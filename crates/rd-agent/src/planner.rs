//! Hybrid AI Video Director Planner (100% Offline NLU + Optional User-Key LLM Reasoning).
//!
//! Converts natural-language editing goals + offline multimodal media analysis
//! into structured, deterministic `AgentAction` plans ready for reversible execution.

use rd_core::{DurationUs, Project, TimestampUs};
use rd_ml::{CaptionSegment, FillerWordDetector, MediaAnalysisReport};
use serde::{Deserialize, Serialize};

use crate::provider::{AiBackend, AiProviderConfig, CaptionPresetStyle, LlmClient};

/// Structured editing tool calls emitted by either the Offline Director or an external LLM.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentAction {
    /// Trim all detected dead-air silence gaps longer than `min_gap_ms` below `threshold_dbfs`.
    TrimSilenceGaps {
        threshold_dbfs: f32,
        min_gap_ms: u32,
    },
    /// Cut specific timeline ranges `[start_us, end_us)` with synchronized ripple close.
    CutTimeRanges {
        ranges_us: Vec<(TimestampUs, TimestampUs)>,
        reason: String,
    },
    /// Remove hesitation filler words (`um`, `uh`, `er`, etc.) found in word-timed transcript.
    RemoveFillerWords,
    /// Assemble an energetic highlight / rough-cut up to `target_duration_s`.
    KeepHighlights { target_duration_s: f32 },
    /// Generate styled subtitle captions on a dedicated Text track.
    GenerateCaptions { style: CaptionPresetStyle },
    /// Attach GPU Kalman stabilization to video clips.
    ApplyStabilization { strength: f32, max_crop: f32 },
    /// Reframe canvas aspect ratio and apply smart subject panning (`auto_reframe`).
    ApplyAutoReframe {
        target_width: u32,
        target_height: u32,
    },
    /// Apply AI Virtual Green Screen background blur/removal (`virtual_green_screen`).
    ApplyVirtualGreenScreen { bg_mode: u32, blur_radius: f32 },
    /// Normalize clip voice levels and attach STFT Wiener audio denoiser.
    AutoNormalizeAudio {
        target_dbfs: f32,
        enable_denoise: bool,
    },
    /// Apply auto exposure, contrast, saturation, and temperature correction (`primary_grade`).
    AutoColorBalance {
        exposure: f32,
        contrast: f32,
        saturation: f32,
        temperature: f32,
    },
    /// Cut video clips aligned to detected musical beats and place timeline cue markers.
    SyncCutsToBeats,
    /// Adjust playback speed across active video clips (`0.25..=4.0`).
    SetClipSpeed { speed: f64 },
    /// Split active clips at an explicit timeline timestamp.
    SplitAtTimestamp { timestamp_us: TimestampUs },
    /// Add annotated cue markers to the timeline.
    AddMarkers { markers: Vec<(TimestampUs, String)> },
}

impl AgentAction {
    /// Human-readable preview description for the UI plan diff.
    pub fn describe(&self) -> String {
        match self {
            Self::TrimSilenceGaps {
                threshold_dbfs,
                min_gap_ms,
            } => format!(
                "Remove dead-air silences (< {:.0} dBFS, >= {} ms) with ripple close",
                threshold_dbfs, min_gap_ms
            ),
            Self::CutTimeRanges { ranges_us, reason } => {
                format!("Cut {} segment(s) ({})", ranges_us.len(), reason)
            }
            Self::RemoveFillerWords => {
                "Cut hesitation filler words (um/uh/er) via ripple edit".into()
            }
            Self::KeepHighlights { target_duration_s } => {
                format!(
                    "Create {:.0}s highlight rough-cut from top-scoring moments",
                    target_duration_s
                )
            }
            Self::GenerateCaptions { style } => {
                format!("Generate timed {:?} captions track", style)
            }
            Self::ApplyStabilization { strength, max_crop } => format!(
                "Apply Kalman video stabilization (strength {:.0}%, max crop {:.0}%)",
                strength * 100.0,
                max_crop * 100.0
            ),
            Self::ApplyAutoReframe {
                target_width,
                target_height,
            } => format!(
                "Reframe project to {}x{} with AI Auto-Reframe tracking",
                target_width, target_height
            ),
            Self::ApplyVirtualGreenScreen { blur_radius, .. } => {
                format!(
                    "Apply AI Virtual Green Screen (bokeh blur {:.1}px)",
                    blur_radius
                )
            }
            Self::AutoNormalizeAudio {
                target_dbfs,
                enable_denoise,
            } => format!(
                "Normalize loudness to {:.0} dBFS{}",
                target_dbfs,
                if *enable_denoise {
                    " + Spectral Denoise"
                } else {
                    ""
                }
            ),
            Self::AutoColorBalance {
                exposure,
                contrast,
                saturation,
                temperature,
            } => format!(
                "Auto color balance (exp {:+.2}, contrast {:+.2}, sat {:.2}, temp {:+.2})",
                exposure, contrast, saturation, temperature
            ),
            Self::SyncCutsToBeats => "Split & sync video cuts to detected musical beats".into(),
            Self::SetClipSpeed { speed } => format!("Adjust clip speed to {:.2}x", speed),
            Self::SplitAtTimestamp { timestamp_us } => {
                format!(
                    "Split active clips at {:.2}s",
                    *timestamp_us as f64 / 1_000_000.0
                )
            }
            Self::AddMarkers { markers } => format!("Add {} AI cue marker(s)", markers.len()),
        }
    }
}

/// Complete, previewable AI editing plan ready for compound execution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentEditPlan {
    pub summary: String,
    pub provider_used: String,
    pub used_offline_fallback: bool,
    pub fallback_reason: Option<String>,
    pub actions: Vec<AgentAction>,
}

impl AgentEditPlan {
    pub fn step_descriptions(&self) -> Vec<String> {
        self.actions.iter().map(AgentAction::describe).collect()
    }
}

/// Wire JSON schema returned by external or local LLMs.
#[derive(Debug, Deserialize)]
pub struct LlmPlanResponse {
    pub summary: Option<String>,
    pub actions: Vec<AgentAction>,
}

/// Verification & critic audit report computed over a proposed [`AgentEditPlan`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanVerificationReport {
    pub estimated_time_saved_s: f64,
    pub total_actions: usize,
    pub deduplicated_actions: usize,
    pub timeline_has_clips: bool,
    pub audio_headroom_safe: bool,
    pub warnings: Vec<String>,
}

/// Multi-turn conversational memory for the Reddart AI Director.
/// Allows iterative creative direction ("now make it 9:16", "also add clean captions").
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DirectorConversationMemory {
    pub recent_prompts: Vec<String>,
    pub last_aspect_target: Option<(u32, u32)>,
    pub last_caption_style: Option<CaptionPresetStyle>,
    pub applied_turn_count: usize,
}

impl DirectorConversationMemory {
    /// Record a prompt turn and remember active stylistic choices.
    pub fn record_plan(&mut self, prompt: &str, plan: &AgentEditPlan) {
        let trimmed = prompt.trim();
        if !trimmed.is_empty() {
            self.recent_prompts.push(trimmed.to_string());
            if self.recent_prompts.len() > 8 {
                let drain = self.recent_prompts.len() - 8;
                self.recent_prompts.drain(..drain);
            }
        }
        for action in &plan.actions {
            match action {
                AgentAction::ApplyAutoReframe {
                    target_width,
                    target_height,
                } => self.last_aspect_target = Some((*target_width, *target_height)),
                AgentAction::GenerateCaptions { style } => self.last_caption_style = Some(*style),
                _ => {}
            }
        }
        self.applied_turn_count += 1;
    }

    /// Build a compact context line prepended to prompts when conversational refinement applies.
    pub fn context_hint(&self) -> Option<String> {
        if self.recent_prompts.is_empty() {
            return None;
        }
        Some(format!(
            "Prior turns: {}",
            self.recent_prompts
                .iter()
                .rev()
                .take(2)
                .rev()
                .cloned()
                .collect::<Vec<_>>()
                .join(" -> ")
        ))
    }
}

/// Hybrid Director Planner supporting 100% offline NLU plus optional user API key LLMs.
pub struct AiDirectorPlanner;

impl AiDirectorPlanner {
    /// Plan timeline edits with multi-turn conversational context + automatic Critic verification pass.
    pub fn plan_with_memory(
        prompt: &str,
        project: &Project,
        analysis: Option<&MediaAnalysisReport>,
        transcript: &[CaptionSegment],
        cfg: &AiProviderConfig,
        memory: &mut DirectorConversationMemory,
    ) -> anyhow::Result<(AgentEditPlan, PlanVerificationReport)> {
        let lower = prompt.to_ascii_lowercase();
        let is_followup = lower.starts_with("also ")
            || lower.starts_with("now ")
            || lower.starts_with("and ")
            || lower.starts_with("make it ");
        let augmented_prompt = if is_followup
            && let Some(hint) = memory.context_hint()
            && !matches!(cfg.active_backend, AiBackend::OfflineBuiltIn)
        {
            format!("{} ({})", prompt.trim(), hint)
        } else {
            prompt.to_string()
        };

        let mut plan = Self::plan(&augmented_prompt, project, analysis, transcript, cfg)?;
        let report = Self::verify_and_critic_plan(&mut plan, project, analysis);
        memory.record_plan(prompt, &plan);
        Ok((plan, report))
    }

    /// Plan timeline edits for `prompt`, using `cfg.active_backend` and automatically falling back
    /// to `OfflineDirectorPlanner` if `cfg.fallback_to_offline_on_error` is enabled.
    pub fn plan(
        prompt: &str,
        project: &Project,
        analysis: Option<&MediaAnalysisReport>,
        transcript: &[CaptionSegment],
        cfg: &AiProviderConfig,
    ) -> anyhow::Result<AgentEditPlan> {
        let mut plan = match &cfg.active_backend {
            AiBackend::OfflineBuiltIn => {
                Self::plan_offline(prompt, project, analysis, transcript, cfg, None)
            }
            other => {
                let system_prompt = Self::llm_system_prompt();
                let user_prompt =
                    Self::build_llm_user_prompt(prompt, project, analysis, transcript);
                match LlmClient::complete_json_prompt(other, &system_prompt, &user_prompt) {
                    Ok(raw) => match Self::parse_llm_response(&raw) {
                        Ok(parsed) if !parsed.actions.is_empty() => AgentEditPlan {
                            summary: parsed
                                .summary
                                .unwrap_or_else(|| format!("AI Plan for: {}", prompt.trim())),
                            provider_used: other.display_name(),
                            used_offline_fallback: false,
                            fallback_reason: None,
                            actions: parsed.actions,
                        },
                        Ok(_) => {
                            let reason = "Model returned empty action list".to_string();
                            if cfg.fallback_to_offline_on_error {
                                Self::plan_offline(
                                    prompt,
                                    project,
                                    analysis,
                                    transcript,
                                    cfg,
                                    Some(reason),
                                )
                            } else {
                                anyhow::bail!(reason);
                            }
                        }
                        Err(e) => {
                            let reason = format!("Failed to parse model JSON plan: {}", e);
                            if cfg.fallback_to_offline_on_error {
                                Self::plan_offline(
                                    prompt,
                                    project,
                                    analysis,
                                    transcript,
                                    cfg,
                                    Some(reason),
                                )
                            } else {
                                anyhow::bail!(reason);
                            }
                        }
                    },
                    Err(e) => {
                        let reason =
                            format!("Model endpoint unavailable ({}), ran 100% offline", e);
                        if cfg.fallback_to_offline_on_error {
                            Self::plan_offline(
                                prompt,
                                project,
                                analysis,
                                transcript,
                                cfg,
                                Some(reason),
                            )
                        } else {
                            anyhow::bail!(reason);
                        }
                    }
                }
            }
        };
        let _ = Self::verify_and_critic_plan(&mut plan, project, analysis);
        Ok(plan)
    }

    /// Audit, clamp, and deduplicate proposed AI actions before transaction execution.
    pub fn verify_and_critic_plan(
        plan: &mut AgentEditPlan,
        project: &Project,
        analysis: Option<&MediaAnalysisReport>,
    ) -> PlanVerificationReport {
        let initial_len = plan.actions.len();
        let timeline_has_clips = project.timeline.total_clip_count() > 0;
        let mut warnings = Vec::new();
        let mut audio_headroom_safe = true;

        // Deduplicate global singleton transforms (keep the user's latest intent)
        let last_reframe = plan
            .actions
            .iter()
            .rposition(|a| matches!(a, AgentAction::ApplyAutoReframe { .. }));
        let last_color = plan
            .actions
            .iter()
            .rposition(|a| matches!(a, AgentAction::AutoColorBalance { .. }));
        let last_captions = plan
            .actions
            .iter()
            .rposition(|a| matches!(a, AgentAction::GenerateCaptions { .. }));

        let mut cleaned = Vec::with_capacity(plan.actions.len());
        for (idx, mut action) in plan.actions.drain(..).enumerate() {
            match &mut action {
                AgentAction::ApplyAutoReframe { .. } if Some(idx) != last_reframe => continue,
                AgentAction::AutoColorBalance { .. } if Some(idx) != last_color => continue,
                AgentAction::GenerateCaptions { .. } if Some(idx) != last_captions => continue,
                AgentAction::SetClipSpeed { speed } => {
                    *speed = speed.clamp(0.25, 4.0);
                }
                AgentAction::AutoNormalizeAudio { target_dbfs, .. } => {
                    if *target_dbfs > -1.0 {
                        audio_headroom_safe = false;
                        warnings.push(
                            "Clamped audio target ceiling to -3.0 dBFS to prevent clipping.".into(),
                        );
                        *target_dbfs = -3.0;
                    }
                }
                AgentAction::SplitAtTimestamp { timestamp_us } => {
                    let dur = project.timeline.duration_us();
                    if dur > 0 && *timestamp_us >= dur {
                        warnings.push("Skipped split timestamp past timeline end.".into());
                        continue;
                    }
                }
                _ => {}
            }
            cleaned.push(action);
        }
        plan.actions = cleaned;

        if !timeline_has_clips {
            warnings.push(
                "Timeline currently has zero clips; drop media before applying edits.".into(),
            );
        }

        let estimated_time_saved_s = analysis
            .map(|a| {
                let mut saved = 0.0f64;
                if plan
                    .actions
                    .iter()
                    .any(|act| matches!(act, AgentAction::TrimSilenceGaps { .. }))
                {
                    saved += a
                        .silence_gaps
                        .iter()
                        .map(|g| g.duration_us as f64 / 1_000_000.0)
                        .sum::<f64>();
                }
                saved
            })
            .unwrap_or(0.0);

        PlanVerificationReport {
            estimated_time_saved_s,
            total_actions: plan.actions.len(),
            deduplicated_actions: initial_len.saturating_sub(plan.actions.len()),
            timeline_has_clips,
            audio_headroom_safe,
            warnings,
        }
    }

    /// Parse JSON (stripping optional ```json ... ``` markdown fences if returned by an LLM).
    pub fn parse_llm_response(raw: &str) -> anyhow::Result<LlmPlanResponse> {
        let mut s = raw.trim();
        if let Some(rest) = s.strip_prefix("```json") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix("```") {
            s = rest.trim();
        }
        if let Some(stripped) = s.strip_suffix("```") {
            s = stripped.trim();
        }
        if let (Some(start), Some(end)) = (s.find('{'), s.rfind('}'))
            && end >= start
        {
            s = &s[start..=end];
        }
        Ok(serde_json::from_str::<LlmPlanResponse>(s)?)
    }

    fn llm_system_prompt() -> String {
        r#"You are Reddart's AI Video Director. Given a user instruction, timeline state, and media analysis JSON, respond ONLY with valid JSON matching:
{"summary":"short description","actions":[...]}
Available action objects:
- {"type":"trim_silence_gaps","threshold_dbfs":-36.0,"min_gap_ms":450}
- {"type":"remove_filler_words"}
- {"type":"keep_highlights","target_duration_s":30.0}
- {"type":"generate_captions","style":"ViralBold"|"CinemaClean"|"Minimal"}
- {"type":"apply_stabilization","strength":0.75,"max_crop":0.12}
- {"type":"apply_auto_reframe","target_width":1080,"target_height":1920}
- {"type":"apply_virtual_green_screen","bg_mode":1,"blur_radius":12.0}
- {"type":"auto_normalize_audio","target_dbfs":-14.0,"enable_denoise":true}
- {"type":"auto_color_balance","exposure":0.0,"contrast":0.1,"saturation":1.08,"temperature":0.0}
- {"type":"sync_cuts_to_beats"}
- {"type":"set_clip_speed","speed":1.5}
- {"type":"split_at_timestamp","timestamp_us":2500000}
Emit only actions grounded in the user's request and media stats."#
            .to_string()
    }

    fn build_llm_user_prompt(
        prompt: &str,
        project: &Project,
        analysis: Option<&MediaAnalysisReport>,
        transcript: &[CaptionSegment],
    ) -> String {
        let track_count = project.timeline.track_count();
        let clip_count = project.timeline.total_clip_count();
        let duration_s = project.timeline.duration_us() as f64 / 1_000_000.0;
        let has_analysis = analysis.map(|a| {
            serde_json::json!({
                "duration_s": a.duration_us as f64 / 1_000_000.0,
                "silence_gaps_count": a.silence_gaps.len(),
                "speech_regions_count": a.speech_regions.len(),
                "scene_cuts_count": a.scene_cuts.len(),
                "beats_count": a.beat_timestamps_us.len(),
                "shake_score": a.shake_score,
                "needs_stabilization": a.needs_stabilization,
                "audio_rms_dbfs": a.audio.rms_dbfs,
                "audio_needs_denoise": a.audio.needs_denoise,
                "color": a.color,
            })
        });
        let snippet_transcript: Vec<_> = transcript
            .iter()
            .take(15)
            .map(|c| serde_json::json!({"t_s": c.start_us as f64 / 1e6, "text": c.text}))
            .collect();

        serde_json::json!({
            "user_prompt": prompt,
            "timeline": {
                "resolution": [project.resolution.width, project.resolution.height],
                "duration_s": duration_s,
                "tracks": track_count,
                "clips": clip_count
            },
            "analysis": has_analysis,
            "transcript_preview": snippet_transcript
        })
        .to_string()
    }

    /// 100% Offline Deterministic + Multimodal Director Planner.
    pub fn plan_offline(
        prompt: &str,
        _project: &Project,
        analysis: Option<&MediaAnalysisReport>,
        transcript: &[CaptionSegment],
        cfg: &AiProviderConfig,
        fallback_reason: Option<String>,
    ) -> AgentEditPlan {
        let lower = prompt.to_ascii_lowercase();
        let mut actions = Vec::new();

        let is_full_auto = contains_any(
            &lower,
            &[
                "auto edit",
                "auto-edit",
                "edit everything",
                "full edit",
                "polish",
                "make it better",
                "professional",
                "enhance all",
                "talking head",
                "podcast to reel",
                "turn this into a reel",
                "make it viral",
            ],
        );

        let is_reel_workflow = contains_any(
            &lower,
            &[
                "podcast to reel",
                "turn this into a reel",
                "make it viral",
                "short-form",
            ],
        );

        // 1. Cut silences / dead air
        if is_full_auto
            || contains_any(
                &lower,
                &[
                    "silence",
                    "dead air",
                    "pause",
                    "tighten",
                    "jump cut",
                    "remove gap",
                    "clean cut",
                ],
            )
        {
            actions.push(AgentAction::TrimSilenceGaps {
                threshold_dbfs: cfg.silence_threshold_dbfs,
                min_gap_ms: cfg.min_silence_ms,
            });
        }

        // 2. Remove hesitation filler words if word timings exist
        let has_fillers = !FillerWordDetector::find_filler_intervals(transcript).is_empty();
        if (is_full_auto && has_fillers)
            || contains_any(&lower, &["filler", "um", "uh", "stutter", "hesitation"])
        {
            actions.push(AgentAction::RemoveFillerWords);
        }

        // 3. Highlight / Rough-Cut assembly
        if contains_any(
            &lower,
            &[
                "highlight",
                "rough cut",
                "rough-cut",
                "best moment",
                "best part",
                "summarize",
                "recap",
            ],
        ) {
            let target_s = extract_seconds_hint(&lower)
                .unwrap_or(30.0)
                .clamp(3.0, 600.0);
            actions.push(AgentAction::KeepHighlights {
                target_duration_s: target_s,
            });
        }

        // 4. Vertical / Square Auto-Reframe
        if is_reel_workflow
            || contains_any(
                &lower,
                &[
                    "9:16", "vertical", "tiktok", "reel", "reels", "shorts", "portrait",
                ],
            )
        {
            actions.push(AgentAction::ApplyAutoReframe {
                target_width: 1080,
                target_height: 1920,
            });
        } else if contains_any(&lower, &["1:1", "square", "instagram feed"]) {
            actions.push(AgentAction::ApplyAutoReframe {
                target_width: 1080,
                target_height: 1080,
            });
        } else if contains_any(&lower, &["16:9", "landscape", "youtube", "widescreen"])
            && contains_any(&lower, &["reframe", "crop", "convert", "format"])
        {
            actions.push(AgentAction::ApplyAutoReframe {
                target_width: 1920,
                target_height: 1080,
            });
        } else if contains_any(&lower, &["reframe", "track subject", "center speaker"]) {
            actions.push(AgentAction::ApplyAutoReframe {
                target_width: 1080,
                target_height: 1920,
            });
        }

        // 5. Captions / Subtitles
        if is_full_auto
            || contains_any(
                &lower,
                &[
                    "caption",
                    "subtitle",
                    "transcribe",
                    "srt",
                    "lyrics",
                    "text overlay",
                ],
            )
        {
            let style = if contains_any(&lower, &["cinema", "film", "clean", "minimal"]) {
                if lower.contains("minimal") {
                    CaptionPresetStyle::Minimal
                } else {
                    CaptionPresetStyle::CinemaClean
                }
            } else if contains_any(
                &lower,
                &["bold", "viral", "hormozi", "tiktok", "reel", "short"],
            ) {
                CaptionPresetStyle::ViralBold
            } else {
                cfg.default_caption_style
            };
            actions.push(AgentAction::GenerateCaptions { style });
        }

        // 6. Stabilization (either explicitly requested OR recommended by visual shake detector during auto-edit)
        if contains_any(
            &lower,
            &["stabiliz", "deshake", "shaky", "steady", "gimbal"],
        ) || (is_full_auto && analysis.map(|a| a.needs_stabilization).unwrap_or(true))
        {
            actions.push(AgentAction::ApplyStabilization {
                strength: 0.78,
                max_crop: 0.12,
            });
        }

        // 7. Virtual Green Screen / Background Blur
        if contains_any(
            &lower,
            &[
                "green screen",
                "background blur",
                "blur background",
                "remove background",
                "cutout",
                "bokeh",
            ],
        ) {
            let bg_mode = if lower.contains("remove") || lower.contains("transparent") {
                0
            } else {
                2 // Bokeh blur mode
            };
            actions.push(AgentAction::ApplyVirtualGreenScreen {
                bg_mode,
                blur_radius: 14.0,
            });
        }

        // 8. Audio Normalize & Spectral Denoise
        if is_full_auto
            || contains_any(
                &lower,
                &[
                    "audio",
                    "denoise",
                    "noise",
                    "hum",
                    "normalize",
                    "loud",
                    "voice",
                    "clean sound",
                    "mix",
                ],
            )
        {
            let denoise = is_full_auto
                || contains_any(&lower, &["denoise", "noise", "hum", "clean", "voice"])
                || analysis.map(|a| a.audio.needs_denoise).unwrap_or(true);
            actions.push(AgentAction::AutoNormalizeAudio {
                target_dbfs: -14.0,
                enable_denoise: denoise,
            });
        }

        // 9. Auto Color Grading from real frame histogram stats
        if is_full_auto
            || contains_any(
                &lower,
                &[
                    "color",
                    "grade",
                    "exposure",
                    "bright",
                    "contrast",
                    "cinematic",
                    "warm",
                    "cool",
                    "white balance",
                ],
            )
        {
            let (exposure, contrast, saturation, temperature) =
                if let Some(color) = analysis.and_then(|a| a.color.as_ref()) {
                    (
                        color.recommended_exposure,
                        color.recommended_contrast,
                        color.recommended_saturation,
                        color.recommended_temperature,
                    )
                } else if lower.contains("cinematic") {
                    (0.02, 0.14, 1.08, -0.04)
                } else {
                    (0.05, 0.10, 1.06, 0.0)
                };
            actions.push(AgentAction::AutoColorBalance {
                exposure,
                contrast,
                saturation,
                temperature,
            });
        }

        // 10. Beat Sync Cuts
        if contains_any(&lower, &["beat", "music sync", "rhythm", "tempo"]) {
            actions.push(AgentAction::SyncCutsToBeats);
        }

        // 11. Speed modification
        if contains_any(
            &lower,
            &[
                "speed",
                "faster",
                "slower",
                "timelapse",
                "slow motion",
                "slow-mo",
            ],
        ) {
            let speed = extract_speed_hint(&lower).unwrap_or_else(|| {
                if contains_any(&lower, &["slow", "0.5"]) {
                    0.5
                } else {
                    1.5
                }
            });
            actions.push(AgentAction::SetClipSpeed { speed });
        }

        // 12. Explicit split timestamp
        if contains_any(&lower, &["split at", "cut at"])
            && let Some(secs) = extract_seconds_hint(&lower)
        {
            actions.push(AgentAction::SplitAtTimestamp {
                timestamp_us: (secs * 1_000_000.0).round() as DurationUs,
            });
        }

        // 13. Fallback helpful smart rough polish if prompt was open-ended
        if actions.is_empty() {
            actions.push(AgentAction::TrimSilenceGaps {
                threshold_dbfs: cfg.silence_threshold_dbfs,
                min_gap_ms: cfg.min_silence_ms,
            });
            actions.push(AgentAction::AutoNormalizeAudio {
                target_dbfs: -14.0,
                enable_denoise: true,
            });
            actions.push(AgentAction::AutoColorBalance {
                exposure: 0.04,
                contrast: 0.10,
                saturation: 1.06,
                temperature: 0.0,
            });
            actions.push(AgentAction::GenerateCaptions {
                style: cfg.default_caption_style,
            });
        }

        let summary = if prompt.trim().is_empty() {
            format!("Offline Auto-Edit Plan ({} steps)", actions.len())
        } else {
            format!("{} ({} automated steps)", prompt.trim(), actions.len())
        };

        AgentEditPlan {
            summary,
            provider_used: AiBackend::OfflineBuiltIn.display_name(),
            used_offline_fallback: fallback_reason.is_some(),
            fallback_reason,
            actions,
        }
    }
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

fn extract_seconds_hint(text: &str) -> Option<f32> {
    for token in text.split_whitespace() {
        let clean =
            token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != ':');
        if let Some(num) = clean
            .strip_suffix("sec")
            .or_else(|| clean.strip_suffix('s'))
            && let Ok(val) = num.parse::<f32>()
        {
            return Some(val);
        }
        if let Some(num) = clean.strip_suffix('m')
            && let Ok(val) = num.parse::<f32>()
        {
            return Some(val * 60.0);
        }
        if let Some((m, s)) = clean.split_once(':')
            && let (Ok(mv), Ok(sv)) = (m.parse::<f32>(), s.parse::<f32>())
        {
            return Some(mv * 60.0 + sv);
        }
    }
    None
}

fn extract_speed_hint(text: &str) -> Option<f64> {
    for token in text.split_whitespace() {
        let clean = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.');
        if let Some(num) = clean.strip_suffix('x')
            && let Ok(val) = num.parse::<f64>()
        {
            return Some(val.clamp(0.25, 4.0));
        }
    }
    None
}
