//! Offline ML Model Discovery, Registry & Optional Downloader.
//!
//! Manages quantized local GGML / ONNX model assets stored under:
//! - `$REDDART_MODELS_DIR` (if set), or
//! - `%USERPROFILE%\.reddart\models` / `$HOME/.reddart/models`.
//!
//! Works 100% offline whenever models are cached on disk, and also detects
//! host runtime backends (FFmpeg `--enable-whisper`, `whisper-cli`, local Ollama).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Supported local neural model families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LocalModelKind {
    /// Quantized Whisper Tiny English (~32 MB GGML q5_1). Fast offline STT.
    WhisperTinyEn,
    /// Quantized Whisper Base English (~60 MB GGML q5_1). Balanced offline STT.
    WhisperBaseEn,
    /// Quantized Whisper Small Multilingual (~190 MB GGML q5_1). High-accuracy offline STT.
    WhisperSmall,
    /// ONNX neural portrait segmentation / matting model (`modnet.onnx`, `rmbg.onnx`).
    OnnxMatting,
    /// In-process quantized GGUF local AI Director reasoning LLM (`Qwen2.5-0.5B-Instruct Q4_K_M`).
    LocalLlmQwen05B,
    /// In-process quantized GGUF local AI Director reasoning LLM (`Qwen2.5-1.5B-Instruct Q4_K_M`).
    LocalLlmQwen15B,
    /// User-supplied custom GGML/ONNX/GGUF model path.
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

/// Runtime availability summary for offline speech, vision, and LLM reasoning backends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfflineBackendStatus {
    pub models_dir: PathBuf,
    pub installed_whisper_models: Vec<PathBuf>,
    pub installed_candle_whisper_dirs: Vec<PathBuf>,
    pub installed_onnx_models: Vec<PathBuf>,
    pub installed_gguf_models: Vec<PathBuf>,
    pub embedded_onnx_cnn_ready: bool,
    pub ffmpeg_whisper_supported: bool,
    pub whisper_cli_available: bool,
    pub ollama_endpoint: Option<String>,
}

/// Registry & manager for local AI models.
pub struct ModelManager;

impl ModelManager {
    /// Resolve the local model storage directory (`REDDART_MODELS_DIR`, `<LocalAppData>\Reddart\models`, or `~/.reddart/models`).
    pub fn models_dir() -> PathBuf {
        rd_core::paths::models_dir()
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

    /// Full commercial catalog covering local Whisper STT, ONNX matting, and in-process GGUF LLMs.
    pub fn full_catalog() -> Vec<LocalModelSpec> {
        let mut catalog = Self::whisper_catalog();
        catalog.extend([
            LocalModelSpec {
                id: "qwen2.5-0.5b-instruct-q4_k_m".into(),
                kind: LocalModelKind::LocalLlmQwen05B,
                display_name: "Built-In AI Brain (Qwen2.5 0.5B Q4 GGUF, 398 MB)".into(),
                filename: "qwen2.5-0.5b-instruct-q4_k_m.gguf".into(),
                size_mb: 398,
                download_url: "https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/resolve/main/qwen2.5-0.5b-instruct-q4_k_m.gguf".into(),
                description: "In-process 100% offline LLM reasoning engine (zero Ollama/server needed).".into(),
            },
            LocalModelSpec {
                id: "qwen2.5-1.5b-instruct-q4_k_m".into(),
                kind: LocalModelKind::LocalLlmQwen15B,
                display_name: "Built-In AI Brain Pro (Qwen2.5 1.5B Q4 GGUF, 986 MB)".into(),
                filename: "qwen2.5-1.5b-instruct-q4_k_m.gguf".into(),
                size_mb: 986,
                download_url: "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf".into(),
                description: "Higher-reasoning local GGUF director model for multi-step creative prompts.".into(),
            },
            LocalModelSpec {
                id: "modnet-portrait-matting".into(),
                kind: LocalModelKind::OnnxMatting,
                display_name: "MODNet Portrait Matting ONNX (25 MB)".into(),
                filename: "modnet-portrait.onnx".into(),
                size_mb: 25,
                download_url: "https://huggingface.co/onnx-community/modnet-webnn/resolve/main/onnx/model.onnx".into(),
                description: "Neural foreground/hair segmentation model executed natively in tract-onnx.".into(),
            },
        ]);
        catalog
    }

    fn model_search_dirs() -> Vec<PathBuf> {
        let mut search_dirs = vec![Self::models_dir()];
        if let Some(legacy) = rd_core::paths::legacy_user_dir() {
            search_dirs.push(legacy.join("models"));
        }
        search_dirs.push(PathBuf::from("models"));
        search_dirs.push(PathBuf::from("assets/models"));
        if let Ok(exe) = std::env::current_exe()
            && let Some(exe_dir) = exe.parent()
        {
            search_dirs.push(exe_dir.join("models"));
            search_dirs.push(exe_dir.join("assets").join("models"));
        }
        search_dirs
    }

    fn scan_files_matching(exts: &[&str], contains: Option<&str>) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for dir in &Self::model_search_dirs() {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file()
                        && let Some(ext) = path.extension().and_then(|e| e.to_str())
                        && exts.iter().any(|e| ext.eq_ignore_ascii_case(e))
                    {
                        let matches_filter = match contains {
                            Some(sub) => path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .map(|n| n.to_ascii_lowercase().contains(sub))
                                .unwrap_or(false),
                            None => true,
                        };
                        if matches_filter {
                            found.push(path);
                        }
                    }
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }

    /// Scan `models_dir()` and common local paths for existing Whisper `.bin` model weights.
    pub fn discover_whisper_models() -> Vec<PathBuf> {
        Self::scan_files_matching(&["bin"], Some("ggml"))
    }

    /// Scan `models_dir()` and local paths for installed `.onnx` models.
    pub fn discover_onnx_models() -> Vec<PathBuf> {
        Self::scan_files_matching(&["onnx"], None)
    }

    /// Scan `models_dir()` and local paths for installed quantized `.gguf` LLMs.
    pub fn discover_gguf_models() -> Vec<PathBuf> {
        Self::scan_files_matching(&["gguf"], None)
    }

    /// Scan `models_dir()` for in-process Candle Whisper directories (`config.json` + `tokenizer.json` + `model.safetensors`).
    pub fn discover_candle_whisper_dirs() -> Vec<PathBuf> {
        let mut found = Vec::new();
        for root in &Self::model_search_dirs() {
            if let Ok(entries) = std::fs::read_dir(root) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir()
                        && p.join("config.json").exists()
                        && p.join("tokenizer.json").exists()
                        && p.join("model.safetensors").exists()
                    {
                        found.push(p);
                    }
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }

    /// Return the best installed external ONNX portrait matting model, if any.
    pub fn best_installed_onnx_matting_model() -> Option<PathBuf> {
        let models = Self::discover_onnx_models();
        for hint in ["modnet", "rmbg", "matting", "portrait", "u2net"] {
            if let Some(p) = models.iter().find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.to_ascii_lowercase().contains(hint))
                    .unwrap_or(false)
            }) {
                return Some(p.clone());
            }
        }
        None
    }

    /// Return the best installed quantized GGUF Director LLM model on disk, if any.
    pub fn best_installed_gguf_model() -> Option<PathBuf> {
        let models = Self::discover_gguf_models();
        for hint in ["3b", "1.5b", "0.5b", "qwen"] {
            if let Some(p) = models.iter().find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.to_ascii_lowercase().contains(hint))
                    .unwrap_or(false)
            }) {
                return Some(p.clone());
            }
        }
        models.into_iter().next()
    }

    /// Compute lowercase hex SHA-256 checksum for any local model file.
    pub fn sha256_file(path: &Path) -> anyhow::Result<String> {
        let mut file = std::fs::File::open(path)?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 65536];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        let digest = hasher.finalize();
        let mut hex = String::with_capacity(64);
        for b in digest {
            hex.push_str(&format!("{:02x}", b));
        }
        Ok(hex)
    }

    /// Verify a downloaded or local file matches an expected SHA-256 hex digest.
    pub fn verify_file_sha256(path: &Path, expected_hex: &str) -> anyhow::Result<bool> {
        let actual = Self::sha256_file(path)?;
        Ok(actual.eq_ignore_ascii_case(expected_hex.trim()))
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

    /// Check whether the resolved FFmpeg binary was compiled with `--enable-whisper`.
    pub fn has_ffmpeg_whisper() -> bool {
        let ffmpeg_bin =
            rd_core::paths::find_ffmpeg_executable().unwrap_or_else(|| PathBuf::from("ffmpeg"));
        let output = Command::new(ffmpeg_bin)
            .args(["-hide_banner", "-h", "filter=whisper"])
            .output();
        if let Ok(out) = output {
            let stdout = String::from_utf8_lossy(&out.stdout);
            stdout.contains("Filter whisper") || stdout.contains("whisper AVOptions")
        } else {
            false
        }
    }

    /// Locate a standalone `whisper-cli` or `whisper-cpp` executable relative to the app bundle or PATH.
    pub fn find_whisper_cli() -> Option<PathBuf> {
        for (stem, env_key) in [
            ("whisper-cli", Some("REDDART_WHISPER_CLI")),
            ("whisper-cpp", None),
        ] {
            if let Some(p) = rd_core::paths::find_bundled_tool(stem, env_key) {
                return Some(p);
            }
        }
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
            installed_candle_whisper_dirs: Self::discover_candle_whisper_dirs(),
            installed_onnx_models: Self::discover_onnx_models(),
            installed_gguf_models: Self::discover_gguf_models(),
            embedded_onnx_cnn_ready:
                crate::neural_runtime::EmbeddedPortraitMattingOnnx::global_session().is_ok(),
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

        let full = ModelManager::full_catalog();
        assert!(
            full.iter()
                .any(|m| m.kind == LocalModelKind::LocalLlmQwen05B)
        );
        assert!(full.iter().any(|m| m.kind == LocalModelKind::OnnxMatting));
    }

    #[test]
    fn test_backend_status_probe_runs_offline() {
        let status = ModelManager::probe_backend_status();
        assert!(!status.models_dir.as_os_str().is_empty());
        assert!(status.embedded_onnx_cnn_ready);
    }
}
