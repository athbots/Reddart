//! Integration tests for `rd-agent`:
//! - 100% offline multimodal analysis -> AI Director planning -> reversible `Command::Compound` execution
//! - Multi-range right-to-left silence/filler cutting & highlight rough-cut with full `Ctrl+Z` undo/redo
//! - Caption generation, beat-sync cuts, stabilization, auto-reframe, color balance, audio normalization
//! - Optional user API key / Ollama config persistence, JSON extraction, and automatic offline fallback

use rd_agent::{
    AgentAction, AgentEditPlan, AgentExecutor, AiBackend, AiDirectorPlanner, AiProviderConfig,
    CaptionPresetStyle, DirectorConversationMemory,
};
use rd_core::{Clip, CommandHistory, Project, TrackKind};
use rd_ml::{AnalyzerConfig, CaptionSegment, MediaAnalyzer, WordTiming};

fn make_talking_head_project(duration_us: i64) -> Project {
    let mut project = Project::new("AI Director Test");
    let v_tid = project.timeline.add_track(TrackKind::Video, "Video 1");
    let a_tid = project.timeline.add_track(TrackKind::Audio, "Dialogue");

    let v_clip = Clip::new_video("raw_interview.mp4", 0, 0, duration_us);
    let a_clip = Clip::new_audio("raw_dialogue.wav", 0, duration_us);

    project.timeline.track_mut(v_tid).unwrap().add_clip(v_clip);
    project.timeline.track_mut(a_tid).unwrap().add_clip(a_clip);
    project
}

#[test]
fn test_offline_full_auto_edit_end_to_end_and_undo_reversibility() {
    // Synthesize 6.0s @ 16 kHz mono:
    // 0.0..0.8s: silence (800 ms)
    // 0.8..2.2s: speech 1
    // 2.2..3.3s: silence (1100 ms)
    // 3.3..5.0s: speech 2
    // 5.0..6.0s: silence (1000 ms)
    let sr = 16_000u32;
    let total_samples = sr as usize * 6;
    let mut pcm = vec![0.0f32; total_samples];
    for (i, sample) in pcm.iter_mut().enumerate() {
        let t = i as f32 / sr as f32;
        if (0.8..2.2).contains(&t) || (3.3..5.0).contains(&t) {
            *sample = 0.25 * (2.0 * std::f32::consts::PI * 240.0 * t).sin();
        }
    }

    // Create darkish sampled RGB frames to verify auto-color balance triggers cleanly
    let w = 32u32;
    let h = 24u32;
    let dark_frame = [45u8, 45u8, 60u8].repeat((w * h) as usize);
    let frames = vec![
        (0, dark_frame.clone()),
        (2_000_000, dark_frame.clone()),
        (4_000_000, dark_frame),
    ];

    let report = MediaAnalyzer::analyze_buffers(
        "raw_interview.mp4",
        &pcm,
        sr,
        1,
        &frames,
        (w, h),
        &AnalyzerConfig::default(),
    );
    assert!(!report.silence_gaps.is_empty(), "Must detect silence gaps");

    let mut project = make_talking_head_project(6_000_000);
    let initial_duration = project.timeline.duration_us();
    assert_eq!(initial_duration, 6_000_000);

    let cfg = AiProviderConfig::default();
    assert!(cfg.active_backend.is_offline());

    let plan = AiDirectorPlanner::plan(
        "Auto edit everything: cut silences, stabilize, clean audio, color balance, add bold captions",
        &project,
        Some(&report),
        &[],
        &cfg,
    )
    .expect("Offline AI plan succeeds");

    assert!(!plan.used_offline_fallback);
    assert!(!plan.actions.is_empty());

    let (cmd, summary) = AgentExecutor::build_compound_command(&plan, &project, Some(&report), &[])
        .expect("Build compound command");
    assert!(summary.total_atomic_commands > 0);
    assert!(
        summary.time_removed_us > 500_000,
        "Silences should shorten timeline"
    );
    assert!(
        summary.captions_added >= 2,
        "Captions track should receive speech segments"
    );
    assert!(
        summary.effects_applied > 0,
        "Color/denoise effects should be applied"
    );

    let mut history = CommandHistory::new(50);
    history
        .execute(cmd, &mut project)
        .expect("Apply AI compound edit");

    let edited_duration = project.timeline.duration_us();
    assert!(
        edited_duration < initial_duration,
        "Expected shorter duration after dead-air removal: {} vs {}",
        edited_duration,
        initial_duration
    );

    // One-step Ctrl+Z must restore the exact original project duration & track count!
    assert!(history.undo(&mut project).unwrap());
    assert_eq!(project.timeline.duration_us(), initial_duration);
    assert_eq!(project.timeline.track_count(), 2);

    // Redo restores the AI edit cleanly
    assert!(history.redo(&mut project).unwrap());
    assert_eq!(project.timeline.duration_us(), edited_duration);
}

#[test]
fn test_filler_word_removal_reframe_and_beat_sync() {
    let mut project = make_talking_head_project(5_000_000);
    let transcript = vec![CaptionSegment {
        text: "Hello um welcome back uh to Reddart".into(),
        start_us: 200_000,
        end_us: 4_000_000,
        words: vec![
            WordTiming {
                word: "Hello".into(),
                start_us: 200_000,
                end_us: 600_000,
            },
            WordTiming {
                word: "um".into(),
                start_us: 700_000,
                end_us: 1_000_000,
            },
            WordTiming {
                word: "welcome".into(),
                start_us: 1_100_000,
                end_us: 1_700_000,
            },
            WordTiming {
                word: "back".into(),
                start_us: 1_800_000,
                end_us: 2_300_000,
            },
            WordTiming {
                word: "uh".into(),
                start_us: 2_400_000,
                end_us: 2_750_000,
            },
            WordTiming {
                word: "to".into(),
                start_us: 2_800_000,
                end_us: 3_100_000,
            },
            WordTiming {
                word: "Reddart".into(),
                start_us: 3_150_000,
                end_us: 3_950_000,
            },
        ],
    }];

    let cfg = AiProviderConfig::default();
    let plan = AiDirectorPlanner::plan(
        "Remove um and uh filler words, make 9:16 vertical for Reels with captions, and sync cuts to beats",
        &project,
        None,
        &transcript,
        &cfg,
    )
    .unwrap();

    assert!(
        plan.actions
            .iter()
            .any(|a| matches!(a, AgentAction::RemoveFillerWords))
    );
    assert!(plan.actions.iter().any(|a| matches!(
        a,
        AgentAction::ApplyAutoReframe {
            target_width: 1080,
            target_height: 1920
        }
    )));
    assert!(
        plan.actions
            .iter()
            .any(|a| matches!(a, AgentAction::SyncCutsToBeats))
    );

    let (cmd, summary) =
        AgentExecutor::build_compound_command(&plan, &project, None, &transcript).unwrap();
    assert!(summary.markers_added > 0);
    assert_eq!(summary.captions_added, 1);

    let mut history = CommandHistory::new(20);
    history.execute(cmd, &mut project).unwrap();
    assert_eq!(project.resolution.width, 1080);
    assert_eq!(project.resolution.height, 1920);
    assert!(project.timeline.duration_us() < 5_000_000);

    // Undo restores 1920x1080 and 5.0s duration cleanly
    history.undo(&mut project).unwrap();
    assert_eq!(project.resolution.width, 1920);
    assert_eq!(project.resolution.height, 1080);
    assert_eq!(project.timeline.duration_us(), 5_000_000);
}

#[test]
fn test_transcript_range_deletion_command() {
    let mut project = make_talking_head_project(4_000_000);
    let cmd =
        AgentExecutor::build_delete_transcript_ranges_command(&project, &[(1_000_000, 1_800_000)]);
    let mut history = CommandHistory::new(10);
    history.execute(cmd, &mut project).unwrap();
    assert_eq!(project.timeline.duration_us(), 3_200_000);
    history.undo(&mut project).unwrap();
    assert_eq!(project.timeline.duration_us(), 4_000_000);
}

#[test]
fn test_llm_json_parsing_and_offline_fallback_when_api_unreachable() {
    // 1. Verify Markdown-fenced JSON parsing from external LLMs
    let llm_raw = r#"```json
    {
      "summary": "Tight vertical highlight cut",
      "actions": [
        {"type": "trim_silence_gaps", "threshold_dbfs": -34.0, "min_gap_ms": 400},
        {"type": "apply_auto_reframe", "target_width": 1080, "target_height": 1920},
        {"type": "generate_captions", "style": "ViralBold"}
      ]
    }
    ```"#;
    let parsed = AiDirectorPlanner::parse_llm_response(llm_raw).expect("Should parse fenced JSON");
    assert_eq!(parsed.actions.len(), 3);
    assert_eq!(
        parsed.summary.as_deref(),
        Some("Tight vertical highlight cut")
    );
    let plan = AgentEditPlan {
        summary: "Test".into(),
        provider_used: "API Key".into(),
        used_offline_fallback: false,
        fallback_reason: None,
        actions: vec![AgentAction::GenerateCaptions {
            style: CaptionPresetStyle::ViralBold,
        }],
    };
    assert_eq!(plan.step_descriptions().len(), 1);

    // 2. Verify graceful automatic offline fallback when a user-configured endpoint is unreachable
    let project = make_talking_head_project(3_000_000);
    let cfg = AiProviderConfig {
        active_backend: AiBackend::LocalOllama {
            endpoint: "http://127.0.0.1:59999".into(),
            model: "qwen2.5:7b".into(),
        },
        fallback_to_offline_on_error: true,
        ..Default::default()
    };

    let fallback_plan =
        AiDirectorPlanner::plan("Cut silences and add captions", &project, None, &[], &cfg)
            .expect("Must succeed via offline fallback");
    assert!(fallback_plan.used_offline_fallback);
    assert!(fallback_plan.fallback_reason.is_some());
    assert!(!fallback_plan.actions.is_empty());
}

#[test]
fn test_provider_config_persistence_roundtrip() {
    let temp = std::env::temp_dir().join(format!("reddart_ai_cfg_{}.json", uuid::Uuid::new_v4()));
    let cfg = AiProviderConfig {
        active_backend: AiBackend::GoogleGemini {
            api_key: "test-user-key-local-only".into(),
            model: "gemini-2.5-flash".into(),
        },
        fallback_to_offline_on_error: true,
        default_caption_style: CaptionPresetStyle::CinemaClean,
        silence_threshold_dbfs: -38.0,
        min_silence_ms: 500,
    };

    cfg.save_to(&temp).expect("Save config");
    let disk_raw = std::fs::read_to_string(&temp).unwrap();
    assert!(
        !disk_raw.contains("test-user-key-local-only"),
        "Secret API key must be sealed (DPAPI/encrypted) on disk, never plaintext JSON"
    );
    let loaded = AiProviderConfig::load_from(&temp).expect("Load config");
    assert_eq!(cfg, loaded);
    let _ = std::fs::remove_file(&temp);
}

#[test]
fn test_multi_turn_director_memory_and_critic_verification() {
    assert!(
        AiBackend::BuiltInLocalLlm {
            model_path: String::new()
        }
        .is_offline()
    );

    let project = make_talking_head_project(6_000_000);
    let cfg = AiProviderConfig::default();
    let mut memory = DirectorConversationMemory::default();

    let (first_plan, report1) = AiDirectorPlanner::plan_with_memory(
        "Turn this podcast to reels",
        &project,
        None,
        &[],
        &cfg,
        &mut memory,
    )
    .expect("Plan 1 should succeed");
    assert!(report1.timeline_has_clips);
    assert_eq!(memory.applied_turn_count, 1);
    assert_eq!(memory.last_aspect_target, Some((1080, 1920)));
    assert!(first_plan.actions.iter().any(|a| matches!(
        a,
        AgentAction::ApplyAutoReframe {
            target_width: 1080,
            target_height: 1920
        }
    )));

    // Critic should deduplicate contradictory global actions & clamp unsafe audio targets
    let mut dirty_plan = AgentEditPlan {
        summary: "Dirty plan".into(),
        provider_used: "Test".into(),
        used_offline_fallback: false,
        fallback_reason: None,
        actions: vec![
            AgentAction::ApplyAutoReframe {
                target_width: 1080,
                target_height: 1080,
            },
            AgentAction::ApplyAutoReframe {
                target_width: 1080,
                target_height: 1920,
            },
            AgentAction::AutoNormalizeAudio {
                target_dbfs: 6.0, // Unsafe clipping loudness
                enable_denoise: true,
            },
            AgentAction::SetClipSpeed { speed: 12.0 },
        ],
    };
    let report2 = AiDirectorPlanner::verify_and_critic_plan(&mut dirty_plan, &project, None);
    assert_eq!(report2.deduplicated_actions, 1);
    assert!(!report2.audio_headroom_safe);
    assert_eq!(dirty_plan.actions.len(), 3);
    assert!(matches!(
        dirty_plan.actions[0],
        AgentAction::ApplyAutoReframe {
            target_width: 1080,
            target_height: 1920
        }
    ));
    assert!(matches!(
        dirty_plan.actions[2],
        AgentAction::SetClipSpeed { speed } if (speed - 4.0).abs() < 1e-6
    ));
}
