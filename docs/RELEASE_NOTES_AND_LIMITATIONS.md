# Reddart v2.0.0 Commercial AI Edition: Built-In Pure-Rust Neural Brainpower, DPAPI Security & Studio Onboarding

**Release Tag:** `v2.0.0`  
**Distribution Archive:** `Reddart-v2.0.0-Windows-x86_64.zip`  
**Binary Checksum (SHA-256):** `28e868145be86b8ae3c2a16e3e95f93358d9e2a9b8f60b974a4e779a91a53cdb`  
**Archive Checksum (SHA-256):** `c6cc3af6a8eb3c29b9fcc5ac5b075804ad9e849dbc82bb1895e42582db7aed51`  
**MSRV:** Rust 1.85.0 (2024 Edition)  

---

## 1. Verified Production Capabilities

Reddart v2.0.0 upgrades the AI stack to true in-process pure-Rust neural execution alongside commercial desktop onboarding, OS-native key protection, and installer packaging:

### Embedded Pure-Rust Neural Inference (`rd-ml` + `tract-onnx` + `candle`)
- **Zero-Download ONNX Portrait Matting CNN (`EmbeddedPortraitMattingOnnx`):** Built-in 2-layer ONNX Opset-13 Convolutional Neural Network compiled & executed natively via `tract-onnx` with $O(1)$ Guided Image Filter refinement, plus plug-and-play external `.onnx` model support (MODNet / RMBG).
- **In-Process Candle Whisper & GGUF Reasoning Engine:** Embedded HuggingFace `candle` runtime running both local Whisper Safetensors ASR and quantized Qwen2 / Qwen2.5 `.gguf` local LLMs (`AiBackend::BuiltInLocalLlm`) directly inside the desktop binary via embedded GGUF BPE tokenization Ã¢â‚¬â€ no Ollama server or external C++ runtime required.
- **Zero-Cloud Offline Editing (`AiBackend::OfflineBuiltIn` + `DirectorConversationMemory`):** Multi-turn conversational context, signal-driven highlight/silence/beat/stabilization/color planning, and an automated Plan Critic & Verifier (`verify_and_critic_plan`).
- **Windows DPAPI Secret Sealing (`rd-agent::secrets`):** Optional third-party API keys (`GoogleGemini`, `OpenAiCompatible`, `AnthropicClaude`) are encrypted at rest via `CryptProtectData` bound to the local Windows user profile and masked (`AIzÃ¢â‚¬Â¢Ã¢â‚¬Â¢Ã¢â‚¬Â¢Ã¢â‚¬Â¢3456`) in Studio UI telemetry.
- **Commercial Onboarding & Installer Suite:** Interactive first-run 60-Second AI Welcome Tour, Offline Neural Model Pack Manager, Privacy/EULA dialog, Inno Setup `installer/Reddart_Setup.iss`, and zero-dependency desktop installer/uninstaller scripts (`install_reddart.ps1` / `uninstall_reddart.ps1`).
- **Simulation-Verified Compound Execution:** Every AI edit plan validates against a cloned timeline and executes right-to-left as a single WAL-journaled `Command::Compound` (`Ctrl+Z` undoable).

### Sandboxed WebAssembly (Wasm / WASI) Plugin Engine (Milestone 25)
- **Bounds-Checked Pure-Rust VM:** 64 KiB linear memory pages up to 16 MiB, 50M gas execution ceiling, declarative `plugin.json` manifests, built-in `chromatic_aberration`, `crt_scanlines`, and `vignette_pulse` procedural/effect plugins, and live compositor/export parity.

### 3D Ambisonics Spatial Audio Engine & Binaural HRTF (Milestone 26)
- **Higher-Order Ambisonics (Up to 3rd Order / 16 Channels):** ACN channel ordering with verified N3D orthonormality, bidirectional SN3D (AmbiX / YouTube 360), N3D, and FuMa normalization converters, Woodworth-Schlosser binaural HRTF monitoring, 3D Euler soundfield rotator, 7.1.4 immersive speaker bed decoding, and Spatial Audio export presets.

### Native Apple ProRes & Avid DNxHR Intermediate Mastering Codecs (Milestone 27)
- **Broadcast Intermediate Fidelity:** All 6 Apple ProRes profiles (Proxy, LT, Standard, HQ, 4444, 4444 XQ) and all 5 Avid DNxHR profiles (LB, SQ, HQ, HQX, 444) across 8-bit, 10-bit, and 12-bit 4:2:2 / 4:4:4 planar YUV color transforms (`BT.709` / `BT.2020`), uncompressed 24-bit `pcm_s24le` audio, and `.mov` / OP-1a `.mxf` containers.

### Real-Time Collaborative Timeline Engine via CRDTs & P2P Sync (Milestone 28)
- **Decentralized Conflict-Free Sync (`rd-core::crdt` + `rd-collab`):** Hybrid Logical Clocks (`HlcTimestamp`), arbitrary-precision base-62 `FractionalIndex` track ordering, field-level `LwwRegister` convergence, resurrection-safe tombstones, `.reddart-crdt` CRC32 append-only delta WAL with torn-write recovery, serverless `reddart-p2p://offer/...` WebRTC SDP/ICE invite codes, non-blocking localhost/LAN `TcpP2pTransport` sockets, and Studio `LIVE SYNC` live peer cursors.

### Full Phase IÃ¢â‚¬â€œIV Creative Foundation Preserved
- **Phase IV AI Creative Suite:** On-device Log-Mel VAD + SubRip/WebVTT Subtitles, $O(1)$ Guided Filter Neural Portrait Matting & Virtual Green Screen, Kalman/RTS Video Stabilization, and Princen-Bradley STFT Wiener Neural Audio Denoising.
- **Phase IÃ¢â‚¬â€œIII Core Engine:** Direct3D 12 / Vulkan DAG render compiler, 48 kHz WASAPI low-latency audio engine, Multi-GPU NVLink rendering, VST3/AU audio plugin hosting, AV1/HEVC hardware export, Optical Flow retiming, Nested Sequences, HDR/ACES color pipeline, and CRC32 WAL crash recovery.

---

## 2. System Requirements & Hardware Compatibility

### Windows Specifications:
- **Operating System:** Windows 10 (version 1903 or higher, 64-bit) or Windows 11.
- **Processor:** 64-bit x86_64 CPU with SSE4.2 support (Intel 8th+ Gen, AMD Ryzen).
- **Memory:** 16 GB DDR4/DDR5 RAM recommended for 4K, multi-layer nested workflows, and local GGUF LLM reasoning.
- **Graphics Card:** DirectX 12 Feature Level 11_0 or Vulkan 1.2 compatible GPU (NVIDIA GTX 900+, AMD Radeon RX 400+, Intel UHD 600+).
- **Audio Output:** WASAPI-compatible stereo output device.
- **External Media Engine:** FFmpeg 6.0+ recommended in system `PATH` or `<app_dir>/bin/`.

### Linux Specifications:
- **Display Server:** Wayland (native fractional scaling) or X11.
- **Graphics:** Vulkan 1.2+ DRI GPU driver (Mesa 23+, NVIDIA 525+).
- **Audio:** PipeWire or PulseAudio low-latency sound server.

### macOS Specifications:
- **Operating System:** macOS 12 (Monterey) or higher (macOS 14+ Sonoma recommended).
- **Architecture:** Universal 2 (Apple Silicon M1/M2/M3/M4 & Intel x86_64).
- **Graphics:** Metal 2.4+ hardware acceleration.

---

## 3. Reporting Issues

To report bugs, regressions, or feature requests:
- **GitHub Issues:** [github.com/athbots/Reddart/issues](https://github.com/athbots/Reddart/issues)
- Include your platform, GPU model, and stdout from `reddart --version`.
