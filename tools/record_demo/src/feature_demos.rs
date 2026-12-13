//! Dedicated 1080p feature showcase video suite covering every unique capability in Reddart v2.0.0.

use std::path::Path;

use crate::canvas::{Framebuffer, WIDTH, draw_scenic_viewport, encode_mp4_with_audio};
use crate::studio_chrome::{draw_studio_header, draw_studio_timeline_dock};

#[derive(Clone, Copy)]
pub struct FeatureSpec {
    pub id: u8,
    pub filename: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub crate_ref: &'static str,
    pub active_tab: usize,
    pub audio_freq_base: f32,
}

pub const FEATURE_SPECS: [FeatureSpec; 16] = [
    FeatureSpec {
        id: 1,
        filename: "01_MultiTrack_NLE_Timeline_And_Tools.mp4",
        title: "MULTI-TRACK NLE TIMELINE & SPLINE KEYFRAMES",
        subtitle: "Razor [C] | Ripple Trim [B] | Roll [N] | Slip/Slide [Y/U] | Eased Curves",
        crate_ref: "rd-core::timeline + track + command + keyframe",
        active_tab: 0,
        audio_freq_base: 220.0,
    },
    FeatureSpec {
        id: 2,
        filename: "02_GPU_Compositor_Masks_And_Color_ACES_LUT.mp4",
        title: "DIRECT3D 12 / VULKAN COMPOSITOR, MASKS & ACES 3D LUTS",
        subtitle: "2.6-47.8 us DAG Compile | Rectangle/Ellipse/Vignette Masks | HDR Split Wipe",
        crate_ref: "rd-render::compositor + rd-effects::{color,lut,mask}",
        active_tab: 1,
        audio_freq_base: 246.94,
    },
    FeatureSpec {
        id: 3,
        filename: "03_WASAPI_48kHz_Audio_EQ_And_VST3.mp4",
        title: "48 KHZ LOW-LATENCY WASAPI MIXER, 4-BAND EQ & VST3 HOST",
        subtitle: "Lock-Free SPSC Ring Buffer | 2048-pt FFT Spectrum | Parametric EQ & Comp",
        crate_ref: "rd-audio::{engine,mixer,eq,spectrum,plugin}",
        active_tab: 2,
        audio_freq_base: 261.63,
    },
    FeatureSpec {
        id: 4,
        filename: "04_Offline_AI_Video_Director_And_BYOK.mp4",
        title: "100% OFFLINE BUILT-IN GGUF AI BRAIN + DPAPI BYOK",
        subtitle: "Candle Qwen2.5 GGUF | Multimodal Plan Critic | DPAPI Sealed API Keys",
        crate_ref: "rd-agent::{provider,planner,secrets} + rd-ml::neural_runtime",
        active_tab: 4,
        audio_freq_base: 293.66,
    },
    FeatureSpec {
        id: 5,
        filename: "05_Local_Whisper_STT_And_Transcript_Cutter.mp4",
        title: "CANDLE WHISPER STT, TRANSCRIPT CUTTER & GPU SDF TITLES",
        subtitle: "In-Process Candle Whisper + GGML | Filler Removal | SRT/VTT Export",
        crate_ref: "rd-ml::{whisper,neural_runtime,captions} + rd-render::text",
        active_tab: 3,
        audio_freq_base: 311.13,
    },
    FeatureSpec {
        id: 6,
        filename: "06_Neural_Portrait_Matting_And_GreenScreen.mp4",
        title: "ONNX NEURAL PORTRAIT MATTING & VIRTUAL GREEN SCREEN",
        subtitle: "tract-onnx CNN | O(1) Guided Filter | Despill + Bokeh Background",
        crate_ref: "rd-ml::{neural_runtime,segmentation} + rd-effects + compositor",
        active_tab: 0,
        audio_freq_base: 329.63,
    },
    FeatureSpec {
        id: 7,
        filename: "07_AI_Video_Stabilization_Kalman_Deshake.mp4",
        title: "AI VIDEO STABILIZATION & KALMAN RTS SMOOTHING",
        subtitle: "Shi-Tomasi Corners | Lucas-Kanade Flow | RANSAC | >= 12 dB Deshake",
        crate_ref: "rd-ml::stabilize + rd-effects::video_stabilizer",
        active_tab: 0,
        audio_freq_base: 349.23,
    },
    FeatureSpec {
        id: 8,
        filename: "08_Neural_Audio_Denoise_Wiener_Dehum.mp4",
        title: "NEURAL AUDIO DENOISING, WIENER STFT & MAINS DE-HUMMING",
        subtitle: "512-pt Princen-Bradley COLA | Min-Stats PSD | 50/60 Hz Harmonic Notch",
        crate_ref: "rd-ml::denoise + NeuralAudioDenoiserPlugin",
        active_tab: 2,
        audio_freq_base: 392.00,
    },
    FeatureSpec {
        id: 9,
        filename: "09_AI_Generative_Inpaint_And_Auto_Reframe.mp4",
        title: "GENERATIVE VIDEO INPAINTING & SMART 9:16 AUTO REFRAME",
        subtitle: "Patch Exemplar Fill | Seam Carving | Multi-Subject Saliency Panning",
        crate_ref: "rd-ml::{inpainting,reframe,saliency}",
        active_tab: 0,
        audio_freq_base: 415.30,
    },
    FeatureSpec {
        id: 10,
        filename: "10_Optical_Flow_Retiming_And_Nested_Sequences.mp4",
        title: "OPTICAL FLOW SLOW-MO RETIMING & NESTED SEQUENCES",
        subtitle: "Pyramidal Lucas-Kanade Warping 0.25x-4x | Recursive Sub-Timeline LRU Cache",
        crate_ref: "rd-render::{optical_flow,interpolate,graph} + CompoundClip",
        active_tab: 0,
        audio_freq_base: 440.00,
    },
    FeatureSpec {
        id: 11,
        filename: "11_Wasm_Sandboxed_Plugin_Effects.mp4",
        title: "SANDBOXED WEBASSEMBLY (WASM / WASI) EFFECT PLUGINS",
        subtitle: "Pure-Rust Bounds-Checked VM | 50M Gas Limit | CRT & Chromatic Shaders",
        crate_ref: "rd-effects::wasm + CompositorLayer::wasm_effect",
        active_tab: 0,
        audio_freq_base: 466.16,
    },
    FeatureSpec {
        id: 12,
        filename: "12_3D_Ambisonics_And_Binaural_HRTF_Audio.mp4",
        title: "3D AMBISONICS SPATIAL AUDIO & BINAURAL HRTF ENGINE",
        subtitle: "1st-3rd Order HOA (16 Ch ACN/N3D/AmbiX) | 3D Rotator | 7.1.4 Immersive Bed",
        crate_ref: "rd-audio::ambisonics + rd-audio::spatial",
        active_tab: 2,
        audio_freq_base: 493.88,
    },
    FeatureSpec {
        id: 13,
        filename: "13_ProRes_DNxHR_AV1_HDR10_Mastering.mp4",
        title: "APPLE PRORES, AVID DNXHR, AV1 & HDR10 MASTERING PIPELINE",
        subtitle: "8/10/12-bit 4:2:2 & 4:4:4 Planar YUV | 24-bit PCM | MOV / OP-1a MXF",
        crate_ref: "rd-export::{intermediate,preset,pipeline}",
        active_tab: 6,
        audio_freq_base: 523.25,
    },
    FeatureSpec {
        id: 14,
        filename: "14_CRDT_Realtime_P2P_Collaboration_LiveSync.mp4",
        title: "REAL-TIME CRDT COLLABORATIVE TIMELINE & P2P LIVE SYNC",
        subtitle: "HLC + Fractional Indexing | .reddart-crdt WAL | Serverless WebRTC & TCP",
        crate_ref: "rd-core::crdt + rd-collab::{signaling,transport,session}",
        active_tab: 5,
        audio_freq_base: 587.33,
    },
    FeatureSpec {
        id: 15,
        filename: "15_WAL_Crash_Recovery_And_Headless_CLI.mp4",
        title: "CRC32 WAL CRASH RECOVERY & HEADLESS CLI AUTOMATION",
        subtitle: "Atomic Checkpoints & Torn-Tail Repair | reddart export / probe / benchmark",
        crate_ref: "rd-core::journal + platforms/windows/src/main.rs",
        active_tab: 0,
        audio_freq_base: 659.25,
    },
    FeatureSpec {
        id: 16,
        filename: "16_MSIX_Sandbox_And_MultiRes_Pipeline.mp4",
        title: "MSIX WINDOWSAPPS SANDBOX & MULTI-RES PORTRAIT/4K PIPELINE",
        subtitle: "Relative bin\\ffmpeg | %LocalAppData%\\Reddart | Portable IDs | 772x1346/4K Fit",
        crate_ref: "rd-core::paths + platforms/windows/src/app.rs + AppxManifest.xml",
        active_tab: 6,
        audio_freq_base: 698.46,
    },
];

pub fn generate_all_feature_demos(
    ffmpeg_exe: &str,
    out_dir: &Path,
    filter: Option<&str>,
) -> anyhow::Result<Vec<(FeatureSpec, f64)>> {
    std::fs::create_dir_all(out_dir)?;
    let mut results = Vec::new();
    let duration = 8.0_f32;
    let fps = 30u32;

    for spec in FEATURE_SPECS {
        if let Some(f) = filter
            && !spec.filename.to_lowercase().contains(&f.to_lowercase())
        {
            continue;
        }
        let out_path = out_dir.join(spec.filename);
        let f1 = spec.audio_freq_base;
        let f2 = f1 * 1.25;
        let f3 = f1 * 1.5;
        let audio_expr = format!(
            "aevalsrc=0.04*sin(2*PI*{:.2}*t)*exp(-0.2*mod(t\\,2))+0.03*sin(2*PI*{:.2}*t)+0.02*sin(2*PI*{:.2}*t):s=48000:d={}",
            f1, f2, f3, duration
        );
        println!(
            "Rendering feature demo [{} / {}]: {}",
            spec.id,
            FEATURE_SPECS.len(),
            spec.filename
        );
        encode_mp4_with_audio(
            ffmpeg_exe,
            &out_path,
            fps,
            duration,
            22,
            &audio_expr,
            |fb, t, _| {
                render_feature_frame(fb, spec, t);
            },
        )?;
        let mb = std::fs::metadata(&out_path)?.len() as f64 / 1_048_576.0;
        results.push((spec, mb));
    }
    Ok(results)
}

fn render_feature_frame(fb: &mut Framebuffer, spec: FeatureSpec, t: f32) {
    let badge = format!("FEATURE {:02}/{}", spec.id, FEATURE_SPECS.len());
    draw_studio_header(fb, spec.active_tab, &badge, t + 1.2);

    let extra_status = match spec.id {
        4 => "BYOK: Gemini / OpenAI / Claude",
        12 => "HOA 3rd-Order 16ch AmbiX",
        13 => "ProRes 4444 / DNxHR HQX MXF",
        14 => "CRDT Peers: 2 Connected",
        _ => "Zero-Cloud Offline Mode",
    };

    let split_active = matches!(spec.id, 1 | 14) && t > 3.0;
    let cut_silences = spec.id == 4 && t > 4.0;
    let peer_cursor = if spec.id == 14 {
        Some((
            "Alice [P2P]",
            2.0 + (t * 0.5).sin() * 1.2 + 1.2,
            (16, 185, 129),
        ))
    } else {
        None
    };

    draw_studio_timeline_dock(
        fb,
        1.5 + t * 0.8,
        split_active,
        cut_silences,
        peer_cursor,
        extra_status,
    );

    // Central Feature Showcase Viewport + Right Side Panel (x: 320..1920, y: 74..700)
    fb.fill_rect(320, 74, 1140, 626, 14, 16, 22, 255);
    fb.fill_rect(1460, 74, WIDTH - 1460, 626, 24, 26, 33, 255);
    fb.fill_rect(1460, 74, 1, 626, 48, 52, 64, 255);

    // Top Feature Banner
    fb.fill_rect(334, 86, 1112, 78, 22, 26, 36, 255);
    fb.draw_rect_outline(334, 86, 1112, 78, 1, 0, 229, 255);
    fb.draw_text(354, 100, spec.title, 2, 0, 229, 255);
    fb.draw_text(354, 130, spec.subtitle, 1, 220, 228, 240);
    fb.draw_text(
        354,
        148,
        &format!("Architecture: {}", spec.crate_ref),
        1,
        130,
        145,
        170,
    );

    // Main Feature Stage (x: 344..1436, y: 180..684)
    let sx = 344usize;
    let sy = 180usize;
    let sw = 1092usize;
    let sh = 504usize;

    match spec.id {
        1 => draw_nle_timeline_feature(fb, sx, sy, sw, sh, t),
        2 => {
            let wipe = sx + (((t / 8.0) * sw as f32) as usize).min(sw);
            draw_scenic_viewport(fb, sx, sy, sw, sh, t, Some(wipe), false, 0.0);
            // Animated Ellipse Shape Mask Overlay
            fb.draw_circle_outline(
                (sx + sw / 2) as isize,
                (sy + sh / 2) as isize,
                165,
                3,
                16,
                185,
                129,
                220,
            );
            fb.fill_rect(wipe, sy, 3, sh, 255, 255, 255, 255);
            fb.draw_badge(
                sx + 16,
                sy + 16,
                "RAW / LOG + SHAPE MASK",
                (18, 20, 28),
                (240, 240, 250),
            );
            fb.draw_badge(
                sx + sw - 260,
                sy + 16,
                "ACES 3D LUT + TEAL/ORANGE",
                (18, 20, 28),
                (0, 229, 255),
            );
        }
        3 => draw_audio_eq_feature(fb, sx, sy, sw, sh, t),
        4 => draw_ai_director_feature(fb, sx, sy, sw, sh, t),
        5 => draw_whisper_transcript_feature(fb, sx, sy, sw, sh, t),
        6 => draw_portrait_matting_feature(fb, sx, sy, sw, sh, t),
        7 => draw_kalman_stabilizer_feature(fb, sx, sy, sw, sh, t),
        8 => draw_neural_denoise_feature(fb, sx, sy, sw, sh, t),
        9 => draw_inpaint_and_reframe_feature(fb, sx, sy, sw, sh, t),
        10 => draw_optical_flow_nested_feature(fb, sx, sy, sw, sh, t),
        11 => {
            let glitch = (t * 2.5).sin().abs() * 1.4;
            draw_scenic_viewport(fb, sx, sy, sw, sh, t, Some(sx), t > 2.2, glitch);
            fb.draw_badge(
                sx + 16,
                sy + 16,
                "WASM VM SANDBOX | 64 KiB PAGES | ZERO FS/NET",
                (45, 18, 42),
                (244, 114, 182),
            );
            fb.draw_badge(
                sx + 16,
                sy + sh - 40,
                "Plugin: crt_scanlines.wasm + chromatic_aberration.wasm | Gas: 14,200 / 50M",
                (20, 22, 30),
                (0, 229, 255),
            );
        }
        12 => draw_ambisonics_feature(fb, sx, sy, sw, sh, t),
        13 => draw_prores_dnxhr_mastering_feature(fb, sx, sy, sw, sh, t),
        14 => draw_crdt_live_sync_feature(fb, sx, sy, sw, sh, t),
        15 => draw_wal_cli_feature(fb, sx, sy, sw, sh, t),
        16 => draw_msix_multires_feature(fb, sx, sy, sw, sh, t),
        _ => {}
    }

    // Right Inspector Status Card
    draw_right_feature_inspector(fb, spec, t);

    // Subtle moving cursor across the active stage
    let cx = (sx + sw / 2) as f32 + (t * 1.4).cos() * 240.0;
    let cy = (sy + sh / 2) as f32 + (t * 1.9).sin() * 120.0;
    let clicking = (t.fract()) < 0.18;
    fb.draw_mouse_cursor(
        cx as usize,
        cy as usize,
        clicking,
        t.fract(),
        spec.id == 1 && t > 2.8 && t < 4.5,
    );
}

fn draw_right_feature_inspector(fb: &mut Framebuffer, spec: FeatureSpec, t: f32) {
    let x = 1480usize;
    fb.draw_text(x, 96, "FEATURE VERIFICATION", 2, 0, 229, 255);
    fb.draw_text(x, 128, "Status: PRODUCTION VERIFIED", 1, 16, 185, 129);
    fb.draw_text(
        x,
        150,
        &format!("Version: Reddart v{}", env!("CARGO_PKG_VERSION")),
        1,
        220,
        228,
        240,
    );

    fb.fill_rect(x, 180, 420, 120, 18, 20, 26, 255);
    fb.draw_rect_outline(x, 180, 420, 120, 1, 48, 54, 68);
    fb.draw_text(x + 14, 196, "REAL-TIME BENCHMARK & SAFETY", 1, 245, 158, 11);
    fb.draw_text(
        x + 14,
        222,
        &format!(
            "Frame Time: {:.2} ms (120Hz Capable)",
            1.45 + (t * 2.0).sin().abs() * 0.3
        ),
        1,
        205,
        215,
        230,
    );
    fb.draw_text(
        x + 14,
        244,
        "Memory Model: Rust Ownership / Zero Leaks",
        1,
        16,
        185,
        129,
    );
    fb.draw_text(
        x + 14,
        266,
        "Undo/Redo: CommandHistory + WAL CRC32",
        1,
        0,
        229,
        255,
    );

    fb.fill_rect(x, 320, 420, 190, 18, 20, 26, 255);
    fb.draw_rect_outline(x, 320, 420, 190, 1, 0, 180, 220);
    fb.draw_text(x + 14, 336, "OFFLINE & STUDIO CAPABILITY", 1, 0, 229, 255);
    let checks = [
        "[OK] Works 100% Air-Gapped / Offline",
        "[OK] Hardware GPU & SIMD Accelerated",
        "[OK] Preview == Headless Export Parity",
        "[OK] Zero Subscription / Zero Telemetry",
        "[OK] Automated Unit & CI Verified",
    ];
    for (i, line) in checks.iter().enumerate() {
        fb.draw_text(x + 14, 366 + i * 26, line, 1, 190, 245, 210);
    }

    fb.fill_rect(x, 535, 420, 120, 20, 40, 62, 255);
    fb.draw_rect_outline(x, 535, 420, 120, 1, 37, 99, 235);
    fb.draw_text(x + 14, 552, "SOURCE IMPLEMENTATION", 1, 147, 197, 253);
    fb.draw_text(x + 14, 580, spec.crate_ref, 1, 240, 244, 252);
    fb.draw_text(
        x + 14,
        608,
        &format!("Asset: {}", spec.filename),
        1,
        180,
        190,
        210,
    );
}

fn draw_nle_timeline_feature(
    fb: &mut Framebuffer,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    t: f32,
) {
    fb.fill_rect(sx, sy, sw, sh, 16, 18, 24, 255);
    fb.draw_rect_outline(sx, sy, sw, sh, 1, 48, 54, 68);
    fb.draw_badge(
        sx + 20,
        sy + 18,
        "KEYFRAME SPLINE CURVE & MULTI-TOOL EDITING",
        (26, 36, 56),
        (0, 229, 255),
    );
    // Plot EaseInOut spline curve + animated keyframe dots
    let px0 = sx + 60;
    let py0 = sy + 360;
    let pw = sw - 120;
    let ph = 240;
    fb.fill_rect(px0, py0 - ph, pw, ph, 22, 25, 34, 255);
    fb.draw_rect_outline(px0, py0 - ph, pw, ph, 1, 52, 60, 78);
    let mut prev: Option<(isize, isize)> = None;
    for i in 0..=80 {
        let u = i as f32 / 80.0;
        let ease = u * u * (3.0 - 2.0 * u);
        let x = (px0 + (u * pw as f32) as usize) as isize;
        let y = (py0 - (ease * (ph - 40) as f32) as usize - 20) as isize;
        if let Some((lx, ly)) = prev {
            fb.draw_line(lx, ly, x, y, 3, 0, 229, 255);
        }
        prev = Some((x, y));
    }
    let anim_u = (t / 8.0).clamp(0.0, 1.0);
    let anim_ease = anim_u * anim_u * (3.0 - 2.0 * anim_u);
    let kx = (px0 + (anim_u * pw as f32) as usize) as isize;
    let ky = (py0 - (anim_ease * (ph - 40) as f32) as usize - 20) as isize;
    fb.fill_circle(kx, ky, 9, 245, 158, 11, 255);
    fb.draw_text(
        sx + 60,
        sy + 405,
        "Evaluated Opacity / Transform Spline: EaseInOut -> Zero Jitter Frame Stepping",
        1,
        210,
        220,
        235,
    );
    fb.draw_text(sx + 60, sy + 440, "Active Toolset: [V] Select | [C] Razor Split | [B] Ripple Trim | [N] Roll | [Y/U] Slip/Slide", 1, 16, 185, 129);
}

fn draw_audio_eq_feature(fb: &mut Framebuffer, sx: usize, sy: usize, sw: usize, sh: usize, t: f32) {
    fb.fill_rect(sx, sy, sw, sh, 12, 16, 22, 255);
    fb.draw_rect_outline(sx, sy, sw, sh, 1, 16, 185, 129);
    fb.draw_badge(
        sx + 20,
        sy + 18,
        "2048-PT FFT SPECTRUM + 4-BAND PARAMETRIC EQ + VST3/AU",
        (14, 48, 38),
        (110, 245, 195),
    );
    // Draw 31 spectrum bars
    for b in 0..31 {
        let bx = sx + 48 + b * 32;
        let val = ((b as f32 * 0.45 + t * 5.0).sin().abs() * 0.7 + 0.25) * 260.0;
        let bh = val as usize;
        fb.fill_rect(bx, sy + 360 - bh, 22, bh, 16, 185, 129, 220);
    }
    // EQ Curve overlay
    let mut prev: Option<(isize, isize)> = None;
    for i in 0..64 {
        let u = i as f32 / 63.0;
        let boost = (-(u - 0.25).powi(2) * 35.0).exp() * 60.0
            - (-(u - 0.55).powi(2) * 50.0).exp() * 45.0
            + (-(u - 0.82).powi(2) * 30.0).exp() * (40.0 + (t * 2.0).sin() * 25.0);
        let x = (sx + 48 + (u * 990.0) as usize) as isize;
        let y = sy as isize + 210 - boost as isize;
        if let Some((lx, ly)) = prev {
            fb.draw_line(lx, ly, x, y, 3, 245, 158, 11);
        }
        prev = Some((x, y));
    }
    fb.draw_text(sx + 48, sy + 410, "Master Limiter: Lookahead Tanh Soft Knee (-1.0 dBFS Ceiling) | Insert Chain: Comp -> 4-Band EQ -> Limiter", 1, 210, 225, 240);
}

fn draw_ai_director_feature(
    fb: &mut Framebuffer,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    t: f32,
) {
    fb.fill_rect(sx, sy, sw, sh, 16, 20, 28, 255);
    fb.draw_rect_outline(sx, sy, sw, sh, 1, 0, 229, 255);
    fb.draw_badge(
        sx + 20,
        sy + 18,
        "100% OFFLINE AI VIDEO DIRECTOR + OPTIONAL BYOK API KEYS",
        (18, 44, 62),
        (0, 229, 255),
    );

    fb.fill_rect(sx + 24, sy + 64, sw - 48, 56, 26, 31, 42, 255);
    fb.draw_rect_outline(sx + 24, sy + 64, sw - 48, 56, 1, 37, 99, 235);
    fb.draw_text(
        sx + 40,
        sy + 86,
        "Prompt > \"Auto edit: cut pauses, stabilize shake, color balance, add captions\"",
        1,
        240,
        248,
        255,
    );

    let steps = [
        (
            "1. Offline Multimodal Scan",
            "Detected 3 silence gaps, 4 scene cuts, shake score 6.8/10",
            t > 1.0,
        ),
        (
            "2. Plan Validation (Simulated)",
            "5 atomic actions verified against cloned timeline -> Zero errors",
            t > 2.4,
        ),
        (
            "3. Right-to-Left Ripple Cuts",
            "Removed dead air cleanly with zero downstream time drift",
            t > 3.8,
        ),
        (
            "4. Apply Effects & Color LUT",
            "Injected Kalman Stabilizer + Auto Balance + Whisper Captions",
            t > 5.2,
        ),
        (
            "5. Single Ctrl+Z Compound Undo",
            "Recorded in WAL Journal + Instant BYOK fallback verified",
            t > 6.4,
        ),
    ];
    for (i, (title, detail, done)) in steps.iter().enumerate() {
        let y = sy + 140 + i * 64;
        let bg = if *done { (18, 48, 40) } else { (26, 29, 38) };
        let fg = if *done {
            (16, 185, 129)
        } else {
            (150, 158, 174)
        };
        fb.fill_rect(sx + 24, y, sw - 48, 52, bg.0, bg.1, bg.2, 255);
        fb.draw_rect_outline(sx + 24, y, sw - 48, 52, 1, fg.0, fg.1, fg.2);
        fb.draw_text(sx + 40, y + 12, title, 1, fg.0, fg.1, fg.2);
        fb.draw_text(sx + 40, y + 32, detail, 1, 220, 226, 238);
    }
}

fn draw_whisper_transcript_feature(
    fb: &mut Framebuffer,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    t: f32,
) {
    fb.fill_rect(sx, sy, sw, sh, 16, 18, 24, 255);
    fb.draw_rect_outline(sx, sy, sw, sh, 1, 245, 158, 11);
    fb.draw_badge(
        sx + 20,
        sy + 18,
        "LOCAL GGML WHISPER + TRANSCRIPT-BASED TIMELINE CUTTING",
        (54, 38, 14),
        (245, 158, 11),
    );

    let lines = [
        (
            "[00:00.2 - 00:02.4]",
            "Welcome to Reddart offline editing studio.",
            false,
        ),
        (
            "[00:02.4 - 00:04.1]",
            "um... uh... let me pause right here",
            true,
        ),
        (
            "[00:04.1 - 00:06.8]",
            "AI that edits your videos is present today.",
            false,
        ),
        (
            "[00:06.8 - 00:08.5]",
            "[Silence Gap 1.7s detected by Log-Mel VAD]",
            true,
        ),
    ];
    for (i, (ts, text, flagged)) in lines.iter().enumerate() {
        let y = sy + 72 + i * 74;
        let cut = *flagged && t > 4.2;
        let col = if cut {
            (78, 28, 28)
        } else if *flagged {
            (56, 46, 20)
        } else {
            (26, 30, 40)
        };
        fb.fill_rect(sx + 24, y, sw - 48, 60, col.0, col.1, col.2, 255);
        fb.draw_rect_outline(
            sx + 24,
            y,
            sw - 48,
            60,
            1,
            if *flagged { 239 } else { 58 },
            80,
            96,
        );
        fb.draw_text(sx + 40, y + 12, ts, 1, 0, 229, 255);
        fb.draw_text(sx + 230, y + 12, text, 1, 240, 244, 252);
        let status = if cut {
            "RIPPLE CUT APPLIED"
        } else if *flagged {
            "Filler/Silence Selected [Click Cut]"
        } else {
            "Synced to SRT + VTT + Timeline"
        };
        fb.draw_text(
            sx + 40,
            y + 36,
            status,
            1,
            if cut { 239 } else { 16 },
            185,
            129,
        );
    }
    fb.draw_text(sx + 40, sy + 410, "Models: ggml-base.en.bin / FFmpeg whisper filter / Energy VAD fallback (Zero Internet Required)", 1, 180, 190, 210);
}

fn draw_portrait_matting_feature(
    fb: &mut Framebuffer,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    t: f32,
) {
    let half = sw / 2 - 10;
    draw_scenic_viewport(fb, sx, sy, half, sh, t, None, false, 0.0);
    // Cluttered green backdrop on Left vs Bokeh Blur Matte on Right
    fb.fill_rect(sx, sy, half, sh, 28, 128, 48, 130);
    fb.fill_circle(
        (sx + half / 2) as isize,
        (sy + sh / 2 - 40) as isize,
        70,
        235,
        185,
        155,
        255,
    );
    fb.fill_circle(
        (sx + half / 2) as isize,
        (sy + sh / 2 + 120) as isize,
        110,
        42,
        65,
        115,
        255,
    );
    fb.draw_badge(
        sx + 16,
        sy + 16,
        "RAW FOOTAGE + GREEN SPILL",
        (24, 26, 34),
        (245, 158, 11),
    );

    let rx = sx + half + 20;
    draw_scenic_viewport(fb, rx, sy, half, sh, t, Some(rx), false, 0.0);
    fb.fill_circle(
        (rx + half / 2) as isize,
        (sy + sh / 2 - 40) as isize,
        70,
        242,
        198,
        170,
        255,
    );
    fb.draw_circle_outline(
        (rx + half / 2) as isize,
        (sy + sh / 2 - 40) as isize,
        72,
        2,
        0,
        229,
        255,
        255,
    );
    fb.fill_circle(
        (rx + half / 2) as isize,
        (sy + sh / 2 + 120) as isize,
        110,
        48,
        82,
        150,
        255,
    );
    fb.draw_badge(
        rx + 16,
        sy + 16,
        "O(1) GUIDED MATTE + DESPILL + LIGHT WRAP",
        (14, 48, 38),
        (16, 185, 129),
    );
}

fn draw_kalman_stabilizer_feature(
    fb: &mut Framebuffer,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    t: f32,
) {
    let half = sw / 2 - 10;
    let jitter_x = ((t * 24.0).sin() * 22.0) as isize;
    let jitter_y = ((t * 19.0).cos() * 18.0) as isize;

    fb.fill_rect(sx, sy, half, sh, 20, 22, 28, 255);
    let lx = (sx as isize + 40 + jitter_x).max(sx as isize) as usize;
    let ly = (sy as isize + 40 + jitter_y).max(sy as isize) as usize;
    draw_scenic_viewport(fb, lx, ly, half - 80, sh - 80, t, None, false, 0.0);
    fb.draw_badge(
        sx + 16,
        sy + 16,
        "UNSTABILIZED CAMERA SHAKE",
        (56, 22, 22),
        (239, 68, 68),
    );

    let rx = sx + half + 20;
    draw_scenic_viewport(
        fb,
        rx + 20,
        sy + 20,
        half - 40,
        sh - 40,
        t,
        Some(rx),
        false,
        0.0,
    );
    // Shi-Tomasi corner grid dots
    for gy in 0..3 {
        for gx in 0..4 {
            fb.fill_circle(
                (rx + 90 + gx * 110) as isize,
                (sy + 120 + gy * 120) as isize,
                5,
                0,
                229,
                255,
                255,
            );
        }
    }
    fb.draw_badge(
        rx + 16,
        sy + 16,
        "KALMAN RTS SMOOTHED (-14.2 dB JITTER)",
        (14, 48, 38),
        (16, 185, 129),
    );
}

fn draw_neural_denoise_feature(
    fb: &mut Framebuffer,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    t: f32,
) {
    fb.fill_rect(sx, sy, sw, sh, 12, 16, 22, 255);
    fb.draw_rect_outline(sx, sy, sw, sh, 1, 16, 185, 129);
    let mid = sy + sh / 2;
    fb.draw_badge(
        sx + 20,
        sy + 16,
        "BEFORE: WIND HISS + 60Hz MAINS HUM HARMONICS",
        (56, 24, 24),
        (239, 68, 68),
    );
    fb.draw_badge(
        sx + 20,
        mid + 16,
        "AFTER: PRINCEN-BRADLEY STFT WIENER + 4-HARMONIC NOTCH (+24 dB SNR)",
        (14, 48, 38),
        (16, 185, 129),
    );
    for i in 0..120 {
        let bx = sx + 30 + i * 8;
        let noisy = (((i as f32 * 0.7 + t * 14.0).sin().abs()) * 75.0) as usize + 18;
        let speech = if (25..75).contains(&i) {
            (((i as f32 * 0.3 + t * 4.0).cos().abs()) * 70.0) as usize + 8
        } else {
            3
        };
        fb.fill_rect(
            bx,
            sy + 165usize.saturating_sub(noisy / 2),
            5,
            noisy,
            239,
            68,
            68,
            255,
        );
        fb.fill_rect(
            bx,
            mid + 165usize.saturating_sub(speech / 2),
            5,
            speech,
            16,
            185,
            129,
            255,
        );
    }
}

fn draw_inpaint_and_reframe_feature(
    fb: &mut Framebuffer,
    sx: usize,
    sy: usize,
    _sw: usize,
    sh: usize,
    t: f32,
) {
    // Left: 16:9 Scene with Generative Inpaint Patch Removal; Right: Vertical 9:16 Saliency Crop tracking subject
    let lw = 700usize;
    draw_scenic_viewport(fb, sx, sy, lw, sh, t, Some(sx), false, 0.0);
    let subj_x = sx + 220 + ((t * 1.2).sin() * 140.0 + 140.0) as usize;
    fb.fill_circle(subj_x as isize, (sy + 260) as isize, 44, 245, 158, 11, 255);
    fb.draw_rect_outline(subj_x.saturating_sub(70), sy + 90, 140, 320, 2, 0, 229, 255);
    // Inpaint hole cleared region
    fb.draw_rect_outline(sx + 520, sy + 320, 90, 90, 2, 16, 185, 129);
    fb.draw_badge(
        sx + 16,
        sy + 16,
        "SALIENCY TRACK + PATCH EXEMPLAR INPAINT",
        (20, 24, 34),
        (0, 229, 255),
    );

    // Right: Vertical 9:16 Output Preview
    let rx = sx + 740;
    let rw = 280usize;
    draw_scenic_viewport(fb, rx, sy, rw, sh, t, Some(rx), false, 0.0);
    fb.fill_circle(
        (rx + rw / 2) as isize,
        (sy + 260) as isize,
        44,
        245,
        158,
        11,
        255,
    );
    fb.draw_rect_outline(rx, sy, rw, sh, 2, 168, 85, 247);
    fb.draw_badge(
        rx + 12,
        sy + 16,
        "9:16 REELS OUTPUT",
        (46, 22, 68),
        (216, 180, 254),
    );
}

fn draw_optical_flow_nested_feature(
    fb: &mut Framebuffer,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    t: f32,
) {
    draw_scenic_viewport(fb, sx, sy, sw, sh, t * 0.25, Some(sx), false, 0.0);
    // Motion flow vectors across grid
    for row in 0..4 {
        for col in 0..8 {
            let x0 = (sx + 100 + col * 120) as isize;
            let y0 = (sy + 110 + row * 90) as isize;
            let vx = (28.0 * (t * 2.0 + col as f32).cos()) as isize;
            fb.draw_line(x0, y0, x0 + vx, y0 - 8, 2, 0, 229, 255);
            fb.fill_circle(x0 + vx, y0 - 8, 4, 245, 158, 11, 255);
        }
    }
    fb.draw_badge(
        sx + 16,
        sy + 16,
        "0.25x OPTICAL FLOW INTERPOLATION + NESTED COMPOUND CACHE",
        (18, 28, 48),
        (0, 229, 255),
    );
}

fn draw_ambisonics_feature(
    fb: &mut Framebuffer,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    t: f32,
) {
    fb.fill_rect(sx, sy, sw, sh, 12, 16, 24, 255);
    fb.draw_rect_outline(sx, sy, sw, sh, 1, 0, 229, 255);
    let cx = (sx + 320) as isize;
    let cy = (sy + sh / 2) as isize;
    fb.draw_circle_outline(cx, cy, 190, 2, 48, 60, 82, 255);
    fb.draw_circle_outline(cx, cy, 125, 1, 38, 48, 66, 255);
    fb.draw_circle_outline(cx, cy, 24, 2, 16, 185, 129, 255);
    // Rotating 3D soundfield emitters (AmbiX ACN 16ch)
    for k in 0..4 {
        let ang = t * 1.4 + k as f32 * 1.57;
        let ex = cx + (ang.cos() * 145.0) as isize;
        let ey = cy + (ang.sin() * 145.0) as isize;
        fb.draw_line(cx, cy, ex, ey, 2, 0, 160, 210);
        fb.fill_circle(ex, ey, 11, 0, 229, 255, 255);
    }
    fb.draw_badge(
        sx + 20,
        sy + 16,
        "3D AMBISONICS RADAR (Y_l^m | 16-CH HOA)",
        (18, 36, 56),
        (0, 229, 255),
    );
    fb.draw_text(
        sx + 600,
        sy + 100,
        "Order: 3rd Order HOA (16 Channels ACN)",
        1,
        220,
        232,
        248,
    );
    fb.draw_text(
        sx + 600,
        sy + 135,
        "Normalization: N3D <-> SN3D (AmbiX) <-> FuMa",
        1,
        16,
        185,
        129,
    );
    fb.draw_text(
        sx + 600,
        sy + 170,
        "Binaural HRTF: Woodworth-Schlosser ITD",
        1,
        0,
        229,
        255,
    );
    fb.draw_text(
        sx + 600,
        sy + 205,
        "Elevation Notch: 6.5 - 9.5 kHz Pinna Cue",
        1,
        245,
        158,
        11,
    );
    fb.draw_text(
        sx + 600,
        sy + 240,
        "Speaker Beds: Stereo / 5.1 / 7.1 / 7.1.4 Height",
        1,
        220,
        232,
        248,
    );
}

fn draw_prores_dnxhr_mastering_feature(
    fb: &mut Framebuffer,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    t: f32,
) {
    fb.fill_rect(sx, sy, sw, sh, 16, 18, 26, 255);
    fb.draw_rect_outline(sx, sy, sw, sh, 2, 37, 99, 235);
    fb.draw_badge(
        sx + 20,
        sy + 16,
        "NATIVE APPLE PRORES & AVID DNXHR + AV1 / HDR10 MASTERING",
        (20, 38, 68),
        (0, 229, 255),
    );

    let presets = [
        (
            "Apple ProRes 422 HQ",
            "10-bit 4:2:2 | apch | MOV | 24-bit PCM",
        ),
        (
            "Apple ProRes 4444 XQ",
            "12-bit 4:4:4 Alpha | ap4x | BT.2020",
        ),
        ("Avid DNxHR HQX", "10-bit 4:2:2 | OP-1a .mxf | Broadcast"),
        ("HDR10 HEVC Main10", "10-bit BT.2020 PQ | NVENC / AMF / QSV"),
        (
            "4K Ultra HD AV1",
            "libsvtav1 / av1_nvenc | Streaming Master",
        ),
    ];
    let active = ((t * 0.8) as usize) % presets.len();
    for (i, (name, meta)) in presets.iter().enumerate() {
        let y = sy + 70 + i * 64;
        let sel = i == active;
        let bg = if sel { (22, 56, 86) } else { (24, 28, 36) };
        fb.fill_rect(sx + 28, y, sw - 56, 54, bg.0, bg.1, bg.2, 255);
        fb.draw_rect_outline(
            sx + 28,
            y,
            sw - 56,
            54,
            if sel { 2 } else { 1 },
            0,
            229,
            255,
        );
        fb.draw_text(sx + 48, y + 12, name, 1, 245, 248, 255);
        fb.draw_text(sx + 48, y + 32, meta, 1, 147, 197, 253);
    }
    let prog = ((t / 8.0) * 100.0).min(100.0);
    fb.fill_rect(sx + 28, sy + 418, sw - 56, 30, 34, 38, 48, 255);
    fb.fill_rect(
        sx + 28,
        sy + 418,
        (((sw - 56) as f32) * (prog / 100.0)) as usize,
        30,
        16,
        185,
        129,
        255,
    );
    fb.draw_text(
        sx + 44,
        sy + 428,
        &format!(
            "MASTER EXPORT PROGRESS: {:.0}% | BIT-EXACT YUV422P10LE",
            prog
        ),
        1,
        10,
        14,
        18,
    );
}

fn draw_crdt_live_sync_feature(
    fb: &mut Framebuffer,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    t: f32,
) {
    let half = sw / 2 - 12;
    for (idx, (peer, col)) in [
        ("PEER A (ALICE) - HOST", (59, 130, 246)),
        ("PEER B (BOB) - JOINED", (16, 185, 129)),
    ]
    .iter()
    .enumerate()
    {
        let px = sx + idx * (half + 24);
        fb.fill_rect(px, sy, half, sh, 16, 20, 28, 255);
        fb.draw_rect_outline(px, sy, half, sh, 2, col.0, col.1, col.2);
        fb.draw_badge(px + 14, sy + 14, peer, (22, 26, 38), *col);
        fb.draw_text(
            px + 20,
            sy + 64,
            "Invite URI: reddart-p2p://offer/eyJzZHBfd...",
            1,
            180,
            195,
            215,
        );
        fb.draw_text(
            px + 20,
            sy + 90,
            "WAL Delta: .reddart-crdt (CRC32 RDCRDT01)",
            1,
            0,
            229,
            255,
        );
        // Converging clip state blocks
        fb.fill_rect(px + 20, sy + 140, 210, 56, 37, 99, 235, 255);
        fb.draw_text(px + 32, sy + 162, "Clip1 (Opacity 0.65)", 1, 255, 255, 255);
        if t > 2.2 {
            fb.fill_rect(px + 245, sy + 140, 240, 56, 16, 145, 105, 255);
            fb.draw_text(
                px + 258,
                sy + 162,
                "Captions [CRDT Sync OK]",
                1,
                255,
                255,
                255,
            );
        }
        fb.draw_text(
            px + 20,
            sy + 240,
            "HLC Wall Sync: Converged Hash Identical",
            1,
            16,
            185,
            129,
        );
        fb.draw_text(
            px + 20,
            sy + 270,
            "Split-Brain Partition Heal: ZERO LOSS",
            1,
            245,
            158,
            11,
        );
    }
}

fn draw_wal_cli_feature(fb: &mut Framebuffer, sx: usize, sy: usize, sw: usize, sh: usize, t: f32) {
    fb.fill_rect(sx, sy, sw, sh, 10, 14, 18, 255);
    fb.draw_rect_outline(sx, sy, sw, sh, 1, 16, 185, 129);
    fb.draw_badge(
        sx + 20,
        sy + 16,
        "CRC32 WRITE-AHEAD LOG + HEADLESS CLI AUTOMATION",
        (14, 48, 38),
        (16, 185, 129),
    );
    let lines = [
        (
            "$ reddart export project.reddart -o master.mov --preset prores_422_hq",
            t > 0.5,
            (0, 229, 255),
        ),
        (
            "WAL Replay: 42 mutations verified (CRC32 OK, 0 torn tail bytes)",
            t > 1.5,
            (16, 185, 129),
        ),
        (
            "Encoder: Apple ProRes 422 HQ (yuv422p10le) + 24-bit pcm_s24le",
            t > 2.5,
            (220, 230, 242),
        ),
        ("$ reddart benchmark", t > 4.0, (0, 229, 255)),
        (
            "DAG 16 tracks x 800 clips -> p50 47.80 us (< 0.3% frame budget)",
            t > 5.0,
            (245, 158, 11),
        ),
        (
            "$ reddart probe master.mov -> 10-bit 4:2:2 MOV Verified",
            t > 6.0,
            (16, 185, 129),
        ),
    ];
    for (i, (txt, show, col)) in lines.iter().enumerate() {
        if *show {
            fb.draw_text(sx + 32, sy + 80 + i * 48, txt, 1, col.0, col.1, col.2);
        }
    }
}

fn draw_msix_multires_feature(
    fb: &mut Framebuffer,
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    t: f32,
) {
    fb.fill_rect(sx, sy, sw, sh, 12, 16, 24, 255);
    fb.draw_rect_outline(sx, sy, sw, sh, 1, 0, 229, 255);
    fb.draw_badge(
        sx + 20,
        sy + 16,
        "MSIX WINDOWSAPPS PORTABILITY + ARBITRARY RESOLUTION LETTERBOX",
        (16, 40, 56),
        (0, 229, 255),
    );
    let checks = [
        (
            "1. Binary Lookup: current_exe()/bin/ffmpeg.exe + ffprobe.exe (PATH=\"\" Verified)",
            t > 0.4,
            (16, 185, 129),
        ),
        (
            "2. AppData Redirect: %LocalAppData%\\Reddart (Zero writes inside read-only WindowsApps)",
            t > 1.6,
            (16, 185, 129),
        ),
        (
            "3. Portable .reddart IDs: samples/footage/shot_01.mp4 across v2.0.0 -> v2.0.1 upgrades",
            t > 2.8,
            (0, 229, 255),
        ),
        (
            "4. Multi-Res Monitor Pipeline: Portrait 772x1346 & 4K auto-fit cleanly to 1920x1080",
            t > 4.0,
            (245, 158, 11),
        ),
        (
            "MSIX AppxManifest + QSV/NVENC Hardware Export: 100% Verified Ready",
            t > 5.4,
            (52, 211, 153),
        ),
    ];
    for (i, (txt, show, col)) in checks.iter().enumerate() {
        if *show {
            fb.draw_text(sx + 28, sy + 84 + i * 52, txt, 1, col.0, col.1, col.2);
        }
    }

    // Mini portrait 9:16 + 16:9 letterbox aspect-fit preview card on bottom-right
    let card_x = sx + sw - 280;
    let card_y = sy + sh - 160;
    fb.fill_rect(card_x, card_y, 256, 144, 18, 20, 28, 255);
    fb.draw_rect_outline(card_x, card_y, 256, 144, 1, 70, 82, 104);
    fb.fill_rect(card_x + 86, card_y + 8, 84, 128, 37, 99, 235, 255);
    fb.draw_text(card_x + 92, card_y + 66, "772x1346", 1, 255, 255, 255);
}
