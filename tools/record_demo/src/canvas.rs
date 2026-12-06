//! High-speed 1920x1080 RGBA framebuffer canvas, bitmap typography, telemetry plot helpers,
//! and FFmpeg pipe encoder with synthesized 48 kHz stereo audio.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

pub const WIDTH: usize = 1920;
pub const HEIGHT: usize = 1080;

pub fn get_glyph(c: char) -> [u8; 8] {
    match c {
        'A' => [0x18, 0x24, 0x42, 0x7E, 0x42, 0x42, 0x42, 0x00],
        'B' => [0x7C, 0x42, 0x42, 0x7C, 0x42, 0x42, 0x7C, 0x00],
        'C' => [0x3C, 0x42, 0x40, 0x40, 0x40, 0x42, 0x3C, 0x00],
        'D' => [0x78, 0x44, 0x42, 0x42, 0x42, 0x44, 0x78, 0x00],
        'E' => [0x7E, 0x40, 0x40, 0x7C, 0x40, 0x40, 0x7E, 0x00],
        'F' => [0x7E, 0x40, 0x40, 0x7C, 0x40, 0x40, 0x40, 0x00],
        'G' => [0x3C, 0x42, 0x40, 0x4E, 0x42, 0x42, 0x3C, 0x00],
        'H' => [0x42, 0x42, 0x42, 0x7E, 0x42, 0x42, 0x42, 0x00],
        'I' => [0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00],
        'J' => [0x1E, 0x06, 0x06, 0x06, 0x06, 0x46, 0x3C, 0x00],
        'K' => [0x42, 0x44, 0x48, 0x70, 0x48, 0x44, 0x42, 0x00],
        'L' => [0x40, 0x40, 0x40, 0x40, 0x40, 0x40, 0x7E, 0x00],
        'M' => [0x81, 0xC3, 0xA5, 0x99, 0x81, 0x81, 0x81, 0x00],
        'N' => [0x42, 0x62, 0x52, 0x4A, 0x46, 0x42, 0x42, 0x00],
        'O' => [0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0x00],
        'P' => [0x7C, 0x42, 0x42, 0x7C, 0x40, 0x40, 0x40, 0x00],
        'Q' => [0x3C, 0x42, 0x42, 0x42, 0x4A, 0x44, 0x3A, 0x00],
        'R' => [0x7C, 0x42, 0x42, 0x7C, 0x48, 0x44, 0x42, 0x00],
        'S' => [0x3C, 0x42, 0x40, 0x3C, 0x02, 0x42, 0x3C, 0x00],
        'T' => [0x7E, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        'U' => [0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0x00],
        'V' => [0x42, 0x42, 0x42, 0x42, 0x24, 0x24, 0x18, 0x00],
        'W' => [0x81, 0x81, 0x81, 0x99, 0xA5, 0xC3, 0x81, 0x00],
        'X' => [0x42, 0x24, 0x18, 0x18, 0x18, 0x24, 0x42, 0x00],
        'Y' => [0x42, 0x24, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        'Z' => [0x7E, 0x04, 0x08, 0x10, 0x20, 0x40, 0x7E, 0x00],
        'a' => [0x00, 0x00, 0x3C, 0x02, 0x3E, 0x42, 0x3E, 0x00],
        'b' => [0x40, 0x40, 0x7C, 0x42, 0x42, 0x42, 0x7C, 0x00],
        'c' => [0x00, 0x00, 0x3C, 0x40, 0x40, 0x40, 0x3C, 0x00],
        'd' => [0x02, 0x02, 0x3E, 0x42, 0x42, 0x42, 0x3E, 0x00],
        'e' => [0x00, 0x00, 0x3C, 0x42, 0x7E, 0x40, 0x3C, 0x00],
        'f' => [0x0C, 0x12, 0x10, 0x3C, 0x10, 0x10, 0x10, 0x00],
        'g' => [0x00, 0x00, 0x3E, 0x42, 0x42, 0x3E, 0x02, 0x3C],
        'h' => [0x40, 0x40, 0x7C, 0x42, 0x42, 0x42, 0x42, 0x00],
        'i' => [0x18, 0x00, 0x38, 0x18, 0x18, 0x18, 0x3C, 0x00],
        'j' => [0x06, 0x00, 0x06, 0x06, 0x06, 0x06, 0x46, 0x3C],
        'k' => [0x40, 0x40, 0x44, 0x48, 0x70, 0x48, 0x44, 0x00],
        'l' => [0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00],
        'm' => [0x00, 0x00, 0xEC, 0x92, 0x92, 0x92, 0x92, 0x00],
        'n' => [0x00, 0x00, 0x7C, 0x42, 0x42, 0x42, 0x42, 0x00],
        'o' => [0x00, 0x00, 0x3C, 0x42, 0x42, 0x42, 0x3C, 0x00],
        'p' => [0x00, 0x00, 0x7C, 0x42, 0x42, 0x7C, 0x40, 0x40],
        'q' => [0x00, 0x00, 0x3E, 0x42, 0x42, 0x3E, 0x02, 0x02],
        'r' => [0x00, 0x00, 0x5C, 0x62, 0x40, 0x40, 0x40, 0x00],
        's' => [0x00, 0x00, 0x3E, 0x40, 0x3C, 0x02, 0x7C, 0x00],
        't' => [0x10, 0x10, 0x7C, 0x10, 0x10, 0x10, 0x0C, 0x00],
        'u' => [0x00, 0x00, 0x42, 0x42, 0x42, 0x46, 0x3A, 0x00],
        'v' => [0x00, 0x00, 0x42, 0x42, 0x24, 0x24, 0x18, 0x00],
        'w' => [0x00, 0x00, 0x81, 0x99, 0x99, 0xA5, 0x42, 0x00],
        'x' => [0x00, 0x00, 0x42, 0x24, 0x18, 0x24, 0x42, 0x00],
        'y' => [0x00, 0x00, 0x42, 0x42, 0x3E, 0x02, 0x3C, 0x00],
        'z' => [0x00, 0x00, 0x7E, 0x04, 0x18, 0x20, 0x7E, 0x00],
        '0' => [0x3C, 0x46, 0x4A, 0x52, 0x62, 0x42, 0x3C, 0x00],
        '1' => [0x18, 0x28, 0x08, 0x08, 0x08, 0x08, 0x3E, 0x00],
        '2' => [0x3C, 0x42, 0x02, 0x0C, 0x30, 0x40, 0x7E, 0x00],
        '3' => [0x3C, 0x42, 0x02, 0x1C, 0x02, 0x42, 0x3C, 0x00],
        '4' => [0x08, 0x18, 0x28, 0x48, 0x7E, 0x08, 0x08, 0x00],
        '5' => [0x7E, 0x40, 0x7C, 0x02, 0x02, 0x42, 0x3C, 0x00],
        '6' => [0x3C, 0x40, 0x7C, 0x42, 0x42, 0x42, 0x3C, 0x00],
        '7' => [0x7E, 0x02, 0x04, 0x08, 0x10, 0x20, 0x20, 0x00],
        '8' => [0x3C, 0x42, 0x42, 0x3C, 0x42, 0x42, 0x3C, 0x00],
        '9' => [0x3C, 0x42, 0x42, 0x3E, 0x02, 0x02, 0x3C, 0x00],
        ':' => [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00],
        ';' => [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x20, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x08, 0x10],
        '-' => [0x00, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x18, 0x18, 0x7E, 0x18, 0x18, 0x00, 0x00],
        '=' => [0x00, 0x00, 0x7E, 0x00, 0x7E, 0x00, 0x00, 0x00],
        '/' => [0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x00],
        '\\' => [0x80, 0x40, 0x20, 0x10, 0x08, 0x04, 0x02, 0x00],
        '[' => [0x3C, 0x20, 0x20, 0x20, 0x20, 0x20, 0x3C, 0x00],
        ']' => [0x3C, 0x04, 0x04, 0x04, 0x04, 0x04, 0x3C, 0x00],
        '(' => [0x0C, 0x18, 0x30, 0x30, 0x30, 0x18, 0x0C, 0x00],
        ')' => [0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x18, 0x30, 0x00],
        '|' => [0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        '>' => [0x20, 0x10, 0x08, 0x04, 0x08, 0x10, 0x20, 0x00],
        '<' => [0x04, 0x08, 0x10, 0x20, 0x10, 0x08, 0x04, 0x00],
        '%' => [0x62, 0x64, 0x08, 0x10, 0x20, 0x4C, 0x8C, 0x00],
        '?' => [0x3C, 0x42, 0x02, 0x0C, 0x10, 0x00, 0x10, 0x00],
        '!' => [0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x18, 0x00],
        '$' => [0x10, 0x7C, 0x90, 0x7C, 0x12, 0x7C, 0x10, 0x00],
        '*' => [0x00, 0x66, 0x3C, 0xFF, 0x3C, 0x66, 0x00, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF],
        '"' => [0x66, 0x66, 0x24, 0x00, 0x00, 0x00, 0x00, 0x00],
        '\'' => [0x18, 0x18, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00],
        '@' => [0x3C, 0x42, 0x5A, 0x56, 0x5E, 0x40, 0x3C, 0x00],
        '#' => [0x24, 0x24, 0x7E, 0x24, 0x7E, 0x24, 0x24, 0x00],
        '&' => [0x38, 0x44, 0x48, 0x30, 0x4A, 0x44, 0x3A, 0x00],
        '~' => [0x00, 0x00, 0x32, 0x4C, 0x00, 0x00, 0x00, 0x00],
        _ => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    }
}

pub struct Framebuffer {
    pub pixels: Vec<u8>,
}

impl Framebuffer {
    pub fn new() -> Self {
        Self {
            pixels: vec![0u8; WIDTH * HEIGHT * 4],
        }
    }

    pub fn clear(&mut self, r: u8, g: u8, b: u8) {
        for px in self.pixels.chunks_exact_mut(4) {
            px[0] = r;
            px[1] = g;
            px[2] = b;
            px[3] = 255;
        }
    }

    #[inline]
    pub fn set_pixel(&mut self, x: usize, y: usize, r: u8, g: u8, b: u8, a: u8) {
        if x < WIDTH && y < HEIGHT {
            let idx = (y * WIDTH + x) * 4;
            if a == 255 {
                self.pixels[idx] = r;
                self.pixels[idx + 1] = g;
                self.pixels[idx + 2] = b;
                self.pixels[idx + 3] = 255;
            } else {
                let alpha = a as f32 * (1.0 / 255.0);
                let inv = 1.0 - alpha;
                self.pixels[idx] = (r as f32 * alpha + self.pixels[idx] as f32 * inv) as u8;
                self.pixels[idx + 1] = (g as f32 * alpha + self.pixels[idx + 1] as f32 * inv) as u8;
                self.pixels[idx + 2] = (b as f32 * alpha + self.pixels[idx + 2] as f32 * inv) as u8;
                self.pixels[idx + 3] = 255;
            }
        }
    }

    pub fn fill_rect(
        &mut self,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        r: u8,
        g: u8,
        b: u8,
        a: u8,
    ) {
        if x >= WIDTH || y >= HEIGHT || w == 0 || h == 0 {
            return;
        }
        let max_x = (x + w).min(WIDTH);
        let max_y = (y + h).min(HEIGHT);
        if a == 255 {
            let row_w = max_x - x;
            for cy in y..max_y {
                let start = (cy * WIDTH + x) * 4;
                let row = &mut self.pixels[start..start + row_w * 4];
                for px in row.chunks_exact_mut(4) {
                    px[0] = r;
                    px[1] = g;
                    px[2] = b;
                    px[3] = 255;
                }
            }
        } else {
            for cy in y..max_y {
                for cx in x..max_x {
                    self.set_pixel(cx, cy, r, g, b, a);
                }
            }
        }
    }

    pub fn draw_rect_outline(
        &mut self,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        thickness: usize,
        r: u8,
        g: u8,
        b: u8,
    ) {
        self.fill_rect(x, y, w, thickness, r, g, b, 255);
        self.fill_rect(
            x,
            y + h.saturating_sub(thickness),
            w,
            thickness,
            r,
            g,
            b,
            255,
        );
        self.fill_rect(x, y, thickness, h, r, g, b, 255);
        self.fill_rect(
            x + w.saturating_sub(thickness),
            y,
            thickness,
            h,
            r,
            g,
            b,
            255,
        );
    }

    pub fn draw_line(
        &mut self,
        x0: isize,
        y0: isize,
        x1: isize,
        y1: isize,
        thickness: isize,
        r: u8,
        g: u8,
        b: u8,
    ) {
        let dx = (x1 - x0) as f32;
        let dy = (y1 - y0) as f32;
        let steps = dx.abs().max(dy.abs()).max(1.0) as isize;
        let rad = (thickness / 2).max(0);
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let px = (x0 as f32 + dx * t).round() as isize;
            let py = (y0 as f32 + dy * t).round() as isize;
            for oy in -rad..=rad {
                for ox in -rad..=rad {
                    let tx = px + ox;
                    let ty = py + oy;
                    if tx >= 0 && tx < WIDTH as isize && ty >= 0 && ty < HEIGHT as isize {
                        self.set_pixel(tx as usize, ty as usize, r, g, b, 255);
                    }
                }
            }
        }
    }

    pub fn fill_circle(
        &mut self,
        cx: isize,
        cy: isize,
        r: isize,
        red: u8,
        green: u8,
        blue: u8,
        alpha: u8,
    ) {
        let r2 = r * r;
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r2 {
                    let px = cx + dx;
                    let py = cy + dy;
                    if px >= 0 && px < WIDTH as isize && py >= 0 && py < HEIGHT as isize {
                        self.set_pixel(px as usize, py as usize, red, green, blue, alpha);
                    }
                }
            }
        }
    }

    pub fn draw_circle_outline(
        &mut self,
        cx: isize,
        cy: isize,
        r: isize,
        thickness: isize,
        red: u8,
        green: u8,
        blue: u8,
        alpha: u8,
    ) {
        let r_outer2 = r * r;
        let r_inner = (r - thickness).max(0);
        let r_inner2 = r_inner * r_inner;
        for dy in -r..=r {
            for dx in -r..=r {
                let d2 = dx * dx + dy * dy;
                if d2 <= r_outer2 && d2 >= r_inner2 {
                    let px = cx + dx;
                    let py = cy + dy;
                    if px >= 0 && px < WIDTH as isize && py >= 0 && py < HEIGHT as isize {
                        self.set_pixel(px as usize, py as usize, red, green, blue, alpha);
                    }
                }
            }
        }
    }

    pub fn draw_text(&mut self, x: usize, y: usize, text: &str, scale: usize, r: u8, g: u8, b: u8) {
        let mut cur_x = x;
        for c in text.chars() {
            let glyph = get_glyph(c);
            for row in 0..8 {
                let bits = glyph[row];
                if bits == 0 {
                    continue;
                }
                for col in 0..8 {
                    if (bits & (1 << (7 - col))) != 0 {
                        self.fill_rect(
                            cur_x + col * scale,
                            y + row * scale,
                            scale,
                            scale,
                            r,
                            g,
                            b,
                            255,
                        );
                    }
                }
            }
            cur_x += 8 * scale;
        }
    }

    pub fn draw_badge(
        &mut self,
        x: usize,
        y: usize,
        text: &str,
        bg: (u8, u8, u8),
        fg: (u8, u8, u8),
    ) -> usize {
        let w = text.len() * 8 + 18;
        self.fill_rect(x, y, w, 24, bg.0, bg.1, bg.2, 235);
        self.draw_rect_outline(x, y, w, 24, 1, fg.0, fg.1, fg.2);
        self.draw_text(x + 9, y + 8, text, 1, fg.0, fg.1, fg.2);
        w
    }

    pub fn draw_mouse_cursor(
        &mut self,
        x: usize,
        y: usize,
        is_clicking: bool,
        click_pulse: f32,
        is_razor: bool,
    ) {
        if click_pulse > 0.0 && click_pulse < 1.0 {
            let radius = (click_pulse * 24.0) as isize + 4;
            let alpha = ((1.0 - click_pulse) * 220.0) as u8;
            self.draw_circle_outline(x as isize, y as isize, radius, 2, 0, 229, 255, alpha);
        }
        if is_clicking {
            self.fill_circle(x as isize, y as isize, 6, 0, 229, 255, 160);
        }
        if is_razor {
            let cx = x as isize;
            let cy = y as isize;
            for i in -9..=9 {
                if i != 0 {
                    self.set_pixel(
                        (cx + i).clamp(0, WIDTH as isize - 1) as usize,
                        cy as usize,
                        255,
                        220,
                        0,
                        255,
                    );
                    self.set_pixel(
                        cx as usize,
                        (cy + i).clamp(0, HEIGHT as isize - 1) as usize,
                        255,
                        220,
                        0,
                        255,
                    );
                }
            }
            self.draw_circle_outline(cx, cy, 5, 1, 255, 220, 0, 255);
            return;
        }
        const MASK: [[u8; 12]; 19] = [
            [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [2, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [2, 1, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0],
            [2, 1, 1, 1, 2, 0, 0, 0, 0, 0, 0, 0],
            [2, 1, 1, 1, 1, 2, 0, 0, 0, 0, 0, 0],
            [2, 1, 1, 1, 1, 1, 2, 0, 0, 0, 0, 0],
            [2, 1, 1, 1, 1, 1, 1, 2, 0, 0, 0, 0],
            [2, 1, 1, 1, 1, 1, 1, 1, 2, 0, 0, 0],
            [2, 1, 1, 1, 1, 1, 1, 1, 1, 2, 0, 0],
            [2, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 0],
            [2, 1, 1, 2, 1, 1, 2, 0, 0, 0, 0, 0],
            [2, 1, 2, 0, 2, 1, 1, 2, 0, 0, 0, 0],
            [2, 2, 0, 0, 2, 1, 1, 2, 0, 0, 0, 0],
            [2, 0, 0, 0, 0, 2, 1, 1, 2, 0, 0, 0],
            [0, 0, 0, 0, 0, 2, 1, 1, 2, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 2, 1, 1, 2, 0, 0],
            [0, 0, 0, 0, 0, 0, 2, 1, 1, 2, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 2, 2, 0, 0, 0],
        ];
        for (dy, row) in MASK.iter().enumerate() {
            for (dx, &val) in row.iter().enumerate() {
                if val == 1 {
                    self.set_pixel(x + dx, y + dy, 255, 255, 255, 255);
                } else if val == 2 {
                    self.set_pixel(x + dx, y + dy, 10, 12, 16, 255);
                }
            }
        }
    }
}

/// Locate FFmpeg executable across PATH and WinGet fallback locations.
pub fn find_ffmpeg() -> String {
    if let Ok(status) = Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        && status.success()
    {
        return "ffmpeg".to_string();
    }
    let fallback = "C:\\Users\\aniru\\AppData\\Local\\Microsoft\\WinGet\\Links\\ffmpeg.exe";
    if Path::new(fallback).exists() {
        return fallback.to_string();
    }
    "ffmpeg".to_string()
}

/// Draw realistic animated mountain/sunset landscape scene inside an arbitrary viewport rectangle.
pub fn draw_scenic_viewport(
    fb: &mut Framebuffer,
    vx: usize,
    vy: usize,
    vw: usize,
    vh: usize,
    t: f32,
    graded_split_x: Option<usize>,
    crt_scanlines: bool,
    chromatic_shift: f32,
) {
    for dy in (0..vh).step_by(2) {
        let ny = dy as f32 / vh as f32;
        for dx in (0..vw).step_by(2) {
            let nx = dx as f32 / vw as f32;
            let px = vx + dx;

            let sun_dist = ((nx - 0.72).powi(2) + (ny - 0.24).powi(2)).sqrt();
            let sun = (1.0 - sun_dist * 2.5).max(0.0);
            let mountain_h = 0.54 + (nx * 6.0).sin() * 0.11 + (nx * 13.5).cos() * 0.05;
            let is_mountain = ny > mountain_h;
            let is_water = ny > 0.72;
            let shimmer = (nx * 28.0 + t * 5.0).sin() * 0.5 + 0.5;

            let (mut r, mut g, mut b) = if is_water {
                (
                    (ny * 40.0 + shimmer * 30.0) as u8,
                    (ny * 92.0 + shimmer * 50.0) as u8,
                    (124.0 + shimmer * 78.0) as u8,
                )
            } else if is_mountain {
                (
                    (36.0 - ny * 14.0) as u8,
                    (46.0 - ny * 16.0) as u8,
                    (68.0 - ny * 20.0) as u8,
                )
            } else {
                (
                    (138.0 + sun * 114.0 + ny * 55.0) as u8,
                    (92.0 + sun * 98.0 + ny * 38.0) as u8,
                    (162.0 - ny * 68.0) as u8,
                )
            };

            if let Some(sx) = graded_split_x
                && px >= sx
            {
                r = (r as f32 * 1.32).min(255.0) as u8;
                g = (g as f32 * 0.96) as u8;
                b = if is_water || is_mountain {
                    (b as f32 * 1.28).min(255.0) as u8
                } else {
                    (b as f32 * 0.74) as u8
                };
            }

            if crt_scanlines && (dy % 6 == 0) {
                r = (r as f32 * 0.62) as u8;
                g = (g as f32 * 0.65) as u8;
                b = (b as f32 * 0.70) as u8;
            }
            if chromatic_shift > 0.0 {
                let edge = ((nx - 0.5).abs() * 2.0) * chromatic_shift;
                r = ((r as f32) + edge * 35.0).min(255.0) as u8;
                b = ((b as f32) + edge * 28.0).min(255.0) as u8;
            }

            fb.fill_rect(px, vy + dy, 2, 2, r, g, b, 255);
        }
    }
}

/// Encode an animated frame generator + synthesized 48kHz stereo AAC audio into a clean H.264 MP4.
pub fn encode_mp4_with_audio<F>(
    ffmpeg_exe: &str,
    out_mp4: &Path,
    fps: u32,
    duration_secs: f32,
    crf: u8,
    audio_expr: &str,
    mut render_fn: F,
) -> anyhow::Result<()>
where
    F: FnMut(&mut Framebuffer, f32, usize),
{
    if let Some(parent) = out_mp4.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let tmp_raw = out_mp4.with_extension("raw.mp4");
    let total_frames = (fps as f32 * duration_secs).round() as usize;

    let mut child = Command::new(ffmpeg_exe)
        .args([
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{}x{}", WIDTH, HEIGHT),
            "-r",
            &fps.to_string(),
            "-i",
            "-",
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-crf",
            &crf.to_string(),
            "-pix_fmt",
            "yuv420p",
            "-y",
            tmp_raw.to_str().unwrap(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;

    let mut stdin = child.stdin.take().expect("open ffmpeg stdin");
    let mut fb = Framebuffer::new();
    for frame_idx in 0..total_frames {
        let t = frame_idx as f32 / fps as f32;
        fb.clear(18, 20, 26);
        render_fn(&mut fb, t, frame_idx);
        stdin.write_all(&fb.pixels)?;
    }
    drop(stdin);

    let status = child.wait()?;
    if !status.success() {
        anyhow::bail!("FFmpeg raw encode failed for {:?}", out_mp4);
    }

    let mux_status = Command::new(ffmpeg_exe)
        .args([
            "-i",
            tmp_raw.to_str().unwrap(),
            "-f",
            "lavfi",
            "-i",
            audio_expr,
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
            "-y",
            out_mp4.to_str().unwrap(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;

    let _ = std::fs::remove_file(&tmp_raw);
    if !mux_status.success() {
        anyhow::bail!("FFmpeg audio mux failed for {:?}", out_mp4);
    }
    Ok(())
}
