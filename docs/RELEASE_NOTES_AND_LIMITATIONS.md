# Reddart v1.5.0 Production Release: Phase V Studio Ecosystem, Offline AI Director & Real-Time CRDT Collaboration

**Release Tag:** `v1.5.0`  
**Distribution Archive:** `Reddart-v1.5.0-Windows-x86_64.zip`  
**Binary Checksum (SHA-256):** `f0737d7e783c71e7594bbfdfc0a20aa6a9dccf51aa07c9058d4f894baa00c704`  
**Archive Checksum (SHA-256):** `daa0bd5c61940dc1fc3b2811ec4e22e68c9c83667045425039b12ce1ed6e63bc`  
**MSRV:** Rust 1.85.0 (2024 Edition)  

---

## 1. Verified Production Capabilities

Reddart v1.5.0 completes all Phase V architectural milestones and ships the industry's first standalone 100% offline & optional BYOK autonomous AI Video Director alongside decentralized CRDT multi-user editing:

### 100% Offline & BYOK Hybrid AI Video Director (`rd-agent` + `rd-ml`)
- **Zero-Cloud Offline Editing (`AiBackend::OfflineBuiltIn`):** Multimodal offline analyzer extracts silence gaps, speech regions, scene cuts, audio beat/transient onsets, Shi-Tomasi/Lucas-Kanade/RANSAC camera shake scores, color exposure/white-balance diagnostics, and multi-signal highlight rankings locally.
- **Local Speech-to-Text & Transcript Cutter:** Zero-cloud GGML Whisper discovery in `~/.reddart/models/`, FFmpeg `whisper` filter & `whisper-cli` JSON decoding, energy-VAD fallback, filler-word detection, and one-click transcript segment ripple cutting.
- **Optional BYOK External Model Support:** Connect Local Ollama, Google Gemini, OpenAI / OpenAI-compatible endpoints, or Anthropic Claude with user-supplied API keys — falling back transparently to the Offline Built-in Director whenever unreachable.
- **Simulation-Verified Compound Execution:** Every AI edit plan validates against a cloned timeline and executes right-to-left as a single WAL-journaled `Command::Compound` (`Ctrl+Z` undoable).

### Sandboxed WebAssembly (Wasm / WASI) Plugin Engine (Milestone 25)
- **Bounds-Checked Pure-Rust VM:** 64 KiB linear memory pages up to 16 MiB, 50M gas execution ceiling, declarative `plugin.json` manifests, built-in `chromatic_aberration`, `crt_scanlines`, and `vignette_pulse` procedural/effect plugins, and live compositor/export parity.

### 3D Ambisonics Spatial Audio Engine & Binaural HRTF (Milestone 26)
- **Higher-Order Ambisonics (Up to 3rd Order / 16 Channels):** ACN channel ordering with verified N3D orthonormality, bidirectional SN3D (AmbiX / YouTube 360), N3D, and FuMa normalization converters, Woodworth-Schlosser binaural HRTF monitoring, 3D Euler soundfield rotator, 7.1.4 immersive speaker bed decoding, and Spatial Audio export presets.

### Native Apple ProRes & Avid DNxHR Intermediate Mastering Codecs (Milestone 27)
- **Broadcast Intermediate Fidelity:** All 6 Apple ProRes profiles (Proxy, LT, Standard, HQ, 4444, 4444 XQ) and all 5 Avid DNxHR profiles (LB, SQ, HQ, HQX, 444) across 8-bit, 10-bit, and 12-bit 4:2:2 / 4:4:4 planar YUV color transforms (`BT.709` / `BT.2020`), uncompressed 24-bit `pcm_s24le` audio, and `.mov` / OP-1a `.mxf` containers.

### Real-Time Collaborative Timeline Engine via CRDTs & P2P Sync (Milestone 28)
- **Decentralized Conflict-Free Sync (`rd-core::crdt` + `rd-collab`):** Hybrid Logical Clocks (`HlcTimestamp`), arbitrary-precision base-62 `FractionalIndex` track ordering, field-level `LwwRegister` convergence, resurrection-safe tombstones, `.reddart-crdt` CRC32 append-only delta WAL with torn-write recovery, serverless `reddart-p2p://offer/...` WebRTC SDP/ICE invite codes, non-blocking localhost/LAN `TcpP2pTransport` sockets, and Studio `LIVE SYNC` live peer cursors.

### Full Phase I–IV Creative Foundation Preserved
- **Phase IV AI Creative Suite:** On-device Log-Mel VAD + SubRip/WebVTT Subtitles, $O(1)$ Guided Filter Neural Portrait Matting & Virtual Green Screen, Kalman/RTS Video Stabilization, and Princen-Bradley STFT Wiener Neural Audio Denoising.
- **Phase I–III Core Engine:** Direct3D 12 / Vulkan DAG render compiler, 48 kHz WASAPI low-latency audio engine, Multi-GPU NVLink rendering, VST3/AU audio plugin hosting, AV1/HEVC hardware export, Optical Flow retiming, Nested Sequences, HDR/ACES color pipeline, and CRC32 WAL crash recovery.
a
---

## 2. System Requirements & Hardware Compatibility

### Windows Specifications:
- **Operating System:** Windows 10 (version 1903 or higher, 64-bit) or Windows 11.
- **Processor:** 64-bit x86_64 CPU with SSE4.2 support (Intel 8th+ Gen, AMD Ryzen).
- **Memory:** 16 GB DDR4/DDR5 RAM recommended for 4K and multi-layer nested workflows.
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
