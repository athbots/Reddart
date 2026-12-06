//! P2P DataChannel Transport Abstraction:
//! - `WireMessage` protocol (Hello / VectorClock / Delta batch / Presence / Heartbeat)
//! - `LoopbackMeshBus` & `LoopbackMeshEndpoint` (deterministic multi-peer mesh with partition & reorder injection)
//! - `TcpP2pTransport` (real non-blocking P2P LAN/localhost length-prefixed JSON DataChannel over sockets)

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use rd_core::{ClipId, CrdtEnvelope, PeerId, TimestampUs, VersionVector};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("Socket I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Peer transport is disconnected")]
    Disconnected,
}

/// Real-time peer playhead and active clip selection awareness.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeerPresence {
    pub peer_id: PeerId,
    pub display_name: String,
    pub playhead_us: TimestampUs,
    pub selected_clip_id: Option<ClipId>,
    pub color_rgb: [u8; 3],
    pub updated_ms: u64,
}

/// Protocol messages exchanged over a Reddart P2P DataChannel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WireMessage {
    Hello {
        peer_id: PeerId,
        display_name: String,
        color_rgb: [u8; 3],
        version_vector: VersionVector,
    },
    SyncRequest {
        sender: PeerId,
        known: VersionVector,
    },
    SyncDelta {
        sender: PeerId,
        ops: Vec<CrdtEnvelope>,
    },
    PresenceUpdate(PeerPresence),
    Heartbeat {
        peer_id: PeerId,
        sent_ms: u64,
    },
    Goodbye {
        peer_id: PeerId,
    },
}

/// Abstract bidirectional P2P DataChannel transport.
pub trait PeerTransport: Send {
    fn local_peer_id(&self) -> PeerId;
    fn local_addr(&self) -> Option<SocketAddr>;
    fn is_connected(&self) -> bool;
    fn broadcast(&mut self, msg: &WireMessage) -> Result<(), TransportError>;
    fn poll_inbound(&mut self) -> Vec<WireMessage>;
    fn peer_count(&self) -> usize;
}

/// Shared state for in-process deterministic multi-peer loopback testing & simulation.
#[derive(Default)]
struct MeshShared {
    inboxes: HashMap<PeerId, VecDeque<WireMessage>>,
    partitions: HashSet<(PeerId, PeerId)>,
    duplicate_packets: bool,
}

/// In-memory multi-peer network router supporting split-brain partitions & packet duplication.
#[derive(Clone, Default)]
pub struct LoopbackMeshBus {
    inner: Arc<Mutex<MeshShared>>,
}

impl LoopbackMeshBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, peer: PeerId) -> LoopbackMeshEndpoint {
        let mut g = self.inner.lock().unwrap();
        g.inboxes.entry(peer).or_default();
        LoopbackMeshEndpoint {
            peer,
            bus: Arc::clone(&self.inner),
        }
    }

    /// Block communication asymmetrically or symmetrically between two peers to simulate network partition.
    pub fn set_partition(&self, a: PeerId, b: PeerId, partitioned: bool) {
        let mut g = self.inner.lock().unwrap();
        if partitioned {
            g.partitions.insert((a, b));
            g.partitions.insert((b, a));
        } else {
            g.partitions.remove(&(a, b));
            g.partitions.remove(&(b, a));
        }
    }

    /// Enable packet duplication to verify CRDT idempotency.
    pub fn set_duplicate_packets(&self, enabled: bool) {
        self.inner.lock().unwrap().duplicate_packets = enabled;
    }
}

/// Endpoint registered on a `LoopbackMeshBus`.
pub struct LoopbackMeshEndpoint {
    peer: PeerId,
    bus: Arc<Mutex<MeshShared>>,
}

impl PeerTransport for LoopbackMeshEndpoint {
    fn local_peer_id(&self) -> PeerId {
        self.peer
    }

    fn local_addr(&self) -> Option<SocketAddr> {
        None
    }

    fn is_connected(&self) -> bool {
        true
    }

    fn broadcast(&mut self, msg: &WireMessage) -> Result<(), TransportError> {
        let mut g = self.bus.lock().unwrap();
        let dup = g.duplicate_packets;
        let targets: Vec<PeerId> = g
            .inboxes
            .keys()
            .copied()
            .filter(|&dst| dst != self.peer && !g.partitions.contains(&(self.peer, dst)))
            .collect();
        for dst in targets {
            if let Some(q) = g.inboxes.get_mut(&dst) {
                q.push_back(msg.clone());
                if dup {
                    q.push_back(msg.clone());
                }
            }
        }
        Ok(())
    }

    fn poll_inbound(&mut self) -> Vec<WireMessage> {
        let mut g = self.bus.lock().unwrap();
        if let Some(q) = g.inboxes.get_mut(&self.peer) {
            q.drain(..).collect()
        } else {
            Vec::new()
        }
    }

    fn peer_count(&self) -> usize {
        self.bus.lock().unwrap().inboxes.len().saturating_sub(1)
    }
}

struct TcpConnState {
    stream: TcpStream,
    rx_buf: Vec<u8>,
}

/// Real non-blocking P2P DataChannel over TCP sockets (localhost / LAN direct connection).
pub struct TcpP2pTransport {
    peer: PeerId,
    listener: Option<TcpListener>,
    local_addr: Option<SocketAddr>,
    conns: Vec<TcpConnState>,
}

impl TcpP2pTransport {
    /// Host a P2P listener on `bind_addr` (e.g. `"127.0.0.1:0"` or `"0.0.0.0:17940"`).
    pub fn bind_host(peer: PeerId, bind_addr: &str) -> Result<Self, TransportError> {
        let listener = TcpListener::bind(bind_addr)?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        Ok(Self {
            peer,
            listener: Some(listener),
            local_addr: Some(addr),
            conns: Vec::new(),
        })
    }

    /// Connect directly to a remote P2P DataChannel host address (`ip:port`).
    pub fn connect(peer: PeerId, remote_addr: &str) -> Result<Self, TransportError> {
        let stream = TcpStream::connect(remote_addr)?;
        stream.set_nonblocking(true)?;
        let _ = stream.set_nodelay(true);
        Ok(Self {
            peer,
            listener: None,
            local_addr: stream.local_addr().ok(),
            conns: vec![TcpConnState {
                stream,
                rx_buf: Vec::new(),
            }],
        })
    }

    /// Accept any newly connected peers without blocking.
    pub fn accept_pending(&mut self) {
        if let Some(ref listener) = self.listener {
            while let Ok((stream, _addr)) = listener.accept() {
                if stream.set_nonblocking(true).is_ok() {
                    let _ = stream.set_nodelay(true);
                    self.conns.push(TcpConnState {
                        stream,
                        rx_buf: Vec::new(),
                    });
                }
            }
        }
    }
}

impl PeerTransport for TcpP2pTransport {
    fn local_peer_id(&self) -> PeerId {
        self.peer
    }

    fn local_addr(&self) -> Option<SocketAddr> {
        self.local_addr
    }

    fn is_connected(&self) -> bool {
        self.listener.is_some() || !self.conns.is_empty()
    }

    fn broadcast(&mut self, msg: &WireMessage) -> Result<(), TransportError> {
        self.accept_pending();
        let payload = serde_json::to_vec(msg)?;
        let len_prefix = (payload.len() as u32).to_be_bytes();
        let mut frame = Vec::with_capacity(4 + payload.len());
        frame.extend_from_slice(&len_prefix);
        frame.extend_from_slice(&payload);

        let mut keep = Vec::with_capacity(self.conns.len());
        for mut conn in self.conns.drain(..) {
            match write_all_nonblocking(&mut conn.stream, &frame) {
                Ok(()) => keep.push(conn),
                Err(_) => {
                    // Drop broken socket cleanly
                }
            }
        }
        self.conns = keep;
        Ok(())
    }

    fn poll_inbound(&mut self) -> Vec<WireMessage> {
        self.accept_pending();
        let mut messages = Vec::new();
        let mut keep = Vec::with_capacity(self.conns.len());

        for mut conn in self.conns.drain(..) {
            let mut chunk = [0u8; 4096];
            let mut alive = true;
            loop {
                match conn.stream.read(&mut chunk) {
                    Ok(0) => {
                        alive = false;
                        break;
                    }
                    Ok(n) => conn.rx_buf.extend_from_slice(&chunk[..n]),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        alive = false;
                        break;
                    }
                }
            }

            while conn.rx_buf.len() >= 4 {
                let len = u32::from_be_bytes([
                    conn.rx_buf[0],
                    conn.rx_buf[1],
                    conn.rx_buf[2],
                    conn.rx_buf[3],
                ]) as usize;
                if conn.rx_buf.len() < 4 + len {
                    break;
                }
                let slice: Vec<u8> = conn.rx_buf.drain(..4 + len).skip(4).collect();
                if let Ok(msg) = serde_json::from_slice::<WireMessage>(&slice) {
                    messages.push(msg);
                }
            }

            if alive {
                keep.push(conn);
            }
        }
        self.conns = keep;
        messages
    }

    fn peer_count(&self) -> usize {
        self.conns.len()
    }
}

fn write_all_nonblocking(stream: &mut TcpStream, mut data: &[u8]) -> std::io::Result<()> {
    let mut attempts = 0;
    while !data.is_empty() {
        match stream.write(data) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "Socket closed",
                ));
            }
            Ok(n) => data = &data[n..],
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                attempts += 1;
                if attempts > 50 {
                    return Err(e);
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
