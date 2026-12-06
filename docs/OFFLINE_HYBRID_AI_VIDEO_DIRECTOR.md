# Reddart Offline & Hybrid AI Video Director (`rd-agent` + `rd-ml`)

**"An AI that can edit your videos is no longer future — it is present."**

Reddart ships an autonomous, timeline-native AI Video Director engineered in Rust to run **100% offline with zero mandatory cloud dependencies**, while optionally allowing creators to connect their own local Ollama models or external API keys (Google Gemini, OpenAI / OpenAI-compatible endpoints, or Anthropic Claude) with instant automatic offline fallback.

---

## 1. Architecture Overview

| Layer | Crate / Module | Responsibility |
| :--- | :--- | :--- |
| **Multimodal Media Intelligence** | `rd-ml::analyzer` (`MediaAnalyzer`) | Offline extraction of RMS silence gaps, speech regions, scene cuts, audio beat/transient onsets, camera shake telemetry (Shi-Tomasi + Lucas-Kanade + RANSAC), frame exposure/white-balance color diagnostics, and multi-signal highlight scoring. |
| **Local Speech & Subtitles** | `rd-ml::whisper` (`WhisperEngine`) & `rd-ml::models` (`ModelManager`) | Zero-cloud GGML Whisper discovery in `~/.reddart/models/`, FFmpeg native `whisper` filter decoding, standalone `whisper-cli` JSON decoding, energy-VAD segmentation fallback, and `FillerWordDetector`. |
| **Autonomous Planner & LLM Router** | `rd-agent::provider` & `rd-agent::planner` | Unified `LlmClient` routing across `OfflineBuiltIn`, `LocalOllama`, `GoogleGemini`, `OpenAiCompatible`, and `AnthropicClaude`, plus structured JSON `AgentEditPlan` synthesis and transparent offline fallback. |
| **Verified Timeline Execution** | `rd-agent::executor` (`AgentExecutor`) | Validates and compiles multi-step AI actions (`RippleCutRanges`, `InsertHighlightReel`, `ApplyColorGrade`, `ApplyStabilizer`, `NormalizeAudio`, `ApplySmartReframe`, `GenerateCaptions`, `TrimDeadAir`, `DeleteTranscriptSegments`) into a single reversible WAL-journaled `Command::Compound`. |
| **Desktop Studio UI** | `platforms/windows/src/ai_panel.rs` & `app.rs` | Non-blocking background workers, natural-language prompt bar, one-click studio actions, Transcript-Based Cutting checkboxes, visual AI Action Plan preview, single-click `Ctrl+Z` compound undo, and Provider / Local Model settings. |

---

## 2. 100% Offline Mode vs. Optional User API Key (BYOK)

Reddart guarantees **every AI capability works 100% offline** out of the box:

1. **Offline Built-in Director (`AiBackend::OfflineBuiltIn` — Default):**
   - Zero internet access, zero API key, zero telemetry.
   - Deterministic multimodal planner interprets natural-language creator instructions (e.g., *"Auto edit: cut pauses, stabilize, clean audio, color balance, add captions"*, *"Create a 30s highlight reel synced to beats"*, *"Reframe 9:16 vertical for Shorts"*) using real timeline clip metrics and `MediaAnalysisReport` telemetry.
2. **Local Ollama (`AiBackend::LocalOllama`):**
   - Connects to `http://127.0.0.1:11434` (configurable) using your own local open-weight models (`qwen2.5`, `llama3.2`, etc.) completely privately on your machine.
3. **Optional User API Keys (BYOK):**
   - **Google Gemini** (`generativelanguage.googleapis.com` / `GEMINI_API_KEY`)
   - **OpenAI / OpenAI-Compatible** (`api.openai.com/v1`, OpenRouter, vLLM, LM Studio / `OPENAI_API_KEY`)
   - **Anthropic Claude** (`api.anthropic.com/v1/messages` / `ANTHROPIC_API_KEY`)
   - If an external provider is unreachable, rate-limited, or returns invalid output, `AiDirectorPlanner` automatically falls back to the Offline Built-in Director without blocking the editor.

---

## 3. Safety & Determinism Guarantees

- **Right-to-Left Ripple Cutting:** Multi-range cuts (`cut_silences`, `cut_filler_words`, `delete_transcript_segments`) execute strictly in descending timeline order so downstream cut coordinates never drift mid-batch.
- **Clone-and-Verify Simulation:** `AgentExecutor::build_compound_command` dry-runs every generated command on a cloned `Project` before mutating the user's open project.
- **Single `Ctrl+Z` Undo & WAL Durability:** Every AI edit batch executes as a single atomic `Command::Compound` persisted via CRC32 Write-Ahead Logging (`ProjectJournal`).

