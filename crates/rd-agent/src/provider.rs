//! AI Model Provider Configuration & Optional User API Key / Local LLM Client.
//!
//! Guarantees 100% offline editing via `AiBackend::OfflineBuiltIn` and `AiBackend::LocalOllama`,
//! while also allowing users to plug in their own API key (`OpenAI`, `GoogleGemini`,
//! `AnthropicClaude`, or custom OpenAI-compatible endpoints) for alternative model planning.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::secrets::{seal_api_key, unseal_api_key};

/// Supported AI reasoning/planning backends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AiBackend {
    /// 100% offline deterministic + multimodal NLU director (works with zero internet or keys).
    #[default]
    OfflineBuiltIn,
    /// 100% offline in-process quantized GGUF neural LLM via HuggingFace `candle`
    /// (`model_path` empty = auto-discover best installed GGUF in `~/.reddart/models`).
    BuiltInLocalLlm { model_path: String },
    /// 100% offline local LLM via Ollama (`http://127.0.0.1:11434`, e.g. `qwen2.5:7b` or `llama3.2`).
    LocalOllama { endpoint: String, model: String },
    /// Optional user-provided API key for OpenAI or compatible APIs (Groq, OpenRouter, Together, LM Studio).
    OpenAiCompatible {
        base_url: String,
        api_key: String,
        model: String,
    },
    /// Optional user-provided API key for Google Gemini (`generativelanguage.googleapis.com`).
    GoogleGemini { api_key: String, model: String },
    /// Optional user-provided API key for Anthropic Claude (`api.anthropic.com`).
    AnthropicClaude { api_key: String, model: String },
}

impl AiBackend {
    /// Human-readable label shown in the Studio UI.
    pub fn display_name(&self) -> String {
        match self {
            Self::OfflineBuiltIn => "100% Offline Built-in AI Director".into(),
            Self::BuiltInLocalLlm { model_path } => {
                if model_path.trim().is_empty() {
                    "100% Offline Built-in GGUF Brain (Auto)".into()
                } else {
                    format!("100% Offline Built-in GGUF ({})", model_path)
                }
            }
            Self::LocalOllama { model, .. } => format!("Offline Local Ollama ({})", model),
            Self::OpenAiCompatible { model, .. } => format!("API Key · OpenAI ({})", model),
            Self::GoogleGemini { model, .. } => format!("API Key · Gemini ({})", model),
            Self::AnthropicClaude { model, .. } => format!("API Key · Claude ({})", model),
        }
    }

    /// Returns true if this backend executes strictly locally without external network calls.
    pub fn is_offline(&self) -> bool {
        matches!(
            self,
            Self::OfflineBuiltIn | Self::BuiltInLocalLlm { .. } | Self::LocalOllama { .. }
        )
    }
}

/// Caption visual preset style applied when AI adds subtitles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CaptionPresetStyle {
    /// Bold white/yellow centered captions with strong outline & drop shadow for short-form reels.
    #[default]
    ViralBold,
    /// Clean lower-third broadcast cinema subtitles.
    CinemaClean,
    /// Minimal high-contrast lower-third captions.
    Minimal,
}

impl CaptionPresetStyle {
    pub fn to_caption_style(self) -> rd_ml::CaptionStyle {
        match self {
            Self::ViralBold => {
                let mut s = rd_ml::CaptionStyle::new("Inter", 56.0);
                s.position_x = 0.5;
                s.position_y = 0.72;
                s.color = [1.0, 0.94, 0.25, 1.0];
                s.outline_width = 0.16;
                s.uppercase = true;
                s.max_chars_per_line = 26;
                s
            }
            Self::CinemaClean => {
                let mut s = rd_ml::CaptionStyle::new("Inter", 40.0);
                s.position_x = 0.5;
                s.position_y = 0.87;
                s.color = [1.0, 1.0, 1.0, 1.0];
                s.outline_width = 0.10;
                s.uppercase = false;
                s.max_chars_per_line = 42;
                s
            }
            Self::Minimal => {
                let mut s = rd_ml::CaptionStyle::new("Inter", 34.0);
                s.position_x = 0.5;
                s.position_y = 0.88;
                s.color = [0.92, 0.94, 0.98, 1.0];
                s.outline_width = 0.06;
                s.drop_shadow = false;
                s.max_chars_per_line = 48;
                s
            }
        }
    }
}

/// Persistent AI configuration for Reddart Studio.
/// Stored locally in `~/.reddart/ai_config.json` (never committed into project files).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiProviderConfig {
    pub active_backend: AiBackend,
    /// Automatically fall back to OfflineBuiltIn if an external model/API key is unreachable.
    pub fallback_to_offline_on_error: bool,
    pub default_caption_style: CaptionPresetStyle,
    pub silence_threshold_dbfs: f32,
    pub min_silence_ms: u32,
}

impl Default for AiProviderConfig {
    fn default() -> Self {
        Self {
            active_backend: AiBackend::OfflineBuiltIn,
            fallback_to_offline_on_error: true,
            default_caption_style: CaptionPresetStyle::ViralBold,
            silence_threshold_dbfs: -36.0,
            min_silence_ms: 450,
        }
    }
}

impl AiProviderConfig {
    /// Resolve default local AI config path (`REDDART_AI_CONFIG` or `~/.reddart/ai_config.json`).
    pub fn config_path() -> PathBuf {
        if let Ok(p) = std::env::var("REDDART_AI_CONFIG") {
            let trimmed = p.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        let home = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        home.join(".reddart").join("ai_config.json")
    }

    pub fn load_default() -> Self {
        Self::load_from(&Self::config_path()).unwrap_or_default()
    }

    pub fn load_from(path: &Path) -> Option<Self> {
        let raw = std::fs::read_to_string(path).ok()?;
        let mut cfg: Self = serde_json::from_str(&raw).ok()?;
        cfg.unseal_secrets_in_place();
        Some(cfg)
    }

    pub fn save_default(&self) -> anyhow::Result<()> {
        self.save_to(&Self::config_path())
    }

    pub fn save_to(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut sealed = self.clone();
        sealed.seal_secrets_in_place();
        let json = serde_json::to_string_pretty(&sealed)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    /// Encrypt BYOK API keys before disk serialization (Windows DPAPI / sealed storage).
    pub fn seal_secrets_in_place(&mut self) {
        match &mut self.active_backend {
            AiBackend::OpenAiCompatible { api_key, .. }
            | AiBackend::GoogleGemini { api_key, .. }
            | AiBackend::AnthropicClaude { api_key, .. } => {
                *api_key = seal_api_key(api_key);
            }
            AiBackend::OfflineBuiltIn
            | AiBackend::BuiltInLocalLlm { .. }
            | AiBackend::LocalOllama { .. } => {}
        }
    }

    /// Decrypt sealed BYOK API keys when loading configuration into memory.
    pub fn unseal_secrets_in_place(&mut self) {
        match &mut self.active_backend {
            AiBackend::OpenAiCompatible { api_key, .. }
            | AiBackend::GoogleGemini { api_key, .. }
            | AiBackend::AnthropicClaude { api_key, .. } => {
                *api_key = unseal_api_key(api_key);
            }
            AiBackend::OfflineBuiltIn
            | AiBackend::BuiltInLocalLlm { .. }
            | AiBackend::LocalOllama { .. } => {}
        }
    }
}

/// Synchronous HTTP/JSON client supporting local Ollama and optional user-provided API keys.
pub struct LlmClient;

impl LlmClient {
    fn http_agent() -> ureq::Agent {
        ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(30))
            .build()
    }

    /// Test connectivity and credentials for the currently configured backend.
    pub fn test_connection(cfg: &AiProviderConfig) -> anyhow::Result<String> {
        match &cfg.active_backend {
            AiBackend::OfflineBuiltIn => Ok(
                "Offline Built-in AI Director active (100% local, zero network required).".into(),
            ),
            AiBackend::BuiltInLocalLlm { model_path } => {
                let resolved = Self::resolve_gguf_path(model_path)?;
                let info = rd_ml::CandleLocalLlmSession::inspect_gguf(&resolved)?;
                Ok(format!(
                    "Verified Built-In GGUF Brain '{}' (arch: {}, {} tensors, {:.1} MB, ctx {}).",
                    resolved.display(),
                    info.architecture,
                    info.tensor_count,
                    info.file_size_bytes as f64 / (1024.0 * 1024.0),
                    info.context_length
                ))
            }
            AiBackend::LocalOllama { endpoint, model } => {
                let url = format!("{}/api/tags", endpoint.trim_end_matches('/'));
                let resp = Self::http_agent().get(&url).call()?;
                let body: serde_json::Value = resp.into_json()?;
                let has_model = body
                    .get("models")
                    .and_then(|m| m.as_array())
                    .map(|arr| {
                        arr.iter().any(|item| {
                            item.get("name")
                                .and_then(|n| n.as_str())
                                .map(|n| n.starts_with(model))
                                .unwrap_or(false)
                        })
                    })
                    .unwrap_or(false);
                if has_model {
                    Ok(format!(
                        "Connected to Ollama ({}) with model '{}'.",
                        endpoint, model
                    ))
                } else {
                    Ok(format!(
                        "Connected to Ollama at {} (pull '{}' if not yet installed).",
                        endpoint, model
                    ))
                }
            }
            AiBackend::OpenAiCompatible {
                base_url,
                api_key,
                model,
            } => {
                if api_key.trim().is_empty() {
                    anyhow::bail!("API key is empty");
                }
                let reply = Self::call_openai(
                    base_url,
                    api_key,
                    model,
                    "Reply with valid JSON: {\"ok\": true}",
                    "ping",
                )?;
                Ok(format!(
                    "Verified OpenAI-compatible model '{}': {}",
                    model, reply
                ))
            }
            AiBackend::GoogleGemini { api_key, model } => {
                if api_key.trim().is_empty() {
                    anyhow::bail!("Gemini API key is empty");
                }
                let reply = Self::call_gemini(
                    api_key,
                    model,
                    "Reply with valid JSON: {\"ok\": true}",
                    "ping",
                )?;
                Ok(format!("Verified Gemini model '{}': {}", model, reply))
            }
            AiBackend::AnthropicClaude { api_key, model } => {
                if api_key.trim().is_empty() {
                    anyhow::bail!("Anthropic API key is empty");
                }
                let reply = Self::call_anthropic(
                    api_key,
                    model,
                    "Reply with valid JSON: {\"ok\": true}",
                    "ping",
                )?;
                Ok(format!("Verified Claude model '{}': {}", model, reply))
            }
        }
    }

    /// Invoke the configured external/local LLM with system and user prompts, returning raw text.
    pub fn complete_json_prompt(
        backend: &AiBackend,
        system_prompt: &str,
        user_prompt: &str,
    ) -> anyhow::Result<String> {
        match backend {
            AiBackend::OfflineBuiltIn => {
                anyhow::bail!("OfflineBuiltIn uses OfflineDirectorPlanner directly")
            }
            AiBackend::BuiltInLocalLlm { model_path } => {
                Self::call_builtin_gguf(model_path, system_prompt, user_prompt)
            }
            AiBackend::LocalOllama { endpoint, model } => {
                Self::call_ollama(endpoint, model, system_prompt, user_prompt)
            }
            AiBackend::OpenAiCompatible {
                base_url,
                api_key,
                model,
            } => Self::call_openai(base_url, api_key, model, system_prompt, user_prompt),
            AiBackend::GoogleGemini { api_key, model } => {
                Self::call_gemini(api_key, model, system_prompt, user_prompt)
            }
            AiBackend::AnthropicClaude { api_key, model } => {
                Self::call_anthropic(api_key, model, system_prompt, user_prompt)
            }
        }
    }

    fn resolve_gguf_path(model_path: &str) -> anyhow::Result<PathBuf> {
        let trimmed = model_path.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.exists() {
                return Ok(p);
            }
            anyhow::bail!("Configured local GGUF model not found at {}", p.display());
        }
        rd_ml::ModelManager::best_installed_gguf_model().ok_or_else(|| {
            anyhow::anyhow!(
                "No local .gguf Director model installed in {}",
                rd_ml::ModelManager::models_dir().display()
            )
        })
    }

    fn call_builtin_gguf(
        model_path: &str,
        system_prompt: &str,
        user_prompt: &str,
    ) -> anyhow::Result<String> {
        static GGUF_CACHE: OnceLock<Mutex<Option<(PathBuf, rd_ml::CandleLocalLlmSession)>>> =
            OnceLock::new();
        let resolved = Self::resolve_gguf_path(model_path)?;
        let cache = GGUF_CACHE.get_or_init(|| Mutex::new(None));
        let mut guard = cache
            .lock()
            .map_err(|_| anyhow::anyhow!("Local GGUF session mutex poisoned"))?;

        let needs_load = guard
            .as_ref()
            .map(|(cached_path, _)| cached_path != &resolved)
            .unwrap_or(true);
        if needs_load {
            let session = rd_ml::CandleLocalLlmSession::load_gguf(&resolved)?;
            *guard = Some((resolved, session));
        }

        let (_, session) = guard
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("Local GGUF session unavailable"))?;
        session.complete_chat(system_prompt, user_prompt, 512)
    }

    fn call_ollama(
        endpoint: &str,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
    ) -> anyhow::Result<String> {
        let url = format!("{}/api/chat", endpoint.trim_end_matches('/'));
        let payload = serde_json::json!({
            "model": model,
            "stream": false,
            "format": "json",
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt}
            ]
        });
        let resp = Self::http_agent().post(&url).send_json(payload)?;
        let json: serde_json::Value = resp.into_json()?;
        let content = json
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_str())
            .ok_or_else(|| anyhow::anyhow!("Unexpected Ollama response structure"))?;
        Ok(content.to_string())
    }

    fn call_openai(
        base_url: &str,
        api_key: &str,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
    ) -> anyhow::Result<String> {
        if api_key.trim().is_empty() {
            anyhow::bail!("API key is required for OpenAI-compatible provider");
        }
        let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        let payload = serde_json::json!({
            "model": model,
            "temperature": 0.1,
            "response_format": {"type": "json_object"},
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt}
            ]
        });
        let resp = Self::http_agent()
            .post(&url)
            .set("Authorization", &format!("Bearer {}", api_key.trim()))
            .send_json(payload)?;
        let json: serde_json::Value = resp.into_json()?;
        let content = json
            .get("choices")
            .and_then(|c| c.as_array())
            .and_then(|arr| arr.first())
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|t| t.as_str())
            .ok_or_else(|| anyhow::anyhow!("Unexpected OpenAI API response structure"))?;
        Ok(content.to_string())
    }

    fn call_gemini(
        api_key: &str,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
    ) -> anyhow::Result<String> {
        if api_key.trim().is_empty() {
            anyhow::bail!("API key is required for Google Gemini");
        }
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            model.trim(),
            api_key.trim()
        );
        let payload = serde_json::json!({
            "systemInstruction": {
                "parts": [{"text": system_prompt}]
            },
            "contents": [
                {
                    "role": "user",
                    "parts": [{"text": user_prompt}]
                }
            ],
            "generationConfig": {
                "temperature": 0.1,
                "responseMimeType": "application/json"
            }
        });
        let resp = Self::http_agent().post(&url).send_json(payload)?;
        let json: serde_json::Value = resp.into_json()?;
        let content = json
            .get("candidates")
            .and_then(|c| c.as_array())
            .and_then(|arr| arr.first())
            .and_then(|c| c.get("content"))
            .and_then(|c| c.get("parts"))
            .and_then(|p| p.as_array())
            .and_then(|arr| arr.first())
            .and_then(|p| p.get("text"))
            .and_then(|t| t.as_str())
            .ok_or_else(|| anyhow::anyhow!("Unexpected Gemini API response structure"))?;
        Ok(content.to_string())
    }

    fn call_anthropic(
        api_key: &str,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
    ) -> anyhow::Result<String> {
        if api_key.trim().is_empty() {
            anyhow::bail!("API key is required for Anthropic Claude");
        }
        let payload = serde_json::json!({
            "model": model,
            "max_tokens": 2048,
            "temperature": 0.1,
            "system": system_prompt,
            "messages": [
                {"role": "user", "content": user_prompt}
            ]
        });
        let resp = Self::http_agent()
            .post("https://api.anthropic.com/v1/messages")
            .set("x-api-key", api_key.trim())
            .set("anthropic-version", "2023-06-01")
            .send_json(payload)?;
        let json: serde_json::Value = resp.into_json()?;
        let content = json
            .get("content")
            .and_then(|c| c.as_array())
            .and_then(|arr| arr.first())
            .and_then(|b| b.get("text"))
            .and_then(|t| t.as_str())
            .ok_or_else(|| anyhow::anyhow!("Unexpected Anthropic API response structure"))?;
        Ok(content.to_string())
    }
}
