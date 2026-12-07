================================================================================
REDDART AI VIDEO STUDIO FOR WINDOWS — COMMERCIAL EDITION v2.0.0
================================================================================

"An AI That Can Edit Your Videos Is No Longer Future — It Is Present."

1. OVERVIEW
Reddart is a standalone, subscription-free, on-device AI Video Studio written in
native Rust (2024 Edition) with:
- Pure-Rust Embedded Neural Inference (`tract-onnx` Opset-13 CNN Portrait Matting
  + external `.onnx` model loader + HuggingFace `candle` Whisper & GGUF LLM Brain)
- 100% Offline AI Video Director + Optional User-Provided API Keys (Gemini, OpenAI,
  Anthropic Claude, or Local Ollama) protected at rest via Windows DPAPI encryption
- Direct3D 12 / Vulkan WGSL Render DAG Compositor & Bit-for-Bit Export Parity
- 48 kHz WASAPI Low-Latency Audio Engine, 4-Band EQ & 3D Ambisonics / HRTF
- Apple ProRes 422/4444, Avid DNxHR, 10-bit AV1 & HDR10 ACES Mastering Codecs
- Real-Time CRDT Multi-User Collaboration & P2P Sync (`LIVE SYNC`)
- CRC32 Write-Ahead Log (`.reddart.wal`) Crash Recovery

2. SYSTEM REQUIREMENTS
- Operating System: Windows 10 (version 1903+) or Windows 11 (64-bit x86_64)
- Processor: 64-bit x86_64 CPU with SSE4.2 (Intel Core i5 / AMD Ryzen 5+)
- Graphics: DirectX 12 or Vulkan 1.2 compatible GPU
- RAM: 8 GB minimum (16 GB recommended for 4K & local GGUF LLM reasoning)
- Optional Media Engine: FFmpeg 6.0+ in `PATH` or `<app_dir>\bin\`

3. QUICK START & COMMERCIAL INSTALLATION
- Portable Launch: Double-click `Reddart.exe` or use `reddart --help` in CLI.
- Desktop Installer: Run `scripts\build_windows_installer.ps1` (or `install_reddart.ps1`)
  to install into `%LOCALAPPDATA%\Programs\Reddart` with Start Menu, Desktop shortcut,
  and `.reddart` file-type association.
- 60-Second AI Tour: Click "Help -> 60-Second AI Welcome Tour..." or open the
  `AI DIRECTOR` tab to scan your footage offline and plan instant reversible cuts.

4. SECURITY & PRIVACY GUARANTEE
- All media analysis, rendering, stabilization, ONNX matting, Whisper transcription,
  and local GGUF inference run 100% on-device with zero telemetry.
- Optional third-party API keys entered in AI Settings are sealed via Windows DPAPI
  (`CryptProtectData`) bound to your Windows user profile in `~/.reddart/ai_config.json`.

5. OFFICIAL LINKS & SUPPORT
- Official Website: https://athbots.github.io/Reddart/
- GitHub & Releases: https://github.com/athbots/Reddart/releases
- Issue Tracker:     https://github.com/athbots/Reddart/issues
================================================================================
