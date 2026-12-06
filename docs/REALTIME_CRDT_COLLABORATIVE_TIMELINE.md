# Real-Time Collaborative Timeline Engine via CRDTs & P2P Sync (Milestone 28)

Reddart Milestone 28 introduces decentralized, conflict-free real-time multi-editor collaboration directly inside the Rust engine and Windows Studio without requiring a central coordination server.

---

## 1. Mathematical & Storage Guarantees (`rd_core::crdt`)

- **Hybrid Logical Clock (`HlcTimestamp`, `LogicalClock`):**
  Every operation carries a strictly ordered causal timestamp `(wall_ms, logical, peer_id)` that preserves happens-before relationships while deterministically breaking simultaneous ties.
- **Arbitrary-Precision Fractional Indexing (`FractionalIndex`):**
  Ordered track lists use base-62 lexicographic string keys (`between(left, right)`), allowing multiple editors to simultaneously insert or reorder tracks between arbitrary positions with zero collision and zero reindexing.
- **Field-Level LWW Registers & Resurrection-Safe Tombstones:**
  `CrdtClipState`, `CrdtTrackState`, `CrdtMarkerState`, and `CrdtSequenceMeta` store individual properties inside `LwwRegister<T>` cells so concurrent non-conflicting edits (e.g., Peer A editing opacity & adding effects while Peer B adjusts volume or trims boundaries) merge non-destructively. Delete tombstones respect `created_at > deleted_at` so `Ctrl+Z` Undo cleanly resurrects deleted clips across all replicas.
- **Append-Only `.reddart-crdt` WAL Delta Log (`CrdtDeltaLog`):**
  CRC32-checksummed binary frames (`b"RDCRDT01"` magic + `[len_le][crc32_le][json_op]`) persist collaborative deltas incrementally and recover cleanly from torn crash writes via `replay_and_repair` and `compact_from`.

---

## 2. Serverless WebRTC Signaling & P2P Transports (`rd_collab`)

- **Serverless WebRTC Offer/Answer & ICE Invite Codes (`rd_collab::signaling`):**
  `RtcSessionDescription` generates RFC 5245 `host` ICE candidates, ICE ufrag/pwd, DTLS-SRTP SHA-256 fingerprints, and self-contained invite URIs (`reddart-p2p://offer/...` and `reddart-p2p://answer/...`) shareable peer-to-peer with zero signaling server infrastructure.
- **P2P Transports (`rd_collab::transport`):**
  - `TcpP2pTransport`: Non-blocking direct localhost / LAN socket DataChannel framing (`WireMessage`).
  - `LoopbackMeshBus`: Deterministic multi-peer router verifying split-brain network partitions, packet duplication, and anti-entropy healing.
- **Session Coordinator (`CollabSession`):**
  Maintains anti-entropy `VersionVector` delta pulls (`Hello` -> `SyncRequest` -> `SyncDelta`), broadcasts throttled playhead & clip selection `PeerPresence`, and persists all local/remote operations to `.reddart-crdt`.

---

## 3. Studio Integration (`platforms/windows`)

- **`LIVE SYNC` Workspace Tab (`collab_panel.rs` & `app.rs`):**
  Create rooms (`reddart-p2p://offer/...`), join via serverless invite code or direct LAN/localhost `ip:port`, trigger manual anti-entropy sync or `.reddart-crdt` WAL replay, view connected peer list, and display live colored remote editor playhead cursors directly on the timeline ruler.

