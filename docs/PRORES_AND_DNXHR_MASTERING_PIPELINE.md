# Native Apple ProRes & Avid DNxHR Intermediate Mastering Codec Pipeline

Reddart's professional mastering pipeline provides visually lossless, intra-frame intermediate encoding and high-bit-depth planar color transforms for cinema finishing, VFX round-tripping, and broadcast delivery.

---

## 1. Architecture Overview

The mastering subsystem spans `rd_export::intermediate`, `rd_export::preset`, and `rd_export::pipeline`:

1. **High-Bit-Depth Planar YUV Engine (`rd_export::intermediate`):**
   - `PlanarYuvFrame` container supporting 8-bit, 10-bit, and 12-bit sample precision packed in little-endian (`u16::to_le_bytes`).
   - `ChromaSubsampling`: `Yuv420` (4:2:0), `Yuv422` (4:2:2 horizontal box decimation), and `Yuv444` (4:4:4 full-resolution chroma).
   - `ColorMatrix`: ITU-R BT.709 (`Kr = 0.2126, Kb = 0.0722`) and ITU-R BT.2020 (`Kr = 0.2627, Kb = 0.0593`).
   - `ColorRange`: SMPTE `Studio` legal swing (`[64, 940]` luma / `[64, 960]` chroma for 10-bit; `[256, 3760]` / `[256, 3840]` for 12-bit) and `Full` range quantization.
   - Bidirectional transforms: `rgba8_to_planar_yuv` and `planar_yuv_to_rgba8`.

2. **Supported Mastering Codec Profiles (`rd_export::preset`):**
   - **Apple ProRes (`ProResProfile` / SMPTE RDD 36):**
     - `Proxy` (`apco`, profile 0): 10-bit 4:2:2 offline editorial (~45 Mbps @ 1080p29.97).
     - `Lt` (`apcs`, profile 1): 10-bit 4:2:2 lightweight editorial (~102 Mbps @ 1080p29.97).
     - `Standard` (`apcn`, profile 2): 10-bit 4:2:2 broadcast intermediate (~147 Mbps @ 1080p29.97).
     - `Hq` (`apch`, profile 3): 10-bit 4:2:2 visually lossless broadcast master (~220 Mbps @ 1080p29.97).
     - `FourFourFourFour` (`ap4h`, profile 4): 10-bit 4:4:4 VFX/grading master (~330 Mbps @ 1080p29.97).
     - `FourFourFourFourXq` (`ap4x`, profile 5): 12-bit 4:4:4 extreme dynamic range master (~500 Mbps @ 1080p29.97).
   - **Avid DNxHR (`DnxhrProfile` / SMPTE VC-3):**
     - `Lb` (`dnxhr_lb`, ID 1): 8-bit 4:2:2 Low Bandwidth proxy (~42 Mbps @ 1080p29.97).
     - `Sq` (`dnxhr_sq`, ID 2): 8-bit 4:2:2 Standard Quality (~145 Mbps @ 1080p29.97).
     - `Hq` (`dnxhr_hq`, ID 3): 8-bit 4:2:2 High Quality (~220 Mbps @ 1080p29.97).
     - `Hqx` (`dnxhr_hqx`, ID 4): 10-bit 4:2:2 High Quality Extended (~220 Mbps @ 1080p29.97).
     - `FourFourFour` (`dnxhr_444`, ID 5): 12-bit / 10-bit 4:4:4 Cinema/VFX master (~440 Mbps @ 1080p29.97).

3. **Mastering Containers & Uncompressed Audio (`IntermediateContainer`):**
   - **QuickTime (`.mov`)** with Apple vendor tag (`-vendor apl0`) for ProRes and uncompressed 24-bit 48 kHz PCM (`pcm_s24le`) audio.
   - **Material eXchange Format (`.mxf` OP-1a)** for broadcast Avid/NLE interchange with uncompressed `pcm_s24le` audio.

4. **Pipeline Integration (`rd_export::pipeline`):**
   - `select_encoder` and `select_encoder_for_profile` map `"prores"` / `"prores_ks"` to `prores_ks` and `"dnxhr"` / `"dnxhd"` to `dnxhd`, with `supports_10bit` and `supports_12bit` capability predicates.
   - `ExportJob::probe_file` returns enriched `MediaProbeResult` metadata including `video_codec`, `audio_codec`, `pix_fmt`, `profile`, `bit_depth`, `audio_channels`, and `audio_sample_rate`.
   - Automatic color metadata signaling (`bt709`, `bt2020_pq`, `bt2020_hlg`, `dci_p3`) without lossy bitrate throttling on constant-quantizer intra-frame mastering codecs.

---

## 2. Verification Matrix

All features are verified by unit tests in `crates/rd-export/src/intermediate.rs` and integration tests in `crates/rd-export/tests/prores_dnxhr_mastering_test.rs`:

| Test Suite | Verified Invariant |
|---|---|
| `test_prores_profile_metadata_and_fourcc` | FourCC tags (`apco`..`ap4x`), profile IDs, chroma formats, resolution-scaled bitrates. |
| `test_dnxhr_profile_metadata_and_fourcc` | VC-3 profile IDs (`dnxhr_lb`..`dnxhr_444`), bit depths (8/10/12), `AVdh` FourCC. |
| `test_mastering_preset_constructors` | All 11 ProRes/DNxHR preset constructors, `.mov`/`.mxf` extensions, `pcm_s24le` audio defaults. |
| `test_planar_yuv_frame_conversions_and_subsampling` | 10-bit 4:2:2 Studio BT.709/BT.2020 and 12-bit 4:4:4 Full Range roundtrip accuracy. |
| `test_real_prores_mastering_export_and_probe` | Real QuickTime `.mov` ProRes 422 HQ encode & `ffprobe` (`yuv422p10le`, 10-bit, `pcm_s24le` 48 kHz). |
| `test_real_prores_4444_export_and_probe` | Real QuickTime `.mov` ProRes 4444 encode & `ffprobe` (`yuv444p10le`, 10-bit). |
| `test_real_dnxhr_hqx_mxf_export_and_probe` | Real `.mxf` OP-1a DNxHR HQX encode & `ffprobe` (`yuv422p10le`, 10-bit, `pcm_s24le`). |
| `test_real_dnxhr_444_export_and_probe` | Real QuickTime `.mov` DNxHR 444 encode & `ffprobe` (`yuv444p10le`). |
