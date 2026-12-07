//! 100% Offline Multimodal Audio & Visual Media Intelligence Analyzer.
//!
//! Performs high-speed local analysis over video and audio streams without cloud calls:
//! - Audio silence & dead-air gap detection (`SilenceGap`)
//! - Speech energy region scoring (`SpeechRegion`)
//! - Spectral-flux musical beat / transient onset detection (`BeatOnset`)
//! - Audio loudness (RMS/Peak dBFS) & hum diagnostics (`AudioDiagnostics`)
//! - Visual shot / scene boundary detection via color histogram Chi-square + SAD (`SceneCut`)
//! - Frame luminance & color cast analysis (`ColorDiagnostics`)
//! - Automated highlight & camera-shake motion scoring (`HighlightSegment`)

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};
use rd_core::{DurationUs, TimestampUs};
use serde::{Deserialize, Serialize};

use crate::denoise::{DetectedHum, MainsHumDetector};
use crate::stabilize::{
    CornerConfig, LucasKanadeConfig, MotionEstimator, OpticalFlowTracker, RansacConfig,
    ShiTomasiCornerDetector,
};
use crate::whisper::{
    AudioPreprocessor, SpeechBoundary, VoiceActivityDetector, WHISPER_SAMPLE_RATE, WhisperConfig,
};

/// A detected silent or dead-air interval suitable for automatic ripple-cut tightening.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SilenceGap {
    pub start_us: TimestampUs,
    pub end_us: TimestampUs,
    pub duration_us: DurationUs,
    pub avg_dbfs: f32,
}

/// An active speech / high-energy audio segment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeechRegion {
    pub start_us: TimestampUs,
    pub end_us: TimestampUs,
    pub rms_dbfs: f32,
    pub peak_dbfs: f32,
    pub excitement_score: f32,
}

/// A detected shot transition or scene cut in the video stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneCut {
    pub timestamp_us: TimestampUs,
    pub histogram_diff: f32,
    pub luma_delta: f32,
    pub confidence: f32,
}

/// Quantitative audio quality & loudness diagnostics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioDiagnostics {
    pub duration_us: DurationUs,
    pub rms_dbfs: f32,
    pub peak_dbfs: f32,
    /// Suggested linear gain multiplier to normalize toward broadcast -14 dBFS RMS without clipping.
    pub recommended_gain: f32,
    pub detected_hum_hz: Option<f32>,
    pub hum_snr_db: f32,
    pub needs_denoise: bool,
}

/// Quantitative exposure & color balance diagnostics derived from sampled frames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColorDiagnostics {
    pub mean_luma: f32,
    pub p5_luma: f32,
    pub p95_luma: f32,
    pub dynamic_range: f32,
    pub color_cast_warmth: f32,
    /// Recommended additive exposure offset in [-0.5, 0.5].
    pub recommended_exposure: f32,
    /// Recommended additive contrast offset in [-0.3, 0.5].
    pub recommended_contrast: f32,
    /// Recommended saturation multiplier in [0.7, 1.4].
    pub recommended_saturation: f32,
    /// Recommended white-balance temperature offset in [-0.4, 0.4].
    pub recommended_temperature: f32,
}

/// A ranked candidate highlight window combining audio excitement and visual motion/scene cues.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HighlightSegment {
    pub start_us: TimestampUs,
    pub end_us: TimestampUs,
    pub score: f32,
    pub reason: String,
}

/// Complete offline multimodal analysis report for a media clip or timeline range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaAnalysisReport {
    pub source_label: String,
    pub duration_us: DurationUs,
    pub audio: AudioDiagnostics,
    pub color: Option<ColorDiagnostics>,
    pub speech_regions: Vec<SpeechRegion>,
    pub silence_gaps: Vec<SilenceGap>,
    pub scene_cuts: Vec<SceneCut>,
    pub beat_timestamps_us: Vec<TimestampUs>,
    pub highlights: Vec<HighlightSegment>,
    pub shake_score: f32,
    pub needs_stabilization: bool,
}

/// Configuration thresholds for offline multimodal analysis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyzerConfig {
    /// Audio silence threshold in dBFS (default: -36.0 dBFS).
    pub silence_threshold_dbfs: f32,
    /// Minimum contiguous silence duration to emit a cut gap (default: 450 ms).
    pub min_silence_duration_us: DurationUs,
    /// Breath/consonant margin preserved on each side of speech cuts (default: 80 ms).
    pub padding_us: DurationUs,
    /// Target visual analysis sample rate in FPS (default: 2.0 fps).
    pub visual_sample_fps: f32,
    /// Target analysis width for sampled visual frames (default: 160 px).
    pub visual_sample_width: u32,
    /// Target analysis height for sampled visual frames (default: 90 px).
    pub visual_sample_height: u32,
}

impl Default for AnalyzerConfig {
    fn default() -> Self {
        Self {
            silence_threshold_dbfs: -36.0,
            min_silence_duration_us: 450_000,
            padding_us: 80_000,
            visual_sample_fps: 2.0,
            visual_sample_width: 160,
            visual_sample_height: 90,
        }
    }
}

/// Offline audio + visual media intelligence engine.
pub struct MediaAnalyzer;

impl MediaAnalyzer {
    /// Convert linear amplitude to decibels full-scale (clamped cleanly at -96 dBFS).
    #[inline]
    pub fn amp_to_dbfs(amp: f32) -> f32 {
        if amp <= 1.584893e-5 {
            -96.0
        } else {
            20.0 * amp.log10()
        }
    }

    /// Analyze mono or interleaved PCM audio offline for silence gaps, speech regions,
    /// beats/transients, hum, and loudness normalization targets.
    pub fn analyze_audio_pcm(
        pcm_interleaved: &[f32],
        sample_rate: u32,
        channels: u16,
        cfg: &AnalyzerConfig,
    ) -> (
        AudioDiagnostics,
        Vec<SpeechRegion>,
        Vec<SilenceGap>,
        Vec<TimestampUs>,
    ) {
        if pcm_interleaved.is_empty() || sample_rate == 0 || channels == 0 {
            return (
                AudioDiagnostics {
                    duration_us: 0,
                    rms_dbfs: -96.0,
                    peak_dbfs: -96.0,
                    recommended_gain: 1.0,
                    detected_hum_hz: None,
                    hum_snr_db: 0.0,
                    needs_denoise: false,
                },
                Vec::new(),
                Vec::new(),
                Vec::new(),
            );
        }

        let ch = channels as usize;
        let frames = pcm_interleaved.len() / ch;
        let mut mono = Vec::with_capacity(frames);
        let mut sq_sum = 0.0f64;
        let mut peak = 0.0f32;

        for i in 0..frames {
            let mut sum = 0.0f32;
            for c in 0..ch {
                sum += pcm_interleaved[i * ch + c];
            }
            let s = sum / ch as f32;
            mono.push(s);
            sq_sum += (s as f64) * (s as f64);
            let abs = s.abs();
            if abs > peak {
                peak = abs;
            }
        }

        let duration_us = ((frames as i64) * 1_000_000) / sample_rate as i64;
        let rms = (sq_sum / frames.max(1) as f64).sqrt() as f32;
        let rms_dbfs = Self::amp_to_dbfs(rms);
        let peak_dbfs = Self::amp_to_dbfs(peak);

        // Compute normalized target gain to bring average RMS near -14 dBFS without clipping (-1.5 dBFS ceiling)
        let recommended_gain = if rms > 1e-4 {
            let target_rms = 10.0f32.powf(-14.0 / 20.0);
            let raw_gain = (target_rms / rms).clamp(0.5, 4.0);
            let max_safe_gain = if peak > 1e-4 { 0.84 / peak } else { 4.0 };
            raw_gain.min(max_safe_gain).clamp(0.5, 4.0)
        } else {
            1.0
        };

        // Mains hum detection via Goertzel
        let hum_det = MainsHumDetector;
        let detected_hum = hum_det.detect_hum(&mono, sample_rate as f32);
        let (snr50, snr60) = hum_det.hum_snr_db(&mono, sample_rate as f32);
        let (detected_hum_hz, hum_snr_db) = match detected_hum {
            DetectedHum::Hum50Hz => (Some(50.0), snr50),
            DetectedHum::Hum60Hz => (Some(60.0), snr60),
            DetectedHum::None => (None, snr50.max(snr60)),
        };

        // Noise floor assessment: estimate 10th percentile frame RMS
        let win_samples = ((sample_rate as usize) / 20).max(1); // 50 ms windows
        let mut win_rms_list = Vec::new();
        for chunk in mono.chunks(win_samples) {
            let e: f32 = chunk.iter().map(|v| v * v).sum::<f32>() / chunk.len() as f32;
            win_rms_list.push(e.sqrt());
        }
        win_rms_list.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let floor_rms = win_rms_list
            .get(win_rms_list.len() / 10)
            .copied()
            .unwrap_or(0.0);
        let needs_denoise = detected_hum_hz.is_some() || (floor_rms > 0.015 && rms > 0.04);

        let diag = AudioDiagnostics {
            duration_us,
            rms_dbfs,
            peak_dbfs,
            recommended_gain,
            detected_hum_hz,
            hum_snr_db,
            needs_denoise,
        };

        // Detect speech regions using linear amplitude threshold derived from silence_threshold_dbfs
        let linear_thresh = 10.0f32.powf(cfg.silence_threshold_dbfs / 20.0);
        let mono_16k =
            AudioPreprocessor::resample_to_16k_mono(pcm_interleaved, sample_rate, channels);
        let vad_cfg = WhisperConfig {
            vad_threshold: linear_thresh.max(0.008),
            min_speech_duration_ms: 200,
            ..Default::default()
        };
        let boundaries = if !mono_16k.is_empty() {
            VoiceActivityDetector::detect_speech_enhanced(&mono_16k, &vad_cfg)
        } else {
            Vec::new()
        };

        let speech_regions = Self::build_speech_regions(&mono, sample_rate, &boundaries);
        let silence_gaps =
            Self::build_silence_gaps(&mono, sample_rate, duration_us, &speech_regions, cfg);
        let beats = Self::detect_beat_onsets(&mono, sample_rate);

        (diag, speech_regions, silence_gaps, beats)
    }

    fn build_speech_regions(
        mono: &[f32],
        sample_rate: u32,
        boundaries: &[SpeechBoundary],
    ) -> Vec<SpeechRegion> {
        let mut out = Vec::with_capacity(boundaries.len());
        let mut global_max_rms = 0.01f32;
        let mut stats = Vec::with_capacity(boundaries.len());

        for b in boundaries {
            let s0 =
                ((b.start_us.max(0) as f64 / 1_000_000.0) * sample_rate as f64).round() as usize;
            let s1 = ((b.end_us.max(b.start_us) as f64 / 1_000_000.0) * sample_rate as f64).round()
                as usize;
            let s0 = s0.min(mono.len());
            let s1 = s1.min(mono.len()).max(s0);
            let slice = &mono[s0..s1];
            let (rms, peak) = if slice.is_empty() {
                (0.0, 0.0)
            } else {
                let sum_sq: f64 = slice.iter().map(|&v| (v as f64) * (v as f64)).sum();
                let p = slice.iter().fold(0.0f32, |acc, &v| acc.max(v.abs()));
                ((sum_sq / slice.len() as f64).sqrt() as f32, p)
            };
            if rms > global_max_rms {
                global_max_rms = rms;
            }
            stats.push((b.start_us, b.end_us, rms, peak));
        }

        for (start_us, end_us, rms, peak) in stats {
            let excitement = (rms / global_max_rms).clamp(0.0, 1.0);
            out.push(SpeechRegion {
                start_us,
                end_us,
                rms_dbfs: Self::amp_to_dbfs(rms),
                peak_dbfs: Self::amp_to_dbfs(peak),
                excitement_score: excitement,
            });
        }
        out
    }

    fn build_silence_gaps(
        mono: &[f32],
        sample_rate: u32,
        duration_us: DurationUs,
        speech: &[SpeechRegion],
        cfg: &AnalyzerConfig,
    ) -> Vec<SilenceGap> {
        let mut gaps = Vec::new();
        if duration_us <= 0 {
            return gaps;
        }

        // Complement of speech regions with safety padding preserved around spoken syllables
        let mut raw_intervals = Vec::new();
        let mut cursor: TimestampUs = 0;

        for s in speech {
            let padded_start = (s.start_us - cfg.padding_us).max(0);
            let padded_end = (s.end_us + cfg.padding_us).min(duration_us);
            if padded_start > cursor {
                raw_intervals.push((cursor, padded_start));
            }
            cursor = cursor.max(padded_end);
        }
        if cursor < duration_us {
            raw_intervals.push((cursor, duration_us));
        }

        for (start_us, end_us) in raw_intervals {
            let dur = end_us - start_us;
            if dur < cfg.min_silence_duration_us {
                continue;
            }
            let s0 = ((start_us as f64 / 1_000_000.0) * sample_rate as f64).round() as usize;
            let s1 = ((end_us as f64 / 1_000_000.0) * sample_rate as f64).round() as usize;
            let slice = &mono[s0.min(mono.len())..s1.min(mono.len())];
            let rms = if slice.is_empty() {
                0.0
            } else {
                let sum_sq: f64 = slice.iter().map(|&v| (v as f64) * (v as f64)).sum();
                (sum_sq / slice.len() as f64).sqrt() as f32
            };
            let avg_dbfs = Self::amp_to_dbfs(rms);
            if avg_dbfs <= cfg.silence_threshold_dbfs + 4.0 {
                gaps.push(SilenceGap {
                    start_us,
                    end_us,
                    duration_us: dur,
                    avg_dbfs,
                });
            }
        }
        gaps
    }

    /// Detect musical beat / transient onsets directly from mono audio PCM via windowed energy flux.
    pub fn detect_beat_onsets(mono: &[f32], sample_rate: u32) -> Vec<TimestampUs> {
        if mono.is_empty() || sample_rate == 0 {
            return Vec::new();
        }
        let hop = (sample_rate as usize / 50).max(64); // 20 ms hop
        let mut energies = Vec::with_capacity(mono.len() / hop + 1);
        for chunk in mono.chunks(hop) {
            let e: f32 = chunk.iter().map(|v| v * v).sum::<f32>() / chunk.len() as f32;
            energies.push(e);
        }

        let mut onsets = Vec::new();
        let min_gap_hops = 12usize; // >= 240 ms between beats (up to 250 BPM)
        let mut last_hit = 0usize;
        let window = 10usize;

        for i in 1..energies.len() {
            let start = i.saturating_sub(window);
            let local_avg: f32 = energies[start..i].iter().sum::<f32>() / (i - start).max(1) as f32;
            let threshold = (local_avg * 2.8).max(0.015);
            if energies[i] > threshold
                && energies[i] > energies[i - 1]
                && (onsets.is_empty() || i - last_hit >= min_gap_hops)
            {
                let ts_us = ((i * hop) as i64 * 1_000_000) / sample_rate as i64;
                onsets.push(ts_us);
                last_hit = i;
            }
        }
        onsets
    }

    /// Analyze a sequence of sampled RGB24 frames `(timestamp_us, rgb24_bytes)` for
    /// scene cuts, color/exposure balance, and camera shake / motion score.
    pub fn analyze_visual_frames(
        frames: &[(TimestampUs, Vec<u8>)],
        width: u32,
        height: u32,
    ) -> (Option<ColorDiagnostics>, Vec<SceneCut>, f32, bool) {
        if frames.is_empty() || width == 0 || height == 0 {
            return (None, Vec::new(), 0.0, false);
        }

        let mut all_luma = Vec::with_capacity(frames.len() * 64);
        let mut r_sum = 0.0f64;
        let mut b_sum = 0.0f64;
        let mut px_total = 0usize;

        let mut prev_hist: Option<[f32; 48]> = None; // 16 bins per R,G,B
        let mut prev_luma_buf: Option<Vec<f32>> = None;
        let mut prev_luma_mean = 0.0f32;
        let mut scene_cuts = Vec::new();

        let detector = ShiTomasiCornerDetector::new(CornerConfig::default());
        let tracker = OpticalFlowTracker::new(LucasKanadeConfig::default());
        let estimator = MotionEstimator::new(RansacConfig::default());
        let mut motion_deltas = Vec::new();
        let w_usize = width as usize;
        let h_usize = height as usize;

        for (ts_us, rgb) in frames {
            let expected_len = (width * height * 3) as usize;
            if rgb.len() < expected_len {
                continue;
            }

            let mut hist = [0.0f32; 48];
            let mut luma_buf = Vec::with_capacity(w_usize * h_usize);
            let mut frame_luma_sum = 0.0f64;

            for chunk in rgb[..expected_len].chunks_exact(3) {
                let r = chunk[0];
                let g = chunk[1];
                let b = chunk[2];

                r_sum += r as f64 / 255.0;
                b_sum += b as f64 / 255.0;
                px_total += 1;

                let y = 0.2126 * (r as f32 / 255.0)
                    + 0.7152 * (g as f32 / 255.0)
                    + 0.0722 * (b as f32 / 255.0);
                frame_luma_sum += y as f64;
                all_luma.push(y);
                luma_buf.push(y);

                hist[(r as usize >> 4).min(15)] += 1.0;
                hist[16 + (g as usize >> 4).min(15)] += 1.0;
                hist[32 + (b as usize >> 4).min(15)] += 1.0;
            }

            let inv_px = 1.0 / (width * height) as f32;
            for bin in &mut hist {
                *bin *= inv_px;
            }
            let frame_luma_mean = (frame_luma_sum * inv_px as f64) as f32;

            if let Some(ref ph) = prev_hist {
                let mut chi_sq = 0.0f32;
                for i in 0..48 {
                    let sum = hist[i] + ph[i];
                    if sum > 1e-6 {
                        let d = hist[i] - ph[i];
                        chi_sq += (d * d) / sum;
                    }
                }
                let luma_delta = (frame_luma_mean - prev_luma_mean).abs();
                if chi_sq > 0.65 || luma_delta > 0.25 {
                    let confidence = (chi_sq / 1.5).max(luma_delta * 2.0).clamp(0.0, 1.0);
                    scene_cuts.push(SceneCut {
                        timestamp_us: *ts_us,
                        histogram_diff: chi_sq,
                        luma_delta,
                        confidence,
                    });
                }
            }

            if let Some(ref pluma) = prev_luma_buf {
                let corners = detector.detect_features(pluma, w_usize, h_usize);
                if corners.len() >= 4 {
                    let flow = tracker.track_features(pluma, &luma_buf, w_usize, h_usize, &corners);
                    if flow.len() >= 3 {
                        let motion = estimator.estimate_motion(&flow, w_usize, h_usize);
                        let mag = (motion.dx * motion.dx + motion.dy * motion.dy).sqrt()
                            + motion.dtheta.abs() * 50.0;
                        motion_deltas.push(mag);
                    }
                }
            }

            prev_hist = Some(hist);
            prev_luma_buf = Some(luma_buf);
            prev_luma_mean = frame_luma_mean;
        }

        let color_diag = if !all_luma.is_empty() && px_total > 0 {
            all_luma.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let n = all_luma.len();
            let p5 = all_luma[n / 20];
            let p95 = all_luma[(n * 19) / 20];
            let mean_luma = all_luma.iter().sum::<f32>() / n as f32;
            let dynamic_range = (p95 - p5).max(0.0);

            let mean_r = (r_sum / px_total as f64) as f32;
            let mean_b = (b_sum / px_total as f64) as f32;
            let color_cast_warmth = mean_r - mean_b;

            // Aim for balanced studio mid-tones (~0.45 mean luma, healthy 0.72 dynamic range)
            let recommended_exposure = ((0.45 - mean_luma) * 1.2).clamp(-0.45, 0.45);
            let recommended_contrast = ((0.72 - dynamic_range) * 0.65).clamp(-0.2, 0.35);
            let recommended_saturation = if dynamic_range < 0.35 { 1.12 } else { 1.05 };
            let recommended_temperature = (-color_cast_warmth * 0.6).clamp(-0.35, 0.35);

            Some(ColorDiagnostics {
                mean_luma,
                p5_luma: p5,
                p95_luma: p95,
                dynamic_range,
                color_cast_warmth,
                recommended_exposure,
                recommended_contrast,
                recommended_saturation,
                recommended_temperature,
            })
        } else {
            None
        };

        // Measure high-frequency frame-to-frame motion variance (shake metric)
        let shake_score = if motion_deltas.len() >= 2 {
            let mean_m = motion_deltas.iter().sum::<f32>() / motion_deltas.len() as f32;
            let var = motion_deltas
                .iter()
                .map(|m| (m - mean_m).powi(2))
                .sum::<f32>()
                / motion_deltas.len() as f32;
            (var.sqrt() + mean_m * 0.25).min(100.0)
        } else {
            0.0
        };
        let needs_stabilization = shake_score > 3.5;

        (color_diag, scene_cuts, shake_score, needs_stabilization)
    }

    /// Analyze in-memory audio & visual buffers (fast, zero disk I/O).
    pub fn analyze_buffers(
        source_label: impl Into<String>,
        pcm_interleaved: &[f32],
        sample_rate: u32,
        channels: u16,
        frames: &[(TimestampUs, Vec<u8>)],
        frame_dims: (u32, u32),
        cfg: &AnalyzerConfig,
    ) -> MediaAnalysisReport {
        let (frame_width, frame_height) = frame_dims;
        let (audio, speech_regions, silence_gaps, beat_timestamps_us) =
            Self::analyze_audio_pcm(pcm_interleaved, sample_rate, channels, cfg);
        let (color, scene_cuts, shake_score, needs_stabilization) =
            Self::analyze_visual_frames(frames, frame_width, frame_height);

        let duration_us = audio
            .duration_us
            .max(frames.last().map(|(t, _)| *t + 500_000).unwrap_or(0));

        let highlights = Self::rank_highlights(&speech_regions, &scene_cuts, duration_us);

        MediaAnalysisReport {
            source_label: source_label.into(),
            duration_us,
            audio,
            color,
            speech_regions,
            silence_gaps,
            scene_cuts,
            beat_timestamps_us,
            highlights,
            shake_score,
            needs_stabilization,
        }
    }

    /// Extract audio & downscaled RGB frames from a real media file via FFmpeg and analyze offline.
    pub fn analyze_media_file(
        media_path: impl AsRef<Path>,
        cfg: &AnalyzerConfig,
    ) -> Result<MediaAnalysisReport> {
        let raw_path = media_path.as_ref();
        let resolved = rd_core::paths::resolve_asset_path(&raw_path.to_string_lossy())
            .unwrap_or_else(|| raw_path.to_path_buf());
        let path = resolved.as_path();
        if !path.exists() {
            anyhow::bail!("Media file does not exist: {}", path.display());
        }

        let ffmpeg_bin = rd_core::paths::find_ffmpeg_executable()
            .unwrap_or_else(|| std::path::PathBuf::from("ffmpeg"));

        // 1. Extract 16 kHz mono PCM via FFmpeg
        let audio_out = Command::new(&ffmpeg_bin)
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-vn", "-f", "f32le", "-ar"])
            .arg(WHISPER_SAMPLE_RATE.to_string())
            .args(["-ac", "1", "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .with_context(|| format!("Failed to extract audio from {}", path.display()))?;

        let mut pcm_16k = Vec::with_capacity(audio_out.stdout.len() / 4);
        for chunk in audio_out.stdout.chunks_exact(4) {
            pcm_16k.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }

        // 2. Sample compact RGB24 frames at visual_sample_fps for scene & exposure inspection
        let vf = format!(
            "fps={},scale={}:{}:flags=fast_bilinear",
            cfg.visual_sample_fps.max(0.5),
            cfg.visual_sample_width,
            cfg.visual_sample_height
        );
        let mut child = Command::new(&ffmpeg_bin)
            .args(["-v", "error", "-i"])
            .arg(path)
            .args([
                "-an", "-vf", &vf, "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("Failed to sample video frames from {}", path.display()))?;

        let mut raw_video = Vec::new();
        if let Some(mut stdout) = child.stdout.take() {
            let _ = stdout.read_to_end(&mut raw_video);
        }
        let _ = child.wait();

        let frame_bytes = (cfg.visual_sample_width * cfg.visual_sample_height * 3) as usize;
        let step_us = (1_000_000.0 / cfg.visual_sample_fps.max(0.5) as f64).round() as i64;
        let mut frames = Vec::new();
        if frame_bytes > 0 {
            for (idx, chunk) in raw_video.chunks_exact(frame_bytes).enumerate() {
                frames.push(((idx as i64) * step_us, chunk.to_vec()));
            }
        }

        Ok(Self::analyze_buffers(
            path.to_string_lossy().to_string(),
            &pcm_16k,
            WHISPER_SAMPLE_RATE,
            1,
            &frames,
            (cfg.visual_sample_width, cfg.visual_sample_height),
            cfg,
        ))
    }

    fn rank_highlights(
        speech: &[SpeechRegion],
        cuts: &[SceneCut],
        duration_us: DurationUs,
    ) -> Vec<HighlightSegment> {
        let mut highlights = Vec::new();

        for s in speech {
            let has_cut = cuts
                .iter()
                .any(|c| c.timestamp_us >= s.start_us && c.timestamp_us <= s.end_us);
            let score =
                (s.excitement_score * 0.75 + if has_cut { 0.25 } else { 0.0 }).clamp(0.0, 1.0);
            highlights.push(HighlightSegment {
                start_us: s.start_us,
                end_us: s.end_us,
                score,
                reason: if has_cut {
                    "High speech energy + visual scene shift".into()
                } else {
                    "Active vocal highlight".into()
                },
            });
        }

        if highlights.is_empty() && duration_us > 0 {
            for c in cuts {
                let start = (c.timestamp_us - 1_000_000).max(0);
                let end = (c.timestamp_us + 2_000_000).min(duration_us);
                if end > start {
                    highlights.push(HighlightSegment {
                        start_us: start,
                        end_us: end,
                        score: c.confidence,
                        reason: "Dynamic visual scene transition".into(),
                    });
                }
            }
        }

        highlights.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        highlights
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_audio_analysis_silence_speech_and_beats() {
        // Build 3.0s @ 16 kHz mono:
        // 0.0..0.6s: silence
        // 0.6..1.4s: speech tone burst (RMS ~0.5)
        // 1.4..2.3s: silence (900ms > min_silence 450ms)
        // 2.3..3.0s: speech tone burst (RMS ~0.7)
        let sr = 16_000u32;
        let mut pcm = vec![0.0f32; sr as usize * 3];
        for (i, sample) in pcm.iter_mut().enumerate() {
            let t = i as f32 / sr as f32;
            if (0.6..1.4).contains(&t) {
                *sample = 0.5 * (2.0 * std::f32::consts::PI * 220.0 * t).sin();
            } else if (2.3..3.0).contains(&t) {
                *sample = 0.7 * (2.0 * std::f32::consts::PI * 330.0 * t).sin();
            }
        }

        let cfg = AnalyzerConfig::default();
        let (diag, speech, silences, beats) = MediaAnalyzer::analyze_audio_pcm(&pcm, sr, 1, &cfg);

        assert_eq!(diag.duration_us, 3_000_000);
        assert!(
            speech.len() >= 2,
            "Expected >= 2 speech regions, got {:?}",
            speech
        );
        assert!(!silences.is_empty(), "Expected detected silence gaps");
        assert!(
            !beats.is_empty(),
            "Expected beat/onset detections on burst edges"
        );
    }

    #[test]
    fn test_visual_scene_cut_and_color_diagnostics() {
        let w = 32u32;
        let h = 24u32;
        let frame_dark_blue = [20u8, 30, 80].repeat((w * h) as usize);
        let frame_bright_warm = [220u8, 200, 140].repeat((w * h) as usize);

        let frames = vec![
            (0, frame_dark_blue.clone()),
            (500_000, frame_dark_blue),
            (1_000_000, frame_bright_warm.clone()),
            (1_500_000, frame_bright_warm),
        ];

        let (color_opt, cuts, _shake, _needs_stab) =
            MediaAnalyzer::analyze_visual_frames(&frames, w, h);
        let color = color_opt.expect("Color diagnostics present");
        assert!(color.mean_luma > 0.1 && color.mean_luma < 0.9);
        assert_eq!(
            cuts.len(),
            1,
            "Expected 1 scene cut at 1.0s, got {:?}",
            cuts
        );
        assert_eq!(cuts[0].timestamp_us, 1_000_000);
    }
}
