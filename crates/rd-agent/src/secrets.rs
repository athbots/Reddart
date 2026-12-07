//! Commercial API Key Protection & Redaction Utilities.
//!
//! Uses OS-native Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`) on Windows targets
//! to bind stored BYOK LLM API keys to the active Windows user account at rest in
//! `~/.reddart/ai_config.json`, while preserving transparent backwards compatibility with
//! plain JSON strings and portable obfuscated envelopes on Linux/macOS.

const DPAPI_PREFIX: &str = "enc:dpapi:";
const OBFS_PREFIX: &str = "enc:rdsec:";

/// Encrypt/seal a sensitive API key before saving to local disk.
/// Idempotent: already-sealed strings are returned unchanged, empty strings stay empty.
pub fn seal_api_key(plaintext: &str) -> String {
    let trimmed = plaintext.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with(DPAPI_PREFIX) || trimmed.starts_with(OBFS_PREFIX) {
        return trimmed.to_string();
    }

    #[cfg(target_os = "windows")]
    if let Ok(encrypted) = dpapi_protect(trimmed.as_bytes()) {
        return format!("{DPAPI_PREFIX}{}", base64_encode(&encrypted));
    }

    let obfuscated = xor_stream_transform(trimmed.as_bytes());
    format!("{OBFS_PREFIX}{}", base64_encode(&obfuscated))
}

/// Decrypt/unseal an API key read from local config into in-memory plaintext.
/// Legacy unprefixed plaintext keys remain readable so existing configs upgrade seamlessly.
pub fn unseal_api_key(stored: &str) -> String {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    if let Some(b64) = trimmed.strip_prefix(DPAPI_PREFIX) {
        #[cfg(target_os = "windows")]
        if let Some(raw) = base64_decode(b64)
            && let Ok(plain) = dpapi_unprotect(&raw)
        {
            return String::from_utf8_lossy(&plain).into_owned();
        }
        return String::new();
    }

    if let Some(b64) = trimmed.strip_prefix(OBFS_PREFIX) {
        if let Some(raw) = base64_decode(b64) {
            let plain = xor_stream_transform(&raw);
            return String::from_utf8_lossy(&plain).into_owned();
        }
        return String::new();
    }

    trimmed.to_string()
}

/// Produce a display-safe masked representation (`sk-••••abcd`) for UI telemetry and logs.
pub fn mask_api_key(plaintext_or_sealed: &str) -> String {
    let raw = unseal_api_key(plaintext_or_sealed);
    let chars: Vec<char> = raw.chars().collect();
    if chars.is_empty() {
        return "(none)".into();
    }
    if chars.len() <= 6 {
        return "••••••".into();
    }
    let head: String = chars[..3].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}••••{tail}")
}

/// Returns `true` if `stored` is sealed/encrypted on disk rather than plaintext.
pub fn is_sealed_secret(stored: &str) -> bool {
    let t = stored.trim();
    t.is_empty() || t.starts_with(DPAPI_PREFIX) || t.starts_with(OBFS_PREFIX)
}

fn xor_stream_transform(input: &[u8]) -> Vec<u8> {
    const KEY: &[u8] = b"ReddartCommercialStudioSecretV2!";
    input
        .iter()
        .enumerate()
        .map(|(i, &b)| b ^ KEY[i % KEY.len()] ^ ((i as u8).wrapping_mul(17)))
        .collect()
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[cfg(target_os = "windows")]
#[link(name = "crypt32")]
unsafe extern "system" {
    fn CryptProtectData(
        p_data_in: *const DataBlob,
        sz_data_descr: *const u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut core::ffi::c_void,
        p_prompt_struct: *mut core::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;

    fn CryptUnprotectData(
        p_data_in: *const DataBlob,
        ppsz_data_descr: *mut *mut u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut core::ffi::c_void,
        p_prompt_struct: *mut core::ffi::c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(hmem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
}

#[cfg(target_os = "windows")]
const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

#[cfg(target_os = "windows")]
fn dpapi_entropy_blob() -> (Vec<u8>, DataBlob) {
    let mut entropy = b"Reddart-Studio-BYOK-V2".to_vec();
    let blob = DataBlob {
        cb_data: entropy.len() as u32,
        pb_data: entropy.as_mut_ptr(),
    };
    (entropy, blob)
}

#[cfg(target_os = "windows")]
fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, ()> {
    let mut input_buf = plaintext.to_vec();
    let in_blob = DataBlob {
        cb_data: input_buf.len() as u32,
        pb_data: input_buf.as_mut_ptr(),
    };
    let (_entropy_buf, entropy_blob) = dpapi_entropy_blob();
    let mut out_blob = DataBlob {
        cb_data: 0,
        pb_data: core::ptr::null_mut(),
    };

    // SAFETY: Valid pointers over pinned Vec buffers and stack DataBlob descriptors;
    // out_blob.pb_data is freed immediately with LocalFree after copying bytes.
    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            core::ptr::null(),
            &entropy_blob,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pb_data.is_null() {
        return Err(());
    }
    let slice = unsafe { core::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
    let out = slice.to_vec();
    unsafe {
        LocalFree(out_blob.pb_data as *mut core::ffi::c_void);
    }
    Ok(out)
}

#[cfg(target_os = "windows")]
fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, ()> {
    let mut input_buf = ciphertext.to_vec();
    let in_blob = DataBlob {
        cb_data: input_buf.len() as u32,
        pb_data: input_buf.as_mut_ptr(),
    };
    let (_entropy_buf, entropy_blob) = dpapi_entropy_blob();
    let mut out_blob = DataBlob {
        cb_data: 0,
        pb_data: core::ptr::null_mut(),
    };

    // SAFETY: Valid pointers over pinned Vec buffers and stack DataBlob descriptors;
    // out_blob.pb_data is freed immediately with LocalFree after copying bytes.
    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            core::ptr::null_mut(),
            &entropy_blob,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pb_data.is_null() {
        return Err(());
    }
    let slice = unsafe { core::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
    let out = slice.to_vec();
    unsafe {
        LocalFree(out_blob.pb_data as *mut core::ffi::c_void);
    }
    Ok(out)
}

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        out.push(B64_ALPHABET[b0 >> 2] as char);
        out.push(B64_ALPHABET[((b0 & 0x03) << 4) | (b1 >> 4)] as char);
        out.push(if chunk.len() > 1 {
            B64_ALPHABET[((b1 & 0x0f) << 2) | (b2 >> 6)] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64_ALPHABET[b2 & 0x3f] as char
        } else {
            '='
        });
    }
    out
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let bytes: Vec<u8> = s.bytes().filter(|&b| !b.is_ascii_whitespace()).collect();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for chunk in bytes.chunks_exact(4) {
        let mut vals = [0u8; 4];
        let mut pad = 0usize;
        for (i, &c) in chunk.iter().enumerate() {
            if c == b'=' {
                pad += 1;
                vals[i] = 0;
            } else {
                vals[i] = B64_ALPHABET.iter().position(|&x| x == c)? as u8;
            }
        }
        out.push((vals[0] << 2) | (vals[1] >> 4));
        if pad < 2 {
            out.push((vals[1] << 4) | (vals[2] >> 2));
        }
        if pad == 0 {
            out.push((vals[2] << 6) | vals[3]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_seal_unseal_roundtrip_and_masking() {
        let secret = "AIzaSyD-CommercialReddartKey123456";
        let sealed = seal_api_key(secret);
        assert!(is_sealed_secret(&sealed));
        assert_ne!(sealed, secret);
        assert!(!sealed.contains("ReddartKey"));
        #[cfg(target_os = "windows")]
        assert!(sealed.starts_with(DPAPI_PREFIX));

        assert_eq!(unseal_api_key(&sealed), secret);
        assert_eq!(mask_api_key(&sealed), "AIz••••3456");
        // Idempotent sealing
        assert_eq!(seal_api_key(&sealed), sealed);
        // Legacy plaintext passes through cleanly
        assert_eq!(unseal_api_key(secret), secret);
    }
}

