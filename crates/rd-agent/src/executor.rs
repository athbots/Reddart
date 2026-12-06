//! Reversible AI Action Compiler & Compound Command Executor.
//!
//! Translates `AgentEditPlan` steps into atomic `rd_core::Command::Compound` batches
//! verified against a live simulation clone of the `Project`, guaranteeing:
//! - Exact clip IDs, indices, and snapshots for every split/ripple operation.
//! - 100% single-step `Ctrl+Z` undo/redo and CRC32 WAL crash safety.

use std::collections::HashMap;

use rd_core::{
    Clip, ClipEffect, ClipId, ClipKind, Command, DurationUs, Project, TimelineMarker, TimestampUs,
    TrackId, TrackKind,
};
use rd_ml::{CaptionSegment, FillerWordDetector, MediaAnalysisReport, generate_caption_track};
use serde::{Deserialize, Serialize};

use crate::planner::{AgentAction, AgentEditPlan};

/// Summary produced after compiling an `AgentEditPlan` into a `Command`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecutionSummary {
    pub label: String,
    pub total_atomic_commands: usize,
    pub time_removed_us: DurationUs,
    pub captions_added: usize,
    pub effects_applied: usize,
    pub markers_added: usize,
}

/// Compiles high-level AI `AgentAction` plans into reversible `rd_core::Command` sequences.
pub struct AgentExecutor;

impl AgentExecutor {
    /// Compile an entire `AgentEditPlan` into a single atomic `Command::Compound`.
    pub fn build_compound_command(
        plan: &AgentEditPlan,
        project: &Project,
        analysis: Option<&MediaAnalysisReport>,
        transcript: &[CaptionSegment],
    ) -> anyhow::Result<(Command, ExecutionSummary)> {
        let mut sim = project.clone();
        let mut commands: Vec<Command> = Vec::new();
        let initial_duration_us = sim.timeline.duration_us();

        let mut captions_added = 0usize;
        let mut effects_applied = 0usize;
        let mut markers_added = 0usize;

        for action in &plan.actions {
            match action {
                AgentAction::TrimSilenceGaps {
                    threshold_dbfs: _,
                    min_gap_ms,
                } => {
                    let min_gap_us = (*min_gap_ms as i64) * 1_000;
                    if let Some(report) = analysis {
                        let ranges: Vec<(TimestampUs, TimestampUs)> = report
                            .silence_gaps
                            .iter()
                            .filter(|g| g.duration_us >= min_gap_us)
                            .map(|g| (g.start_us, g.end_us))
                            .collect();
                        if !ranges.is_empty() {
                            Self::apply_cut_ranges(&mut sim, &mut commands, &ranges);
                        }
                    }
                }
                AgentAction::CutTimeRanges { ranges_us, .. } => {
                    Self::apply_cut_ranges(&mut sim, &mut commands, ranges_us);
                }
                AgentAction::RemoveFillerWords => {
                    let fillers = FillerWordDetector::find_filler_intervals(transcript);
                    let ranges: Vec<(TimestampUs, TimestampUs)> = fillers
                        .into_iter()
                        .filter(|w| w.end_us - w.start_us >= 80_000)
                        .map(|w| (w.start_us, w.end_us))
                        .collect();
                    if !ranges.is_empty() {
                        Self::apply_cut_ranges(&mut sim, &mut commands, &ranges);
                    }
                }
                AgentAction::KeepHighlights { target_duration_s } => {
                    if let Some(report) = analysis {
                        let total_dur = sim.timeline.duration_us();
                        let cut_ranges = Self::compute_non_highlight_cut_ranges(
                            report,
                            total_dur,
                            (*target_duration_s * 1_000_000.0).round() as DurationUs,
                        );
                        if !cut_ranges.is_empty() {
                            Self::apply_cut_ranges(&mut sim, &mut commands, &cut_ranges);
                        }
                    }
                }
                AgentAction::GenerateCaptions { style } => {
                    let segs = if !transcript.is_empty() {
                        transcript.to_vec()
                    } else if let Some(report) = analysis {
                        report
                            .speech_regions
                            .iter()
                            .enumerate()
                            .map(|(idx, r)| CaptionSegment {
                                text: format!("Speech segment {}", idx + 1),
                                start_us: r.start_us,
                                end_us: r.end_us,
                                words: Vec::new(),
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };

                    if !segs.is_empty() {
                        let caption_style = style.to_caption_style();
                        let (_, clips) =
                            generate_caption_track(&segs, &caption_style, "AI Subtitles");
                        let track_id =
                            Self::ensure_text_track(&mut sim, &mut commands, "AI Subtitles");
                        for clip in clips {
                            let cmd = Command::AddClip { track_id, clip };
                            if cmd.apply(&mut sim).is_ok() {
                                commands.push(cmd);
                                captions_added += 1;
                            }
                        }
                    }
                }
                AgentAction::ApplyStabilization { strength, max_crop } => {
                    let mut params = HashMap::new();
                    params.insert("strength".into(), strength.clamp(0.0, 1.0));
                    params.insert("max_crop".into(), max_crop.clamp(0.0, 0.35));
                    params.insert("border_mode".into(), 0.0);
                    effects_applied += Self::upsert_video_effect(
                        &mut sim,
                        &mut commands,
                        "video_stabilizer",
                        params,
                    );
                }
                AgentAction::ApplyAutoReframe {
                    target_width,
                    target_height,
                } => {
                    if *target_width > 0 && *target_height > 0 {
                        let res_cmd = Command::SetProjectResolution {
                            old_width: sim.resolution.width,
                            old_height: sim.resolution.height,
                            new_width: *target_width,
                            new_height: *target_height,
                        };
                        if res_cmd.apply(&mut sim).is_ok() {
                            commands.push(res_cmd);
                        }
                    }
                    let mut params = HashMap::new();
                    let aspect_idx = if *target_width < *target_height {
                        0.0 // 9:16
                    } else if *target_width == *target_height {
                        1.0 // 1:1
                    } else {
                        2.0
                    };
                    params.insert("target_aspect".into(), aspect_idx);
                    params.insert("pan_x".into(), 0.0);
                    params.insert("pan_y".into(), 0.0);
                    params.insert("zoom".into(), 1.0);
                    effects_applied +=
                        Self::upsert_video_effect(&mut sim, &mut commands, "auto_reframe", params);
                }
                AgentAction::ApplyVirtualGreenScreen {
                    bg_mode,
                    blur_radius,
                } => {
                    let mut params = HashMap::new();
                    params.insert("bg_mode".into(), *bg_mode as f32);
                    params.insert("blur_radius".into(), *blur_radius);
                    params.insert("spill".into(), 0.6);
                    effects_applied += Self::upsert_video_effect(
                        &mut sim,
                        &mut commands,
                        "virtual_green_screen",
                        params,
                    );
                }
                AgentAction::AutoNormalizeAudio {
                    target_dbfs: _,
                    enable_denoise,
                } => {
                    let gain = analysis
                        .map(|a| a.audio.recommended_gain)
                        .unwrap_or(1.15)
                        .clamp(0.5, 3.5);
                    let targets: Vec<(TrackId, ClipId, f32)> = sim
                        .timeline
                        .tracks()
                        .iter()
                        .filter(|t| {
                            !t.locked && (t.kind == TrackKind::Audio || t.kind == TrackKind::Video)
                        })
                        .flat_map(|t| {
                            t.clips().iter().filter_map(move |c| {
                                let has_audio = match &c.kind {
                                    ClipKind::Audio(_) => true,
                                    ClipKind::Video(v) => v.has_audio,
                                    _ => false,
                                };
                                if has_audio {
                                    Some((t.id, c.id, c.volume))
                                } else {
                                    None
                                }
                            })
                        })
                        .collect();

                    for (track_id, clip_id, old_vol) in targets {
                        let new_vol = (old_vol * gain).clamp(0.1, 2.5);
                        let cmd = Command::SetClipVolume {
                            track_id,
                            clip_id,
                            old_volume: old_vol,
                            new_volume: new_vol,
                        };
                        if cmd.apply(&mut sim).is_ok() {
                            commands.push(cmd);
                        }
                    }

                    if *enable_denoise {
                        let mut params = HashMap::new();
                        params.insert("reduction_db".into(), 14.0);
                        params.insert("auto_dehum".into(), 1.0);
                        effects_applied += Self::upsert_video_effect(
                            &mut sim,
                            &mut commands,
                            "neural_denoise",
                            params,
                        );
                    }
                }
                AgentAction::AutoColorBalance {
                    exposure,
                    contrast,
                    saturation,
                    temperature,
                } => {
                    let mut params = HashMap::new();
                    params.insert("exposure".into(), *exposure);
                    params.insert("contrast".into(), *contrast);
                    params.insert("saturation".into(), *saturation);
                    params.insert("temperature".into(), *temperature);
                    params.insert("tint".into(), 0.0);
                    effects_applied +=
                        Self::upsert_video_effect(&mut sim, &mut commands, "primary_grade", params);
                }
                AgentAction::SyncCutsToBeats => {
                    let beats: Vec<TimestampUs> = if let Some(report) = analysis
                        && !report.beat_timestamps_us.is_empty()
                    {
                        report.beat_timestamps_us.clone()
                    } else {
                        let dur = sim.timeline.duration_us();
                        (500_000..dur).step_by(500_000).collect()
                    };

                    // Place beat markers and split video track cleanly on beat timestamps
                    let base_marker_id =
                        sim.timeline.markers.iter().map(|m| m.id).max().unwrap_or(0) + 1;
                    for (idx, &beat_us) in beats.iter().enumerate() {
                        let marker = TimelineMarker {
                            id: base_marker_id + idx as u64,
                            time_us: beat_us,
                            name: format!("Beat {}", idx + 1),
                            color_rgb: [245, 158, 11],
                        };
                        let m_cmd = Command::AddMarker { marker };
                        if m_cmd.apply(&mut sim).is_ok() {
                            commands.push(m_cmd);
                            markers_added += 1;
                        }
                        Self::split_video_tracks_at(&mut sim, &mut commands, beat_us);
                    }
                }
                AgentAction::SetClipSpeed { speed } => {
                    let targets: Vec<(TrackId, ClipId, f64)> = sim
                        .timeline
                        .tracks()
                        .iter()
                        .filter(|t| !t.locked && t.kind == TrackKind::Video)
                        .flat_map(|t| t.clips().iter().map(move |c| (t.id, c.id, c.speed)))
                        .collect();
                    for (track_id, clip_id, old_speed) in targets {
                        let cmd = Command::SetSpeed {
                            track_id,
                            clip_id,
                            old_speed,
                            new_speed: speed.clamp(0.25, 4.0),
                        };
                        if cmd.apply(&mut sim).is_ok() {
                            commands.push(cmd);
                        }
                    }
                }
                AgentAction::SplitAtTimestamp { timestamp_us } => {
                    Self::split_all_av_tracks_at(&mut sim, &mut commands, *timestamp_us);
                }
                AgentAction::AddMarkers { markers } => {
                    let base_id = sim.timeline.markers.iter().map(|m| m.id).max().unwrap_or(0) + 1;
                    for (idx, (ts, label)) in markers.iter().enumerate() {
                        let cmd = Command::AddMarker {
                            marker: TimelineMarker {
                                id: base_id + idx as u64,
                                time_us: *ts,
                                name: label.clone(),
                                color_rgb: [59, 130, 246],
                            },
                        };
                        if cmd.apply(&mut sim).is_ok() {
                            commands.push(cmd);
                            markers_added += 1;
                        }
                    }
                }
            }
        }

        let final_duration_us = sim.timeline.duration_us();
        let time_removed_us = (initial_duration_us - final_duration_us).max(0);
        let label = format!("AI: {}", plan.summary);

        let summary = ExecutionSummary {
            label: label.clone(),
            total_atomic_commands: commands.len(),
            time_removed_us,
            captions_added,
            effects_applied,
            markers_added,
        };

        Ok((Command::Compound { label, commands }, summary))
    }

    /// Build a single reversible command that deletes specific transcript segments from all
    /// synchronized video/audio tracks AND removes those text clips from subtitle tracks.
    pub fn build_delete_transcript_ranges_command(
        project: &Project,
        ranges_us: &[(TimestampUs, TimestampUs)],
    ) -> Command {
        let mut sim = project.clone();
        let mut commands = Vec::new();
        Self::apply_cut_ranges(&mut sim, &mut commands, ranges_us);
        Command::Compound {
            label: format!("AI Transcript Cut ({} segment(s))", ranges_us.len()),
            commands,
        }
    }

    fn normalize_and_merge_ranges(
        ranges: &[(TimestampUs, TimestampUs)],
    ) -> Vec<(TimestampUs, TimestampUs)> {
        let mut clean: Vec<(TimestampUs, TimestampUs)> = ranges
            .iter()
            .copied()
            .filter(|(s, e)| *e > *s && *e > 0)
            .map(|(s, e)| (s.max(0), e))
            .collect();
        if clean.is_empty() {
            return clean;
        }
        clean.sort_by_key(|r| r.0);

        let mut merged = vec![clean[0]];
        for (s, e) in clean.into_iter().skip(1) {
            let last = merged.last_mut().expect("non-empty merged ranges");
            if s <= last.1 + 50_000 {
                last.1 = last.1.max(e);
            } else {
                merged.push((s, e));
            }
        }
        merged
    }

    /// Apply ripple cuts across all unlocked Video/Audio tracks right-to-left so earlier
    /// timestamps remain exact throughout multi-range cuts.
    fn apply_cut_ranges(
        sim: &mut Project,
        commands: &mut Vec<Command>,
        ranges: &[(TimestampUs, TimestampUs)],
    ) {
        let merged = Self::normalize_and_merge_ranges(ranges);
        if merged.is_empty() {
            return;
        }

        let track_ids: Vec<TrackId> = sim
            .timeline
            .tracks()
            .iter()
            .filter(|t| !t.locked && (t.kind == TrackKind::Video || t.kind == TrackKind::Audio))
            .map(|t| t.id)
            .collect();

        const MIN_SLICE_US: DurationUs = 60_000;

        // Iterate right-to-left so downstream ripple shifts never invalidate earlier cut ranges
        for &(cut_start, cut_end) in merged.iter().rev() {
            for &track_id in &track_ids {
                // Collect snapshot of clips intersecting [cut_start, cut_end) on this track
                let intersecting: Vec<(usize, Clip)> = sim
                    .timeline
                    .track(track_id)
                    .map(|t| {
                        t.clips()
                            .iter()
                            .enumerate()
                            .filter(|(_, c)| {
                                let c_end = c.position_us + c.duration_us();
                                c_end > cut_start && c.position_us < cut_end
                            })
                            .map(|(idx, c)| (idx, c.clone()))
                            .collect()
                    })
                    .unwrap_or_default();

                // Process clips on this track right-to-left as well
                for (_idx, orig_clip) in intersecting.into_iter().rev() {
                    let c_start = orig_clip.position_us;
                    let c_end = orig_clip.position_us + orig_clip.duration_us();

                    let cut_interior_start =
                        cut_start > c_start + MIN_SLICE_US && cut_start < c_end - MIN_SLICE_US;
                    let cut_interior_end =
                        cut_end > c_start + MIN_SLICE_US && cut_end < c_end - MIN_SLICE_US;

                    if cut_interior_start && cut_interior_end {
                        // Split tail at cut_end, then split middle at cut_start, then ripple delete middle
                        let tail_id = ClipId::new();
                        let split_tail = Command::SplitClip {
                            track_id,
                            original_clip_id: orig_clip.id,
                            new_clip_id: tail_id,
                            split_time_us: cut_end,
                            original_clip_snapshot: orig_clip.clone(),
                        };
                        if split_tail.apply(sim).is_ok() {
                            commands.push(split_tail);
                        } else {
                            continue;
                        }

                        let snapshot_before_head_split = sim
                            .timeline
                            .track(track_id)
                            .and_then(|t| t.clip(orig_clip.id).cloned());
                        if let Some(snap2) = snapshot_before_head_split {
                            let mid_id = ClipId::new();
                            let split_head = Command::SplitClip {
                                track_id,
                                original_clip_id: snap2.id,
                                new_clip_id: mid_id,
                                split_time_us: cut_start,
                                original_clip_snapshot: snap2,
                            };
                            if split_head.apply(sim).is_ok() {
                                commands.push(split_head);
                                Self::ripple_delete_clip_by_id(sim, commands, track_id, mid_id);
                            }
                        }
                    } else if cut_start <= c_start + MIN_SLICE_US && cut_interior_end {
                        // Cut removes head [c_start, cut_end]
                        let tail_id = ClipId::new();
                        let split_cmd = Command::SplitClip {
                            track_id,
                            original_clip_id: orig_clip.id,
                            new_clip_id: tail_id,
                            split_time_us: cut_end,
                            original_clip_snapshot: orig_clip.clone(),
                        };
                        if split_cmd.apply(sim).is_ok() {
                            commands.push(split_cmd);
                            Self::ripple_delete_clip_by_id(sim, commands, track_id, orig_clip.id);
                        }
                    } else if cut_interior_start && cut_end >= c_end - MIN_SLICE_US {
                        // Cut removes tail [cut_start, c_end]
                        let tail_id = ClipId::new();
                        let split_cmd = Command::SplitClip {
                            track_id,
                            original_clip_id: orig_clip.id,
                            new_clip_id: tail_id,
                            split_time_us: cut_start,
                            original_clip_snapshot: orig_clip.clone(),
                        };
                        if split_cmd.apply(sim).is_ok() {
                            commands.push(split_cmd);
                            Self::ripple_delete_clip_by_id(sim, commands, track_id, tail_id);
                        }
                    } else if cut_start <= c_start + MIN_SLICE_US && cut_end >= c_end - MIN_SLICE_US
                    {
                        // Whole clip lies inside cut range
                        Self::ripple_delete_clip_by_id(sim, commands, track_id, orig_clip.id);
                    }
                }
            }
        }
    }

    fn ripple_delete_clip_by_id(
        sim: &mut Project,
        commands: &mut Vec<Command>,
        track_id: TrackId,
        clip_id: ClipId,
    ) {
        if let Some(track) = sim.timeline.track(track_id)
            && let Some(pos) = track.clips().iter().position(|c| c.id == clip_id)
        {
            let clip_snapshot = track.clips()[pos].clone();
            let cmd = Command::RippleDelete {
                track_id,
                clip: clip_snapshot,
                original_index: pos,
            };
            if cmd.apply(sim).is_ok() {
                commands.push(cmd);
            }
        }
    }

    fn split_video_tracks_at(
        sim: &mut Project,
        commands: &mut Vec<Command>,
        timestamp_us: TimestampUs,
    ) {
        let targets: Vec<(TrackId, Clip)> = sim
            .timeline
            .tracks()
            .iter()
            .filter(|t| !t.locked && t.kind == TrackKind::Video)
            .filter_map(|t| {
                t.clip_at(timestamp_us)
                    .filter(|c| {
                        timestamp_us > c.position_us + 80_000
                            && timestamp_us < c.position_us + c.duration_us() - 80_000
                    })
                    .map(|c| (t.id, c.clone()))
            })
            .collect();

        for (track_id, clip) in targets {
            let cmd = Command::SplitClip {
                track_id,
                original_clip_id: clip.id,
                new_clip_id: ClipId::new(),
                split_time_us: timestamp_us,
                original_clip_snapshot: clip,
            };
            if cmd.apply(sim).is_ok() {
                commands.push(cmd);
            }
        }
    }

    fn split_all_av_tracks_at(
        sim: &mut Project,
        commands: &mut Vec<Command>,
        timestamp_us: TimestampUs,
    ) {
        let targets: Vec<(TrackId, Clip)> = sim
            .timeline
            .tracks()
            .iter()
            .filter(|t| !t.locked && (t.kind == TrackKind::Video || t.kind == TrackKind::Audio))
            .filter_map(|t| {
                t.clip_at(timestamp_us)
                    .filter(|c| {
                        timestamp_us > c.position_us + 60_000
                            && timestamp_us < c.position_us + c.duration_us() - 60_000
                    })
                    .map(|c| (t.id, c.clone()))
            })
            .collect();

        for (track_id, clip) in targets {
            let cmd = Command::SplitClip {
                track_id,
                original_clip_id: clip.id,
                new_clip_id: ClipId::new(),
                split_time_us: timestamp_us,
                original_clip_snapshot: clip,
            };
            if cmd.apply(sim).is_ok() {
                commands.push(cmd);
            }
        }
    }

    fn ensure_text_track(
        sim: &mut Project,
        commands: &mut Vec<Command>,
        preferred_name: &str,
    ) -> TrackId {
        if let Some(existing) = sim
            .timeline
            .tracks()
            .iter()
            .find(|t| t.kind == TrackKind::Text && t.name == preferred_name)
        {
            return existing.id;
        }
        let max_id = sim
            .timeline
            .tracks()
            .iter()
            .map(|t| t.id.0)
            .max()
            .unwrap_or(0);
        let new_id = TrackId(max_id + 10);
        let index = sim.timeline.track_count();
        let cmd = Command::AddTrack {
            track_id: new_id,
            kind: TrackKind::Text,
            name: preferred_name.into(),
            index,
        };
        let _ = cmd.apply(sim);
        commands.push(cmd);
        new_id
    }

    fn upsert_video_effect(
        sim: &mut Project,
        commands: &mut Vec<Command>,
        effect_id: &str,
        parameters: HashMap<String, f32>,
    ) -> usize {
        let targets: Vec<(TrackId, ClipId, Vec<ClipEffect>)> = sim
            .timeline
            .tracks()
            .iter()
            .filter(|t| !t.locked && t.kind == TrackKind::Video)
            .flat_map(|t| {
                t.clips()
                    .iter()
                    .map(move |c| (t.id, c.id, c.effects.clone()))
            })
            .collect();

        let mut applied = 0usize;
        for (track_id, clip_id, old_effects) in targets {
            let mut new_effects = old_effects.clone();
            new_effects.retain(|e| e.effect_id != effect_id);
            new_effects.push(ClipEffect {
                effect_id: effect_id.into(),
                parameters: parameters.clone(),
                enabled: true,
            });
            let cmd = Command::SetClipEffects {
                track_id,
                clip_id,
                old_effects,
                new_effects,
            };
            if cmd.apply(sim).is_ok() {
                commands.push(cmd);
                applied += 1;
            }
        }
        applied
    }

    fn compute_non_highlight_cut_ranges(
        report: &MediaAnalysisReport,
        total_dur_us: DurationUs,
        target_dur_us: DurationUs,
    ) -> Vec<(TimestampUs, TimestampUs)> {
        if total_dur_us <= target_dur_us || report.highlights.is_empty() {
            return Vec::new();
        }

        // Select highest-scoring non-overlapping highlights up to target_dur_us
        let mut kept: Vec<(TimestampUs, TimestampUs)> = Vec::new();
        let mut accumulated = 0i64;

        for h in &report.highlights {
            let s = h.start_us.max(0);
            let e = h.end_us.min(total_dur_us);
            if e <= s + 150_000 {
                continue;
            }
            let overlaps = kept.iter().any(|&(ks, ke)| s < ke && e > ks);
            if overlaps {
                continue;
            }
            let seg_dur = e - s;
            if accumulated + seg_dur > target_dur_us && !kept.is_empty() {
                let remaining = (target_dur_us - accumulated).max(0);
                if remaining >= 400_000 {
                    kept.push((s, s + remaining));
                }
                break;
            }
            kept.push((s, e));
            accumulated += seg_dur;
            if accumulated >= target_dur_us {
                break;
            }
        }

        if kept.is_empty() {
            return Vec::new();
        }

        kept.sort_by_key(|k| k.0);
        let mut cuts = Vec::new();
        let mut cursor = 0i64;
        for (ks, ke) in kept {
            if ks > cursor + 100_000 {
                cuts.push((cursor, ks));
            }
            cursor = cursor.max(ke);
        }
        if cursor + 100_000 < total_dur_us {
            cuts.push((cursor, total_dur_us));
        }
        cuts
    }
}
