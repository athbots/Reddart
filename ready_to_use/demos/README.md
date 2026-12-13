# Reddart v2.0.0 Consolidated Demo & Feature Video Library

All Reddart v2.0.0 showcase, walkthrough, and feature demonstration videos are consolidated in this single directory (`ready_to_use/demos/`), generated deterministically by `cargo run --release -p record-demo`.

## Flagship Walkthroughs & Studio Demos

| Video | Format | Description |
|---|---|---|
| [Reddart_Master_Showcase.mp4](Reddart_Master_Showcase.mp4) | 1920x1080 @ 60 fps (32s) | Complete end-to-end Commercial AI Studio flagship showcase |
| [Reddart_Master_Demo.mp4](Reddart_Master_Demo.mp4) | 1920x1080 @ 60 fps (32s) | Bundled studio sample media & workspace walkthrough |
| [Reddart_Controlled_Walkthrough.mp4](Reddart_Controlled_Walkthrough.mp4) | 1920x1080 @ 60 fps (32s) | Interactive UI cursor walkthrough across Edit, Color, AI, Live Sync & Deliver |
| [Reddart_Windows_Demo.mp4](Reddart_Windows_Demo.mp4) | 1920x1080 @ 60 fps (24s) | Condensed Windows Desktop highlight reel |

## Unique Feature Demonstrations (16 Videos)

| # | Feature Demo Video | Size | Feature Summary | Source Modules |
|---|---|---|---|---|
| 01 | [01_MultiTrack_NLE_Timeline_And_Tools.mp4](01_MultiTrack_NLE_Timeline_And_Tools.mp4) | 0.51 MB | MULTI-TRACK NLE TIMELINE & SPLINE KEYFRAMES | `rd-core::timeline + track + command + keyframe` |
| 02 | [02_GPU_Compositor_Masks_And_Color_ACES_LUT.mp4](02_GPU_Compositor_Masks_And_Color_ACES_LUT.mp4) | 0.67 MB | DIRECT3D 12 / VULKAN COMPOSITOR, MASKS & ACES 3D LUTS | `rd-render::compositor + rd-effects::{color,lut,mask}` |
| 03 | [03_WASAPI_48kHz_Audio_EQ_And_VST3.mp4](03_WASAPI_48kHz_Audio_EQ_And_VST3.mp4) | 0.80 MB | 48 KHZ LOW-LATENCY WASAPI MIXER, 4-BAND EQ & VST3 HOST | `rd-audio::{engine,mixer,eq,spectrum,plugin}` |
| 04 | [04_Offline_AI_Video_Director_And_BYOK.mp4](04_Offline_AI_Video_Director_And_BYOK.mp4) | 0.50 MB | 100% OFFLINE BUILT-IN GGUF AI BRAIN + DPAPI BYOK | `rd-agent::{provider,planner,secrets} + rd-ml::neural_runtime` |
| 05 | [05_Local_Whisper_STT_And_Transcript_Cutter.mp4](05_Local_Whisper_STT_And_Transcript_Cutter.mp4) | 0.48 MB | CANDLE WHISPER STT, TRANSCRIPT CUTTER & GPU SDF TITLES | `rd-ml::{whisper,neural_runtime,captions} + rd-render::text` |
| 06 | [06_Neural_Portrait_Matting_And_GreenScreen.mp4](06_Neural_Portrait_Matting_And_GreenScreen.mp4) | 0.64 MB | ONNX NEURAL PORTRAIT MATTING & VIRTUAL GREEN SCREEN | `rd-ml::{neural_runtime,segmentation} + rd-effects + compositor` |
| 07 | [07_AI_Video_Stabilization_Kalman_Deshake.mp4](07_AI_Video_Stabilization_Kalman_Deshake.mp4) | 0.81 MB | AI VIDEO STABILIZATION & KALMAN RTS SMOOTHING | `rd-ml::stabilize + rd-effects::video_stabilizer` |
| 08 | [08_Neural_Audio_Denoise_Wiener_Dehum.mp4](08_Neural_Audio_Denoise_Wiener_Dehum.mp4) | 0.91 MB | NEURAL AUDIO DENOISING, WIENER STFT & MAINS DE-HUMMING | `rd-ml::denoise + NeuralAudioDenoiserPlugin` |
| 09 | [09_AI_Generative_Inpaint_And_Auto_Reframe.mp4](09_AI_Generative_Inpaint_And_Auto_Reframe.mp4) | 0.74 MB | GENERATIVE VIDEO INPAINTING & SMART 9:16 AUTO REFRAME | `rd-ml::{inpainting,reframe,saliency}` |
| 10 | [10_Optical_Flow_Retiming_And_Nested_Sequences.mp4](10_Optical_Flow_Retiming_And_Nested_Sequences.mp4) | 0.74 MB | OPTICAL FLOW SLOW-MO RETIMING & NESTED SEQUENCES | `rd-render::{optical_flow,interpolate,graph} + CompoundClip` |
| 11 | [11_Wasm_Sandboxed_Plugin_Effects.mp4](11_Wasm_Sandboxed_Plugin_Effects.mp4) | 0.78 MB | SANDBOXED WEBASSEMBLY (WASM / WASI) EFFECT PLUGINS | `rd-effects::wasm + CompositorLayer::wasm_effect` |
| 12 | [12_3D_Ambisonics_And_Binaural_HRTF_Audio.mp4](12_3D_Ambisonics_And_Binaural_HRTF_Audio.mp4) | 0.70 MB | 3D AMBISONICS SPATIAL AUDIO & BINAURAL HRTF ENGINE | `rd-audio::ambisonics + rd-audio::spatial` |
| 13 | [13_ProRes_DNxHR_AV1_HDR10_Mastering.mp4](13_ProRes_DNxHR_AV1_HDR10_Mastering.mp4) | 0.46 MB | APPLE PRORES, AVID DNXHR, AV1 & HDR10 MASTERING PIPELINE | `rd-export::{intermediate,preset,pipeline}` |
| 14 | [14_CRDT_Realtime_P2P_Collaboration_LiveSync.mp4](14_CRDT_Realtime_P2P_Collaboration_LiveSync.mp4) | 0.48 MB | REAL-TIME CRDT COLLABORATIVE TIMELINE & P2P LIVE SYNC | `rd-core::crdt + rd-collab::{signaling,transport,session}` |
| 15 | [15_WAL_Crash_Recovery_And_Headless_CLI.mp4](15_WAL_Crash_Recovery_And_Headless_CLI.mp4) | 0.41 MB | CRC32 WAL CRASH RECOVERY & HEADLESS CLI AUTOMATION | `rd-core::journal + platforms/windows/src/main.rs` |
| 16 | [16_MSIX_Sandbox_And_MultiRes_Pipeline.mp4](16_MSIX_Sandbox_And_MultiRes_Pipeline.mp4) | 0.44 MB | MSIX WINDOWSAPPS SANDBOX & MULTI-RES PORTRAIT/4K PIPELINE | `rd-core::paths + platforms/windows/src/app.rs + AppxManifest.xml` |
