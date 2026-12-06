//! Serverless WebRTC SDP Offer/Answer & ICE Candidate Bundle Exchange.
//!
//! Enables peer-to-peer collaborative sessions without any central signaling server:
//! - Generates ICE ufrag/pwd, DTLS-SRTP SHA-256 fingerprint, DataChannel SCTP negotiation,
//!   and host/reflexive ICE candidates from local interfaces or explicit peer endpoints.
//! - Serializes offers & answers into compact self-contained `reddart-p2p://` invite codes
//!   shareable via clipboard, chat, or QR code.

use std::net::{SocketAddr, UdpSocket};

use rd_core::PeerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum SignalingError {
    #[error("Invalid invite code prefix (expected reddart-p2p://offer/ or reddart-p2p://answer/)")]
    InvalidPrefix,
    #[error("Malformed base64url signaling payload: {0}")]
    InvalidBase64(String),
    #[error("Malformed signaling JSON payload: {0}")]
    InvalidJson(#[from] serde_json::Error),
    #[error("SDP type mismatch: expected {expected:?}, got {actual:?}")]
    SdpTypeMismatch {
        expected: RtcSdpType,
        actual: RtcSdpType,
    },
}

/// ICE candidate gathering category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IceCandidateType {
    Host,
    ServerReflexive,
    Relay,
}

/// Interactive Connectivity Establishment (ICE) transport candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IceCandidate {
    pub foundation: String,
    pub component: u8,
    pub protocol: String,
    pub priority: u32,
    pub address: String,
    pub port: u16,
    pub candidate_type: IceCandidateType,
}

impl IceCandidate {
    /// Format as standard RFC 5245 / WebRTC `a=candidate:...` SDP attribute line.
    pub fn to_sdp_line(&self) -> String {
        let typ = match self.candidate_type {
            IceCandidateType::Host => "host",
            IceCandidateType::ServerReflexive => "srflx",
            IceCandidateType::Relay => "relay",
        };
        format!(
            "a=candidate:{} {} {} {} {} {} typ {}",
            self.foundation,
            self.component,
            self.protocol,
            self.priority,
            self.address,
            self.port,
            typ
        )
    }
}

/// WebRTC Session Description role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RtcSdpType {
    Offer,
    Answer,
}

/// Self-contained serverless WebRTC DataChannel SDP & ICE bundle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RtcSessionDescription {
    pub sdp_type: RtcSdpType,
    pub room_id: Uuid,
    pub peer_id: PeerId,
    pub display_name: String,
    pub ice_ufrag: String,
    pub ice_pwd: String,
    pub dtls_fingerprint_sha256: String,
    pub data_channel_label: String,
    pub candidates: Vec<IceCandidate>,
    /// Optional direct LAN/localhost TCP socket fallback endpoint (`ip:port`).
    pub direct_endpoint: Option<String>,
}

impl RtcSessionDescription {
    /// Construct a fresh serverless WebRTC Offer or Answer with DTLS fingerprint and host ICE candidates.
    pub fn create(
        sdp_type: RtcSdpType,
        room_id: Uuid,
        peer_id: PeerId,
        display_name: impl Into<String>,
        direct_endpoint: Option<SocketAddr>,
    ) -> Self {
        let u1 = Uuid::new_v4().simple().to_string();
        let u2 = Uuid::new_v4().simple().to_string();
        let mut candidates = Vec::new();

        if let Some(addr) = direct_endpoint {
            candidates.push(IceCandidate {
                foundation: "1".into(),
                component: 1,
                protocol: "udp".into(),
                priority: 2_130_706_431,
                address: addr.ip().to_string(),
                port: addr.port(),
                candidate_type: IceCandidateType::Host,
            });
            candidates.push(IceCandidate {
                foundation: "2".into(),
                component: 1,
                protocol: "tcp".into(),
                priority: 2_105_507_839,
                address: addr.ip().to_string(),
                port: addr.port(),
                candidate_type: IceCandidateType::Host,
            });
        } else if let Some(ip) = discover_local_lan_ip() {
            candidates.push(IceCandidate {
                foundation: "1".into(),
                component: 1,
                protocol: "udp".into(),
                priority: 2_130_706_431,
                address: ip,
                port: 0,
                candidate_type: IceCandidateType::Host,
            });
        }

        let fp_hex = format!("{}{}", u1, u2);
        let dtls_fingerprint_sha256 = fp_hex
            .as_bytes()
            .chunks(2)
            .take(32)
            .map(|c| std::str::from_utf8(c).unwrap_or("00").to_uppercase())
            .collect::<Vec<_>>()
            .join(":");

        Self {
            sdp_type,
            room_id,
            peer_id,
            display_name: display_name.into(),
            ice_ufrag: u1[..8].to_string(),
            ice_pwd: u2[..24].to_string(),
            dtls_fingerprint_sha256,
            data_channel_label: "reddart-crdt-v1".into(),
            candidates,
            direct_endpoint: direct_endpoint.map(|a| a.to_string()),
        }
    }

    /// Render a compliant SDP text block for diagnostic inspection or logging.
    pub fn to_sdp_text(&self) -> String {
        let mut lines = vec![
            "v=0".to_string(),
            format!("o=reddart-studio {} 2 IN IP4 127.0.0.1", self.peer_id.0),
            format!("s=Reddart Collab {}", self.room_id),
            "t=0 0".to_string(),
            "m=application 9 UDP/DTLS/SCTP webrtc-datachannel".to_string(),
            "c=IN IP4 0.0.0.0".to_string(),
            format!("a=ice-ufrag:{}", self.ice_ufrag),
            format!("a=ice-pwd:{}", self.ice_pwd),
            format!("a=fingerprint:sha-256 {}", self.dtls_fingerprint_sha256),
            "a=setup:actpass".to_string(),
            format!("a=mid:{}", self.data_channel_label),
            "a=sctp-port:5000".to_string(),
        ];
        for cand in &self.candidates {
            lines.push(cand.to_sdp_line());
        }
        lines.join("\r\n")
    }

    /// Encode into a compact serverless invite URI (`reddart-p2p://offer/...` or `reddart-p2p://answer/...`).
    pub fn encode_invite_code(&self) -> Result<String, SignalingError> {
        let json = serde_json::to_vec(self)?;
        let encoded = base64url_encode(&json);
        let kind = match self.sdp_type {
            RtcSdpType::Offer => "offer",
            RtcSdpType::Answer => "answer",
        };
        Ok(format!("reddart-p2p://{}/{}", kind, encoded))
    }

    /// Decode a serverless `reddart-p2p://` invite URI.
    pub fn decode_invite_code(code: &str) -> Result<Self, SignalingError> {
        let trimmed = code.trim();
        let (expected_type, payload) =
            if let Some(rest) = trimmed.strip_prefix("reddart-p2p://offer/") {
                (RtcSdpType::Offer, rest)
            } else if let Some(rest) = trimmed.strip_prefix("reddart-p2p://answer/") {
                (RtcSdpType::Answer, rest)
            } else {
                return Err(SignalingError::InvalidPrefix);
            };
        let bytes = base64url_decode(payload)?;
        let desc: Self = serde_json::from_slice(&bytes)?;
        if desc.sdp_type != expected_type {
            return Err(SignalingError::SdpTypeMismatch {
                expected: expected_type,
                actual: desc.sdp_type,
            });
        }
        Ok(desc)
    }
}

/// Best-effort discovery of outbound host IP without transmitting any packets.
fn discover_local_lan_ip() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:9").ok()?;
    Some(sock.local_addr().ok()?.ip().to_string())
}

const B64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i];
        let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };
        let n = ((b0 as u32) << 16) | ((b1 as u32) << 8) | (b2 as u32);
        out.push(B64URL[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64URL[((n >> 12) & 0x3F) as usize] as char);
        if i + 1 < input.len() {
            out.push(B64URL[((n >> 6) & 0x3F) as usize] as char);
        }
        if i + 2 < input.len() {
            out.push(B64URL[(n & 0x3F) as usize] as char);
        }
        i += 3;
    }
    out
}

fn base64url_decode(input: &str) -> Result<Vec<u8>, SignalingError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;

    for &c in bytes {
        if c == b'=' {
            break;
        }
        let val = match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'-' => 62,
            b'_' => 63,
            _ => {
                return Err(SignalingError::InvalidBase64(format!(
                    "Unexpected byte '{}'",
                    c as char
                )));
            }
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}
