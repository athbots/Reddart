//! Cross-Platform & MSIX Sandbox-Safe Path Resolution, Bundled Tool Discovery, and Asset Portability.
//!
//! Ensures Reddart operates seamlessly inside read-only versioned sandboxes such as
//! Windows MSIX (`C:\Program Files\WindowsApps\Reddart_<ver>_...`):
//! 1. **Bundled Tool Lookup (`find_ffmpeg_executable`, `find_ffprobe_executable`):**
//!    Resolves `ffmpeg`/`ffprobe` relative to `std::env::current_exe()` (`<exe_dir>\bin\`)
//!    before consulting `PATH`.
//! 2. **Standard AppData Redirection (`user_data_dir`, `default_projects_dir`, `ai_config_path`, `models_dir`):**
//!    Redirects all writable user configs, logs, WAL journals, AI models, and default projects
//!    into `%LOCALAPPDATA%\Reddart` on Windows (which MSIX automatically virtualizes to
//!    `%LOCALAPPDATA%\Packages\<PFN>\LocalCache\Local\Reddart`), never beside `Reddart.exe`.
//! 3. **Portable Asset Identifiers (`to_portable_asset_id`, `resolve_asset_path`):**
//!    Strips installation directory prefixes before persisting references into `.reddart` files
//!    and resolves bundled assets dynamically relative to the active `current_exe()`.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Root writable user data directory (`%LOCALAPPDATA%\Reddart` on Windows).
///
/// Honors `REDDART_DATA_DIR` first (useful for isolated tests or enterprise overrides).
pub fn user_data_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("REDDART_DATA_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|s| !s.is_empty()) {
            return PathBuf::from(local).join("Reddart");
        }
        if let Some(roaming) = std::env::var_os("APPDATA").filter(|s| !s.is_empty()) {
            return PathBuf::from(roaming).join("Reddart");
        }
        if let Some(profile) = std::env::var_os("USERPROFILE").filter(|s| !s.is_empty()) {
            return PathBuf::from(profile)
                .join("AppData")
                .join("Local")
                .join("Reddart");
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME").filter(|s| !s.is_empty()) {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Reddart");
        }
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()) {
            return PathBuf::from(xdg).join("reddart");
        }
        if let Some(home) = std::env::var_os("HOME").filter(|s| !s.is_empty()) {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("reddart");
        }
    }

    std::env::temp_dir().join("Reddart")
}

/// Legacy dot-directory (`~/.reddart`) checked as read-only fallback for pre-v2.0.1 upgrades.
pub fn legacy_user_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .filter(|s| !s.is_empty())
        .map(|h| PathBuf::from(h).join(".reddart"))
}

/// Standard user config directory (equals `user_data_dir()` on Windows so MSIX LocalCache captures all state).
pub fn user_config_dir() -> PathBuf {
    user_data_dir()
}

/// Standard local AI config file (`REDDART_AI_CONFIG` or `%LOCALAPPDATA%\Reddart\ai_config.json`).
pub fn ai_config_path() -> PathBuf {
    if let Ok(p) = std::env::var("REDDART_AI_CONFIG") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    user_config_dir().join("ai_config.json")
}

/// Local neural model cache directory (`REDDART_MODELS_DIR` or `%LOCALAPPDATA%\Reddart\models`).
pub fn models_dir() -> PathBuf {
    if let Ok(p) = std::env::var("REDDART_MODELS_DIR") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    user_data_dir().join("models")
}

/// Default writable folder for unsaved / template `.reddart` projects and WAL journals
/// (`REDDART_PROJECTS_DIR` or `%LOCALAPPDATA%\Reddart\projects`).
pub fn default_projects_dir() -> PathBuf {
    if let Ok(p) = std::env::var("REDDART_PROJECTS_DIR") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    user_data_dir().join("projects")
}

/// Directory storing append-only `.reddart-crdt` collaborative WAL logs.
pub fn collab_dir() -> PathBuf {
    user_data_dir().join("collab")
}

/// Directory storing frame/proxy caches (`%LOCALAPPDATA%\Reddart\cache`).
pub fn cache_dir() -> PathBuf {
    user_data_dir().join("cache")
}

/// Directory storing diagnostic logs (`%LOCALAPPDATA%\Reddart\logs`).
pub fn logs_dir() -> PathBuf {
    user_data_dir().join("logs")
}

/// Locate bundled executable (`ffmpeg` / `ffprobe` / `whisper-cli`) prioritizing `std::env::current_exe()`.
///
/// Search order:
/// 1. Explicit `env_override` environment variable (if set and exists)
/// 2. `<current_exe_dir>/bin/<exe_name>`
/// 3. `<current_exe_dir>/<exe_name>`
/// 4. `<cwd>/bin/<exe_name>` and `<cwd>/ready_to_use/windows/bin/<exe_name>`
/// 5. System `PATH` probe (`<name> -version`)
pub fn find_bundled_tool(tool_stem: &str, env_override: Option<&str>) -> Option<PathBuf> {
    if let Some(var) = env_override
        && let Ok(val) = std::env::var(var)
    {
        let p = PathBuf::from(val.trim());
        if !val.trim().is_empty() && p.exists() {
            return Some(p);
        }
    }

    let bin_name = if cfg!(windows) {
        format!("{tool_stem}.exe")
    } else {
        tool_stem.to_string()
    };

    if let Ok(exe_path) = std::env::current_exe()
        && let Some(exe_dir) = exe_path.parent()
    {
        let bin_sub = exe_dir.join("bin").join(&bin_name);
        if bin_sub.exists() {
            return Some(bin_sub);
        }
        let adjacent = exe_dir.join(&bin_name);
        if adjacent.exists() {
            return Some(adjacent);
        }
    }

    let local_bin = PathBuf::from("bin").join(&bin_name);
    if local_bin.exists() {
        return Some(local_bin);
    }
    let rtu_bin = PathBuf::from("ready_to_use/windows/bin").join(&bin_name);
    if rtu_bin.exists() {
        return Some(rtu_bin);
    }

    let probe = Command::new(tool_stem)
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if probe {
        Some(PathBuf::from(tool_stem))
    } else {
        None
    }
}

/// Locate FFmpeg prioritizing `<current_exe_dir>\bin\ffmpeg.exe` for zero-PATH MSIX operation.
pub fn find_ffmpeg_executable() -> Option<PathBuf> {
    find_bundled_tool("ffmpeg", Some("REDDART_FFMPEG_PATH"))
}

/// Locate FFprobe prioritizing `<current_exe_dir>\bin\ffprobe.exe` for zero-PATH MSIX operation.
pub fn find_ffprobe_executable() -> Option<PathBuf> {
    find_bundled_tool("ffprobe", Some("REDDART_FFPROBE_PATH"))
}

/// Strip install-root prefixes (such as `C:\Program Files\WindowsApps\Reddart_...\`) so
/// bundled assets save as portable relative identifiers (`samples/footage/shot_01.mp4`, etc.).
pub fn to_portable_asset_id(path: impl AsRef<Path>) -> String {
    let raw_str = path.as_ref().to_string_lossy();
    let normalized = raw_str.replace('\\', "/");

    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        let exe_norm = exe_dir.to_string_lossy().replace('\\', "/");
        let exe_prefix = format!("{}/", exe_norm.trim_end_matches('/'));
        if let Some(rel) = strip_prefix_ignore_ascii_case(&normalized, &exe_prefix) {
            return rel.to_string();
        }
    }

    for marker in ["/samples/", "/assets/", "/effects/"] {
        if let Some(pos) = normalized.to_ascii_lowercase().rfind(marker) {
            return normalized[pos + 1..].to_string();
        }
    }

    for prefix in [
        "ready_to_use/windows/samples/",
        "ready_to_use/windows/",
        "ready_to_use/",
    ] {
        if let Some(rel) = strip_prefix_ignore_ascii_case(&normalized, prefix) {
            return rel.to_string();
        }
    }

    if normalized
        .to_ascii_lowercase()
        .ends_with("/reddart_master_demo.mp4")
    {
        return "Reddart_Master_Demo.mp4".to_string();
    }

    normalized
}

fn strip_prefix_ignore_ascii_case<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    if value.len() >= prefix.len() && value[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&value[prefix.len()..])
    } else {
        None
    }
}

/// Extract canonical relative suffixes from any raw or legacy-WindowsApps asset reference.
fn portable_suffix_candidates(raw: &str) -> Vec<PathBuf> {
    let normalized = raw.replace('\\', "/");
    let mut suffixes = Vec::new();

    let clean_raw = normalized.trim_start_matches("./");
    if !clean_raw.is_empty() && !Path::new(clean_raw).is_absolute() {
        suffixes.push(PathBuf::from(clean_raw));
        if let Some(without_samples) = clean_raw.strip_prefix("samples/") {
            suffixes.push(PathBuf::from(without_samples));
        }
    }

    let lower = normalized.to_ascii_lowercase();
    for marker in ["/samples/", "/assets/", "/effects/"] {
        if let Some(pos) = lower.rfind(marker) {
            let tail = &normalized[pos + 1..];
            suffixes.push(PathBuf::from(tail));
            if let Some(without_samples) = tail.strip_prefix("samples/") {
                suffixes.push(PathBuf::from(without_samples));
            }
        }
    }

    if let Some(file_name) = Path::new(raw).file_name() {
        let fname = file_name.to_string_lossy();
        if fname.eq_ignore_ascii_case("Reddart_Master_Demo.mp4") {
            suffixes.push(PathBuf::from(fname.as_ref()));
            suffixes.push(PathBuf::from("samples").join(fname.as_ref()));
        }
    }

    suffixes
}

/// Resolve an asset or media reference against:
/// 1. Direct filesystem path (if it already exists)
/// 2. `REDDART_SAMPLE_DIR` override
/// 3. Active `<current_exe_dir>` & `<current_exe_dir>/samples` (MSIX upgrade-safe)
/// 4. Writable `user_data_dir()` & `default_projects_dir()`
/// 5. Standard repository/working-directory asset roots (`samples/`, `ready_to_use/windows/`, etc.)
pub fn resolve_asset_path(raw_path: &str) -> Option<PathBuf> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return None;
    }

    let direct = PathBuf::from(trimmed);
    if direct.exists() {
        return Some(direct);
    }

    let suffixes = portable_suffix_candidates(trimmed);
    if suffixes.is_empty() {
        return None;
    }

    let mut search_roots: Vec<PathBuf> = Vec::new();
    if let Ok(sample_dir) = std::env::var("REDDART_SAMPLE_DIR")
        && !sample_dir.trim().is_empty()
    {
        search_roots.push(PathBuf::from(sample_dir.trim()));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        search_roots.push(exe_dir.to_path_buf());
        search_roots.push(exe_dir.join("samples"));
        if let Some(parent) = exe_dir.parent() {
            search_roots.push(parent.to_path_buf());
            search_roots.push(parent.join("samples"));
        }
    }
    search_roots.push(user_data_dir());
    search_roots.push(user_data_dir().join("samples"));
    search_roots.extend([
        PathBuf::from("samples"),
        PathBuf::from("../samples"),
        PathBuf::from("ready_to_use/demos"),
        PathBuf::from("ready_to_use/windows/samples"),
        PathBuf::from("ready_to_use/windows"),
        PathBuf::from("ready_to_use"),
        PathBuf::from("../ready_to_use/demos"),
        PathBuf::from("../../ready_to_use/demos"),
        PathBuf::from("../../../ready_to_use/demos"),
        PathBuf::from("../ready_to_use/windows/samples"),
        PathBuf::from("../../ready_to_use/windows/samples"),
        PathBuf::from("../../../ready_to_use/windows/samples"),
    ]);

    for root in &search_roots {
        for suffix in &suffixes {
            let candidate = root.join(suffix);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_portable_asset_id_strips_windowsapps_or_install_prefix() {
        let winapps =
            r"C:\Program Files\WindowsApps\Reddart_2.0.0_x64__abc123\samples\footage\shot_01.mp4";
        assert_eq!(to_portable_asset_id(winapps), "samples/footage/shot_01.mp4");

        let demo_abs =
            r"C:\Program Files\WindowsApps\Reddart_2.0.0_x64__abc123\Reddart_Master_Demo.mp4";
        assert_eq!(to_portable_asset_id(demo_abs), "Reddart_Master_Demo.mp4");
    }

    #[test]
    fn test_resolve_bundled_asset_across_renamed_dir() {
        let temp_root =
            std::env::temp_dir().join(format!("reddart_paths_test_{}", uuid::Uuid::new_v4()));
        let renamed_install = temp_root.join("Reddart_Renamed_v201");
        let footage_dir = renamed_install.join("samples").join("footage");
        std::fs::create_dir_all(&footage_dir).unwrap();
        let file = footage_dir.join("shot_01.mp4");
        std::fs::write(&file, b"fake mp4").unwrap();

        // Simulate a legacy project saved with old versioned WindowsApps absolute path
        let legacy_ref =
            r"C:\Program Files\WindowsApps\Reddart_2.0.0_x64__old\samples\footage\shot_01.mp4";
        // Check suffix extraction matches renamed install dir cleanly
        let suffixes = portable_suffix_candidates(legacy_ref);
        assert!(suffixes.iter().any(|s| renamed_install.join(s).exists()));

        let _ = std::fs::remove_dir_all(&temp_root);
    }

    #[test]
    fn test_appdata_paths_do_not_target_current_exe_dir() {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let data_dir = user_data_dir();
        if let Some(ed) = exe_dir {
            assert_ne!(data_dir, ed);
        }
        assert!(default_projects_dir().starts_with(&data_dir));
        assert!(models_dir().starts_with(&data_dir));
    }
}
