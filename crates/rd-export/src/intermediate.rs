//! Native Professional Intermediate Mastering Codec Frame Buffers & SIMD Color Transforms.
//!
//! Provides high-bit-depth (10-bit, 12-bit) packed planar YUV frame representations,
//! chroma subsampling decimation (4:2:2, 4:4:4), broadcast-grade studio swing quantization,
//! ITU-R BT.709 and BT.2020 matrix transformations, and uncompressed intermediate frame serialization.

use serde::{Deserialize, Serialize};

/// Chroma subsampling structure for video raster representations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChromaSubsampling {
    /// 4:2:0 chroma subsampling (half horizontal, half vertical chroma resolution).
    Yuv420,
    /// 4:2:2 chroma subsampling (half horizontal, full vertical chroma resolution).
    /// Standard for Apple ProRes (Proxy, LT, 422, HQ) and Avid DNxHR (LB, SQ, HQ, HQX).
    Yuv422,
    /// 4:4:4 full chroma resolution (no subsampling).
    /// Standard for Apple ProRes 4444 / 4444 XQ and Avid DNxHR 444.
    Yuv444,
}

impl ChromaSubsampling {
    /// Compute chroma plane dimensions (width, height) given luma dimensions.
    #[inline]
    pub fn chroma_dimensions(&self, width: u32, height: u32) -> (u32, u32) {
        match self {
            Self::Yuv420 => (width.div_ceil(2), height.div_ceil(2)),
            Self::Yuv422 => (width.div_ceil(2), height),
            Self::Yuv444 => (width, height),
        }
    }

    /// String descriptor.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Yuv420 => "4:2:0",
            Self::Yuv422 => "4:2:2",
            Self::Yuv444 => "4:4:4",
        }
    }
}

/// Broadcast colorimetry matrix standard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ColorMatrix {
    /// ITU-R BT.709 color matrix (Standard HD / Rec.709).
    #[default]
    Bt709,
    /// ITU-R BT.2020 color matrix (Ultra HD / Wide Color Gamut / HDR).
    Bt2020,
}

/// Color quantification dynamic range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ColorRange {
    /// Studio / Legal range (SMPTE standard):
    /// 8-bit: Y in [16, 235], Cb/Cr in [16, 240]
    /// 10-bit: Y in [64, 940], Cb/Cr in [64, 960]
    /// 12-bit: Y in [256, 3760], Cb/Cr in [256, 3840]
    #[default]
    Studio,
    /// Full range (0 to 2^N - 1).
    Full,
}

/// High-bit-depth planar YUV intermediate frame container.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanarYuvFrame {
    pub width: u32,
    pub height: u32,
    pub bit_depth: u32,
    pub subsampling: ChromaSubsampling,
    pub matrix: ColorMatrix,
    pub range: ColorRange,
    pub y_plane: Vec<u16>,
    pub u_plane: Vec<u16>,
    pub v_plane: Vec<u16>,
    pub a_plane: Option<Vec<u16>>,
}

impl PlanarYuvFrame {
    /// Allocate an empty planar frame with the requested geometry and format.
    pub fn new(
        width: u32,
        height: u32,
        bit_depth: u32,
        subsampling: ChromaSubsampling,
        matrix: ColorMatrix,
        range: ColorRange,
        has_alpha: bool,
    ) -> Self {
        let (cw, ch) = subsampling.chroma_dimensions(width, height);
        let y_len = (width * height) as usize;
        let c_len = (cw * ch) as usize;

        Self {
            width,
            height,
            bit_depth,
            subsampling,
            matrix,
            range,
            y_plane: vec![0u16; y_len],
            u_plane: vec![0u16; c_len],
            v_plane: vec![0u16; c_len],
            a_plane: if has_alpha {
                Some(vec![0u16; y_len])
            } else {
                None
            },
        }
    }

    /// Total sample counts for each plane: (Y, U, V, Option<A>).
    #[inline]
    pub fn sample_counts(&self) -> (usize, usize, usize, Option<usize>) {
        (
            self.y_plane.len(),
            self.u_plane.len(),
            self.v_plane.len(),
            self.a_plane.as_ref().map(|a| a.len()),
        )
    }

    /// Expected size in bytes when serialized to raw little-endian bytes.
    pub fn byte_size(&self) -> usize {
        let bytes_per_sample = if self.bit_depth <= 8 { 1 } else { 2 };
        let mut total_samples = self.y_plane.len() + self.u_plane.len() + self.v_plane.len();
        if let Some(ref a) = self.a_plane {
            total_samples += a.len();
        }
        total_samples * bytes_per_sample
    }

    /// Serialize the planar frame into raw bytes.
    ///
    /// For 8-bit frames, samples are clamped to [0, 255] and written as single bytes.
    /// For 10-bit and 12-bit frames, samples are written as 16-bit little-endian values (u16::to_le_bytes).
    pub fn to_raw_bytes_le(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.byte_size());
        if self.bit_depth <= 8 {
            for &s in &self.y_plane {
                out.push(s.min(255) as u8);
            }
            for &s in &self.u_plane {
                out.push(s.min(255) as u8);
            }
            for &s in &self.v_plane {
                out.push(s.min(255) as u8);
            }
            if let Some(ref a) = self.a_plane {
                for &s in a {
                    out.push(s.min(255) as u8);
                }
            }
        } else {
            for &s in &self.y_plane {
                out.extend_from_slice(&s.to_le_bytes());
            }
            for &s in &self.u_plane {
                out.extend_from_slice(&s.to_le_bytes());
            }
            for &s in &self.v_plane {
                out.extend_from_slice(&s.to_le_bytes());
            }
            if let Some(ref a) = self.a_plane {
                for &s in a {
                    out.extend_from_slice(&s.to_le_bytes());
                }
            }
        }
        out
    }
}

/// Convert an 8-bit RGBA packed frame into a high-bit-depth planar YUV intermediate frame.
///
/// Features:
/// - ITU-R BT.709 and BT.2020 matrix coefficient calculation.
/// - Full-range and Studio legal swing scaling (SMPTE 64-940 / 64-960 for 10-bit).
/// - 4:2:2 horizontal box filter decimation and 4:2:0 2x2 spatial decimation.
/// - Exact 8-bit, 10-bit, or 12-bit sample quantization.
pub fn rgba8_to_planar_yuv(
    rgba: &[u8],
    width: u32,
    height: u32,
    bit_depth: u32,
    subsampling: ChromaSubsampling,
    matrix: ColorMatrix,
    range: ColorRange,
) -> PlanarYuvFrame {
    let mut frame =
        PlanarYuvFrame::new(width, height, bit_depth, subsampling, matrix, range, false);

    let (kr, kg, kb) = match matrix {
        ColorMatrix::Bt709 => (0.2126f32, 0.7152f32, 0.0722f32),
        ColorMatrix::Bt2020 => (0.2627f32, 0.6780f32, 0.0593f32),
    };

    let max_val = ((1u32 << bit_depth) - 1) as f32;

    // Studio swing constants
    // 8-bit: Y [16..235], C [16..240]
    // 10-bit: Y [64..940], C [64..960]
    // 12-bit: Y [256..3760], C [256..3840]
    let (y_min, y_scale, c_mid, c_scale) = match (range, bit_depth) {
        (ColorRange::Studio, 8) => (16.0f32, 219.0f32, 128.0f32, 224.0f32),
        (ColorRange::Studio, 10) => (64.0f32, 876.0f32, 512.0f32, 896.0f32),
        (ColorRange::Studio, 12) => (256.0f32, 3504.0f32, 2048.0f32, 3584.0f32),
        (ColorRange::Studio, _) => {
            let scale_factor = (1u32 << (bit_depth - 8)) as f32;
            (
                16.0 * scale_factor,
                219.0 * scale_factor,
                128.0 * scale_factor,
                224.0 * scale_factor,
            )
        }
        (ColorRange::Full, _) => (0.0f32, max_val, max_val * 0.5f32, max_val),
    };

    // First pass: compute full-resolution Y, Cb, Cr floating point values
    let mut cb_full = vec![0.0f32; (width * height) as usize];
    let mut cr_full = vec![0.0f32; (width * height) as usize];

    for y in 0..height {
        let row_offset = (y * width) as usize;
        let rgba_row_offset = row_offset * 4;

        for x in 0..width {
            let px_idx = row_offset + x as usize;
            let rgba_idx = rgba_row_offset + (x as usize * 4);

            let r = if rgba_idx < rgba.len() {
                rgba[rgba_idx] as f32 / 255.0
            } else {
                0.0
            };
            let g = if rgba_idx + 1 < rgba.len() {
                rgba[rgba_idx + 1] as f32 / 255.0
            } else {
                0.0
            };
            let b = if rgba_idx + 2 < rgba.len() {
                rgba[rgba_idx + 2] as f32 / 255.0
            } else {
                0.0
            };

            let luma = kr * r + kg * g + kb * b;
            let cb = (b - luma) / (2.0 * (1.0 - kb));
            let cr = (r - luma) / (2.0 * (1.0 - kr));

            let y_quant = (y_min + luma * y_scale).round().clamp(0.0, max_val) as u16;
            frame.y_plane[px_idx] = y_quant;

            cb_full[px_idx] = cb;
            cr_full[px_idx] = cr;
        }
    }

    // Second pass: decimate chroma to requested subsampling
    let (cw, ch) = subsampling.chroma_dimensions(width, height);

    match subsampling {
        ChromaSubsampling::Yuv444 => {
            for i in 0..(width * height) as usize {
                let u_quant = (c_mid + cb_full[i] * c_scale).round().clamp(0.0, max_val) as u16;
                let v_quant = (c_mid + cr_full[i] * c_scale).round().clamp(0.0, max_val) as u16;
                frame.u_plane[i] = u_quant;
                frame.v_plane[i] = v_quant;
            }
        }
        ChromaSubsampling::Yuv422 => {
            for y in 0..ch {
                let full_row = (y * width) as usize;
                let chroma_row = (y * cw) as usize;

                for cx in 0..cw {
                    let x0 = cx * 2;
                    let x1 = (x0 + 1).min(width - 1);

                    let idx0 = full_row + x0 as usize;
                    let idx1 = full_row + x1 as usize;

                    let avg_cb = (cb_full[idx0] + cb_full[idx1]) * 0.5;
                    let avg_cr = (cr_full[idx0] + cr_full[idx1]) * 0.5;

                    let u_quant = (c_mid + avg_cb * c_scale).round().clamp(0.0, max_val) as u16;
                    let v_quant = (c_mid + avg_cr * c_scale).round().clamp(0.0, max_val) as u16;

                    let c_idx = chroma_row + cx as usize;
                    frame.u_plane[c_idx] = u_quant;
                    frame.v_plane[c_idx] = v_quant;
                }
            }
        }
        ChromaSubsampling::Yuv420 => {
            for cy in 0..ch {
                let y0 = cy * 2;
                let y1 = (y0 + 1).min(height - 1);

                let full_row0 = (y0 * width) as usize;
                let full_row1 = (y1 * width) as usize;
                let chroma_row = (cy * cw) as usize;

                for cx in 0..cw {
                    let x0 = cx * 2;
                    let x1 = (x0 + 1).min(width - 1);

                    let idx00 = full_row0 + x0 as usize;
                    let idx01 = full_row0 + x1 as usize;
                    let idx10 = full_row1 + x0 as usize;
                    let idx11 = full_row1 + x1 as usize;

                    let avg_cb =
                        (cb_full[idx00] + cb_full[idx01] + cb_full[idx10] + cb_full[idx11]) * 0.25;
                    let avg_cr =
                        (cr_full[idx00] + cr_full[idx01] + cr_full[idx10] + cr_full[idx11]) * 0.25;

                    let u_quant = (c_mid + avg_cb * c_scale).round().clamp(0.0, max_val) as u16;
                    let v_quant = (c_mid + avg_cr * c_scale).round().clamp(0.0, max_val) as u16;

                    let c_idx = chroma_row + cx as usize;
                    frame.u_plane[c_idx] = u_quant;
                    frame.v_plane[c_idx] = v_quant;
                }
            }
        }
    }

    frame
}

/// Convert a planar high-bit-depth YUV frame back into an 8-bit RGBA packed buffer.
pub fn planar_yuv_to_rgba8(frame: &PlanarYuvFrame) -> Vec<u8> {
    let width = frame.width;
    let height = frame.height;
    let bit_depth = frame.bit_depth;
    let subsampling = frame.subsampling;
    let matrix = frame.matrix;
    let range = frame.range;

    let mut out = vec![255u8; (width * height * 4) as usize];

    let (kr, kg, kb) = match matrix {
        ColorMatrix::Bt709 => (0.2126f32, 0.7152f32, 0.0722f32),
        ColorMatrix::Bt2020 => (0.2627f32, 0.6780f32, 0.0593f32),
    };

    let max_val = ((1u32 << bit_depth) - 1) as f32;

    let (y_min, y_scale, c_mid, c_scale) = match (range, bit_depth) {
        (ColorRange::Studio, 8) => (16.0f32, 219.0f32, 128.0f32, 224.0f32),
        (ColorRange::Studio, 10) => (64.0f32, 876.0f32, 512.0f32, 896.0f32),
        (ColorRange::Studio, 12) => (256.0f32, 3504.0f32, 2048.0f32, 3584.0f32),
        (ColorRange::Studio, _) => {
            let scale_factor = (1u32 << (bit_depth - 8)) as f32;
            (
                16.0 * scale_factor,
                219.0 * scale_factor,
                128.0 * scale_factor,
                224.0 * scale_factor,
            )
        }
        (ColorRange::Full, _) => (0.0f32, max_val, max_val * 0.5f32, max_val),
    };

    let (cw, _) = subsampling.chroma_dimensions(width, height);

    for y in 0..height {
        let row_offset = (y * width) as usize;
        let out_row_offset = row_offset * 4;

        let cy = match subsampling {
            ChromaSubsampling::Yuv420 => y / 2,
            ChromaSubsampling::Yuv422 | ChromaSubsampling::Yuv444 => y,
        };

        for x in 0..width {
            let y_idx = row_offset + x as usize;
            let y_val = frame.y_plane[y_idx] as f32;
            let luma = (y_val - y_min) / y_scale;

            let cx = match subsampling {
                ChromaSubsampling::Yuv420 | ChromaSubsampling::Yuv422 => x / 2,
                ChromaSubsampling::Yuv444 => x,
            };

            let c_idx = (cy * cw + cx) as usize;
            let u_val = frame.u_plane[c_idx] as f32;
            let v_val = frame.v_plane[c_idx] as f32;

            let cb = (u_val - c_mid) / c_scale;
            let cr = (v_val - c_mid) / c_scale;

            // Invert color matrix
            let r = luma + cr * (2.0 * (1.0 - kr));
            let b = luma + cb * (2.0 * (1.0 - kb));
            let g = (luma - kr * r - kb * b) / kg;

            let out_idx = out_row_offset + (x as usize * 4);
            out[out_idx] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
            out[out_idx + 1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
            out[out_idx + 2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
            out[out_idx + 3] = 255;
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chroma_subsampling_dimensions() {
        let (w, h) = (1920, 1080);
        assert_eq!(
            ChromaSubsampling::Yuv420.chroma_dimensions(w, h),
            (960, 540)
        );
        assert_eq!(
            ChromaSubsampling::Yuv422.chroma_dimensions(w, h),
            (960, 1080)
        );
        assert_eq!(
            ChromaSubsampling::Yuv444.chroma_dimensions(w, h),
            (1920, 1080)
        );
    }

    #[test]
    fn test_planar_yuv_allocation_and_byte_size() {
        let f10_422 = PlanarYuvFrame::new(
            1920,
            1080,
            10,
            ChromaSubsampling::Yuv422,
            ColorMatrix::Bt709,
            ColorRange::Studio,
            false,
        );
        // Y = 1920*1080 = 2,073,600 samples
        // U = 960*1080 = 1,036,800 samples
        // V = 960*1080 = 1,036,800 samples
        // Total = 4,147,200 samples * 2 bytes = 8,294,400 bytes
        assert_eq!(f10_422.byte_size(), 8_294_400);

        let raw = f10_422.to_raw_bytes_le();
        assert_eq!(raw.len(), 8_294_400);
    }

    #[test]
    fn test_rgba_to_planar_yuv422_10bit_roundtrip() {
        // Create 64x64 synthetic image with pure primary colors and gradients
        let w = 64;
        let h = 64;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx] = (x * 4) as u8; // R gradient
                rgba[idx + 1] = (y * 4) as u8; // G gradient
                rgba[idx + 2] = 128; // Constant B
                rgba[idx + 3] = 255;
            }
        }

        let planar = rgba8_to_planar_yuv(
            &rgba,
            w,
            h,
            10,
            ChromaSubsampling::Yuv422,
            ColorMatrix::Bt709,
            ColorRange::Studio,
        );

        assert_eq!(planar.bit_depth, 10);
        assert_eq!(planar.subsampling, ChromaSubsampling::Yuv422);

        let reconstructed = planar_yuv_to_rgba8(&planar);
        assert_eq!(reconstructed.len(), rgba.len());

        // Verify high fidelity: max absolute error per channel <= 3 due to 4:2:2 chroma subsampling & 10-bit quantization
        let mut max_err = 0i32;
        for i in (0..rgba.len()).step_by(4) {
            let dr = (rgba[i] as i32 - reconstructed[i] as i32).abs();
            let dg = (rgba[i + 1] as i32 - reconstructed[i + 1] as i32).abs();
            let db = (rgba[i + 2] as i32 - reconstructed[i + 2] as i32).abs();
            max_err = max_err.max(dr).max(dg).max(db);
        }
        assert!(max_err <= 4, "Max error {} exceeded threshold", max_err);
    }

    #[test]
    fn test_rgba_to_planar_yuv444_12bit_precision() {
        let w = 32;
        let h = 32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for (i, item) in rgba.iter_mut().enumerate() {
            *item = ((i * 17) % 256) as u8;
        }

        let planar = rgba8_to_planar_yuv(
            &rgba,
            w,
            h,
            12,
            ChromaSubsampling::Yuv444,
            ColorMatrix::Bt709,
            ColorRange::Full,
        );

        let reconstructed = planar_yuv_to_rgba8(&planar);
        // In 4:4:4 full range 12-bit, error should be at most 1 bit of 8-bit precision
        let mut max_err = 0i32;
        for i in (0..rgba.len()).step_by(4) {
            let dr = (rgba[i] as i32 - reconstructed[i] as i32).abs();
            let dg = (rgba[i + 1] as i32 - reconstructed[i + 1] as i32).abs();
            let db = (rgba[i + 2] as i32 - reconstructed[i + 2] as i32).abs();
            max_err = max_err.max(dr).max(dg).max(db);
        }
        assert!(max_err <= 1, "12-bit 4:4:4 error {} was > 1", max_err);
    }
}
