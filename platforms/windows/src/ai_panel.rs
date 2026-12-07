//! Reddart AI Director Panel — 100% Offline Autonomous Editing + Optional User API Key Support.
//!
//! Surfaces:
//! - Multimodal offline timeline analyzer (silences, speech regions, scene cuts, beats, shake, color).
//! - Natural-language AI prompt box & quick studio action buttons.
//! - Human-in-the-loop plan diff preview with single-step `Ctrl+Z` compound undo.
//! - Transcript-based video cutting (select lines -> ripple-cut timeline).
//! - Model & API Key manager (Offline Built-in, Local Ollama, Gemini, OpenAI, Anthropic).

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use rd_agent::{
    AgentEditPlan, AgentExecutor, AiBackend, AiDirectorPlanner, AiProviderConfig, LlmClient,
};
use rd_core::ClipKind;
use rd_ml::{
    AnalyzerConfig, CaptionSegment, MediaAnalysisReport, MediaAnalyzer, ModelManager,
    OfflineBackendStatus, WhisperConfig, WhisperEngine,
};

/// Result payload emitted by background AI worker threads.
pub enum AiWorkerMessage {
    AnalysisReady {
        report: Option<MediaAnalysisReport>,
        transcript: Vec<CaptionSegment>,
        note: String,
    },
    PlanReady(Result<AgentEditPlan, String>),
    ConnectionTested(Result<String, String>),
    ModelDownloaded(Result<PathBuf, String>),
}

/// Persistent UI state for the Reddart AI Director panel.
pub struct AiStudioState {
    pub prompt_input: String,
    pub provider_config: AiProviderConfig,
    pub backend_kind_idx: usize,
    pub ollama_endpoint: String,
    pub ollama_model: String,
    pub openai_base_url: String,
    pub openai_key: String,
    pub openai_model: String,
    pub gemini_key: String,
    pub gemini_model: String,
    pub claude_key: String,
    pub claude_model: String,
    pub show_settings: bool,
    pub last_analysis: Option<MediaAnalysisReport>,
    pub transcript: Vec<CaptionSegment>,
    pub selected_segments: Vec<bool>,
    pub pending_plan: Option<AgentEditPlan>,
    pub status_note: String,
    pub busy: bool,
    pub backend_status: OfflineBackendStatus,
    pub worker_rx: Option<Receiver<AiWorkerMessage>>,
}

impl Default for AiStudioState {
    fn default() -> Self {
        let cfg = AiProviderConfig::load_default();
        let mut ollama_endpoint = "http://127.0.0.1:11434".to_string();
        let mut ollama_model = "qwen2.5:7b".to_string();
        let mut openai_base_url = "https://api.openai.com/v1".to_string();
        let mut openai_key = String::new();
        let mut openai_model = "gpt-4o-mini".to_string();
        let mut gemini_key = String::new();
        let mut gemini_model = "gemini-2.5-flash".to_string();
        let mut claude_key = String::new();
        let mut claude_model = "claude-3-5-sonnet-latest".to_string();

        let backend_kind_idx = match &cfg.active_backend {
            AiBackend::OfflineBuiltIn => 0,
            AiBackend::BuiltInLocalLlm { .. } => 1,
            AiBackend::LocalOllama { endpoint, model } => {
                ollama_endpoint = endpoint.clone();
                ollama_model = model.clone();
                2
            }
            AiBackend::GoogleGemini { api_key, model } => {
                gemini_key = api_key.clone();
                gemini_model = model.clone();
                3
            }
            AiBackend::OpenAiCompatible {
                base_url,
                api_key,
                model,
            } => {
                openai_base_url = base_url.clone();
                openai_key = api_key.clone();
                openai_model = model.clone();
                4
            }
            AiBackend::AnthropicClaude { api_key, model } => {
                claude_key = api_key.clone();
                claude_model = model.clone();
                5
            }
        };

        let backend_status = OfflineBackendStatus {
            models_dir: ModelManager::models_dir(),
            installed_whisper_models: ModelManager::discover_whisper_models(),
            installed_candle_whisper_dirs: ModelManager::discover_candle_whisper_dirs(),
            installed_onnx_models: ModelManager::discover_onnx_models(),
            installed_gguf_models: ModelManager::discover_gguf_models(),
            embedded_onnx_cnn_ready: true,
            ffmpeg_whisper_supported: false,
            whisper_cli_available: false,
            ollama_endpoint: None,
        };

        Self {
            prompt_input:
                "Auto edit: cut pauses, stabilize, clean audio, color balance, add captions".into(),
            provider_config: cfg,
            backend_kind_idx,
            ollama_endpoint,
            ollama_model,
            openai_base_url,
            openai_key,
            openai_model,
            gemini_key,
            gemini_model,
            claude_key,
            claude_model,
            show_settings: false,
            last_analysis: None,
            transcript: Vec::new(),
            selected_segments: Vec::new(),
            pending_plan: None,
            status_note: "100% Offline Built-in AI Director ready. Zero internet required.".into(),
            busy: false,
            backend_status,
            worker_rx: None,
        }
    }
}

impl AiStudioState {
    /// Sync UI dropdown/fields back into `self.provider_config`.
    pub fn sync_provider_config(&mut self) {
        self.provider_config.active_backend = match self.backend_kind_idx {
            1 => AiBackend::BuiltInLocalLlm {
                model_path: String::new(),
            },
            2 => AiBackend::LocalOllama {
                endpoint: self.ollama_endpoint.clone(),
                model: self.ollama_model.clone(),
            },
            3 => AiBackend::GoogleGemini {
                api_key: self.gemini_key.clone(),
                model: self.gemini_model.clone(),
            },
            4 => AiBackend::OpenAiCompatible {
                base_url: self.openai_base_url.clone(),
                api_key: self.openai_key.clone(),
                model: self.openai_model.clone(),
            },
            5 => AiBackend::AnthropicClaude {
                api_key: self.claude_key.clone(),
                model: self.claude_model.clone(),
            },
            _ => AiBackend::OfflineBuiltIn,
        };
    }

    /// Poll background worker thread messages without blocking UI frame loop.
    pub fn poll_worker(&mut self) {
        let mut finished = false;
        if let Some(ref rx) = self.worker_rx {
            while let Ok(msg) = rx.try_recv() {
                finished = true;
                self.busy = false;
                match msg {
                    AiWorkerMessage::AnalysisReady {
                        report,
                        transcript,
                        note,
                    } => {
                        self.last_analysis = report;
                        self.selected_segments = vec![false; transcript.len()];
                        self.transcript = transcript;
                        self.status_note = note;
                    }
                    AiWorkerMessage::PlanReady(Ok(plan)) => {
                        self.status_note = format!(
                            "Plan ready via {}: {} action(s)",
                            plan.provider_used,
                            plan.actions.len()
                        );
                        self.pending_plan = Some(plan);
                    }
                    AiWorkerMessage::PlanReady(Err(err)) => {
                        self.status_note = format!("AI planning error: {}", err);
                    }
                    AiWorkerMessage::ConnectionTested(Ok(msg)) => {
                        self.status_note = msg;
                    }
                    AiWorkerMessage::ConnectionTested(Err(err)) => {
                        self.status_note = format!("Connection test failed: {}", err);
                    }
                    AiWorkerMessage::ModelDownloaded(Ok(path)) => {
                        self.backend_status.installed_whisper_models =
                            ModelManager::discover_whisper_models();
                        self.status_note = format!("Downloaded offline model: {}", path.display());
                    }
                    AiWorkerMessage::ModelDownloaded(Err(err)) => {
                        self.status_note = format!("Model download failed: {}", err);
                    }
                }
            }
        }
        if finished {
            self.worker_rx = None;
        }
    }

    /// Find the primary video or audio source file on the timeline for offline media intelligence.
    fn primary_source_path(project: &rd_core::Project) -> Option<PathBuf> {
        for track in project.timeline.tracks() {
            for clip in track.clips() {
                let raw = match &clip.kind {
                    ClipKind::Video(v) => Some(v.source_path.as_str()),
                    ClipKind::Audio(a) => Some(a.source_path.as_str()),
                    _ => None,
                };
                if let Some(p) = raw {
                    if let Some(resolved) = rd_export::resolve_media_path(p) {
                        return Some(resolved);
                    }
                    let direct = PathBuf::from(p);
                    if direct.exists() {
                        return Some(direct);
                    }
                }
            }
        }
        None
    }

    /// Launch non-blocking offline multimodal media + Whisper analysis in a background thread.
    pub fn start_analysis(&mut self, project: &rd_core::Project) {
        let source = Self::primary_source_path(project);
        let fallback_duration = project.timeline.duration_us();
        self.busy = true;
        self.status_note =
            "Analyzing video scenes, audio silences, beats & speech locally...".into();

        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);

        std::thread::spawn(move || {
            if let Some(path) = source {
                let report =
                    MediaAnalyzer::analyze_media_file(&path, &AnalyzerConfig::default()).ok();
                let engine = WhisperEngine::with_auto_discovered_model(WhisperConfig::default());
                let transcript = engine.transcribe_media_file(&path).unwrap_or_default();
                let note = if let Some(ref r) = report {
                    format!(
                        "Offline scan complete: {} speech, {} silence gaps, {} scene cuts, {} beats",
                        r.speech_regions.len(),
                        r.silence_gaps.len(),
                        r.scene_cuts.len(),
                        r.beat_timestamps_us.len()
                    )
                } else {
                    "Media file analyzed with timeline heuristic fallback.".into()
                };
                let _ = tx.send(AiWorkerMessage::AnalysisReady {
                    report,
                    transcript,
                    note,
                });
            } else {
                // Build synthetic timeline analysis if timeline has generated/empty media paths
                let segs = if fallback_duration > 0 {
                    vec![CaptionSegment {
                        text: "Timeline Dialogue Segment".into(),
                        start_us: 0,
                        end_us: fallback_duration.min(3_000_000),
                        words: Vec::new(),
                    }]
                } else {
                    Vec::new()
                };
                let _ = tx.send(AiWorkerMessage::AnalysisReady {
                    report: None,
                    transcript: segs,
                    note: "No disk video file on timeline yet; ready for direct timeline commands."
                        .into(),
                });
            }
        });
    }

    /// Generate an AI editing plan for `prompt` using active offline or user-API-key backend.
    pub fn start_plan(&mut self, prompt: String, project: &rd_core::Project) {
        self.sync_provider_config();
        let cfg = self.provider_config.clone();
        let proj_clone = project.clone();
        let analysis = self.last_analysis.clone();
        let transcript = self.transcript.clone();

        self.busy = true;
        self.status_note = format!("Planning via {}...", cfg.active_backend.display_name());

        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);

        std::thread::spawn(move || {
            let res =
                AiDirectorPlanner::plan(&prompt, &proj_clone, analysis.as_ref(), &transcript, &cfg)
                    .map_err(|e| e.to_string());
            let _ = tx.send(AiWorkerMessage::PlanReady(res));
        });
    }

    /// Execute the active `AgentEditPlan` synchronously as one undoable `Command::Compound`
    /// and return `(command, summary_label)` to the editor.
    pub fn take_ready_command(
        &mut self,
        project: &rd_core::Project,
    ) -> Option<(rd_core::Command, String)> {
        let plan = self.pending_plan.take()?;
        match AgentExecutor::build_compound_command(
            &plan,
            project,
            self.last_analysis.as_ref(),
            &self.transcript,
        ) {
            Ok((cmd, summary)) => {
                self.status_note = format!(
                    "Applied {} ({} atomic edits, -{:.1}s trimmed, +{} captions). Ctrl+Z undoes all.",
                    summary.label,
                    summary.total_atomic_commands,
                    summary.time_removed_us as f64 / 1_000_000.0,
                    summary.captions_added
                );
                Some((cmd, summary.label))
            }
            Err(e) => {
                self.status_note = format!("Failed to compile AI edit plan: {}", e);
                None
            }
        }
    }
}

/// Render the AI Director workspace panel inside Reddart Desktop.
pub fn render_ai_director_panel(
    ui: &mut egui::Ui,
    ai: &mut AiStudioState,
    project: &mut rd_core::Project,
    history: &mut rd_core::CommandHistory,
    journal: &mut Option<rd_core::ProjectJournal>,
    trigger_update: &mut bool,
    status_message: &mut Option<(String, std::time::Instant)>,
) {
    ai.poll_worker();

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("AI VIDEO DIRECTOR")
                .strong()
                .size(12.0)
                .color(egui::Color32::from_rgb(56, 189, 248)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let badge_txt = if ai.provider_config.active_backend.is_offline() {
                "100% OFFLINE"
            } else {
                "API + OFFLINE"
            };
            let badge_col = if ai.provider_config.active_backend.is_offline() {
                egui::Color32::from_rgb(16, 185, 129)
            } else {
                egui::Color32::from_rgb(59, 130, 246)
            };
            ui.label(
                egui::RichText::new(badge_txt)
                    .strong()
                    .size(10.0)
                    .color(badge_col),
            );
        });
    });

    ui.separator();

    egui::ScrollArea::vertical().show(ui, |ui| {
        // 1. Model & User API Key Settings
        ui.horizontal(|ui| {
            if ui
                .selectable_label(ai.show_settings, "⚙ Model & API Key Settings")
                .clicked()
            {
                ai.show_settings = !ai.show_settings;
                if ai.show_settings {
                    ai.backend_status = ModelManager::probe_backend_status();
                }
            }
        });

        if ai.show_settings {
            ui.group(|ui| {
                let backend_labels = [
                    "Offline Built-in Director (Zero Internet)",
                    "Offline Local Ollama (localhost)",
                    "User API Key · Google Gemini",
                    "User API Key · OpenAI / Compatible",
                    "User API Key · Anthropic Claude",
                ];
                ui.label("Reasoning Model Backend:");
                egui::ComboBox::from_id_salt("ai_backend_combo")
                    .selected_text(backend_labels[ai.backend_kind_idx])
                    .show_ui(ui, |ui| {
                        for (i, lbl) in backend_labels.iter().enumerate() {
                            ui.selectable_value(&mut ai.backend_kind_idx, i, *lbl);
                        }
                    });

                match ai.backend_kind_idx {
                    1 => {
                        ui.label("Ollama Endpoint:");
                        ui.text_edit_singleline(&mut ai.ollama_endpoint);
                        ui.label("Model Name:");
                        ui.text_edit_singleline(&mut ai.ollama_model);
                    }
                    2 => {
                        ui.label("Gemini API Key (stored locally):");
                        ui.add(egui::TextEdit::singleline(&mut ai.gemini_key).password(true));
                        ui.label("Model:");
                        ui.text_edit_singleline(&mut ai.gemini_model);
                    }
                    3 => {
                        ui.label("API Base URL:");
                        ui.text_edit_singleline(&mut ai.openai_base_url);
                        ui.label("API Key (stored locally):");
                        ui.add(egui::TextEdit::singleline(&mut ai.openai_key).password(true));
                        ui.label("Model:");
                        ui.text_edit_singleline(&mut ai.openai_model);
                    }
                    4 => {
                        ui.label("Anthropic API Key (stored locally):");
                        ui.add(egui::TextEdit::singleline(&mut ai.claude_key).password(true));
                        ui.label("Model:");
                        ui.text_edit_singleline(&mut ai.claude_model);
                    }
                    _ => {
                        ui.label(
                            egui::RichText::new("Runs 100% locally with zero API keys or internet.")
                                .size(10.5)
                                .color(egui::Color32::from_rgb(148, 163, 184)),
                        );
                    }
                }

                ui.checkbox(
                    &mut ai.provider_config.fallback_to_offline_on_error,
                    "Auto-fallback to Offline Director if external model fails",
                );

                ui.horizontal(|ui| {
                    if ui.small_button("Save Settings").clicked() {
                        ai.sync_provider_config();
                        match ai.provider_config.save_default() {
                            Ok(()) => ai.status_note = "Saved AI config locally.".into(),
                            Err(e) => ai.status_note = format!("Save failed: {}", e),
                        }
                    }
                    if ui.small_button("Test Backend").clicked() && !ai.busy {
                        ai.sync_provider_config();
                        let cfg = ai.provider_config.clone();
                        ai.busy = true;
                        let (tx, rx) = mpsc::channel();
                        ai.worker_rx = Some(rx);
                        std::thread::spawn(move || {
                            let res =
                                LlmClient::test_connection(&cfg).map_err(|e| e.to_string());
                            let _ = tx.send(AiWorkerMessage::ConnectionTested(res));
                        });
                    }
                });

                ui.separator();
                ui.label(
                    egui::RichText::new("OFFLINE WHISPER NEURAL SPEECH MODELS")
                        .strong()
                        .size(10.5),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Cached Models: {} | FFmpeg Whisper: {}",
                        ai.backend_status.installed_whisper_models.len(),
                        if ai.backend_status.ffmpeg_whisper_supported {
                            "Ready"
                        } else {
                            "VAD Fallback"
                        }
                    ))
                    .size(10.0),
                );
                if ui.small_button("Download Whisper Tiny EN (32 MB)").clicked() && !ai.busy {
                    if let Some(spec) = ModelManager::whisper_catalog().into_iter().next() {
                        ai.busy = true;
                        ai.status_note = "Downloading Whisper Tiny EN into ~/.reddart/models...".into();
                        let (tx, rx) = mpsc::channel();
                        ai.worker_rx = Some(rx);
                        std::thread::spawn(move || {
                            let res = ModelManager::download_model_to_cache(&spec)
                                .map_err(|e| e.to_string());
                            let _ = tx.send(AiWorkerMessage::ModelDownloaded(res));
                        });
                    }
                }
            });
            ui.add_space(6.0);
        }

        // 2. Step 1: Analyze Timeline Offline
        ui.group(|ui| {
            ui.label(egui::RichText::new("1. MULTIMODAL TIMELINE SCAN").strong().size(11.0));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !ai.busy,
                        egui::Button::new("🔍 Scan Audio, Scenes & Speech"),
                    )
                    .clicked()
                {
                    ai.start_analysis(project);
                }
            });

            if let Some(ref rep) = ai.last_analysis {
                ui.label(
                    egui::RichText::new(format!(
                        "Speech: {} | Silences: {} | Cuts: {} | Beats: {}",
                        rep.speech_regions.len(),
                        rep.silence_gaps.len(),
                        rep.scene_cuts.len(),
                        rep.beat_timestamps_us.len()
                    ))
                    .monospace()
                    .size(10.0)
                    .color(egui::Color32::from_rgb(52, 211, 153)),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Audio RMS: {:.1} dBFS (Gain {:.2}x) | Shake: {:.1}{}",
                        rep.audio.rms_dbfs,
                        rep.audio.recommended_gain,
                        rep.shake_score,
                        if rep.needs_stabilization { " [Shaky]" } else { " [Steady]" }
                    ))
                    .size(10.0),
                );
            }
        });

        ui.add_space(6.0);

        // 3. Step 2: Natural Language AI Director Prompt & Quick Actions
        ui.group(|ui| {
            ui.label(egui::RichText::new("2. AI PROMPT DIRECTOR").strong().size(11.0));
            ui.add(
                egui::TextEdit::multiline(&mut ai.prompt_input)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );

            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!ai.busy, egui::Button::new("✨ Plan AI Edit"))
                    .clicked()
                {
                    ai.start_plan(ai.prompt_input.clone(), project);
                }
                if ui
                    .add_enabled(!ai.busy, egui::Button::new("⚡ Auto-Edit All"))
                    .clicked()
                {
                    ai.start_plan(
                        "Auto edit everything: cut silences, stabilize, denoise and normalize audio, auto color grade, add bold captions".into(),
                        project,
                    );
                }
            });

            ui.add_space(4.0);
            ui.label(egui::RichText::new("1-Click Studio AI Actions:").size(10.5));
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("✂ Cut Silences").clicked() && !ai.busy {
                    ai.start_plan("Remove silences and dead air pauses".into(), project);
                }
                if ui.small_button("💬 Viral Captions").clicked() && !ai.busy {
                    ai.start_plan("Generate bold viral captions".into(), project);
                }
                if ui.small_button("📱 9:16 Reels").clicked() && !ai.busy {
                    ai.start_plan("Reframe 9:16 vertical for Reels with bold captions".into(), project);
                }
                if ui.small_button("🎙 Fix Audio").clicked() && !ai.busy {
                    ai.start_plan("Denoise and normalize voice audio".into(), project);
                }
                if ui.small_button("🎥 Stabilize + Color").clicked() && !ai.busy {
                    ai.start_plan("Stabilize shaky clips and auto color balance".into(), project);
                }
                if ui.small_button("🎵 Beat-Sync Cuts").clicked() && !ai.busy {
                    ai.start_plan("Sync cuts to music beats".into(), project);
                }
                if ui.small_button("🎬 30s Highlight").clicked() && !ai.busy {
                    ai.start_plan("Create a 30s highlight rough cut".into(), project);
                }
            });
        });

        // 4. Plan Preview & Reversible Execution
        if let Some(ref plan) = ai.pending_plan {
            ui.add_space(6.0);
            let mut apply_now = false;
            let mut discard = false;
            ui.group(|ui| {
                ui.label(
                    egui::RichText::new(format!("PROPOSED PLAN ({})", plan.provider_used))
                        .strong()
                        .size(11.0)
                        .color(egui::Color32::from_rgb(250, 204, 21)),
                );
                if let Some(ref reason) = plan.fallback_reason {
                    ui.label(
                        egui::RichText::new(format!("Note: {}", reason))
                            .size(10.0)
                            .color(egui::Color32::from_rgb(251, 146, 60)),
                    );
                }
                for (idx, desc) in plan.step_descriptions().iter().enumerate() {
                    ui.label(egui::RichText::new(format!("{}. {}", idx + 1, desc)).size(10.5));
                }
                ui.horizontal(|ui| {
                    if ui.button("✅ Apply to Timeline (Ctrl+Z Undo)").clicked() {
                        apply_now = true;
                    }
                    if ui.small_button("Discard").clicked() {
                        discard = true;
                    }
                });
            });

            if apply_now && let Some((cmd, label)) = ai.take_ready_command(project) {
                let res = if let Some(j) = journal {
                    history.execute_with_journal(cmd, project, j)
                } else {
                    history.execute(cmd, project)
                };
                match res {
                    Ok(()) => {
                        *trigger_update = true;
                        *status_message = Some((label, std::time::Instant::now()));
                    }
                    Err(e) => {
                        ai.status_note = format!("Execution failed: {}", e);
                    }
                }
            } else if discard {
                ai.pending_plan = None;
            }
        }

        // 5. Transcript Text-Based Timeline Cutter
        if !ai.transcript.is_empty() {
            ui.add_space(6.0);
            ui.group(|ui| {
                ui.label(
                    egui::RichText::new("3. TRANSCRIPT TEXT EDITOR")
                        .strong()
                        .size(11.0),
                );
                for (i, seg) in ai.transcript.iter().enumerate() {
                    if i < ai.selected_segments.len() {
                        ui.checkbox(
                            &mut ai.selected_segments[i],
                            format!("[{:.2}s] {}", seg.start_us as f64 / 1e6, seg.text),
                        );
                    }
                }
                if ui.small_button("✂ Cut Checked Lines from Timeline").clicked() {
                    let ranges: Vec<(i64, i64)> = ai
                        .transcript
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| ai.selected_segments.get(*i).copied().unwrap_or(false))
                        .map(|(_, s)| (s.start_us, s.end_us))
                        .collect();
                    if !ranges.is_empty() {
                        let cmd =
                            AgentExecutor::build_delete_transcript_ranges_command(project, &ranges);
                        let res = if let Some(j) = journal {
                            history.execute_with_journal(cmd, project, j)
                        } else {
                            history.execute(cmd, project)
                        };
                        if res.is_ok() {
                            *trigger_update = true;
                            ai.status_note = format!(
                                "Cut {} transcript segment(s) cleanly (Ctrl+Z to undo).",
                                ranges.len()
                            );
                        }
                    }
                }
            });
        }

        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(&ai.status_note)
                .size(10.5)
                .color(egui::Color32::from_rgb(148, 163, 184)),
        );
    });
}
