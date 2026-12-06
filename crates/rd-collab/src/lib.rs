//! # rd-collab: Real-Time Collaborative Timeline Synchronization Engine
//!
//! Connects `rd_core::CrdtTimeline` with serverless WebRTC DataChannel SDP/ICE signaling
//! and peer-to-peer transports (`LoopbackMeshBus` & `TcpP2pTransport`).

pub mod session;
pub mod signaling;
pub mod transport;

pub use session::{CollabSession, SessionMetrics, SessionState};
pub use signaling::{
    IceCandidate, IceCandidateType, RtcSdpType, RtcSessionDescription, SignalingError,
};
pub use transport::{
    LoopbackMeshBus, LoopbackMeshEndpoint, PeerPresence, PeerTransport, TcpP2pTransport,
    TransportError, WireMessage,
};
