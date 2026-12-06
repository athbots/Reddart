//! Offline ML Model Discovery, Registry & Optional Downloader.
//!
//! Manages quantized local GGML / ONNX model assets stored under:
//! - `$REDDART_MODELS_DIR` (if set), or
//! - `%USERPROFILE%\.reddart\models` / `$HOME/.reddart/models`.
//!
//! Works 100% offline whenever models are cached on disk, and also detects
//! host runtime backends (FFmpeg `--enable-whisper`, `whisper-cli`, local Ollama).

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Supported local neural model families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LocalModelKind {
    /// Quantized Whisper Tiny English (~44 MB GGML q5_1). Fast offline STT.
    WhisperTinyEn,
    /// Quantized Whisper Base English (~78 MB GGML q5_1). Balanced offline STT.
    WhisperBaseEn,
    /// Quantized Whisper Small Multilingual (~190 MB GGML q5_1). High-accuracy offline STT.
    WhisperSmall,
    /// User-supplied custom GGML/ONNX model path.
    Custom,
}

/// Catalog entry describing an installable offline neural model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalModelSpec {
    pub id: String,
    pub kind: LocalModelKind,
    pub display_name: String,
    pub filename: String,
    pub size_mb: u32,
    pub download_url: String,
    pub description: String,
}

/// Runtime availability summary for offline speech & vision backends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineBackendStatus {
    pub models_dir: PathBuf,
    pub installed_whisper_models: Vec<PathBuf>,
    pub ffmpeg_whisper_supported: bool,
    pub whisper_cli_available: bool,
    pub ollama_endpoint: Option<String>,
}

/// Registry & manager for local AI models.
pub struct ModelManager;

impl ModelManager {
    /// Resolve the local model storage directory (`REDDART_MODELS_DIR` or `~/.reddart/models`).
    pub fn models_dir() -> PathBuf {
        if let Ok(env_dir) = std::env::var("REDDART_MODELS_DIR") {
            let trimmed = env_dir.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        let home = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        home.join(".reddart").join("models")
    }

    /// Built-in catalog of open-weights offline Whisper models (ggerganov/whisper.cpp).
    pub fn whisper_catalog() -> Vec<LocalModelSpec> {
        vec![
            LocalModelSpec {
                id: "whisper-tiny.en-q5_1".into(),
                kind: LocalModelKind::WhisperTinyEn,
                display_name: "Whisper Tiny EN (Fast, 32 MB)".into(),
                filename: "ggml-tiny.en-q5_1.bin".into(),
                size_mb: 32,
                download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en-q5_1.bin".into(),
                description: "Ultra-fast English speech-to-text for instant rough cuts and captions.".into(),
            },
            LocalModelSpec {
                id: "whisper-base.en-q5_1".into(),
                kind: LocalModelKind::WhisperBaseEn,
                display_name: "Whisper Base EN (Balanced, 60 MB)".into(),
                filename: "ggml-base.en-q5_1.bin".into(),
                size_mb: 60,
                download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en-q5_1.bin".into(),
                description: "Recommended balanced English transcription with accurate punctuation.".into(),
            },
            LocalModelSpec {
                id: "whisper-small-q5_1".into(),
                kind: LocalModelKind::WhisperSmall,
                display_name: "Whisper Small Multilingual (190 MB)".into(),
                filename: "ggml-small-q5_1.bin".into(),
                size_mb: 190,
                download_url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin".into(),
                description: "Multi-language speech recognition and translation for studio edits.".into(),
            },
        ]
    }

    /// Scan `models_dir()` and common local paths for existing Whisper `.bin` model weights.
    pub fn discover_whisper_models() -> Vec<PathBuf> {
        let mut found = Vec::new();
        let search_dirs = [
            Self::models_dir(),
            PathBuf::from("models"),
            PathBuf::from("assets/models"),
        ];
        for dir in &search_dirs {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file()
                        && let Some(ext) = path.extension().and_then(|e| e.to_str())
                        && ext.eq_ignore_ascii_case("bin")
                        && let Some(name) = path.file_name().and_then(|n| n.to_str())
                        && name.to_ascii_lowercase().contains("ggml")
                    {
                        found.push(path);
                    }
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }

    /// Return the highest-quality Whisper GGML `.bin` model installed on disk, if any.
    pub fn best_installed_whisper_model() -> Option<PathBuf> {
        let models = Self::discover_whisper_models();
        let priority = ["medium", "small", "base", "tiny"];
        for tier in priority {
            if let Some(p) = models.iter().find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.to_ascii_lowercase().contains(tier))
                    .unwrap_or(false)
            }) {
                return Some(p.clone());
            }
        }
        models.into_iter().next()
    }

    /// Check whether the host FFmpeg binary was compiled with `--enable-whisper`.
    pub fn has_ffmpeg_whisper() -> bool {
        let output = Command::new("ffmpeg")
            .args(["-hide_banner", "-h", "filter=whisper"])
            .output();
        if let Ok(out) = output {
            let stdout = String::from_utf8_lossy(&out.stdout);
            stdout.contains("Filter whisper") || stdout.contains("whisper AVOptions")
        } else {
            false
        }
    }

    /// Locate a standalone `whisper-cli` or `whisper-cpp` executable on PATH if installed.
    pub fn find_whisper_cli() -> Option<PathBuf> {
        let candidates = if cfg!(windows) {
            ["whisper-cli.exe", "whisper-cpp.exe", "main.exe"]
        } else {
            ["whisper-cli", "whisper-cpp", "whisper"]
        };
        for bin in candidates {
            if let Ok(out) = Command::new(bin).arg("--help").output()
                && out.status.success()
            {
                return Some(PathBuf::from(bin));
            }
        }
        None
    }

    /// Probe whether a local Ollama server is listening on localhost:11434 (offline local LLM).
    pub fn probe_local_ollama(endpoint: &str) -> bool {
        let url = format!("{}/api/tags", endpoint.trim_end_matches('/'));
        ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_millis(350))
            .build()
            .get(&url)
            .call()
            .is_ok()
    }

    /// Inspect full offline AI capabilities on this workstation.
    pub fn probe_backend_status() -> OfflineBackendStatus {
        let default_ollama = "http://127.0.0.1:11434";
        let ollama_endpoint = if Self::probe_local_ollama(default_ollama) {
            Some(default_ollama.to_string())
        } else {
            None
        };

        OfflineBackendStatus {
            models_dir: Self::models_dir(),
            installed_whisper_models: Self::discover_whisper_models(),
            ffmpeg_whisper_supported: Self::has_ffmpeg_whisper(),
            whisper_cli_available: Self::find_whisper_cli().is_some(),
            ollama_endpoint,
        }
    }

    /// Download a model spec into `models_dir()` atomically (optional online step to populate offline cache).
    pub fn download_model_to_cache(spec: &LocalModelSpec) -> anyhow::Result<PathBuf> {
        Self::download_model_to_dir(spec, &Self::models_dir())
    }

    /// Download a model spec into an explicit destination directory atomically.
    pub fn download_model_to_dir(
        spec: &LocalModelSpec,
        dest_dir: &Path,
    ) -> anyhow::Result<PathBuf> {
        std::fs::create_dir_all(dest_dir)?;
        let final_path = dest_dir.join(&spec.filename);
        if final_path.exists() {
            return Ok(final_path);
        }
        let part_path = dest_dir.join(format!("{}.part", spec.filename));

        let resp = ureq::get(&spec.download_url).call()?;
        let mut reader = resp.into_reader();
        let mut file = std::fs::File::create(&part_path)?;
        let mut buf = [0u8; 65536];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
        }
        file.flush()?;
        drop(file);

        std::fs::rename(&part_path, &final_path)?;
        Ok(final_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_whisper_catalog_and_model_discovery() {
        let catalog = ModelManager::whisper_catalog();
        assert!(catalog.len() >= 3);
        assert!(
            catalog
                .iter()
                .any(|m| m.filename == "ggml-tiny.en-q5_1.bin")
        );
        assert!(
            catalog
                .iter()
                .all(|m| m.download_url.starts_with("https://"))
        );
    }

    #[test]
    fn test_backend_status_probe_runs_offline() {
        let status = ModelManager::probe_backend_status();
        assert!(!status.models_dir.as_os_str().is_empty());
    }
}
