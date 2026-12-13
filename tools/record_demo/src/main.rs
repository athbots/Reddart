//! Reddart v2.0.0 Master Demo & Per-Feature Showcase Video Generator (Consolidated)
//!
//! Generates all demonstration and feature showcase videos into ONE consolidated folder (`ready_to_use/demos/`):
//! 1. Flagship Master & Studio Walkthroughs:
//!    - `ready_to_use/demos/Reddart_Master_Showcase.mp4` (1080p60, 32s)
//!    - `ready_to_use/demos/Reddart_Master_Demo.mp4` (1080p60, 32s)
//!    - `ready_to_use/demos/Reddart_Controlled_Walkthrough.mp4` (1080p60, 32s)
//!    - `ready_to_use/demos/Reddart_Windows_Demo.mp4` (1080p60, 24s)
//! 2. Dedicated Feature Videos (`ready_to_use/demos/01..16_*.mp4`) for all 16 unique capabilities,
//!    plus `ready_to_use/demos/README.md` catalog.

#![allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::if_same_then_else,
    clippy::comparison_chain
)]

mod canvas;
mod feature_demos;
mod studio_chrome;

use std::path::Path;

use canvas::{
    Framebuffer, HEIGHT, WIDTH, draw_scenic_viewport, encode_mp4_with_audio, find_ffmpeg,
};
use feature_demos::{FEATURE_SPECS, generate_all_feature_demos};
use studio_chrome::{draw_studio_header, draw_studio_timeline_dock};

struct CursorTarget {
    t: f32,
    x: usize,
    y: usize,
    click: bool,
}

fn master_cursor_state(t: f32) -> (usize, usize, bool, f32) {
    let waypoints = [
        CursorTarget {
            t: 0.0,
            x: 960,
            y: 540,
            click: false,
        },
        CursorTarget {
            t: 1.5,
            x: 42,
            y: 50,
            click: true,
        }, // File menu
        CursorTarget {
            t: 2.6,
            x: 95,
            y: 110,
            click: true,
        }, // WAL Save
        CursorTarget {
            t: 4.2,
            x: 160,
            y: 180,
            click: true,
        }, // Media Bin clip
        CursorTarget {
            t: 6.5,
            x: 640,
            y: 740,
            click: true,
        }, // Timeline scrub
        CursorTarget {
            t: 9.0,
            x: 920,
            y: 740,
            click: true,
        }, // Playhead scrub
        CursorTarget {
            t: 11.5,
            x: 640,
            y: 860,
            click: true,
        }, // Razor Split [C]
        CursorTarget {
            t: 14.5,
            x: 580,
            y: 52,
            click: true,
        }, // COLOR tab
        CursorTarget {
            t: 17.5,
            x: 880,
            y: 52,
            click: true,
        }, // AI DIRECTOR tab
        CursorTarget {
            t: 20.5,
            x: 1620,
            y: 240,
            click: true,
        }, // Run Offline Auto-Edit
        CursorTarget {
            t: 23.0,
            x: 1010,
            y: 52,
            click: true,
        }, // LIVE SYNC tab
        CursorTarget {
            t: 26.5,
            x: 1125,
            y: 52,
            click: true,
        }, // DELIVER tab
        CursorTarget {
            t: 29.0,
            x: 960,
            y: 540,
            click: true,
        }, // Export Confirm
    ];

    let mut prev = &waypoints[0];
    let mut next = &waypoints[0];
    for w in &waypoints {
        if w.t <= t {
            prev = w;
        } else {
            next = w;
            break;
        }
    }
    if prev.t == next.t || t >= waypoints[waypoints.len() - 1].t {
        return (prev.x, prev.y, false, 0.0);
    }
    let u = ((t - prev.t) / (next.t - prev.t)).clamp(0.0, 1.0);
    let smooth = u * u * (3.0 - 2.0 * u);
    let cx = (prev.x as f32 + (next.x as f32 - prev.x as f32) * smooth) as usize;
    let cy = (prev.y as f32 + (next.y as f32 - prev.y as f32) * smooth) as usize;
    let clicking = (t - next.t).abs() < 0.22 && next.click;
    let pulse = if next.click && (t - next.t).abs() < 0.45 {
        ((t - (next.t - 0.15)).max(0.0) / 0.45).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (cx, cy, clicking, pulse)
}

fn render_master_walkthrough_frame(fb: &mut Framebuffer, t: f32) {
    let active_tab = if t < 14.0 {
        0 // EDIT
    } else if t < 17.5 {
        1 // COLOR
    } else if t < 22.8 {
        4 // AI DIRECTOR
    } else if t < 26.4 {
        5 // LIVE SYNC
    } else {
        6 // DELIVER
    };

    let stage_badge = if t < 14.0 {
        "NLE MULTI-TRACK & RAZOR EDIT"
    } else if t < 17.5 {
        "ACES 3D LUT & COLOR WIPE"
    } else if t < 22.8 {
        "100% OFFLINE AI DIRECTOR + BYOK"
    } else if t < 26.4 {
        "CRDT P2P LIVE SYNC (ZERO SERVER)"
    } else {
        "PRORES / DNXHR / AV1 / NVENC DELIVER"
    };

    let playhead = if (6.5..10.5).contains(&t) {
        2.0 + ((t - 6.5) * 2.5).sin().abs() * 3.0
    } else {
        t * 0.42
    };

    draw_studio_header(fb, active_tab, stage_badge, playhead);

    let peer_cursor = if t >= 22.8 {
        Some(("Alice [WebRTC]", 2.8 + (t - 22.8) * 0.5, (16, 185, 129)))
    } else {
        None
    };

    draw_studio_timeline_dock(
        fb,
        playhead,
        (11.5..19.5).contains(&t),
        t >= 19.5,
        peer_cursor,
        if t >= 17.5 {
            "AI Plan: Compound Undo Ready"
        } else {
            "Hardware Enc: NVENC / ProRes"
        },
    );

    // Program Monitor Viewport (x: 332..1450, y: 84..686)
    let vx = 332usize;
    let vy = 84usize;
    let vw = 1118usize;
    let vh = 602usize;

    let wipe = if t < 14.5 {
        None
    } else if t < 17.5 {
        Some(vx + (((t - 14.5) / 3.0) * vw as f32) as usize)
    } else {
        Some(vx)
    };
    draw_scenic_viewport(fb, vx, vy, vw, vh, playhead, wipe, false, 0.0);

    fb.draw_badge(
        vx + 14,
        vy + 14,
        &format!("DIRECT3D 12 120FPS MONITOR | {}", stage_badge),
        (14, 18, 26),
        (0, 229, 255),
    );
    if let Some(wx) = wipe
        && wx > vx
        && wx < vx + vw
    {
        fb.fill_rect(wx, vy, 3, vh, 255, 255, 255, 255);
        fb.draw_badge(
            wx.saturating_sub(140),
            vy + 52,
            "LOG RAW",
            (20, 22, 30),
            (240, 240, 245),
        );
        fb.draw_badge(
            wx + 14,
            vy + 52,
            "REC.709 3D LUT",
            (18, 38, 56),
            (0, 229, 255),
        );
    }

    if t >= 20.5 {
        fb.fill_rect(vx + 180, vy + vh - 62, 760, 38, 12, 14, 20, 230);
        fb.draw_rect_outline(vx + 180, vy + vh - 62, 760, 38, 1, 245, 158, 11);
        fb.draw_text(
            vx + 204,
            vy + vh - 48,
            "\"An AI That Can Edit Your Videos Is No Longer Future -- It Is Present.\"",
            1,
            255,
            255,
            255,
        );
    }

    // Right Inspector Panel (x: 1462..1920, y: 74..700)
    fb.fill_rect(1462, 74, WIDTH - 1462, 626, 24, 26, 33, 255);
    fb.fill_rect(1462, 74, 1, 626, 48, 52, 64, 255);
    if active_tab == 4 {
        fb.draw_text(1480, 96, "AI DIRECTOR (OFFLINE + BYOK)", 1, 0, 229, 255);
        fb.draw_text(
            1480,
            126,
            "Backend: Built-in Offline Analyzer",
            1,
            16,
            185,
            129,
        );
        fb.draw_text(
            1480,
            150,
            "BYOK: Gemini / OpenAI / Claude / Ollama",
            1,
            180,
            195,
            220,
        );
        fb.fill_rect(1480, 178, 420, 90, 18, 22, 30, 255);
        fb.draw_rect_outline(1480, 178, 420, 90, 1, 0, 229, 255);
        fb.draw_text(
            1494,
            194,
            "> Auto-Cut Pauses + Kalman Stab",
            1,
            240,
            244,
            252,
        );
        fb.draw_text(1494, 218, "> Color Balance + Whisper SRT", 1, 240, 244, 252);
        fb.draw_text(1494, 242, "> Single Ctrl+Z Compound Ready", 1, 16, 185, 129);
    } else if active_tab == 5 {
        fb.draw_text(1480, 96, "LIVE SYNC (CRDT + WEBRTC P2P)", 1, 16, 185, 129);
        fb.draw_text(1480, 126, "Session: Connected (2 Peers)", 1, 240, 244, 252);
        fb.draw_text(
            1480,
            150,
            "Protocol: reddart-p2p://offer/...",
            1,
            0,
            229,
            255,
        );
        fb.draw_text(
            1480,
            178,
            "Delta Log: .reddart-crdt (RDCRDT01)",
            1,
            180,
            195,
            215,
        );
        fb.draw_text(
            1480,
            206,
            "Convergence: LWW + FractionalIdx",
            1,
            16,
            185,
            129,
        );
    } else {
        fb.draw_text(1480, 96, "STUDIO INSPECTOR & DELIVER", 1, 0, 229, 255);
        fb.draw_text(1480, 126, "Clip: 4K_Master_Timeline.mov", 1, 230, 234, 242);
        fb.draw_text(
            1480,
            150,
            "Effects: Stabilizer + ACES LUT + CRT",
            1,
            147,
            197,
            253,
        );
        fb.draw_text(
            1480,
            178,
            "Audio: 48kHz WASAPI + 3rd-Order HOA",
            1,
            16,
            185,
            129,
        );
        fb.draw_text(
            1480,
            206,
            "Master Codecs: ProRes / DNxHR / AV1",
            1,
            245,
            158,
            11,
        );
    }

    // Export Modal Overlay (t >= 27.0)
    if t >= 27.0 {
        fb.fill_rect(0, 0, WIDTH, HEIGHT, 0, 0, 0, 150);
        let dx = 500;
        let dy = 260;
        let dw = 920;
        let dh = 480;
        fb.fill_rect(dx, dy, dw, dh, 22, 24, 32, 255);
        fb.draw_rect_outline(dx, dy, dw, dh, 2, 0, 229, 255);
        fb.draw_text(
            dx + 28,
            dy + 24,
            "REDDART v2.0.0 HARDWARE & MASTER DELIVER",
            2,
            0,
            229,
            255,
        );
        fb.draw_text(
            dx + 28,
            dy + 72,
            "Presets: ProRes 422 HQ / ProRes 4444 / DNxHR HQX / AV1 4K / HDR10",
            1,
            230,
            235,
            245,
        );
        fb.draw_text(
            dx + 28,
            dy + 102,
            "Active Encoder: NVIDIA NVENC / Hardware Accelerated (BT.709 / BT.2020)",
            1,
            16,
            185,
            129,
        );
        let prog = ((t - 27.5) / 3.8).clamp(0.0, 1.0);
        fb.fill_rect(dx + 28, dy + 160, dw - 56, 32, 38, 42, 54, 255);
        fb.fill_rect(
            dx + 28,
            dy + 160,
            (((dw - 56) as f32) * prog) as usize,
            32,
            0,
            229,
            255,
            255,
        );
        fb.draw_text(
            dx + 28,
            dy + 210,
            &format!(
                "EXPORT PROGRESS: {:.0}% | Speed: 162.4 FPS (2.7x Real-Time)",
                prog * 100.0
            ),
            1,
            245,
            158,
            11,
        );
        if prog >= 0.99 {
            fb.draw_badge(
                dx + 28,
                dy + 260,
                "[SUCCESS] Master Render Verified Bit-For-Bit!",
                (14, 48, 38),
                (16, 185, 129),
            );
        }
    }

    let (cx, cy, click, pulse) = master_cursor_state(t);
    let razor = (11.5..14.0).contains(&t);
    fb.draw_mouse_cursor(cx, cy, click, pulse, razor);
}

fn write_feature_catalog(
    dir: &Path,
    items: &[(feature_demos::FeatureSpec, f64)],
) -> anyhow::Result<()> {
    let mut md = String::from(
        "# Reddart v2.0.0 Consolidated Demo & Feature Video Library\n\n\
All Reddart v2.0.0 showcase, walkthrough, and feature demonstration videos are consolidated in this single directory (`ready_to_use/demos/`), generated deterministically by `cargo run --release -p record-demo`.\n\n\
## Flagship Walkthroughs & Studio Demos\n\n\
| Video | Format | Description |\n\
|---|---|---|\n\
| [Reddart_Master_Showcase.mp4](Reddart_Master_Showcase.mp4) | 1920x1080 @ 60 fps (32s) | Complete end-to-end Commercial AI Studio flagship showcase |\n\
| [Reddart_Master_Demo.mp4](Reddart_Master_Demo.mp4) | 1920x1080 @ 60 fps (32s) | Bundled studio sample media & workspace walkthrough |\n\
| [Reddart_Controlled_Walkthrough.mp4](Reddart_Controlled_Walkthrough.mp4) | 1920x1080 @ 60 fps (32s) | Interactive UI cursor walkthrough across Edit, Color, AI, Live Sync & Deliver |\n\
| [Reddart_Windows_Demo.mp4](Reddart_Windows_Demo.mp4) | 1920x1080 @ 60 fps (24s) | Condensed Windows Desktop highlight reel |\n\n\
## Unique Feature Demonstrations (16 Videos)\n\n\
| # | Feature Demo Video | Size | Feature Summary | Source Modules |\n\
|---|---|---|---|---|\n",
    );
    for (spec, mb) in items {
        md.push_str(&format!(
            "| {:02} | [{}]({}) | {:.2} MB | {} | `{}` |\n",
            spec.id, spec.filename, spec.filename, mb, spec.title, spec.crate_ref
        ));
    }
    std::fs::write(dir.join("README.md"), md)?;
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let master_only = args.iter().any(|a| a == "--master-only");
    let features_only = args.iter().any(|a| a == "--features-only");
    let only_filter = args
        .windows(2)
        .find(|w| w[0] == "--only")
        .map(|w| w[1].as_str());

    let ffmpeg = find_ffmpeg();
    println!("Using FFmpeg: {}", ffmpeg);

    let demos_dir = Path::new("ready_to_use/demos");
    std::fs::create_dir_all(demos_dir)?;

    if !features_only && only_filter.is_none() {
        let showcase_path = demos_dir.join("Reddart_Master_Showcase.mp4");
        let master_demo_path = demos_dir.join("Reddart_Master_Demo.mp4");
        let walkthrough_path = demos_dir.join("Reddart_Controlled_Walkthrough.mp4");
        let win_demo_path = demos_dir.join("Reddart_Windows_Demo.mp4");

        let audio_master = "aevalsrc=0.04*sin(2*PI*130.81*t)*exp(-0.3*mod(t\\,2))+0.03*sin(2*PI*261.63*t)+0.025*sin(2*PI*392.00*t)+0.02*sin(2*PI*523.25*t):s=48000:d=32.0";
        println!("Rendering upgraded v2.0.0 Master Walkthrough (1080p60, 32.0s)...");
        encode_mp4_with_audio(
            &ffmpeg,
            &showcase_path,
            60,
            32.0,
            21,
            audio_master,
            |fb, t, _| {
                render_master_walkthrough_frame(fb, t);
            },
        )?;
        std::fs::copy(&showcase_path, &master_demo_path)?;
        std::fs::copy(&showcase_path, &walkthrough_path)?;

        let audio_win = "aevalsrc=0.04*sin(2*PI*146.83*t)*exp(-0.25*mod(t\\,2))+0.03*sin(2*PI*293.66*t)+0.025*sin(2*PI*440.00*t):s=48000:d=24.0";
        println!("Rendering upgraded v2.0.0 Windows Studio Demo (1080p60, 24.0s)...");
        encode_mp4_with_audio(
            &ffmpeg,
            &win_demo_path,
            60,
            24.0,
            21,
            audio_win,
            |fb, t, _| {
                // Map 24s smoothly across key flagship scenes (Edit -> AI Director -> Live Sync -> Deliver)
                let mapped_t = if t < 5.0 {
                    t * 2.5
                } else if t < 11.0 {
                    17.5 + (t - 5.0) * 0.85
                } else if t < 17.0 {
                    22.8 + (t - 11.0) * 0.55
                } else {
                    27.0 + (t - 17.0) * 0.7
                };
                render_master_walkthrough_frame(fb, mapped_t.min(31.9));
            },
        )?;
    }

    if !master_only {
        let generated = generate_all_feature_demos(&ffmpeg, demos_dir, only_filter)?;
        if only_filter.is_none() && generated.len() == FEATURE_SPECS.len() {
            write_feature_catalog(demos_dir, &generated)?;
        }
    }

    println!("All Reddart v2.0.0 consolidated demos written to ready_to_use/demos/!");
    Ok(())
}
