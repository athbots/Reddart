//! # rd-export: Export Pipeline
//!
//! Parallel pipeline: decode → GPU render → hardware encode.
//! Stages are joined by bounded queues so each stays busy.
//!
//! Technical Proposal Section 3.10:
//! - Separate export pipeline running at higher than real-time speeds.
//! - Parallel decode, render, encode stages.
//! - Presets calibrated for target social platforms and broadcast mastering (ProRes, DNxHR).

pub mod intermediate;
pub mod pipeline;
pub mod preset;

pub use intermediate::{
    ChromaSubsampling, ColorMatrix, ColorRange, PlanarYuvFrame, planar_yuv_to_rgba8,
    rgba8_to_planar_yuv,
};
pub use pipeline::{
    BackgroundExportHandle, ColorGradeSettings, ExportJob, ExportProgress, HardwareEncoderReport,
    MediaProbeResult, RenderRequest, find_ffmpeg_executable, find_ffprobe_executable,
    generate_offline_graphic, is_ffmpeg_available, mix_project_audio, mix_project_audio_range,
    probe_hardware_encoders, render_project_to_file, resample_and_grade_frame, resolve_media_path,
    select_encoder, select_encoder_for_profile, start_export_project, supports_10bit,
    supports_12bit,
};
pub use preset::{
    DnxhrProfile, ExportPreset, IntermediateContainer, ProResProfile, RateControlMode,
};
