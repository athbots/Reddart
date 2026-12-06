//! Integration tests for `rd-collab`:
//! 1. Serverless WebRTC SDP Offer/Answer + ICE candidate bundle invite code round-trip.
//! 2. Multi-peer LoopbackMesh split-brain partition, packet duplication, and convergent heal.
//! 3. Live non-blocking localhost TCP DataChannel P2P synchronization between two projects + `.reddart-crdt` WAL recovery.

use rd_collab::{
    CollabSession, LoopbackMeshBus, PeerTransport, RtcSdpType, RtcSessionDescription, SessionState,
    TcpP2pTransport,
};
use rd_core::{Clip, Command, CommandHistory, CrdtDeltaLog, PeerId, Project, TrackKind};
use uuid::Uuid;

#[test]
fn test_serverless_webrtc_offer_answer_invite_code_roundtrip() {
    let mut proj_host = Project::new("Host Room");
    let tid = PeerId::new().scoped_track_id(1);
    proj_host
        .timeline
        .insert_track_with_id(tid, 0, TrackKind::Video, "V1");

    let bus = LoopbackMeshBus::new();
    let host_ep = bus.register(PeerId::new());
    let guest_ep = bus.register(PeerId::new());

    let mut host = CollabSession::new(
        "Alice (Host)",
        [59, 130, 246],
        &proj_host,
        Box::new(host_ep),
        None,
    )
    .unwrap();
    let mut guest = CollabSession::new(
        "Bob (Guest)",
        [16, 185, 129],
        &Project::new("Empty"),
        Box::new(guest_ep),
        None,
    )
    .unwrap();

    // Host creates serverless SDP Offer invite URI
    let offer_code = host.create_serverless_offer().unwrap();
    assert!(offer_code.starts_with("reddart-p2p://offer/"));

    // Verify SDP text format
    let parsed_offer = RtcSessionDescription::decode_invite_code(&offer_code).unwrap();
    let sdp = parsed_offer.to_sdp_text();
    assert!(sdp.contains("m=application 9 UDP/DTLS/SCTP webrtc-datachannel"));
    assert!(sdp.contains("a=fingerprint:sha-256"));
    assert_eq!(parsed_offer.sdp_type, RtcSdpType::Offer);

    // Guest accepts offer and returns Answer URI
    let (guest_seen_offer, answer_code) =
        guest.accept_offer_and_create_answer(&offer_code).unwrap();
    assert_eq!(guest_seen_offer.room_id, host.room_id);
    assert!(answer_code.starts_with("reddart-p2p://answer/"));

    // Host applies answer -> connected
    let host_seen_answer = host.apply_remote_answer(&answer_code).unwrap();
    assert_eq!(host_seen_answer.peer_id, guest.local_peer_id());
    assert!(matches!(host.state, SessionState::Connected { .. }));
}

#[test]
fn test_loopback_mesh_split_brain_partition_heal_and_presence() {
    let bus = LoopbackMeshBus::new();
    bus.set_duplicate_packets(true);

    let p_a = PeerId::new();
    let p_b = PeerId::new();
    let p_c = PeerId::new();

    let mut proj_a = Project::new("Studio Cut");
    let tid_v1 = p_a.scoped_track_id(1);
    proj_a
        .timeline
        .insert_track_with_id(tid_v1, 0, TrackKind::Video, "V1");
    let c_intro = Clip::new_video("intro.mp4", 0, 0, 5_000_000);
    let c_intro_id = c_intro.id;
    proj_a.timeline.track_mut(tid_v1).unwrap().add_clip(c_intro);

    // Start all peers synced to initial project
    let mut sess_a = CollabSession::new(
        "Alice",
        [59, 130, 246],
        &proj_a,
        Box::new(bus.register(p_a)),
        None,
    )
    .unwrap();
    let mut proj_b = proj_a.clone();
    let mut sess_b = CollabSession::new(
        "Bob",
        [16, 185, 129],
        &proj_b,
        Box::new(bus.register(p_b)),
        None,
    )
    .unwrap();
    let mut proj_c = proj_a.clone();
    let mut sess_c = CollabSession::new(
        "Carol",
        [245, 158, 11],
        &proj_c,
        Box::new(bus.register(p_c)),
        None,
    )
    .unwrap();

    // Broadcast initial Hellos + Presence
    sess_a.send_hello().unwrap();
    sess_b.send_hello().unwrap();
    sess_c.send_hello().unwrap();
    sess_b
        .publish_presence(2_500_000, Some(c_intro_id))
        .unwrap();

    for _ in 0..2 {
        sess_a.poll_and_apply(Some(&mut proj_a));
        sess_b.poll_and_apply(Some(&mut proj_b));
        sess_c.poll_and_apply(Some(&mut proj_c));
    }

    assert_eq!(
        sess_a.remote_presences.get(&p_b).unwrap().playhead_us,
        2_500_000
    );

    // Partition Peer C away from A & B!
    bus.set_partition(p_a, p_c, true);
    bus.set_partition(p_b, p_c, true);

    // While partitioned: Alice edits opacity & adds overlay track; Carol changes clip volume
    let mut hist_a = CommandHistory::new(100);
    let v2_tid = p_a.scoped_track_id(2);
    hist_a
        .execute(
            Command::Compound {
                label: "Alice Cut".into(),
                commands: vec![
                    Command::SetOpacity {
                        track_id: tid_v1,
                        clip_id: c_intro_id,
                        old_opacity: 1.0,
                        new_opacity: 0.65,
                    },
                    Command::AddTrack {
                        track_id: v2_tid,
                        index: 1,
                        kind: TrackKind::Text,
                        name: "Captions".into(),
                    },
                    Command::AddClip {
                        track_id: v2_tid,
                        clip: Clip::new_text("Live Sync!", 1_000_000, 2_000_000),
                    },
                ],
            },
            &mut proj_a,
        )
        .unwrap();
    sess_a.publish_project_changes(&proj_a).unwrap();

    let mut hist_c = CommandHistory::new(100);
    hist_c
        .execute(
            Command::SetClipVolume {
                track_id: tid_v1,
                clip_id: c_intro_id,
                old_volume: 1.0,
                new_volume: 0.5,
            },
            &mut proj_c,
        )
        .unwrap();
    sess_c.publish_project_changes(&proj_c).unwrap();

    // Heal partition & trigger anti-entropy sync
    bus.set_partition(p_a, p_c, false);
    bus.set_partition(p_b, p_c, false);

    sess_a.request_anti_entropy_sync().unwrap();
    sess_b.request_anti_entropy_sync().unwrap();
    sess_c.request_anti_entropy_sync().unwrap();

    for _ in 0..4 {
        sess_a.poll_and_apply(Some(&mut proj_a));
        sess_b.poll_and_apply(Some(&mut proj_b));
        sess_c.poll_and_apply(Some(&mut proj_c));
    }

    let hash_a = proj_a.timeline.compute_content_hash();
    let hash_b = proj_b.timeline.compute_content_hash();
    let hash_c = proj_c.timeline.compute_content_hash();
    assert_eq!(hash_a, hash_b);
    assert_eq!(hash_b, hash_c);
    assert_eq!(proj_c.timeline.total_clip_count(), 2);
    let merged_intro = proj_b
        .timeline
        .track(tid_v1)
        .unwrap()
        .clip(c_intro_id)
        .unwrap();
    assert!((merged_intro.opacity - 0.65).abs() < 1e-6);
    assert!((merged_intro.volume - 0.5).abs() < 1e-6);
}

#[test]
fn test_real_tcp_p2p_socket_sync_and_delta_wal_persistence() {
    let dir = std::env::temp_dir().join(format!("rd_collab_tcp_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let host_wal = dir.join("host.reddart-crdt");
    let guest_wal = dir.join("guest.reddart-crdt");

    let p_host = PeerId::new();
    let p_guest = PeerId::new();

    let mut proj_host = Project::new("Socket Session");
    let tid = p_host.scoped_track_id(1);
    proj_host
        .timeline
        .insert_track_with_id(tid, 0, TrackKind::Video, "V1");
    let mut proj_guest = proj_host.clone();

    let tcp_host = TcpP2pTransport::bind_host(p_host, "127.0.0.1:0").unwrap();
    let host_addr = tcp_host.local_addr().unwrap().to_string();

    let mut sess_host = CollabSession::new(
        "Host",
        [59, 130, 246],
        &proj_host,
        Box::new(tcp_host),
        Some(&host_wal),
    )
    .unwrap();

    let tcp_guest = TcpP2pTransport::connect(p_guest, &host_addr).unwrap();
    let mut sess_guest = CollabSession::new(
        "Guest",
        [16, 185, 129],
        &proj_guest,
        Box::new(tcp_guest),
        Some(&guest_wal),
    )
    .unwrap();

    // Handshake over real TCP localhost socket
    sess_guest.send_hello().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    sess_host.poll_and_apply(Some(&mut proj_host));
    sess_host.send_hello().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    sess_guest.poll_and_apply(Some(&mut proj_guest));

    // Host adds clip & emits live delta
    let c1 = Clip::new_video("broll.mp4", 0, 0, 4_000_000);
    proj_host.timeline.track_mut(tid).unwrap().add_clip(c1);
    let emitted = sess_host.publish_project_changes(&proj_host).unwrap();
    assert_eq!(emitted.len(), 1);

    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(15));
        sess_guest.poll_and_apply(Some(&mut proj_guest));
        if proj_guest.timeline.total_clip_count() == 1 {
            break;
        }
    }

    assert_eq!(proj_guest.timeline.total_clip_count(), 1);
    assert_eq!(
        proj_host.timeline.compute_content_hash(),
        proj_guest.timeline.compute_content_hash()
    );

    // Drop sessions and verify `.reddart-crdt` WAL log persists all ops cleanly
    drop(sess_host);
    drop(sess_guest);
    let report = CrdtDeltaLog::replay_and_repair(&guest_wal).unwrap();
    assert_eq!(report.valid_entries, 1);

    let _ = std::fs::remove_dir_all(&dir);
}
