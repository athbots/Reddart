//! Integration verification for rd-core CRDT Timeline State Modeling,
//! Fractional Indexing, Command Synchronization, and `.reddart-crdt` Delta WAL.

use rd_core::{
    Clip, ClipEffect, Command, CommandHistory, CrdtDeltaLog, CrdtOp, CrdtTimeline, FractionalIndex,
    PeerId, Project, RetimeMode, TrackKind,
};
use std::collections::HashMap;
use uuid::Uuid;

#[test]
fn test_project_command_undo_redo_replication_via_crdt() {
    let mut proj_a = Project::new("Collab Edit");
    let mut hist_a = CommandHistory::new(100);
    let p_a = PeerId::new();
    let p_b = PeerId::new();

    let mut crdt_a = CrdtTimeline::from_project(p_a, &proj_a);
    let mut crdt_b = CrdtTimeline::from_project(p_b, &proj_a);

    let tid = p_a.scoped_track_id(1);
    hist_a
        .execute(
            Command::AddTrack {
                track_id: tid,
                index: 0,
                kind: TrackKind::Video,
                name: "Primary V1".into(),
            },
            &mut proj_a,
        )
        .unwrap();

    let c1 = Clip::new_video("scene1.mp4", 0, 0, 4_000_000);
    let c1_id = c1.id;
    let c2 = Clip::new_video("scene2.mp4", 4_000_000, 0, 3_000_000);
    let c2_id = c2.id;

    hist_a
        .execute(
            Command::Compound {
                label: "Insert Scene 1 & 2".into(),
                commands: vec![
                    Command::AddClip {
                        track_id: tid,
                        clip: c1,
                    },
                    Command::AddClip {
                        track_id: tid,
                        clip: c2.clone(),
                    },
                ],
            },
            &mut proj_a,
        )
        .unwrap();

    let deltas1 = crdt_a.sync_from_project(&proj_a);
    assert!(!deltas1.is_empty());

    // Delete clip 2, then UNDO removal to prove resurrection across peers
    hist_a
        .execute(
            Command::RemoveClip {
                track_id: tid,
                clip: c2,
            },
            &mut proj_a,
        )
        .unwrap();
    let deltas2 = crdt_a.sync_from_project(&proj_a);

    hist_a.undo(&mut proj_a).unwrap();
    let deltas3 = crdt_a.sync_from_project(&proj_a);

    // Apply all deltas (including duplicates) to Peer B
    for d in deltas1
        .iter()
        .chain(deltas2.iter())
        .chain(deltas3.iter())
        .chain(deltas2.iter())
    {
        crdt_b.apply_envelope(d);
    }

    let mut proj_b = Project::new("Replica B");
    crdt_b.apply_to_project(&mut proj_b);

    assert_eq!(
        proj_a.timeline.compute_content_hash(),
        proj_b.timeline.compute_content_hash()
    );
    assert_eq!(proj_b.timeline.total_clip_count(), 2);
    assert!(proj_b.timeline.track(tid).unwrap().clip(c1_id).is_some());
    assert!(proj_b.timeline.track(tid).unwrap().clip(c2_id).is_some());
}

#[test]
fn test_three_peer_out_of_order_split_brain_merge_convergence() {
    let p1 = PeerId::new();
    let p2 = PeerId::new();
    let p3 = PeerId::new();

    let mut r1 = CrdtTimeline::new(p1);
    let mut r2 = CrdtTimeline::new(p2);
    let mut r3 = CrdtTimeline::new(p3);

    // Peer 1 sets up base track + clip
    let tid = p1.scoped_track_id(1);
    let t_op = r1.apply_local(CrdtOp::UpsertTrack {
        id: tid,
        kind: TrackKind::Video,
        name: "Main V1".into(),
        order_key: FractionalIndex::between(None, None),
        enabled: true,
        locked: false,
    });
    let base_clip = Clip::new_video("interview.mov", 0, 0, 10_000_000);
    let cid = base_clip.id;
    let c_op = r1.apply_local(CrdtOp::UpsertClip {
        track_id: tid,
        clip: Box::new(base_clip),
    });

    for peer in [&mut r2, &mut r3] {
        peer.apply_envelope(&t_op);
        peer.apply_envelope(&c_op);
    }

    // Partitioned concurrent edits across all 3 peers:
    // Peer 1 adds a top overlay track using fractional indexing and sets effects
    let overlay_tid = p1.scoped_track_id(2);
    let op_p1_track = r1.apply_local(CrdtOp::UpsertTrack {
        id: overlay_tid,
        kind: TrackKind::Text,
        name: "Titles".into(),
        order_key: FractionalIndex::between(Some("V"), None),
        enabled: true,
        locked: false,
    });
    let mut eff_params = HashMap::new();
    eff_params.insert("contrast".into(), 1.2);
    let op_p1_eff = r1.apply_local(CrdtOp::SetClipEffects {
        clip_id: cid,
        effects: vec![ClipEffect {
            effect_id: "brightness_contrast".into(),
            parameters: eff_params,
            enabled: true,
        }],
    });

    // Peer 2 adds audio bed BELOW V1 using fractional indexing and changes speed
    let audio_tid = p2.scoped_track_id(1);
    let op_p2_track = r2.apply_local(CrdtOp::UpsertTrack {
        id: audio_tid,
        kind: TrackKind::Audio,
        name: "Music Bed".into(),
        order_key: FractionalIndex::between(None, Some("V")),
        enabled: true,
        locked: false,
    });
    let op_p2_speed = r2.apply_local(CrdtOp::SetClipSpeed {
        clip_id: cid,
        speed: 1.25,
        retime_mode: RetimeMode::Blend,
    });

    // Peer 3 trims clip in-point and adjusts volume
    let op_p3_trim = r3.apply_local(CrdtOp::TrimClip {
        clip_id: cid,
        position_us: 500_000,
        source_in_us: 1_000_000,
        source_out_us: 9_000_000,
    });
    let op_p3_vol = r3.apply_local(CrdtOp::SetClipVolume {
        clip_id: cid,
        volume: 0.75,
    });

    // Deliver in reverse/shuffled orders!
    for op in [
        &op_p3_vol,
        &op_p2_speed,
        &op_p1_eff,
        &op_p3_trim,
        &op_p2_track,
        &op_p1_track,
    ] {
        r1.apply_envelope(op);
    }
    for op in [
        &op_p1_track,
        &op_p3_trim,
        &op_p2_track,
        &op_p1_eff,
        &op_p3_vol,
        &op_p2_speed,
    ] {
        r2.apply_envelope(op);
    }
    // Peer 3 receives via state merge
    r3.merge_state(&r1);
    r3.merge_state(&r2);

    assert_eq!(r1.content_hash(), r2.content_hash());
    assert_eq!(r2.content_hash(), r3.content_hash());

    let tl = r3.to_timeline(0);
    assert_eq!(tl.track_count(), 3);
    assert_eq!(tl.tracks()[0].id, audio_tid);
    assert_eq!(tl.tracks()[1].id, tid);
    assert_eq!(tl.tracks()[2].id, overlay_tid);

    let merged_clip = tl.track(tid).unwrap().clip(cid).unwrap();
    assert_eq!(merged_clip.effects.len(), 1);
    assert!((merged_clip.speed - 1.25).abs() < 1e-9);
    assert_eq!(merged_clip.source_in_us, 1_000_000);
    assert!((merged_clip.volume - 0.75).abs() < 1e-6);
}

#[test]
fn test_delta_log_compaction_and_ops_since_anti_entropy() {
    let dir = std::env::temp_dir().join(format!("rd_crdt_integ_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let wal_path = dir.join("collab.reddart-crdt");

    let p1 = PeerId::new();
    let mut r1 = CrdtTimeline::new(p1);
    let mut r2 = CrdtTimeline::new(PeerId::new());

    let tid = p1.scoped_track_id(1);
    let op1 = r1.apply_local(CrdtOp::UpsertTrack {
        id: tid,
        kind: TrackKind::Video,
        name: "V1".into(),
        order_key: "V".into(),
        enabled: true,
        locked: false,
    });
    let op2 = r1.apply_local(CrdtOp::UpsertClip {
        track_id: tid,
        clip: Box::new(Clip::new_video("a.mp4", 0, 0, 2_000_000)),
    });

    // Replicate only op1 first
    r2.apply_envelope(&op1);
    let missing = r1.ops_since(&r2.version_vector);
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].id, op2.id);

    // Persist + compact WAL log
    let mut log = CrdtDeltaLog::open(&wal_path).unwrap();
    log.append(&op1).unwrap();
    log.append(&op2).unwrap();
    log.compact_from(&r1).unwrap();
    drop(log);

    let replay = CrdtDeltaLog::replay_and_repair(&wal_path).unwrap();
    assert_eq!(replay.valid_entries, 2);
    assert_eq!(replay.truncated_tail_bytes, 0);

    let _ = std::fs::remove_dir_all(&dir);
}
