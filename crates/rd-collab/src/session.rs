//! High-Level Collaborative Session Coordinator (`CollabSession`).
//!
//! Combines:
//! - Convergent `CrdtTimeline` state
//! - Append-only `.reddart-crdt` WAL delta log
//! - Serverless WebRTC SDP Offer/Answer signaling codes
//! - Live peer presence (remote playheads + clip selections)
//! - Anti-entropy delta sync over `PeerTransport`

use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rd_core::{
    ClipId, CrdtDeltaLog, CrdtEnvelope, CrdtTimeline, PeerId, Project, TimestampUs, VersionVector,
};
use uuid::Uuid;

use crate::signaling::{RtcSdpType, RtcSessionDescription, SignalingError};
use crate::transport::{PeerPresence, PeerTransport, TransportError, WireMessage};

/// Handshake and connection lifecycle state for a P2P DataChannel session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionState {
    Idle,
    OfferCreated { room_id: Uuid },
    AnswerApplied { room_id: Uuid },
    Connected { peer_count: usize },
}

/// Statistics for the collaborative session UI & diagnostics.
#[derive(Debug, Clone, Default)]
pub struct SessionMetrics {
    pub local_ops_emitted: u64,
    pub remote_ops_applied: u64,
    pub anti_entropy_syncs: u64,
}

/// Full P2P Collaborative Editing Coordinator.
pub struct CollabSession {
    pub room_id: Uuid,
    pub display_name: String,
    pub color_rgb: [u8; 3],
    pub state: SessionState,
    pub crdt: CrdtTimeline,
    pub delta_log: Option<CrdtDeltaLog>,
    pub remote_presences: HashMap<PeerId, PeerPresence>,
    pub remote_vectors: HashMap<PeerId, VersionVector>,
    pub metrics: SessionMetrics,
    pub last_offer: Option<RtcSessionDescription>,
    pub last_answer: Option<RtcSessionDescription>,
    transport: Box<dyn PeerTransport>,
}

impl CollabSession {
    /// Start a collaborative session backed by an existing `Project` and `PeerTransport`.
    pub fn new(
        display_name: impl Into<String>,
        color_rgb: [u8; 3],
        project: &Project,
        transport: Box<dyn PeerTransport>,
        wal_path: Option<&Path>,
    ) -> std::io::Result<Self> {
        let peer_id = transport.local_peer_id();
        let mut crdt = CrdtTimeline::from_project(peer_id, project);
        let delta_log = match wal_path {
            Some(p) => {
                if p.exists() {
                    if let Ok(report) = CrdtDeltaLog::replay_and_repair(p) {
                        for env in &report.envelopes {
                            crdt.apply_envelope(env);
                        }
                    }
                }
                Some(CrdtDeltaLog::open(p)?)
            }
            None => None,
        };

        let room_id = project.id;
        Ok(Self {
            room_id,
            display_name: display_name.into(),
            color_rgb,
            state: SessionState::Idle,
            crdt,
            delta_log,
            remote_presences: HashMap::new(),
            remote_vectors: HashMap::new(),
            metrics: SessionMetrics::default(),
            last_offer: None,
            last_answer: None,
            transport,
        })
    }

    pub fn local_peer_id(&self) -> PeerId {
        self.crdt.peer_id
    }

    pub fn local_endpoint_addr(&self) -> Option<String> {
        self.transport.local_addr().map(|a| a.to_string())
    }

    /// Replace the active network transport (e.g. switching from idle loopback to live TCP socket).
    pub fn set_transport(&mut self, transport: Box<dyn PeerTransport>) {
        self.transport = transport;
    }

    /// Generate a serverless WebRTC SDP Offer invite code (`reddart-p2p://offer/...`).
    pub fn create_serverless_offer(&mut self) -> Result<String, SignalingError> {
        let desc = RtcSessionDescription::create(
            RtcSdpType::Offer,
            self.room_id,
            self.crdt.peer_id,
            self.display_name.clone(),
            self.transport.local_addr(),
        );
        let code = desc.encode_invite_code()?;
        self.state = SessionState::OfferCreated {
            room_id: self.room_id,
        };
        self.last_offer = Some(desc);
        Ok(code)
    }

    /// Accept a peer's `reddart-p2p://offer/...` code and generate an Answer invite code (`reddart-p2p://answer/...`).
    pub fn accept_offer_and_create_answer(
        &mut self,
        offer_code: &str,
    ) -> Result<(RtcSessionDescription, String), SignalingError> {
        let offer = RtcSessionDescription::decode_invite_code(offer_code)?;
        if offer.sdp_type != RtcSdpType::Offer {
            return Err(SignalingError::SdpTypeMismatch {
                expected: RtcSdpType::Offer,
                actual: offer.sdp_type,
            });
        }
        self.room_id = offer.room_id;
        let answer = RtcSessionDescription::create(
            RtcSdpType::Answer,
            offer.room_id,
            self.crdt.peer_id,
            self.display_name.clone(),
            self.transport.local_addr(),
        );
        let code = answer.encode_invite_code()?;
        self.state = SessionState::AnswerApplied {
            room_id: offer.room_id,
        };
        self.last_answer = Some(answer);
        Ok((offer, code))
    }

    /// Apply a remote peer's `reddart-p2p://answer/...` code on the offering side.
    pub fn apply_remote_answer(
        &mut self,
        answer_code: &str,
    ) -> Result<RtcSessionDescription, SignalingError> {
        let answer = RtcSessionDescription::decode_invite_code(answer_code)?;
        if answer.sdp_type != RtcSdpType::Answer {
            return Err(SignalingError::SdpTypeMismatch {
                expected: RtcSdpType::Answer,
                actual: answer.sdp_type,
            });
        }
        self.state = SessionState::Connected {
            peer_count: self.transport.peer_count().max(1),
        };
        self.last_answer = Some(answer.clone());
        Ok(answer)
    }

    /// Announce presence + version vector to connected peers.
    pub fn send_hello(&mut self) -> Result<(), TransportError> {
        self.transport.broadcast(&WireMessage::Hello {
            peer_id: self.crdt.peer_id,
            display_name: self.display_name.clone(),
            color_rgb: self.color_rgb,
            version_vector: self.crdt.version_vector.clone(),
        })
    }

    /// Broadcast local playhead and active selection presence.
    pub fn publish_presence(
        &mut self,
        playhead_us: TimestampUs,
        selected_clip_id: Option<ClipId>,
    ) -> Result<(), TransportError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.transport
            .broadcast(&WireMessage::PresenceUpdate(PeerPresence {
                peer_id: self.crdt.peer_id,
                display_name: self.display_name.clone(),
                playhead_us,
                selected_clip_id,
                color_rgb: self.color_rgb,
                updated_ms: now,
            }))
    }

    /// Diff the local `Project` after a command, persist to `.reddart-crdt`, and broadcast delta ops.
    pub fn publish_project_changes(
        &mut self,
        project: &Project,
    ) -> Result<Vec<CrdtEnvelope>, TransportError> {
        let deltas = self.crdt.sync_from_project(project);
        if !deltas.is_empty() {
            if let Some(ref mut log) = self.delta_log {
                log.append_batch(&deltas)?;
            }
            self.metrics.local_ops_emitted += deltas.len() as u64;
            self.transport.broadcast(&WireMessage::SyncDelta {
                sender: self.crdt.peer_id,
                ops: deltas.clone(),
            })?;
        }
        Ok(deltas)
    }

    /// Trigger an anti-entropy delta pull from connected peers using our current `VersionVector`.
    pub fn request_anti_entropy_sync(&mut self) -> Result<(), TransportError> {
        self.metrics.anti_entropy_syncs += 1;
        self.transport.broadcast(&WireMessage::SyncRequest {
            sender: self.crdt.peer_id,
            known: self.crdt.version_vector.clone(),
        })
    }

    /// Pump inbound P2P DataChannel messages, update CRDT & `.reddart-crdt`, and optionally update `project`.
    /// Returns the number of newly applied remote CRDT operations (`> 0` means timeline changed!).
    pub fn poll_and_apply(&mut self, project: Option<&mut Project>) -> usize {
        let inbound = self.transport.poll_inbound();
        let mut applied_count = 0usize;
        let mut outbound_replies: Vec<WireMessage> = Vec::new();
        let mut newly_applied_ops: Vec<CrdtEnvelope> = Vec::new();

        for msg in inbound {
            match msg {
                WireMessage::Hello {
                    peer_id,
                    display_name,
                    color_rgb,
                    version_vector,
                } => {
                    self.remote_vectors.insert(peer_id, version_vector.clone());
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64;
                    self.remote_presences
                        .entry(peer_id)
                        .and_modify(|p| {
                            p.display_name = display_name.clone();
                            p.color_rgb = color_rgb;
                            p.updated_ms = now;
                        })
                        .or_insert(PeerPresence {
                            peer_id,
                            display_name,
                            playhead_us: 0,
                            selected_clip_id: None,
                            color_rgb,
                            updated_ms: now,
                        });
                    let missing = self.crdt.ops_since(&version_vector);
                    if !missing.is_empty() {
                        outbound_replies.push(WireMessage::SyncDelta {
                            sender: self.crdt.peer_id,
                            ops: missing,
                        });
                    }
                    outbound_replies.push(WireMessage::SyncRequest {
                        sender: self.crdt.peer_id,
                        known: self.crdt.version_vector.clone(),
                    });
                }
                WireMessage::SyncRequest { known, .. } => {
                    let missing = self.crdt.ops_since(&known);
                    if !missing.is_empty() {
                        outbound_replies.push(WireMessage::SyncDelta {
                            sender: self.crdt.peer_id,
                            ops: missing,
                        });
                    }
                }
                WireMessage::SyncDelta { ops, .. } => {
                    for env in ops {
                        if self.crdt.apply_envelope(&env) {
                            applied_count += 1;
                            newly_applied_ops.push(env);
                        }
                    }
                }
                WireMessage::PresenceUpdate(p) => {
                    if p.peer_id != self.crdt.peer_id {
                        self.remote_presences.insert(p.peer_id, p);
                    }
                }
                WireMessage::Heartbeat { .. } => {}
                WireMessage::Goodbye { peer_id } => {
                    self.remote_presences.remove(&peer_id);
                    self.remote_vectors.remove(&peer_id);
                }
            }
        }

        if !newly_applied_ops.is_empty() {
            self.metrics.remote_ops_applied += newly_applied_ops.len() as u64;
            if let Some(ref mut log) = self.delta_log {
                let _ = log.append_batch(&newly_applied_ops);
            }
            if let Some(proj) = project {
                self.crdt.apply_to_project(proj);
            }
        }

        for reply in outbound_replies {
            let _ = self.transport.broadcast(&reply);
        }

        if self.transport.peer_count() > 0 {
            self.state = SessionState::Connected {
                peer_count: self.transport.peer_count(),
            };
        }

        applied_count
    }

    pub fn leave(&mut self) {
        let _ = self.transport.broadcast(&WireMessage::Goodbye {
            peer_id: self.crdt.peer_id,
        });
        self.state = SessionState::Idle;
    }
}
