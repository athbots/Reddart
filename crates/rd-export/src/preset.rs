//! Export presets calibrated for social platforms and professional delivery.
//!
//! Section 3.10 of the Technical Proposal:
//! Presets are calibrated against measured upload results, not assumed bitrates.

use serde::{Deserialize, Serialize};

fn default_bit_depth() -> u32 {
    8
}

/// Apple ProRes codec profiles conforming to Apple Inc. specifications and SMPTE RDD 36.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProResProfile {
    /// ProRes 422 Proxy (Profile 0, fourcc `apco`): Lightweight offline editorial (~45 Mbps at 1080p29.97).
    Proxy = 0,
    /// ProRes 422 LT (Profile 1, fourcc `apcs`): High efficiency intermediate (~102 Mbps at 1080p29.97).
    Lt = 1,
    /// ProRes 422 (Profile 2, fourcc `apcn`): Standard broadcast editorial (~147 Mbps at 1080p29.97).
    Standard = 2,
    /// ProRes 422 HQ (Profile 3, fourcc `apch`): Visually lossless broadcast master (~220 Mbps at 1080p29.97).
    Hq = 3,
    /// ProRes 4444 (Profile 4, fourcc `ap4h`): 10-bit or 12-bit 4:4:4 mastering with optional alpha (~330 Mbps at 1080p29.97).
    FourFourFourFour = 4,
    /// ProRes 4444 XQ (Profile 5, fourcc `ap4x`): Extreme dynamic range 12-bit mastering (~500 Mbps at 1080p29.97).
    FourFourFourFourXq = 5,
}

impl ProResProfile {
    pub fn profile_number(&self) -> u32 {
        *self as u32
    }

    pub fn profile_name(&self) -> &'static str {
        match self {
            Self::Proxy => "proxy",
            Self::Lt => "lt",
            Self::Standard => "standard",
            Self::Hq => "hq",
            Self::FourFourFourFour => "4444",
            Self::FourFourFourFourXq => "4444xq",
        }
    }

    pub fn fourcc(&self) -> &'static str {
        match self {
            Self::Proxy => "apco",
            Self::Lt => "apcs",
            Self::Standard => "apcn",
            Self::Hq => "apch",
            Self::FourFourFourFour => "ap4h",
            Self::FourFourFourFourXq => "ap4x",
        }
    }

    pub fn chroma_subsampling(&self) -> &'static str {
        match self {
            Self::FourFourFourFour | Self::FourFourFourFourXq => "4:4:4",
            _ => "4:2:2",
        }
    }

    pub fn default_bit_depth(&self) -> u32 {
        match self {
            Self::FourFourFourFourXq => 12,
            _ => 10,
        }
    }

    pub fn nominal_bitrate_kbps(&self, width: u32, height: u32, fps: f64) -> u32 {
        let base_kbps = match self {
            Self::Proxy => 45000,
            Self::Lt => 102000,
            Self::Standard => 147000,
            Self::Hq => 220000,
            Self::FourFourFourFour => 330000,
            Self::FourFourFourFourXq => 500000,
        };
        let scale = (width as f64 * height as f64 * fps) / (1920.0 * 1080.0 * 29.97);
        ((base_kbps as f64 * scale).round() as u32).max(10000)
    }

    pub fn parse_profile(s: &str) -> Option<Self> {
        let lower = s.to_ascii_lowercase();
        if lower.contains("proxy") || lower == "0" {
            Some(Self::Proxy)
        } else if lower.contains("lt") || lower == "1" {
            Some(Self::Lt)
        } else if lower.contains("standard")
            || lower == "2"
            || lower == "prores_422"
            || lower == "422"
        {
            Some(Self::Standard)
        } else if lower.contains("hqx")
            || lower == "5"
            || lower.contains("4444xq")
            || lower.contains("xq")
        {
            Some(Self::FourFourFourFourXq)
        } else if lower.contains("4444") || lower == "4" {
            Some(Self::FourFourFourFour)
        } else if lower.contains("hq") || lower == "3" {
            Some(Self::Hq)
        } else {
            None
        }
    }
}

/// Avid DNxHR codec profiles conforming to SMPTE VC-3 specifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DnxhrProfile {
    /// DNxHR LB (Low Bandwidth, profile 1): 8-bit 4:2:2 offline proxy editorial.
    Lb = 1,
    /// DNxHR SQ (Standard Quality, profile 2): 8-bit 4:2:2 standard editorial.
    Sq = 2,
    /// DNxHR HQ (High Quality, profile 3): 8-bit 4:2:2 high-fidelity editing.
    Hq = 3,
    /// DNxHR HQX (High Quality Extended, profile 4): 10-bit 4:2:2 broadcast finishing master.
    Hqx = 4,
    /// DNxHR 444 (Cinema / VFX, profile 5): 10-bit or 12-bit 4:4:4 cinema grading master.
    FourFourFour = 5,
}

impl DnxhrProfile {
    pub fn profile_id(&self) -> u32 {
        *self as u32
    }

    pub fn profile_name(&self) -> &'static str {
        match self {
            Self::Lb => "dnxhr_lb",
            Self::Sq => "dnxhr_sq",
            Self::Hq => "dnxhr_hq",
            Self::Hqx => "dnxhr_hqx",
            Self::FourFourFour => "dnxhr_444",
        }
    }

    pub fn fourcc(&self) -> &'static str {
        "AVdh"
    }

    pub fn chroma_subsampling(&self) -> &'static str {
        match self {
            Self::FourFourFour => "4:4:4",
            _ => "4:2:2",
        }
    }

    pub fn default_bit_depth(&self) -> u32 {
        match self {
            Self::Lb | Self::Sq | Self::Hq => 8,
            Self::Hqx => 10,
            Self::FourFourFour => 12,
        }
    }

    pub fn nominal_bitrate_kbps(&self, width: u32, height: u32, fps: f64) -> u32 {
        let base_kbps = match self {
            Self::Lb => 42000,
            Self::Sq => 145000,
            Self::Hq => 220000,
            Self::Hqx => 220000,
            Self::FourFourFour => 440000,
        };
        let scale = (width as f64 * height as f64 * fps) / (1920.0 * 1080.0 * 29.97);
        ((base_kbps as f64 * scale).round() as u32).max(10000)
    }

    pub fn parse_profile(s: &str) -> Option<Self> {
        let lower = s.to_ascii_lowercase();
        if lower.contains("444") || lower == "5" {
            Some(Self::FourFourFour)
        } else if lower.contains("hqx") || lower == "4" {
            Some(Self::Hqx)
        } else if lower.contains("hq") || lower == "3" {
            Some(Self::Hq)
        } else if lower.contains("sq") || lower == "2" {
            Some(Self::Sq)
        } else if lower.contains("lb") || lower == "1" {
            Some(Self::Lb)
        } else {
            None
        }
    }
}

/// Intermediate container format for broadcast deliverables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IntermediateContainer {
    /// QuickTime Movie (`.mov`).
    QuickTime,
    /// Material eXchange Format (`.mxf` OP-1a).
    Mxf,
}

impl IntermediateContainer {
    pub fn extension(&self) -> &'static str {
        match self {
            Self::QuickTime => ".mov",
            Self::Mxf => ".mxf",
        }
    }

    pub fn format_name(&self) -> &'static str {
        match self {
            Self::QuickTime => "mov",
            Self::Mxf => "mxf",
        }
    }
}

/// Rate control modes for hardware and software video encoders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RateControlMode {
    /// Constant Bitrate (CBR) targeting fixed bitrate with tight buffer constraints.
    Cbr,
    /// Variable Bitrate (VBR) balancing quality and file size around average bitrate.
    Vbr,
    /// Constant Rate Factor / Constant Quality (CRF/CQ: lower is higher quality).
    Crf(u32),
    /// Constrained Variable Bitrate with explicit peak and buffer ceilings.
    Cvbr {
        max_bitrate_kbps: u32,
        bufsize_kbps: u32,
    },
}

/// Export preset defining video and audio encoding configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportPreset {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub video_bitrate_kbps: u32,
    pub audio_bitrate_kbps: u32,
    pub video_codec: String,
    pub audio_codec: String,
    #[serde(default = "default_bit_depth")]
    pub bit_depth: u32,
    #[serde(default)]
    pub color_space: Option<String>,
    #[serde(default)]
    pub rate_control: Option<RateControlMode>,
    #[serde(default)]
    pub audio_layout: Option<rd_audio::ChannelLayout>,
    #[serde(default)]
    pub intermediate_profile: Option<String>,
    #[serde(default)]
    pub container_format: Option<IntermediateContainer>,
}

impl Default for ExportPreset {
    fn default() -> Self {
        Self::youtube_1080p()
    }
}

impl ExportPreset {
    /// Standard 1080p landscape (YouTube, Vimeo, Web).
    pub fn youtube_1080p() -> Self {
        Self {
            name: "YouTube 1080p".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 8000,
            audio_bitrate_kbps: 192,
            video_codec: "h264".into(),
            audio_codec: "aac".into(),
            bit_depth: 8,
            color_space: Some("bt709".into()),
            rate_control: Some(RateControlMode::Vbr),
            audio_layout: None,
            intermediate_profile: None,
            container_format: None,
        }
    }

    /// Vertical 9:16 (TikTok, Instagram Reels, YouTube Shorts).
    pub fn vertical_9_16_1080p() -> Self {
        Self {
            name: "Shorts / TikTok 1080x1920".into(),
            width: 1080,
            height: 1920,
            fps: 30.0,
            video_bitrate_kbps: 7000,
            audio_bitrate_kbps: 192,
            video_codec: "h264".into(),
            audio_codec: "aac".into(),
            bit_depth: 8,
            color_space: Some("bt709".into()),
            rate_control: Some(RateControlMode::Vbr),
            audio_layout: None,
            intermediate_profile: None,
            container_format: None,
        }
    }

    /// Ultra HD 4K landscape (H.265 / HEVC).
    pub fn uhd_4k() -> Self {
        Self {
            name: "4K UHD HEVC".into(),
            width: 3840,
            height: 2160,
            fps: 30.0,
            video_bitrate_kbps: 25000,
            audio_bitrate_kbps: 320,
            video_codec: "hevc".into(),
            audio_codec: "aac".into(),
            bit_depth: 8,
            color_space: Some("bt709".into()),
            rate_control: Some(RateControlMode::Vbr),
            audio_layout: None,
            intermediate_profile: None,
            container_format: None,
        }
    }

    /// Square 1:1 format (Instagram Feed).
    pub fn instagram_square() -> Self {
        Self {
            name: "Instagram Square (1080x1080)".into(),
            width: 1080,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 6000,
            audio_bitrate_kbps: 192,
            video_codec: "h264".into(),
            audio_codec: "aac".into(),
            bit_depth: 8,
            color_space: Some("bt709".into()),
            rate_control: Some(RateControlMode::Vbr),
            audio_layout: None,
            intermediate_profile: None,
            container_format: None,
        }
    }

    /// Next-Generation AV1 1080p (superior compression efficiency for streaming).
    pub fn av1_1080p() -> Self {
        Self {
            name: "AV1 1080p Web".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 5500,
            audio_bitrate_kbps: 192,
            video_codec: "av1".into(),
            audio_codec: "aac".into(),
            bit_depth: 8,
            color_space: Some("bt709".into()),
            rate_control: Some(RateControlMode::Vbr),
            audio_layout: None,
            intermediate_profile: None,
            container_format: None,
        }
    }

    /// Next-Generation AV1 4K UHD.
    pub fn av1_4k() -> Self {
        Self {
            name: "AV1 4K UHD".into(),
            width: 3840,
            height: 2160,
            fps: 30.0,
            video_bitrate_kbps: 18000,
            audio_bitrate_kbps: 320,
            video_codec: "av1".into(),
            audio_codec: "aac".into(),
            bit_depth: 8,
            color_space: Some("bt709".into()),
            rate_control: Some(RateControlMode::Vbr),
            audio_layout: None,
            intermediate_profile: None,
            container_format: None,
        }
    }

    /// 10-Bit HDR10 HEVC 4K UHD (BT.2020 Color Primaries + SMPTE ST 2084 PQ curve).
    pub fn hdr10_hevc_4k() -> Self {
        Self {
            name: "HDR10 HEVC 4K UHD (10-bit BT.2020 PQ)".into(),
            width: 3840,
            height: 2160,
            fps: 30.0,
            video_bitrate_kbps: 28000,
            audio_bitrate_kbps: 320,
            video_codec: "hevc".into(),
            audio_codec: "aac".into(),
            bit_depth: 10,
            color_space: Some("bt2020_pq".into()),
            rate_control: Some(RateControlMode::Vbr),
            audio_layout: None,
            intermediate_profile: None,
            container_format: None,
        }
    }

    /// 10-Bit HDR10 AV1 4K UHD.
    pub fn hdr10_av1_4k() -> Self {
        Self {
            name: "HDR10 AV1 4K UHD (10-bit BT.2020 PQ)".into(),
            width: 3840,
            height: 2160,
            fps: 30.0,
            video_bitrate_kbps: 20000,
            audio_bitrate_kbps: 320,
            video_codec: "av1".into(),
            audio_codec: "aac".into(),
            bit_depth: 10,
            color_space: Some("bt2020_pq".into()),
            rate_control: Some(RateControlMode::Vbr),
            audio_layout: None,
            intermediate_profile: None,
            container_format: None,
        }
    }

    /// Apple ProRes 422 Proxy (10-bit 4:2:2 offline proxy).
    pub fn prores_422_proxy() -> Self {
        Self {
            name: "Apple ProRes 422 Proxy".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 45000,
            audio_bitrate_kbps: 0,
            video_codec: "prores".into(),
            audio_codec: "pcm_s24le".into(),
            bit_depth: 10,
            color_space: Some("bt709".into()),
            rate_control: None,
            audio_layout: None,
            intermediate_profile: Some("proxy".into()),
            container_format: Some(IntermediateContainer::QuickTime),
        }
    }

    /// Apple ProRes 422 LT (10-bit 4:2:2 lightweight intermediate).
    pub fn prores_422_lt() -> Self {
        Self {
            name: "Apple ProRes 422 LT".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 102000,
            audio_bitrate_kbps: 0,
            video_codec: "prores".into(),
            audio_codec: "pcm_s24le".into(),
            bit_depth: 10,
            color_space: Some("bt709".into()),
            rate_control: None,
            audio_layout: None,
            intermediate_profile: Some("lt".into()),
            container_format: Some(IntermediateContainer::QuickTime),
        }
    }

    /// Apple ProRes 422 Standard Editorial Intermediate (10-bit 4:2:2).
    pub fn prores_422() -> Self {
        Self {
            name: "Apple ProRes 422".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 147000,
            audio_bitrate_kbps: 0,
            video_codec: "prores".into(),
            audio_codec: "pcm_s24le".into(),
            bit_depth: 10,
            color_space: Some("bt709".into()),
            rate_control: None,
            audio_layout: None,
            intermediate_profile: Some("standard".into()),
            container_format: Some(IntermediateContainer::QuickTime),
        }
    }

    /// Apple ProRes 422 HQ Broadcast Master (10-bit 4:2:2).
    pub fn prores_422_hq() -> Self {
        Self {
            name: "Apple ProRes 422 HQ Broadcast Master".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 220000,
            audio_bitrate_kbps: 0,
            video_codec: "prores".into(),
            audio_codec: "pcm_s24le".into(),
            bit_depth: 10,
            color_space: Some("bt709".into()),
            rate_control: None,
            audio_layout: None,
            intermediate_profile: Some("hq".into()),
            container_format: Some(IntermediateContainer::QuickTime),
        }
    }

    /// Preserved alias for Apple ProRes 422 HQ Broadcast Master (10-bit 4:2:2).
    pub fn mastering_prores_422() -> Self {
        Self::prores_422_hq()
    }

    /// Apple ProRes 4444 Cinema & VFX Master (10-bit 4:4:4 with uncompressed alpha capability).
    pub fn prores_4444() -> Self {
        Self {
            name: "Apple ProRes 4444 Cinema Master".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 330000,
            audio_bitrate_kbps: 0,
            video_codec: "prores".into(),
            audio_codec: "pcm_s24le".into(),
            bit_depth: 10,
            color_space: Some("bt709".into()),
            rate_control: None,
            audio_layout: None,
            intermediate_profile: Some("4444".into()),
            container_format: Some(IntermediateContainer::QuickTime),
        }
    }

    /// Apple ProRes 4444 XQ Maximum Dynamic Range Master (12-bit 4:4:4).
    pub fn prores_4444_xq() -> Self {
        Self {
            name: "Apple ProRes 4444 XQ Extreme Quality".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 500000,
            audio_bitrate_kbps: 0,
            video_codec: "prores".into(),
            audio_codec: "pcm_s24le".into(),
            bit_depth: 12,
            color_space: Some("bt709".into()),
            rate_control: None,
            audio_layout: None,
            intermediate_profile: Some("4444xq".into()),
            container_format: Some(IntermediateContainer::QuickTime),
        }
    }

    /// Avid DNxHR LB (Low Bandwidth) 8-bit 4:2:2 offline proxy.
    pub fn dnxhr_lb() -> Self {
        Self {
            name: "Avid DNxHR LB (Low Bandwidth)".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 42000,
            audio_bitrate_kbps: 0,
            video_codec: "dnxhr".into(),
            audio_codec: "pcm_s24le".into(),
            bit_depth: 8,
            color_space: Some("bt709".into()),
            rate_control: None,
            audio_layout: None,
            intermediate_profile: Some("dnxhr_lb".into()),
            container_format: Some(IntermediateContainer::QuickTime),
        }
    }

    /// Avid DNxHR SQ (Standard Quality) 8-bit 4:2:2 standard editorial.
    pub fn dnxhr_sq() -> Self {
        Self {
            name: "Avid DNxHR SQ (Standard Quality)".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 145000,
            audio_bitrate_kbps: 0,
            video_codec: "dnxhr".into(),
            audio_codec: "pcm_s24le".into(),
            bit_depth: 8,
            color_space: Some("bt709".into()),
            rate_control: None,
            audio_layout: None,
            intermediate_profile: Some("dnxhr_sq".into()),
            container_format: Some(IntermediateContainer::QuickTime),
        }
    }

    /// Avid DNxHR HQ (High Quality) 8-bit 4:2:2 high-fidelity editing.
    pub fn dnxhr_hq() -> Self {
        Self {
            name: "Avid DNxHR HQ (High Quality)".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 220000,
            audio_bitrate_kbps: 0,
            video_codec: "dnxhr".into(),
            audio_codec: "pcm_s24le".into(),
            bit_depth: 8,
            color_space: Some("bt709".into()),
            rate_control: None,
            audio_layout: None,
            intermediate_profile: Some("dnxhr_hq".into()),
            container_format: Some(IntermediateContainer::QuickTime),
        }
    }

    /// Avid DNxHR HQX (High Quality Extended) 10-bit 4:2:2 broadcast finishing master.
    pub fn dnxhr_hqx() -> Self {
        Self {
            name: "Avid DNxHR HQX (10-bit Extended Master)".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 220000,
            audio_bitrate_kbps: 0,
            video_codec: "dnxhr".into(),
            audio_codec: "pcm_s24le".into(),
            bit_depth: 10,
            color_space: Some("bt709".into()),
            rate_control: None,
            audio_layout: None,
            intermediate_profile: Some("dnxhr_hqx".into()),
            container_format: Some(IntermediateContainer::QuickTime),
        }
    }

    /// Avid DNxHR 444 Cinema & VFX Master (12-bit / 10-bit 4:4:4 RGB grading master).
    pub fn dnxhr_444() -> Self {
        Self {
            name: "Avid DNxHR 444 (Cinema 4:4:4 Master)".into(),
            width: 1920,
            height: 1080,
            fps: 30.0,
            video_bitrate_kbps: 440000,
            audio_bitrate_kbps: 0,
            video_codec: "dnxhr".into(),
            audio_codec: "pcm_s24le".into(),
            bit_depth: 12,
            color_space: Some("bt709".into()),
            rate_control: None,
            audio_layout: None,
            intermediate_profile: Some("dnxhr_444".into()),
            container_format: Some(IntermediateContainer::QuickTime),
        }
    }

    /// Calibrated YouTube 360 / Spatial Audio VR preset with 1st Order Ambisonics (AmbiX format).
    pub fn youtube_spatial_audio_360() -> Self {
        Self {
            name: "YouTube 360 Spatial Audio (AmbiX)".into(),
            width: 3840,
            height: 2160,
            fps: 30.0,
            video_bitrate_kbps: 30000,
            audio_bitrate_kbps: 512,
            video_codec: "hevc".into(),
            audio_codec: "aac".into(),
            bit_depth: 8,
            color_space: Some("bt709".into()),
            rate_control: Some(RateControlMode::Vbr),
            audio_layout: Some(rd_audio::ChannelLayout::Ambisonics1stOrder),
            intermediate_profile: None,
            container_format: None,
        }
    }

    /// Cinema 7.1.4 Immersive Bed Delivery Preset (Dolby Atmos / SMPTE delivery compatible).
    pub fn cinema_immersive_714() -> Self {
        Self {
            name: "Cinema 7.1.4 Immersive Bed Delivery".into(),
            width: 3840,
            height: 2160,
            fps: 24.0,
            video_bitrate_kbps: 45000,
            audio_bitrate_kbps: 768,
            video_codec: "hevc".into(),
            audio_codec: "pcm_s24le".into(),
            bit_depth: 10,
            color_space: Some("bt709".into()),
            rate_control: Some(RateControlMode::Vbr),
            audio_layout: Some(rd_audio::ChannelLayout::Surround714),
            intermediate_profile: None,
            container_format: None,
        }
    }

    /// Builder helper to configure intermediate profile string.
    pub fn with_intermediate_profile(mut self, profile: impl Into<String>) -> Self {
        self.intermediate_profile = Some(profile.into());
        self
    }

    /// Builder helper to configure intermediate container format (.mov or .mxf).
    pub fn with_container_format(mut self, container: IntermediateContainer) -> Self {
        self.container_format = Some(container);
        self
    }

    /// Parse active ProRes profile if video_codec is "prores".
    pub fn prores_profile(&self) -> Option<ProResProfile> {
        if self.video_codec.eq_ignore_ascii_case("prores")
            || self.video_codec.eq_ignore_ascii_case("prores_ks")
        {
            if let Some(ref p) = self.intermediate_profile {
                ProResProfile::parse_profile(p)
            } else {
                match self.bit_depth {
                    12 => Some(ProResProfile::FourFourFourFourXq),
                    _ => Some(ProResProfile::Hq),
                }
            }
        } else {
            None
        }
    }

    /// Parse active DNxHR profile if video_codec is "dnxhr" or "dnxhd".
    pub fn dnxhr_profile(&self) -> Option<DnxhrProfile> {
        if self.video_codec.eq_ignore_ascii_case("dnxhr")
            || self.video_codec.eq_ignore_ascii_case("dnxhd")
        {
            if let Some(ref p) = self.intermediate_profile {
                DnxhrProfile::parse_profile(p)
            } else {
                match self.bit_depth {
                    12 => Some(DnxhrProfile::FourFourFour),
                    10 => Some(DnxhrProfile::Hqx),
                    _ => Some(DnxhrProfile::Hq),
                }
            }
        } else {
            None
        }
    }

    /// Returns true if this preset represents a professional uncompressed/visually-lossless mastering format.
    pub fn is_intermediate_mastering(&self) -> bool {
        self.prores_profile().is_some() || self.dnxhr_profile().is_some()
    }

    /// Suggested file container extension for this preset (.mov, .mxf, or .mp4).
    pub fn suggested_container_extension(&self) -> &'static str {
        if let Some(container) = self.container_format {
            container.extension()
        } else if self.video_codec.eq_ignore_ascii_case("prores")
            || self.video_codec.eq_ignore_ascii_case("dnxhr")
            || self.video_codec.eq_ignore_ascii_case("dnxhd")
        {
            ".mov"
        } else {
            ".mp4"
        }
    }

    /// Builder helper to configure audio channel layout.
    pub fn with_audio_layout(mut self, layout: rd_audio::ChannelLayout) -> Self {
        self.audio_layout = Some(layout);
        self
    }

    /// Builder helper to set bit depth (8, 10, or 12).
    pub fn with_bit_depth(mut self, bit_depth: u32) -> Self {
        self.bit_depth = bit_depth;
        self
    }

    /// Builder helper to set color space metadata ("bt709", "bt2020_pq", "bt2020_hlg", "dci_p3").
    pub fn with_color_space(mut self, color_space: impl Into<String>) -> Self {
        self.color_space = Some(color_space.into());
        self
    }

    /// Builder helper to configure rate control mode.
    pub fn with_rate_control(mut self, rate_control: RateControlMode) -> Self {
        self.rate_control = Some(rate_control);
        self
    }
}
