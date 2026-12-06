//! Real-Time Collaborative Timeline Engine via CRDTs & Append-Only `.reddart-crdt` WAL Deltas.
//!
//! Provides mathematically convergent replicated timeline state across distributed peers:
//! - **Hybrid Logical Clock (`HlcTimestamp`, `LogicalClock`):** Strict causal ordering with
//!   deterministic `(wall_ms, logical, peer)` total order tie-breaking.
//! - **Fractional Indexing (`FractionalIndex`):** Arbitrary-precision base-62 lexicographic
//!   ordering keys supporting unbounded interleaved insertions with zero reindexing.
//! - **Field-Level LWW Registers + Resurrection-Safe Tombstones:** Concurrent edits to distinct
//!   clip properties merge without loss; concurrent edits to the same field converge identically
//!   on all peers regardless of message arrival order.
//! - **Append-Only `.reddart-crdt` Delta Log (`CrdtDeltaLog`):** CRC32-checksummed WAL binary
//!   framing with automatic torn-write truncation recovery.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::clip::{Clip, ClipEffect, ClipId, ClipKind, RetimeMode, Transform2D};
use crate::journal::crc32_checksum;
use crate::keyframe::KeyframeTrack;
use crate::project::Project;
use crate::timeline::{Timeline, TimelineMarker};
use crate::track::{TrackId, TrackKind};
use crate::{FrameRate, Resolution, TimestampUs};

/// Binary magic header for append-only `.reddart-crdt` delta logs.
pub const CRDT_WAL_MAGIC: &[u8; 8] = b"RDCRDT01";

/// Base-62 alphabet (ASCII-sorted: `0..9 < A..Z < a..z`) for fractional indexing.
const BASE62_ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// Globally unique identifier for a collaborative editing peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PeerId(pub Uuid);

impl PeerId {
    /// Generate a new random PeerId.
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    /// Generate a deterministic TrackId scoped to this peer and counter to prevent cross-peer ID collisions.
    pub fn scoped_track_id(&self, local_counter: u32) -> TrackId {
        let bytes = self.0.as_bytes();
        let peer_tag = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) | 0x8000_0000;
        TrackId(((peer_tag as u64) << 32) | (local_counter as u64))
    }
}

impl Default for PeerId {
    fn default() -> Self {
        Self::new()
    }
}

/// Hybrid Logical Clock timestamp providing a strict total order across all distributed operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct HlcTimestamp {
    pub wall_ms: u64,
    pub logical: u32,
    pub peer: PeerId,
}

impl HlcTimestamp {
    pub fn zero(peer: PeerId) -> Self {
        Self {
            wall_ms: 0,
            logical: 0,
            peer,
        }
    }
}

/// Per-peer Hybrid Logical Clock maintaining monotonicity across local ticks and remote observations.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogicalClock {
    pub peer: PeerId,
    pub last: HlcTimestamp,
}

impl LogicalClock {
    pub fn new(peer: PeerId) -> Self {
        Self {
            peer,
            last: HlcTimestamp::zero(peer),
        }
    }

    fn system_wall_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }

    /// Advance the clock for a new local event.
    pub fn tick(&mut self) -> HlcTimestamp {
        let phys = Self::system_wall_ms();
        let (wall_ms, logical) = if phys > self.last.wall_ms {
            (phys, 0)
        } else {
            (self.last.wall_ms, self.last.logical.saturating_add(1))
        };
        self.last = HlcTimestamp {
            wall_ms,
            logical,
            peer: self.peer,
        };
        self.last
    }

    /// Observe a remote HLC timestamp and advance local clock past it.
    pub fn observe(&mut self, remote: HlcTimestamp) -> HlcTimestamp {
        let phys = Self::system_wall_ms();
        let max_wall = phys.max(self.last.wall_ms).max(remote.wall_ms);
        let logical = if max_wall == self.last.wall_ms && max_wall == remote.wall_ms {
            self.last.logical.max(remote.logical).saturating_add(1)
        } else if max_wall == self.last.wall_ms {
            self.last.logical.saturating_add(1)
        } else if max_wall == remote.wall_ms {
            remote.logical.saturating_add(1)
        } else {
            0
        };
        self.last = HlcTimestamp {
            wall_ms: max_wall,
            logical,
            peer: self.peer,
        };
        self.last
    }
}

/// Arbitrary-precision lexicographic fractional indexing for ordered collections (tracks, layers).
pub struct FractionalIndex;

impl FractionalIndex {
    fn char_to_idx(b: u8) -> usize {
        BASE62_ALPHABET
            .iter()
            .position(|&c| c == b)
            .unwrap_or(BASE62_ALPHABET.len() / 2)
    }

    fn idx_to_char(idx: usize) -> char {
        BASE62_ALPHABET[idx.min(BASE62_ALPHABET.len() - 1)] as char
    }

    /// Generate a fractional index string strictly ordered between `left` and `right` (`left < mid < right`).
    pub fn between(left: Option<&str>, right: Option<&str>) -> String {
        match (left, right) {
            (None, None) => "V".to_string(),
            (None, Some(r)) => Self::before(r),
            (Some(l), None) => Self::after(l),
            (Some(l), Some(r)) => {
                if l >= r {
                    return Self::after(l);
                }
                Self::midpoint(l, r)
            }
        }
    }

    /// Generate a key strictly less than `right`.
    pub fn before(right: &str) -> String {
        if right.is_empty() {
            return "V".to_string();
        }
        let bytes = right.as_bytes();
        let mut prefix = String::new();
        for &b in bytes {
            let idx = Self::char_to_idx(b);
            if idx > 1 {
                prefix.push(Self::idx_to_char(idx / 2));
                return prefix;
            } else if idx == 1 {
                prefix.push(Self::idx_to_char(0));
                prefix.push('V');
                return prefix;
            } else {
                prefix.push(Self::idx_to_char(0));
            }
        }
        format!("{}V", prefix)
    }

    /// Generate a key strictly greater than `left`.
    pub fn after(left: &str) -> String {
        if left.is_empty() {
            return "V".to_string();
        }
        let bytes = left.as_bytes();
        let last_idx = Self::char_to_idx(*bytes.last().unwrap_or(&b'V'));
        let max_idx = BASE62_ALPHABET.len() - 1;
        if last_idx + 1 < max_idx {
            let mut out = left[..left.len() - 1].to_string();
            let mid = (last_idx + 1 + max_idx) / 2;
            out.push(Self::idx_to_char(mid.max(last_idx + 1)));
            out
        } else {
            format!("{}V", left)
        }
    }

    fn midpoint(left: &str, right: &str) -> String {
        let lb = left.as_bytes();
        let rb = right.as_bytes();
        let mut out = String::new();
        let max_len = lb.len().max(rb.len());

        for pos in 0..=max_len {
            let li = if pos < lb.len() {
                Self::char_to_idx(lb[pos])
            } else {
                0
            };
            let ri = if pos < rb.len() {
                Self::char_to_idx(rb[pos])
            } else {
                BASE62_ALPHABET.len() - 1
            };

            if li == ri {
                out.push(Self::idx_to_char(li));
                continue;
            }
            if ri > li + 1 {
                out.push(Self::idx_to_char((li + ri) / 2));
                return out;
            }
            // Adjacent digits (e.g., li and li+1): keep `li` and recurse against suffix or max
            out.push(Self::idx_to_char(li));
            let suffix = if pos + 1 < lb.len() {
                &left[pos + 1..]
            } else {
                ""
            };
            let tail = Self::after(suffix);
            out.push_str(&tail);
            return out;
        }
        format!("{}V", left)
    }

    /// Generate `count` evenly spaced fractional keys in strictly ascending lexicographical order.
    pub fn spread(count: usize) -> Vec<String> {
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let prev = out.last().map(|s: &String| s.as_str());
            out.push(Self::between(prev, None));
        }
        out
    }
}

/// Last-Write-Wins register ordered by `HlcTimestamp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LwwRegister<T> {
    pub value: T,
    pub ts: HlcTimestamp,
}

impl<T: Clone> LwwRegister<T> {
    pub fn new(value: T, ts: HlcTimestamp) -> Self {
        Self { value, ts }
    }

    /// Apply candidate value if `ts > self.ts`. Returns `true` if updated.
    pub fn set(&mut self, value: T, ts: HlcTimestamp) -> bool {
        if ts > self.ts {
            self.value = value;
            self.ts = ts;
            true
        } else {
            false
        }
    }

    /// Lattice join of two LWW registers.
    pub fn merge(&mut self, other: &Self) {
        if other.ts > self.ts {
            self.value = other.value.clone();
            self.ts = other.ts;
        }
    }
}

/// Unique operation identifier for deduplication and vector clock tracking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct OpId {
    pub peer: PeerId,
    pub seq: u64,
}

/// Per-peer sequence counters for anti-entropy delta synchronization.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionVector {
    pub clocks: BTreeMap<PeerId, u64>,
}

impl VersionVector {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, peer: &PeerId) -> u64 {
        self.clocks.get(peer).copied().unwrap_or(0)
    }

    pub fn observe(&mut self, id: OpId) {
        let entry = self.clocks.entry(id.peer).or_insert(0);
        if id.seq > *entry {
            *entry = id.seq;
        }
    }

    pub fn merge(&mut self, other: &VersionVector) {
        for (&peer, &seq) in &other.clocks {
            let entry = self.clocks.entry(peer).or_insert(0);
            if seq > *entry {
                *entry = seq;
            }
        }
    }
}

/// CRDT Track record supporting out-of-order upserts, fractional reordering, and tombstones.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrdtTrackState {
    pub id: TrackId,
    pub kind: TrackKind,
    pub name: LwwRegister<String>,
    pub order_key: LwwRegister<String>,
    pub enabled: LwwRegister<bool>,
    pub locked: LwwRegister<bool>,
    pub created_at: HlcTimestamp,
    pub deleted_at: Option<HlcTimestamp>,
}

impl CrdtTrackState {
    pub fn is_alive(&self) -> bool {
        match self.deleted_at {
            Some(del_ts) => self.created_at > del_ts,
            None => true,
        }
    }
}

/// CRDT Clip record with field-level LWW registers for non-destructive multi-peer concurrent edits.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrdtClipState {
    pub id: ClipId,
    pub track_id: LwwRegister<TrackId>,
    pub kind: LwwRegister<ClipKind>,
    pub position_us: LwwRegister<TimestampUs>,
    pub source_in_us: LwwRegister<TimestampUs>,
    pub source_out_us: LwwRegister<TimestampUs>,
    pub speed: LwwRegister<f64>,
    pub retime_mode: LwwRegister<RetimeMode>,
    pub opacity: LwwRegister<f32>,
    pub transform: LwwRegister<Transform2D>,
    pub effects: LwwRegister<Vec<ClipEffect>>,
    pub volume: LwwRegister<f32>,
    pub pan: LwwRegister<f32>,
    pub pan_surround: LwwRegister<f32>,
    pub lfe_send: LwwRegister<f32>,
    pub keyframes: LwwRegister<HashMap<String, KeyframeTrack>>,
    pub created_at: HlcTimestamp,
    pub deleted_at: Option<HlcTimestamp>,
}

impl CrdtClipState {
    pub fn from_clip(track_id: TrackId, clip: &Clip, ts: HlcTimestamp) -> Self {
        Self {
            id: clip.id,
            track_id: LwwRegister::new(track_id, ts),
            kind: LwwRegister::new(clip.kind.clone(), ts),
            position_us: LwwRegister::new(clip.position_us, ts),
            source_in_us: LwwRegister::new(clip.source_in_us, ts),
            source_out_us: LwwRegister::new(clip.source_out_us, ts),
            speed: LwwRegister::new(clip.speed, ts),
            retime_mode: LwwRegister::new(clip.retime_mode, ts),
            opacity: LwwRegister::new(clip.opacity, ts),
            transform: LwwRegister::new(clip.transform, ts),
            effects: LwwRegister::new(clip.effects.clone(), ts),
            volume: LwwRegister::new(clip.volume, ts),
            pan: LwwRegister::new(clip.pan, ts),
            pan_surround: LwwRegister::new(clip.pan_surround, ts),
            lfe_send: LwwRegister::new(clip.lfe_send, ts),
            keyframes: LwwRegister::new(clip.keyframes.clone(), ts),
            created_at: ts,
            deleted_at: None,
        }
    }

    pub fn to_clip(&self) -> Clip {
        Clip {
            id: self.id,
            kind: self.kind.value.clone(),
            position_us: self.position_us.value,
            source_in_us: self.source_in_us.value,
            source_out_us: self.source_out_us.value,
            speed: self.speed.value,
            retime_mode: self.retime_mode.value,
            opacity: self.opacity.value,
            transform: self.transform.value,
            effects: self.effects.value.clone(),
            volume: self.volume.value,
            pan: self.pan.value,
            pan_surround: self.pan_surround.value,
            lfe_send: self.lfe_send.value,
            keyframes: self.keyframes.value.clone(),
        }
    }

    pub fn is_alive(&self) -> bool {
        match self.deleted_at {
            Some(del_ts) => self.created_at > del_ts,
            None => true,
        }
    }

    /// Lattice join of two CRDT clip states at field granularity.
    pub fn merge(&mut self, other: &Self) {
        self.track_id.merge(&other.track_id);
        self.kind.merge(&other.kind);
        self.position_us.merge(&other.position_us);
        self.source_in_us.merge(&other.source_in_us);
        self.source_out_us.merge(&other.source_out_us);
        self.speed.merge(&other.speed);
        self.retime_mode.merge(&other.retime_mode);
        self.opacity.merge(&other.opacity);
        self.transform.merge(&other.transform);
        self.effects.merge(&other.effects);
        self.volume.merge(&other.volume);
        self.pan.merge(&other.pan);
        self.pan_surround.merge(&other.pan_surround);
        self.lfe_send.merge(&other.lfe_send);
        self.keyframes.merge(&other.keyframes);
        if other.created_at > self.created_at {
            self.created_at = other.created_at;
        }
        match (self.deleted_at, other.deleted_at) {
            (Some(a), Some(b)) => self.deleted_at = Some(a.max(b)),
            (None, Some(b)) => self.deleted_at = Some(b),
            _ => {}
        }
    }
}

/// CRDT Marker record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrdtMarkerState {
    pub marker: LwwRegister<TimelineMarker>,
    pub deleted_at: Option<HlcTimestamp>,
}

impl CrdtMarkerState {
    pub fn is_alive(&self) -> bool {
        match self.deleted_at {
            Some(del_ts) => self.marker.ts > del_ts,
            None => true,
        }
    }
}

/// Replicated sequence metadata registers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrdtSequenceMeta {
    pub resolution: LwwRegister<Resolution>,
    pub frame_rate: LwwRegister<FrameRate>,
    pub mark_in_us: LwwRegister<Option<TimestampUs>>,
    pub mark_out_us: LwwRegister<Option<TimestampUs>>,
}

/// Operation-based delta mutations emitted and replicated across peers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CrdtOp {
    UpsertTrack {
        id: TrackId,
        kind: TrackKind,
        name: String,
        order_key: String,
        enabled: bool,
        locked: bool,
    },
    ReorderTrack {
        id: TrackId,
        order_key: String,
    },
    SetTrackMeta {
        id: TrackId,
        name: String,
        enabled: bool,
        locked: bool,
    },
    DeleteTrack {
        id: TrackId,
    },
    UpsertClip {
        track_id: TrackId,
        clip: Box<Clip>,
    },
    DeleteClip {
        clip_id: ClipId,
    },
    MoveClip {
        clip_id: ClipId,
        track_id: TrackId,
        position_us: TimestampUs,
    },
    TrimClip {
        clip_id: ClipId,
        position_us: TimestampUs,
        source_in_us: TimestampUs,
        source_out_us: TimestampUs,
    },
    SetClipSpeed {
        clip_id: ClipId,
        speed: f64,
        retime_mode: RetimeMode,
    },
    SetClipOpacity {
        clip_id: ClipId,
        opacity: f32,
    },
    SetClipTransform {
        clip_id: ClipId,
        transform: Transform2D,
    },
    SetClipEffects {
        clip_id: ClipId,
        effects: Vec<ClipEffect>,
    },
    SetClipVolume {
        clip_id: ClipId,
        volume: f32,
    },
    SetClipSpatialAudio {
        clip_id: ClipId,
        pan: f32,
        pan_surround: f32,
        lfe_send: f32,
    },
    SetClipKeyframes {
        clip_id: ClipId,
        keyframes: HashMap<String, KeyframeTrack>,
    },
    UpsertMarker {
        marker: TimelineMarker,
    },
    DeleteMarker {
        id: u64,
    },
    SetMarkInOut {
        mark_in_us: Option<TimestampUs>,
        mark_out_us: Option<TimestampUs>,
    },
    SetSequenceFormat {
        resolution: Resolution,
        frame_rate: FrameRate,
    },
}

/// Wire and WAL envelope wrapping a single CRDT operation with its causal identity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrdtEnvelope {
    pub id: OpId,
    pub ts: HlcTimestamp,
    pub op: CrdtOp,
}

/// Convergent Conflict-free Replicated Timeline state model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrdtTimeline {
    pub peer_id: PeerId,
    pub clock: LogicalClock,
    pub next_seq: u64,
    pub tracks: BTreeMap<TrackId, CrdtTrackState>,
    pub clips: BTreeMap<ClipId, CrdtClipState>,
    pub markers: BTreeMap<u64, CrdtMarkerState>,
    pub meta: CrdtSequenceMeta,
    pub version_vector: VersionVector,
    pub op_history: Vec<CrdtEnvelope>,
    seen_ops: HashSet<OpId>,
}

impl CrdtTimeline {
    /// Create a fresh empty CRDT timeline owned by `peer_id`.
    pub fn new(peer_id: PeerId) -> Self {
        let zero = HlcTimestamp::zero(peer_id);
        Self {
            peer_id,
            clock: LogicalClock::new(peer_id),
            next_seq: 1,
            tracks: BTreeMap::new(),
            clips: BTreeMap::new(),
            markers: BTreeMap::new(),
            meta: CrdtSequenceMeta {
                resolution: LwwRegister::new(Resolution::HD_1080, zero),
                frame_rate: LwwRegister::new(FrameRate::FPS_30, zero),
                mark_in_us: LwwRegister::new(None, zero),
                mark_out_us: LwwRegister::new(None, zero),
            },
            version_vector: VersionVector::new(),
            op_history: Vec::new(),
            seen_ops: HashSet::new(),
        }
    }

    /// Bootstrap a CRDT timeline from an existing local `Project`.
    pub fn from_project(peer_id: PeerId, project: &Project) -> Self {
        let mut crdt = Self::new(peer_id);
        let init_ts = HlcTimestamp {
            wall_ms: project.created_at.max(1) as u64,
            logical: 0,
            peer: PeerId(Uuid::nil()),
        };
        crdt.clock.observe(init_ts);
        crdt.meta.resolution = LwwRegister::new(project.resolution, init_ts);
        crdt.meta.frame_rate = LwwRegister::new(project.frame_rate, init_ts);
        crdt.meta.mark_in_us = LwwRegister::new(project.timeline.mark_in_us, init_ts);
        crdt.meta.mark_out_us = LwwRegister::new(project.timeline.mark_out_us, init_ts);

        let keys = FractionalIndex::spread(project.timeline.tracks().len());
        for (idx, track) in project.timeline.tracks().iter().enumerate() {
            crdt.tracks.insert(
                track.id,
                CrdtTrackState {
                    id: track.id,
                    kind: track.kind,
                    name: LwwRegister::new(track.name.clone(), init_ts),
                    order_key: LwwRegister::new(keys[idx].clone(), init_ts),
                    enabled: LwwRegister::new(track.enabled, init_ts),
                    locked: LwwRegister::new(track.locked, init_ts),
                    created_at: init_ts,
                    deleted_at: None,
                },
            );
            for clip in track.clips() {
                crdt.clips
                    .insert(clip.id, CrdtClipState::from_clip(track.id, clip, init_ts));
            }
        }
        for m in &project.timeline.markers {
            crdt.markers.insert(
                m.id,
                CrdtMarkerState {
                    marker: LwwRegister::new(m.clone(), init_ts),
                    deleted_at: None,
                },
            );
        }
        crdt
    }

    /// Emit and locally apply a new operation.
    pub fn apply_local(&mut self, op: CrdtOp) -> CrdtEnvelope {
        let ts = self.clock.tick();
        let id = OpId {
            peer: self.peer_id,
            seq: self.next_seq,
        };
        self.next_seq += 1;
        let env = CrdtEnvelope { id, ts, op };
        self.apply_envelope(&env);
        env
    }

    /// Allocate a globally collision-free `TrackId` for collaborative local track creation.
    pub fn allocate_track_id(&mut self) -> TrackId {
        let candidate = self.peer_id.scoped_track_id(self.next_seq as u32);
        if !self.tracks.contains_key(&candidate) {
            return candidate;
        }
        let mut salt = self.next_seq as u32;
        loop {
            salt = salt.wrapping_add(1);
            let id = self.peer_id.scoped_track_id(salt);
            if !self.tracks.contains_key(&id) {
                return id;
            }
        }
    }

    /// Apply a remote or replayed `CrdtEnvelope` idempotently. Returns `true` if newly seen.
    pub fn apply_envelope(&mut self, env: &CrdtEnvelope) -> bool {
        if !self.seen_ops.insert(env.id) {
            return false;
        }
        self.clock.observe(env.ts);
        self.version_vector.observe(env.id);
        self.op_history.push(env.clone());

        let ts = env.ts;
        match &env.op {
            CrdtOp::UpsertTrack {
                id,
                kind,
                name,
                order_key,
                enabled,
                locked,
            } => {
                if let Some(existing) = self.tracks.get_mut(id) {
                    existing.kind = *kind;
                    existing.name.set(name.clone(), ts);
                    existing.order_key.set(order_key.clone(), ts);
                    existing.enabled.set(*enabled, ts);
                    existing.locked.set(*locked, ts);
                    if ts > existing.created_at {
                        existing.created_at = ts;
                    }
                } else {
                    self.tracks.insert(
                        *id,
                        CrdtTrackState {
                            id: *id,
                            kind: *kind,
                            name: LwwRegister::new(name.clone(), ts),
                            order_key: LwwRegister::new(order_key.clone(), ts),
                            enabled: LwwRegister::new(*enabled, ts),
                            locked: LwwRegister::new(*locked, ts),
                            created_at: ts,
                            deleted_at: None,
                        },
                    );
                }
            }
            CrdtOp::ReorderTrack { id, order_key } => {
                if let Some(track) = self.tracks.get_mut(id) {
                    track.order_key.set(order_key.clone(), ts);
                }
            }
            CrdtOp::SetTrackMeta {
                id,
                name,
                enabled,
                locked,
            } => {
                if let Some(track) = self.tracks.get_mut(id) {
                    track.name.set(name.clone(), ts);
                    track.enabled.set(*enabled, ts);
                    track.locked.set(*locked, ts);
                }
            }
            CrdtOp::DeleteTrack { id } => {
                let entry = self.tracks.entry(*id).or_insert_with(|| CrdtTrackState {
                    id: *id,
                    kind: TrackKind::Video,
                    name: LwwRegister::new(String::new(), HlcTimestamp::zero(env.id.peer)),
                    order_key: LwwRegister::new("V".into(), HlcTimestamp::zero(env.id.peer)),
                    enabled: LwwRegister::new(true, HlcTimestamp::zero(env.id.peer)),
                    locked: LwwRegister::new(false, HlcTimestamp::zero(env.id.peer)),
                    created_at: HlcTimestamp::zero(env.id.peer),
                    deleted_at: Some(ts),
                });
                entry.deleted_at = Some(entry.deleted_at.map_or(ts, |d| d.max(ts)));
            }
            CrdtOp::UpsertClip { track_id, clip } => {
                if let Some(existing) = self.clips.get_mut(&clip.id) {
                    existing.track_id.set(*track_id, ts);
                    existing.kind.set(clip.kind.clone(), ts);
                    existing.position_us.set(clip.position_us, ts);
                    existing.source_in_us.set(clip.source_in_us, ts);
                    existing.source_out_us.set(clip.source_out_us, ts);
                    existing.speed.set(clip.speed, ts);
                    existing.retime_mode.set(clip.retime_mode, ts);
                    existing.opacity.set(clip.opacity, ts);
                    existing.transform.set(clip.transform, ts);
                    existing.effects.set(clip.effects.clone(), ts);
                    existing.volume.set(clip.volume, ts);
                    existing.pan.set(clip.pan, ts);
                    existing.pan_surround.set(clip.pan_surround, ts);
                    existing.lfe_send.set(clip.lfe_send, ts);
                    existing.keyframes.set(clip.keyframes.clone(), ts);
                    if ts > existing.created_at {
                        existing.created_at = ts;
                    }
                } else {
                    self.clips
                        .insert(clip.id, CrdtClipState::from_clip(*track_id, clip, ts));
                }
            }
            CrdtOp::DeleteClip { clip_id } => {
                if let Some(existing) = self.clips.get_mut(clip_id) {
                    existing.deleted_at = Some(existing.deleted_at.map_or(ts, |d| d.max(ts)));
                } else {
                    let placeholder = Clip::new_video("", 0, 0, 1);
                    let mut c = CrdtClipState::from_clip(
                        TrackId(0),
                        &placeholder,
                        HlcTimestamp::zero(env.id.peer),
                    );
                    c.id = *clip_id;
                    c.deleted_at = Some(ts);
                    self.clips.insert(*clip_id, c);
                }
            }
            CrdtOp::MoveClip {
                clip_id,
                track_id,
                position_us,
            } => {
                if let Some(existing) = self.clips.get_mut(clip_id) {
                    existing.track_id.set(*track_id, ts);
                    existing.position_us.set(*position_us, ts);
                }
            }
            CrdtOp::TrimClip {
                clip_id,
                position_us,
                source_in_us,
                source_out_us,
            } => {
                if let Some(existing) = self.clips.get_mut(clip_id) {
                    existing.position_us.set(*position_us, ts);
                    existing.source_in_us.set(*source_in_us, ts);
                    existing.source_out_us.set(*source_out_us, ts);
                }
            }
            CrdtOp::SetClipSpeed {
                clip_id,
                speed,
                retime_mode,
            } => {
                if let Some(existing) = self.clips.get_mut(clip_id) {
                    existing.speed.set(*speed, ts);
                    existing.retime_mode.set(*retime_mode, ts);
                }
            }
            CrdtOp::SetClipOpacity { clip_id, opacity } => {
                if let Some(existing) = self.clips.get_mut(clip_id) {
                    existing.opacity.set(*opacity, ts);
                }
            }
            CrdtOp::SetClipTransform { clip_id, transform } => {
                if let Some(existing) = self.clips.get_mut(clip_id) {
                    existing.transform.set(*transform, ts);
                }
            }
            CrdtOp::SetClipEffects { clip_id, effects } => {
                if let Some(existing) = self.clips.get_mut(clip_id) {
                    existing.effects.set(effects.clone(), ts);
                }
            }
            CrdtOp::SetClipVolume { clip_id, volume } => {
                if let Some(existing) = self.clips.get_mut(clip_id) {
                    existing.volume.set(*volume, ts);
                }
            }
            CrdtOp::SetClipSpatialAudio {
                clip_id,
                pan,
                pan_surround,
                lfe_send,
            } => {
                if let Some(existing) = self.clips.get_mut(clip_id) {
                    existing.pan.set(*pan, ts);
                    existing.pan_surround.set(*pan_surround, ts);
                    existing.lfe_send.set(*lfe_send, ts);
                }
            }
            CrdtOp::SetClipKeyframes { clip_id, keyframes } => {
                if let Some(existing) = self.clips.get_mut(clip_id) {
                    existing.keyframes.set(keyframes.clone(), ts);
                }
            }
            CrdtOp::UpsertMarker { marker } => {
                if let Some(existing) = self.markers.get_mut(&marker.id) {
                    existing.marker.set(marker.clone(), ts);
                } else {
                    self.markers.insert(
                        marker.id,
                        CrdtMarkerState {
                            marker: LwwRegister::new(marker.clone(), ts),
                            deleted_at: None,
                        },
                    );
                }
            }
            CrdtOp::DeleteMarker { id } => {
                if let Some(existing) = self.markers.get_mut(id) {
                    existing.deleted_at = Some(existing.deleted_at.map_or(ts, |d| d.max(ts)));
                }
            }
            CrdtOp::SetMarkInOut {
                mark_in_us,
                mark_out_us,
            } => {
                self.meta.mark_in_us.set(*mark_in_us, ts);
                self.meta.mark_out_us.set(*mark_out_us, ts);
            }
            CrdtOp::SetSequenceFormat {
                resolution,
                frame_rate,
            } => {
                self.meta.resolution.set(*resolution, ts);
                self.meta.frame_rate.set(*frame_rate, ts);
            }
        }
        true
    }

    /// Extract all unseen operations missing from a remote peer's `VersionVector`.
    pub fn ops_since(&self, remote_vv: &VersionVector) -> Vec<CrdtEnvelope> {
        self.op_history
            .iter()
            .filter(|env| env.id.seq > remote_vv.get(&env.id.peer))
            .cloned()
            .collect()
    }

    /// State-based CRDT lattice merge (`merge(&remote)` guarantees strong eventual consistency).
    pub fn merge_state(&mut self, remote: &CrdtTimeline) {
        self.clock.observe(remote.clock.last);
        self.version_vector.merge(&remote.version_vector);

        for (tid, r_track) in &remote.tracks {
            if let Some(l_track) = self.tracks.get_mut(tid) {
                l_track.name.merge(&r_track.name);
                l_track.order_key.merge(&r_track.order_key);
                l_track.enabled.merge(&r_track.enabled);
                l_track.locked.merge(&r_track.locked);
                if r_track.created_at > l_track.created_at {
                    l_track.created_at = r_track.created_at;
                    l_track.kind = r_track.kind;
                }
                match (l_track.deleted_at, r_track.deleted_at) {
                    (Some(a), Some(b)) => l_track.deleted_at = Some(a.max(b)),
                    (None, Some(b)) => l_track.deleted_at = Some(b),
                    _ => {}
                }
            } else {
                self.tracks.insert(*tid, r_track.clone());
            }
        }

        for (cid, r_clip) in &remote.clips {
            if let Some(l_clip) = self.clips.get_mut(cid) {
                l_clip.merge(r_clip);
            } else {
                self.clips.insert(*cid, r_clip.clone());
            }
        }

        for (mid, r_marker) in &remote.markers {
            if let Some(l_marker) = self.markers.get_mut(mid) {
                l_marker.marker.merge(&r_marker.marker);
                match (l_marker.deleted_at, r_marker.deleted_at) {
                    (Some(a), Some(b)) => l_marker.deleted_at = Some(a.max(b)),
                    (None, Some(b)) => l_marker.deleted_at = Some(b),
                    _ => {}
                }
            } else {
                self.markers.insert(*mid, r_marker.clone());
            }
        }

        self.meta.resolution.merge(&remote.meta.resolution);
        self.meta.frame_rate.merge(&remote.meta.frame_rate);
        self.meta.mark_in_us.merge(&remote.meta.mark_in_us);
        self.meta.mark_out_us.merge(&remote.meta.mark_out_us);

        for env in &remote.op_history {
            if self.seen_ops.insert(env.id) {
                self.op_history.push(env.clone());
            }
        }
    }

    /// Materialize the convergent CRDT state into a deterministic `rd_core::Timeline`.
    pub fn to_timeline(&self, preserve_playhead_us: TimestampUs) -> Timeline {
        let mut timeline = Timeline::new();
        timeline.playhead_us = preserve_playhead_us;
        timeline.mark_in_us = self.meta.mark_in_us.value;
        timeline.mark_out_us = self.meta.mark_out_us.value;

        let mut alive_tracks: Vec<&CrdtTrackState> =
            self.tracks.values().filter(|t| t.is_alive()).collect();
        alive_tracks.sort_by(|a, b| {
            a.order_key
                .value
                .cmp(&b.order_key.value)
                .then_with(|| a.created_at.cmp(&b.created_at))
                .then_with(|| a.id.0.cmp(&b.id.0))
        });

        for (idx, ct) in alive_tracks.iter().enumerate() {
            timeline.insert_track_with_id(ct.id, idx, ct.kind, ct.name.value.clone());
            if let Some(track) = timeline.track_mut(ct.id) {
                track.enabled = ct.enabled.value;
                track.locked = ct.locked.value;
            }
        }

        let mut alive_clips: Vec<&CrdtClipState> =
            self.clips.values().filter(|c| c.is_alive()).collect();
        alive_clips.sort_by(|a, b| {
            a.position_us
                .value
                .cmp(&b.position_us.value)
                .then_with(|| a.id.0.cmp(&b.id.0))
        });

        for cc in alive_clips {
            if let Some(track) = timeline.track_mut(cc.track_id.value) {
                track.add_clip(cc.to_clip());
            }
        }

        for cm in self.markers.values().filter(|m| m.is_alive()) {
            timeline.insert_marker(cm.marker.value.clone());
        }

        timeline
    }

    /// Apply converged CRDT state onto a live `Project`, preserving local transient UI playhead.
    pub fn apply_to_project(&self, project: &mut Project) {
        let playhead = project.timeline.playhead_us;
        project.resolution = self.meta.resolution.value;
        project.frame_rate = self.meta.frame_rate.value;
        project.timeline = self.to_timeline(playhead);
    }

    /// Synchronize a locally mutated `Project` into fine-grained `CrdtEnvelope` delta operations.
    ///
    /// Works universally across all `rd_core::Command` types, `Command::Compound`, `Undo`, and `Redo`.
    pub fn sync_from_project(&mut self, project: &Project) -> Vec<CrdtEnvelope> {
        let mut emitted = Vec::new();

        if project.resolution != self.meta.resolution.value
            || project.frame_rate != self.meta.frame_rate.value
        {
            emitted.push(self.apply_local(CrdtOp::SetSequenceFormat {
                resolution: project.resolution,
                frame_rate: project.frame_rate,
            }));
        }

        if project.timeline.mark_in_us != self.meta.mark_in_us.value
            || project.timeline.mark_out_us != self.meta.mark_out_us.value
        {
            emitted.push(self.apply_local(CrdtOp::SetMarkInOut {
                mark_in_us: project.timeline.mark_in_us,
                mark_out_us: project.timeline.mark_out_us,
            }));
        }

        // Sync deleted tracks
        let live_track_ids: HashSet<TrackId> =
            project.timeline.tracks().iter().map(|t| t.id).collect();
        let to_delete_tracks: Vec<TrackId> = self
            .tracks
            .values()
            .filter(|t| t.is_alive() && !live_track_ids.contains(&t.id))
            .map(|t| t.id)
            .collect();
        for tid in to_delete_tracks {
            emitted.push(self.apply_local(CrdtOp::DeleteTrack { id: tid }));
        }

        // Sync added/updated/reordered tracks using fractional indexing
        let spreads = FractionalIndex::spread(project.timeline.tracks().len().max(1));
        for (idx, track) in project.timeline.tracks().iter().enumerate() {
            match self.tracks.get(&track.id).filter(|t| t.is_alive()) {
                None => {
                    let prev_key = idx
                        .checked_sub(1)
                        .and_then(|pi| project.timeline.tracks().get(pi))
                        .and_then(|pt| self.tracks.get(&pt.id))
                        .map(|ct| ct.order_key.value.clone());
                    let next_key = project
                        .timeline
                        .tracks()
                        .get(idx + 1)
                        .and_then(|nt| self.tracks.get(&nt.id))
                        .map(|ct| ct.order_key.value.clone());
                    let order_key =
                        FractionalIndex::between(prev_key.as_deref(), next_key.as_deref());
                    emitted.push(self.apply_local(CrdtOp::UpsertTrack {
                        id: track.id,
                        kind: track.kind,
                        name: track.name.clone(),
                        order_key: if order_key.is_empty() {
                            spreads[idx].clone()
                        } else {
                            order_key
                        },
                        enabled: track.enabled,
                        locked: track.locked,
                    }));
                }
                Some(existing) => {
                    if existing.name.value != track.name
                        || existing.enabled.value != track.enabled
                        || existing.locked.value != track.locked
                    {
                        emitted.push(self.apply_local(CrdtOp::SetTrackMeta {
                            id: track.id,
                            name: track.name.clone(),
                            enabled: track.enabled,
                            locked: track.locked,
                        }));
                    }
                }
            }
        }

        // Collect all live clips indexed by ClipId
        let mut live_clips: HashMap<ClipId, (TrackId, &Clip)> = HashMap::new();
        for track in project.timeline.tracks() {
            for clip in track.clips() {
                live_clips.insert(clip.id, (track.id, clip));
            }
        }

        // Deleted clips
        let to_delete_clips: Vec<ClipId> = self
            .clips
            .values()
            .filter(|c| c.is_alive() && !live_clips.contains_key(&c.id))
            .map(|c| c.id)
            .collect();
        for cid in to_delete_clips {
            emitted.push(self.apply_local(CrdtOp::DeleteClip { clip_id: cid }));
        }

        // Inserted or field-mutated clips
        for (cid, (track_id, clip)) in live_clips {
            match self.clips.get(&cid).filter(|c| c.is_alive()).cloned() {
                None => {
                    emitted.push(self.apply_local(CrdtOp::UpsertClip {
                        track_id,
                        clip: Box::new(clip.clone()),
                    }));
                }
                Some(cur) => {
                    if cur.track_id.value != track_id || cur.position_us.value != clip.position_us {
                        if cur.source_in_us.value != clip.source_in_us
                            || cur.source_out_us.value != clip.source_out_us
                        {
                            emitted.push(self.apply_local(CrdtOp::TrimClip {
                                clip_id: cid,
                                position_us: clip.position_us,
                                source_in_us: clip.source_in_us,
                                source_out_us: clip.source_out_us,
                            }));
                        } else {
                            emitted.push(self.apply_local(CrdtOp::MoveClip {
                                clip_id: cid,
                                track_id,
                                position_us: clip.position_us,
                            }));
                        }
                    } else if cur.source_in_us.value != clip.source_in_us
                        || cur.source_out_us.value != clip.source_out_us
                    {
                        emitted.push(self.apply_local(CrdtOp::TrimClip {
                            clip_id: cid,
                            position_us: clip.position_us,
                            source_in_us: clip.source_in_us,
                            source_out_us: clip.source_out_us,
                        }));
                    }

                    if (cur.speed.value - clip.speed).abs() > 1e-9
                        || cur.retime_mode.value != clip.retime_mode
                    {
                        emitted.push(self.apply_local(CrdtOp::SetClipSpeed {
                            clip_id: cid,
                            speed: clip.speed,
                            retime_mode: clip.retime_mode,
                        }));
                    }

                    if (cur.opacity.value - clip.opacity).abs() > 1e-6 {
                        emitted.push(self.apply_local(CrdtOp::SetClipOpacity {
                            clip_id: cid,
                            opacity: clip.opacity,
                        }));
                    }

                    if cur.transform.value != clip.transform {
                        emitted.push(self.apply_local(CrdtOp::SetClipTransform {
                            clip_id: cid,
                            transform: clip.transform,
                        }));
                    }

                    if serde_json::to_string(&cur.effects.value).ok()
                        != serde_json::to_string(&clip.effects).ok()
                    {
                        emitted.push(self.apply_local(CrdtOp::SetClipEffects {
                            clip_id: cid,
                            effects: clip.effects.clone(),
                        }));
                    }

                    if (cur.volume.value - clip.volume).abs() > 1e-6 {
                        emitted.push(self.apply_local(CrdtOp::SetClipVolume {
                            clip_id: cid,
                            volume: clip.volume,
                        }));
                    }

                    if (cur.pan.value - clip.pan).abs() > 1e-6
                        || (cur.pan_surround.value - clip.pan_surround).abs() > 1e-6
                        || (cur.lfe_send.value - clip.lfe_send).abs() > 1e-6
                    {
                        emitted.push(self.apply_local(CrdtOp::SetClipSpatialAudio {
                            clip_id: cid,
                            pan: clip.pan,
                            pan_surround: clip.pan_surround,
                            lfe_send: clip.lfe_send,
                        }));
                    }

                    if serde_json::to_string(&cur.keyframes.value).ok()
                        != serde_json::to_string(&clip.keyframes).ok()
                    {
                        emitted.push(self.apply_local(CrdtOp::SetClipKeyframes {
                            clip_id: cid,
                            keyframes: clip.keyframes.clone(),
                        }));
                    }
                }
            }
        }

        // Sync markers
        let live_markers: HashMap<u64, &TimelineMarker> =
            project.timeline.markers.iter().map(|m| (m.id, m)).collect();
        let to_delete_markers: Vec<u64> = self
            .markers
            .iter()
            .filter(|&(&id, m)| m.is_alive() && !live_markers.contains_key(&id))
            .map(|(&id, _)| id)
            .collect();
        for mid in to_delete_markers {
            emitted.push(self.apply_local(CrdtOp::DeleteMarker { id: mid }));
        }
        for (mid, m) in live_markers {
            let changed = match self.markers.get(&mid).filter(|cm| cm.is_alive()) {
                None => true,
                Some(existing) => existing.marker.value != *m,
            };
            if changed {
                emitted.push(self.apply_local(CrdtOp::UpsertMarker { marker: m.clone() }));
            }
        }

        emitted
    }

    /// Reconstruct a deterministic snapshot hash identical across converged replicas.
    pub fn content_hash(&self) -> u64 {
        self.to_timeline(0).compute_content_hash()
    }
}

/// Result of replaying a `.reddart-crdt` append-only delta log.
#[derive(Debug, Clone)]
pub struct CrdtLogReplayReport {
    pub envelopes: Vec<CrdtEnvelope>,
    pub valid_entries: usize,
    pub truncated_tail_bytes: usize,
}

/// Append-only CRC32-checksummed WAL delta log storing CRDT operations (`.reddart-crdt`).
///
/// Binary layout:
/// - Bytes `[0..8]`: `b"RDCRDT01"` magic header
/// - Sequence of records: `[payload_len: u32 LE][crc32: u32 LE][utf8 json payload]`
pub struct CrdtDeltaLog {
    path: PathBuf,
    file: File,
}

impl CrdtDeltaLog {
    /// Open or create an append-only `.reddart-crdt` log, verifying header and recovering from any torn tail.
    pub fn open(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }

        let exists = path.exists();
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)?;

        let len = file.metadata()?.len();
        if !exists || len < CRDT_WAL_MAGIC.len() as u64 {
            file.set_len(0)?;
            file.seek(SeekFrom::Start(0))?;
            file.write_all(CRDT_WAL_MAGIC)?;
            file.sync_all()?;
        } else {
            let mut magic = [0u8; 8];
            file.seek(SeekFrom::Start(0))?;
            file.read_exact(&mut magic)?;
            if &magic != CRDT_WAL_MAGIC {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "Invalid .reddart-crdt WAL magic header",
                ));
            }
            file.seek(SeekFrom::End(0))?;
        }

        Ok(Self { path, file })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append a single `CrdtEnvelope` record with CRC32 checksum and flush cleanly.
    pub fn append(&mut self, env: &CrdtEnvelope) -> std::io::Result<()> {
        let payload = serde_json::to_vec(env)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let crc = crc32_checksum(&payload);
        let len_bytes = (payload.len() as u32).to_le_bytes();
        let crc_bytes = crc.to_le_bytes();

        self.file.seek(SeekFrom::End(0))?;
        self.file.write_all(&len_bytes)?;
        self.file.write_all(&crc_bytes)?;
        self.file.write_all(&payload)?;
        self.file.flush()?;
        Ok(())
    }

    /// Append a batch of envelopes and fsync once at the end of the batch.
    pub fn append_batch(&mut self, envs: &[CrdtEnvelope]) -> std::io::Result<()> {
        if envs.is_empty() {
            return Ok(());
        }
        self.file.seek(SeekFrom::End(0))?;
        for env in envs {
            let payload = serde_json::to_vec(env)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            let crc = crc32_checksum(&payload);
            self.file.write_all(&(payload.len() as u32).to_le_bytes())?;
            self.file.write_all(&crc.to_le_bytes())?;
            self.file.write_all(&payload)?;
        }
        self.file.sync_all()?;
        Ok(())
    }

    /// Replay a `.reddart-crdt` file, verifying CRC32 checksums and truncating any torn tail bytes.
    pub fn replay_and_repair(path: impl AsRef<Path>) -> std::io::Result<CrdtLogReplayReport> {
        let path = path.as_ref();
        let mut bytes = Vec::new();
        {
            let mut f = File::open(path)?;
            f.read_to_end(&mut bytes)?;
        }

        if bytes.len() < CRDT_WAL_MAGIC.len() || &bytes[..8] != CRDT_WAL_MAGIC {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Missing or invalid .reddart-crdt header",
            ));
        }

        let mut cursor = CRDT_WAL_MAGIC.len();
        let mut last_valid_offset = cursor;
        let mut envelopes = Vec::new();

        while cursor + 8 <= bytes.len() {
            let len = u32::from_le_bytes([
                bytes[cursor],
                bytes[cursor + 1],
                bytes[cursor + 2],
                bytes[cursor + 3],
            ]) as usize;
            let expected_crc = u32::from_le_bytes([
                bytes[cursor + 4],
                bytes[cursor + 5],
                bytes[cursor + 6],
                bytes[cursor + 7],
            ]);
            let payload_start = cursor + 8;
            let payload_end = payload_start.saturating_add(len);
            if payload_end > bytes.len() {
                break;
            }
            let slice = &bytes[payload_start..payload_end];
            if crc32_checksum(slice) != expected_crc {
                break;
            }
            match serde_json::from_slice::<CrdtEnvelope>(slice) {
                Ok(env) => {
                    envelopes.push(env);
                    cursor = payload_end;
                    last_valid_offset = cursor;
                }
                Err(_) => break,
            }
        }

        let truncated_tail_bytes = bytes.len().saturating_sub(last_valid_offset);
        if truncated_tail_bytes > 0 {
            let f = OpenOptions::new().write(true).open(path)?;
            f.set_len(last_valid_offset as u64)?;
            f.sync_all()?;
        }

        Ok(CrdtLogReplayReport {
            valid_entries: envelopes.len(),
            envelopes,
            truncated_tail_bytes,
        })
    }

    /// Compact the log down to a minimal replayable history from `crdt`.
    pub fn compact_from(&mut self, crdt: &CrdtTimeline) -> std::io::Result<()> {
        self.file.set_len(0)?;
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(CRDT_WAL_MAGIC)?;
        self.append_batch(&crdt.op_history)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fractional_index_midpoint_and_thousands_insertions() {
        let a = FractionalIndex::between(None, None);
        let b = FractionalIndex::between(Some(&a), None);
        let c = FractionalIndex::between(None, Some(&a));
        assert!(c < a && a < b);

        // Repeatedly insert between c and a (adjacent boundary stress test)
        let mut left = c;
        let right = a;
        for _ in 0..500 {
            let mid = FractionalIndex::between(Some(&left), Some(&right));
            assert!(
                left < mid && mid < right,
                "Fractional ordering violated: left={} mid={} right={}",
                left,
                mid,
                right
            );
            left = mid;
        }
    }

    #[test]
    fn test_crdt_lww_convergence_regardless_of_order() {
        let p1 = PeerId::new();
        let p2 = PeerId::new();

        let mut crdt1 = CrdtTimeline::new(p1);
        let mut crdt2 = CrdtTimeline::new(p2);

        let tid = TrackId(1);
        let op_t = crdt1.apply_local(CrdtOp::UpsertTrack {
            id: tid,
            kind: TrackKind::Video,
            name: "Video 1".into(),
            order_key: "V".into(),
            enabled: true,
            locked: false,
        });
        let clip = Clip::new_video("a.mp4", 0, 0, 5_000_000);
        let cid = clip.id;
        let op_c = crdt1.apply_local(CrdtOp::UpsertClip {
            track_id: tid,
            clip: Box::new(clip),
        });

        crdt2.apply_envelope(&op_t);
        crdt2.apply_envelope(&op_c);

        // Peer 1 changes opacity; Peer 2 concurrently changes volume & speed
        let op_p1 = crdt1.apply_local(CrdtOp::SetClipOpacity {
            clip_id: cid,
            opacity: 0.4,
        });
        let op_p2_vol = crdt2.apply_local(CrdtOp::SetClipVolume {
            clip_id: cid,
            volume: 1.5,
        });
        let op_p2_spd = crdt2.apply_local(CrdtOp::SetClipSpeed {
            clip_id: cid,
            speed: 2.0,
            retime_mode: RetimeMode::OpticalFlow,
        });

        crdt1.apply_envelope(&op_p2_spd);
        crdt1.apply_envelope(&op_p2_vol);
        crdt2.apply_envelope(&op_p1);

        // Both edits survive concurrently and hashes are identical!
        assert_eq!(crdt1.content_hash(), crdt2.content_hash());
        let tl = crdt1.to_timeline(0);
        let c = tl.track(tid).unwrap().clip(cid).unwrap();
        assert!((c.opacity - 0.4).abs() < 1e-6);
        assert!((c.volume - 1.5).abs() < 1e-6);
        assert!((c.speed - 2.0).abs() < 1e-6);
    }

    #[test]
    fn test_crdt_delta_log_append_and_torn_write_recovery() {
        let dir = std::env::temp_dir().join(format!("rd_crdt_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let wal_path = dir.join("session.reddart-crdt");

        let p1 = PeerId::new();
        let mut crdt = CrdtTimeline::new(p1);
        let tid = crdt.allocate_track_id();
        let op1 = crdt.apply_local(CrdtOp::UpsertTrack {
            id: tid,
            kind: TrackKind::Video,
            name: "V1".into(),
            order_key: "V".into(),
            enabled: true,
            locked: false,
        });
        let op2 = crdt.apply_local(CrdtOp::UpsertClip {
            track_id: tid,
            clip: Box::new(Clip::new_video("clip.mp4", 0, 0, 3_000_000)),
        });

        {
            let mut log = CrdtDeltaLog::open(&wal_path).unwrap();
            log.append_batch(&[op1, op2]).unwrap();
        }

        // Inject torn tail corruption
        {
            let mut f = OpenOptions::new().append(true).open(&wal_path).unwrap();
            f.write_all(&[0xAA, 0xBB, 0xCC, 0x10, 0x00, 0x00, 0x00, 0xDE, 0xAD])
                .unwrap();
        }

        let report = CrdtDeltaLog::replay_and_repair(&wal_path).unwrap();
        assert_eq!(report.valid_entries, 2);
        assert_eq!(report.truncated_tail_bytes, 9);

        let mut recovered = CrdtTimeline::new(PeerId::new());
        for env in &report.envelopes {
            recovered.apply_envelope(env);
        }
        assert_eq!(recovered.content_hash(), crdt.content_hash());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
