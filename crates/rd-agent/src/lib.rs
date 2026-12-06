//! # rd-agent: Hybrid AI Video Editing Director
//!
//! Translates natural-language editing intent + multimodal audio/visual media intelligence
//! into reversible `rd_core::Command::Compound` edits.
//!
//! Architecture:
//! - **100% Offline Built-in Mode:** Full NLU director + local Whisper + multimodal analyzer.
//! - **100% Offline Local LLM Mode:** Connects to local Ollama (`127.0.0.1:11434`) if installed.
//! - **Optional User API Key Mode:** Bring your own OpenAI, Gemini, or Anthropic key for
//!   custom cloud LLM planning, with automatic offline fallback.

pub mod executor;
pub mod planner;
pub mod provider;

pub use executor::{AgentExecutor, ExecutionSummary};
pub use planner::{AgentAction, AgentEditPlan, AiDirectorPlanner, LlmPlanResponse};
pub use provider::{AiBackend, AiProviderConfig, CaptionPresetStyle, LlmClient};
