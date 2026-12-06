//! Shared Reddart v1.5.0 Desktop Studio chrome renderer for demo & feature showcase videos.

use crate::canvas::{Framebuffer, WIDTH};

pub const STUDIO_TABS: [&str; 7] = [
    "EDIT",
    "COLOR",
    "AUDIO",
    "TITLES",
    "AI DIRECTOR",
    "LIVE SYNC",
    "DELIVER",
];

/// Draw Reddart v1.5.0 top bar, navigation deck, and right inspector header.
pub fn draw_studio_header(
    fb: &mut Framebuffer,
    active_tab: usize,
    feature_badge: &str,
    playhead_secs: f32,
) {
    // 1. Window Title Bar (y: 0..36)
    fb.fill_rect(0, 0, WIDTH, 36, 16, 18, 22, 255);
    fb.fill_rect(0, 35, WIDTH, 1, 40, 44, 54, 255);

    fb.fill_rect(12, 10, 16, 16, 0, 229, 255, 255);
    fb.fill_rect(15, 13, 10, 10, 16, 18, 22, 255);
    fb.draw_text(
        38,
        14,
        "Reddart Studio v1.5.0 - Feature_Showcase.reddart (D3D12 | 48kHz WASAPI | CRDT WAL)",
        1,
        205,
        212,
        228,
    );

    // Feature Pill on top-right
    let badge_w = feature_badge.len() * 8 + 20;
    let bx = WIDTH.saturating_sub(badge_w + 130);
    fb.draw_badge(bx, 6, feature_badge, (22, 40, 56), (0, 229, 255));

    fb.draw_text(WIDTH - 105, 14, "-   []   X", 1, 160, 168, 182);

    // 2. Navigation Bar + Studio Tabs (y: 36..74)
    fb.fill_rect(0, 36, WIDTH, 38, 26, 28, 35, 255);
    fb.fill_rect(0, 73, WIDTH, 1, 44, 48, 58, 255);

    let menus = ["File", "Edit", "Timeline", "AI", "Collab", "Help"];
    let mut mx = 16usize;
    for m in menus {
        fb.draw_text(mx, 50, m, 1, 195, 200, 214);
        mx += m.len() * 8 + 18;
    }

    let mut tx = 520usize;
    for (idx, tab) in STUDIO_TABS.iter().enumerate() {
        let w = tab.len() * 8 + 26;
        let is_active = idx == active_tab;
        if is_active {
            fb.fill_rect(tx, 40, w, 30, 16, 56, 86, 255);
            fb.draw_rect_outline(tx, 40, w, 30, 1, 0, 229, 255);
            fb.draw_text(tx + 13, 51, tab, 1, 0, 229, 255);
        } else {
            fb.fill_rect(tx, 40, w, 30, 34, 37, 46, 255);
            fb.draw_text(tx + 13, 51, tab, 1, 155, 162, 178);
        }
        tx += w + 8;
    }

    let tc = format!(
        "00:00:{:02}:{:02}",
        (playhead_secs as u32) % 60,
        ((playhead_secs.fract()) * 30.0) as u32
    );
    fb.draw_text(WIDTH - 140, 51, &tc, 1, 0, 229, 255);
}

/// Draw standard Left Media Bin + Bottom Multi-Track Timeline (`y: 700..1080`) with optional remote cursor.
pub fn draw_studio_timeline_dock(
    fb: &mut Framebuffer,
    playhead_secs: f32,
    is_split: bool,
    cut_silences: bool,
    peer_cursor_secs: Option<(&str, f32, (u8, u8, u8))>,
    extra_audio_label: &str,
) {
    // 1. Left Media Bin (x: 0..320, y: 74..700)
    fb.fill_rect(0, 74, 320, 626, 22, 24, 30, 255);
    fb.fill_rect(319, 74, 1, 626, 44, 48, 58, 255);
    fb.draw_text(18, 88, "MEDIA BIN & TEMPLATES", 1, 0, 229, 255);

    let bins = [
        ("Interview_4K_RAW.mov", "10-bit 4:2:2 | 12.0s"),
        ("B_Roll_Mountains.mp4", "3840x2160 | 60fps"),
        ("Podcast_Clean.wav", "48 kHz Stereo PCM"),
        ("Music_Bed_360.wav", "HOA 3rd-Order AmbiX"),
        ("Retro_CRT.wasm", "Sandboxed Wasm Effect"),
    ];
    for (i, (name, sub)) in bins.iter().enumerate() {
        let y = 118 + i * 74;
        fb.fill_rect(14, y, 292, 62, 32, 35, 44, 255);
        fb.draw_rect_outline(14, y, 292, 62, 1, 52, 58, 72);
        fb.fill_rect(22, y + 8, 68, 46, 20, 48, 70, 255);
        fb.draw_text(102, y + 14, name, 1, 232, 236, 245);
        fb.draw_text(102, y + 34, sub, 1, 130, 140, 160);
    }

    // Telemetry card at bottom of Media Bin
    fb.fill_rect(14, 512, 292, 170, 18, 22, 28, 255);
    fb.draw_rect_outline(14, 512, 292, 170, 1, 37, 99, 235);
    fb.draw_text(26, 526, "ENGINE TELEMETRY", 1, 0, 229, 255);
    fb.draw_text(26, 550, "DAG Eval:  14.9 us p50", 1, 16, 185, 129);
    fb.draw_text(26, 572, "GPU Preview: D3D12 / wgpu", 1, 200, 210, 225);
    fb.draw_text(26, 594, "Audio Bus: 48kHz 32-bit", 1, 16, 185, 129);
    fb.draw_text(26, 616, "WAL Journal: CRC32 Sync", 1, 16, 185, 129);
    fb.draw_text(26, 638, "Offline AI: Ready (Zero Cloud)", 1, 0, 229, 255);
    fb.draw_text(26, 660, extra_audio_label, 1, 245, 158, 11);

    // 2. Bottom Timeline Dock (x: 0..1920, y: 700..1080)
    fb.fill_rect(0, 700, WIDTH, 380, 20, 22, 27, 255);
    fb.fill_rect(0, 700, WIDTH, 1, 50, 54, 66, 255);

    // Track headers (x: 0..180)
    let tracks = [
        ("V2 OVERLAY", (168, 85, 247)),
        ("V1 MAIN VIDEO", (37, 99, 235)),
        ("A1 DIALOGUE", (16, 185, 129)),
        ("T1 CAPTIONS", (245, 158, 11)),
    ];
    for (idx, (tname, col)) in tracks.iter().enumerate() {
        let ty = 748 + idx * 78;
        fb.fill_rect(0, ty, 180, 72, 26, 28, 35, 255);
        fb.fill_rect(0, ty, 6, 72, col.0, col.1, col.2, 255);
        fb.draw_text(14, ty + 16, tname, 1, 225, 230, 242);
        fb.draw_text(14, ty + 38, "[M] [S] [Lock]", 1, 130, 140, 155);
    }

    // Time Ruler (y: 704..744)
    fb.fill_rect(180, 702, WIDTH - 180, 42, 24, 26, 33, 255);
    for sec in 0..=14 {
        let rx = 180 + sec * 116;
        if rx < WIDTH - 10 {
            fb.fill_rect(rx, 728, 1, 16, 90, 96, 112, 255);
            fb.draw_text(rx + 4, 710, &format!("{}s", sec), 1, 150, 156, 172);
        }
    }

    // V2 Clip (Overlay / Wasm / Inpaint / Title)
    fb.fill_rect(296, 752, 540, 62, 92, 42, 138, 255);
    fb.draw_rect_outline(296, 752, 540, 62, 1, 168, 85, 247);
    fb.draw_text(
        310,
        776,
        "V2: AI Matting + AutoReframe 9:16 + Wasm CRT",
        1,
        245,
        240,
        255,
    );

    // V1 Main Video Clip (shows split or silence-cut compaction dynamically)
    if is_split {
        fb.fill_rect(184, 830, 456, 62, 30, 82, 175, 255);
        fb.draw_rect_outline(184, 830, 456, 62, 1, 96, 165, 250);
        fb.draw_text(198, 854, "Scene_01_Cut.mov", 1, 240, 248, 255);

        fb.fill_rect(646, 830, 740, 62, 30, 96, 155, 255);
        fb.draw_rect_outline(646, 830, 740, 62, 1, 96, 165, 250);
        fb.draw_text(660, 854, "Scene_02_KalmanStab.mov", 1, 240, 248, 255);
    } else if cut_silences {
        for seg in 0..4 {
            let sx = 184 + seg * 250;
            fb.fill_rect(sx, 830, 242, 62, 30, 88, 175, 255);
            fb.draw_rect_outline(sx, 830, 242, 62, 1, 0, 229, 255);
            fb.draw_text(sx + 10, 854, "Trimmed Speech", 1, 240, 250, 255);
        }
    } else {
        fb.fill_rect(184, 830, 1200, 62, 30, 82, 175, 255);
        fb.draw_rect_outline(184, 830, 1200, 62, 1, 96, 165, 250);
        fb.draw_text(
            200,
            854,
            "4K_Master_Timeline_Seq.mov (OpticalFlow 0.5x)",
            1,
            240,
            248,
            255,
        );
    }

    // A1 Audio Clip + Waveform
    fb.fill_rect(184, 908, 1200, 62, 14, 96, 70, 255);
    fb.draw_rect_outline(184, 908, 1200, 62, 1, 16, 185, 129);
    for wx in (192..1376).step_by(6) {
        let wave_h = ((wx as f32 * 0.05 + playhead_secs * 3.0).sin().abs() * 24.0) as usize + 6;
        fb.fill_rect(
            wx,
            940usize.saturating_sub(wave_h / 2),
            3,
            wave_h,
            110,
            245,
            195,
            255,
        );
    }

    // T1 Subtitle / Captions Track
    for i in 0..4 {
        let sx = 200 + i * 290;
        fb.fill_rect(sx, 986, 260, 56, 110, 74, 14, 255);
        fb.draw_rect_outline(sx, 986, 260, 56, 1, 245, 158, 11);
        fb.draw_text(
            sx + 10,
            1008,
            &format!("[CC {}] Whisper Offline", i + 1),
            1,
            255,
            245,
            220,
        );
    }

    // Optional Remote Peer Cursor (CRDT Live Sync)
    if let Some((pname, psec, rgb)) = peer_cursor_secs {
        let px = 180 + (psec * 116.0) as usize;
        if px < WIDTH - 10 {
            fb.fill_rect(px, 702, 2, 370, rgb.0, rgb.1, rgb.2, 255);
            fb.fill_rect(
                px + 2,
                704,
                pname.len() * 8 + 12,
                18,
                rgb.0,
                rgb.1,
                rgb.2,
                255,
            );
            fb.draw_text(px + 8, 709, pname, 1, 12, 14, 18);
        }
    }

    // Primary Local Playhead
    let px = (180 + (playhead_secs * 116.0) as usize).min(WIDTH - 12);
    fb.fill_rect(px, 702, 2, 376, 239, 68, 68, 255);
    fb.fill_rect(px.saturating_sub(6), 702, 14, 14, 239, 68, 68, 255);
}
