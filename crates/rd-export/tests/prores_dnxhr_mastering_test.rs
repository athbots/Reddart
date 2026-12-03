//! Integration test suite for Native Apple ProRes & Avid DNxHR Intermediate Mastering Codecs,
//! 10-bit/12-bit planar YUV frame buffers, 4:2:2/4:4:4 chroma subsampling, uncompressed PCM audio,
//! and broadcast container delivery (.mov, .mxf).

use rd_export::{
    ChromaSubsampling, ColorMatrix, ColorRange, DnxhrProfile, ExportJob, ExportPreset,
    IntermediateContainer, ProResProfile, is_ffmpeg_available, planar_yuv_to_rgba8,
    rgba8_to_planar_yuv, select_encoder, select_encoder_for_profile, supports_10bit,
    supports_12bit,
};

#[test]
fn test_prores_profile_metadata_and_fourcc() {
    let profiles = [
        (ProResProfile::Proxy, 0, "proxy", "apco", "4:2:2", 10),
        (ProResProfile::Lt, 1, "lt", "apcs", "4:2:2", 10),
        (ProResProfile::Standard, 2, "standard", "apcn", "4:2:2", 10),
        (ProResProfile::Hq, 3, "hq", "apch", "4:2:2", 10),
        (
            ProResProfile::FourFourFourFour,
            4,
            "4444",
            "ap4h",
            "4:4:4",
            10,
        ),
        (
            ProResProfile::FourFourFourFourXq,
            5,
            "4444xq",
            "ap4x",
            "4:4:4",
            12,
        ),
    ];

    for (prof, num, name, fourcc, subsampling, bit_depth) in profiles {
        assert_eq!(prof.profile_number(), num);
        assert_eq!(prof.profile_name(), name);
        assert_eq!(prof.fourcc(), fourcc);
        assert_eq!(prof.chroma_subsampling(), subsampling);
        assert_eq!(prof.default_bit_depth(), bit_depth);

        // Verify string parser
        assert_eq!(ProResProfile::parse_profile(name), Some(prof));
        assert_eq!(ProResProfile::parse_profile(&num.to_string()), Some(prof));

        // Verify nominal bitrates scale with resolution and frame rate
        let br_1080p = prof.nominal_bitrate_kbps(1920, 1080, 29.97);
        let br_4k = prof.nominal_bitrate_kbps(3840, 2160, 29.97);
        assert!(br_4k >= br_1080p * 3);
    }
}

#[test]
fn test_dnxhr_profile_metadata_and_fourcc() {
    let profiles = [
        (DnxhrProfile::Lb, 1, "dnxhr_lb", "AVdh", "4:2:2", 8),
        (DnxhrProfile::Sq, 2, "dnxhr_sq", "AVdh", "4:2:2", 8),
        (DnxhrProfile::Hq, 3, "dnxhr_hq", "AVdh", "4:2:2", 8),
        (DnxhrProfile::Hqx, 4, "dnxhr_hqx", "AVdh", "4:2:2", 10),
        (
            DnxhrProfile::FourFourFour,
            5,
            "dnxhr_444",
            "AVdh",
            "4:4:4",
            12,
        ),
    ];

    for (prof, id, name, fourcc, subsampling, bit_depth) in profiles {
        assert_eq!(prof.profile_id(), id);
        assert_eq!(prof.profile_name(), name);
        assert_eq!(prof.fourcc(), fourcc);
        assert_eq!(prof.chroma_subsampling(), subsampling);
        assert_eq!(prof.default_bit_depth(), bit_depth);

        // Verify string parser
        assert_eq!(DnxhrProfile::parse_profile(name), Some(prof));

        // Verify nominal bitrates scale with resolution and frame rate
        let br_1080p = prof.nominal_bitrate_kbps(1920, 1080, 29.97);
        let br_4k = prof.nominal_bitrate_kbps(3840, 2160, 29.97);
        assert!(br_4k >= br_1080p * 3);
    }
}

#[test]
fn test_mastering_preset_constructors() {
    // 1. ProRes presets
    let proxy = ExportPreset::prores_422_proxy();
    assert_eq!(proxy.video_codec, "prores");
    assert_eq!(proxy.bit_depth, 10);
    assert_eq!(proxy.audio_codec, "pcm_s24le");
    assert_eq!(proxy.prores_profile(), Some(ProResProfile::Proxy));
    assert!(proxy.is_intermediate_mastering());
    assert_eq!(proxy.suggested_container_extension(), ".mov");

    let lt = ExportPreset::prores_422_lt();
    assert_eq!(lt.prores_profile(), Some(ProResProfile::Lt));

    let standard = ExportPreset::prores_422();
    assert_eq!(standard.prores_profile(), Some(ProResProfile::Standard));

    let hq = ExportPreset::prores_422_hq();
    assert_eq!(hq.prores_profile(), Some(ProResProfile::Hq));

    let mastering = ExportPreset::mastering_prores_422();
    assert_eq!(mastering.prores_profile(), Some(ProResProfile::Hq));

    let p4444 = ExportPreset::prores_4444();
    assert_eq!(p4444.bit_depth, 10);
    assert_eq!(
        p4444.prores_profile(),
        Some(ProResProfile::FourFourFourFour)
    );

    let p4444_xq = ExportPreset::prores_4444_xq();
    assert_eq!(p4444_xq.bit_depth, 12);
    assert_eq!(
        p4444_xq.prores_profile(),
        Some(ProResProfile::FourFourFourFourXq)
    );

    // 2. Avid DNxHR presets
    let lb = ExportPreset::dnxhr_lb();
    assert_eq!(lb.video_codec, "dnxhr");
    assert_eq!(lb.bit_depth, 8);
    assert_eq!(lb.audio_codec, "pcm_s24le");
    assert_eq!(lb.dnxhr_profile(), Some(DnxhrProfile::Lb));
    assert!(lb.is_intermediate_mastering());

    let sq = ExportPreset::dnxhr_sq();
    assert_eq!(sq.dnxhr_profile(), Some(DnxhrProfile::Sq));

    let dnx_hq = ExportPreset::dnxhr_hq();
    assert_eq!(dnx_hq.dnxhr_profile(), Some(DnxhrProfile::Hq));

    let hqx = ExportPreset::dnxhr_hqx();
    assert_eq!(hqx.bit_depth, 10);
    assert_eq!(hqx.dnxhr_profile(), Some(DnxhrProfile::Hqx));

    let dnx_444 = ExportPreset::dnxhr_444();
    assert_eq!(dnx_444.bit_depth, 12);
    assert_eq!(dnx_444.dnxhr_profile(), Some(DnxhrProfile::FourFourFour));

    // 3. Container formatting
    let mxf_preset = ExportPreset::dnxhr_hqx().with_container_format(IntermediateContainer::Mxf);
    assert_eq!(mxf_preset.suggested_container_extension(), ".mxf");
}

#[test]
fn test_intermediate_preset_serialization() {
    let preset = ExportPreset::prores_422_hq()
        .with_color_space("bt709")
        .with_container_format(IntermediateContainer::QuickTime);

    let json = serde_json::to_string_pretty(&preset).expect("Serialize ProRes preset");
    let deserialized: ExportPreset =
        serde_json::from_str(&json).expect("Deserialize ProRes preset");

    assert_eq!(preset, deserialized);
    assert_eq!(deserialized.prores_profile(), Some(ProResProfile::Hq));
    assert_eq!(
        deserialized.container_format,
        Some(IntermediateContainer::QuickTime)
    );

    let dnx_preset = ExportPreset::dnxhr_444().with_container_format(IntermediateContainer::Mxf);
    let dnx_json = serde_json::to_string(&dnx_preset).expect("Serialize DNxHR preset");
    let dnx_deser: ExportPreset =
        serde_json::from_str(&dnx_json).expect("Deserialize DNxHR preset");

    assert_eq!(dnx_preset, dnx_deser);
    assert_eq!(dnx_deser.dnxhr_profile(), Some(DnxhrProfile::FourFourFour));
    assert_eq!(dnx_deser.container_format, Some(IntermediateContainer::Mxf));
}

#[test]
fn test_encoder_selection_and_bit_depth_support() {
    // 10-bit support
    assert!(supports_10bit("prores"));
    assert!(supports_10bit("prores_ks"));
    assert!(supports_10bit("dnxhd"));
    assert!(supports_10bit("dnxhr"));
    assert!(supports_10bit("libx265"));

    // 12-bit support
    assert!(supports_12bit("prores"));
    assert!(supports_12bit("prores_ks"));
    assert!(supports_12bit("dnxhd"));
    assert!(supports_12bit("dnxhr"));
    assert!(supports_12bit("libx265"));
    assert!(!supports_12bit("h264"));
    assert!(!supports_12bit("h264_nvenc"));

    // Encoder resolution
    assert_eq!(select_encoder("prores"), "prores_ks");
    assert_eq!(select_encoder("prores_ks"), "prores_ks");
    assert_eq!(select_encoder("dnxhr"), "dnxhd");
    assert_eq!(select_encoder("dnxhd"), "dnxhd");

    // Profile-aware resolution
    assert_eq!(select_encoder_for_profile("prores", 10), "prores_ks");
    assert_eq!(select_encoder_for_profile("prores", 12), "prores_ks");
    assert_eq!(select_encoder_for_profile("dnxhr", 8), "dnxhd");
    assert_eq!(select_encoder_for_profile("dnxhr", 10), "dnxhd");
    assert_eq!(select_encoder_for_profile("dnxhr", 12), "dnxhd");
}

#[test]
fn test_planar_yuv_frame_conversions_and_subsampling() {
    let w = 128;
    let h = 64;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            rgba[idx] = (x * 2) as u8;
            rgba[idx + 1] = (y * 4) as u8;
            rgba[idx + 2] = 200;
            rgba[idx + 3] = 255;
        }
    }

    // 1. 10-bit 4:2:2 Rec.709 Studio Range
    let f10_709 = rgba8_to_planar_yuv(
        &rgba,
        w,
        h,
        10,
        ChromaSubsampling::Yuv422,
        ColorMatrix::Bt709,
        ColorRange::Studio,
    );
    assert_eq!(f10_709.bit_depth, 10);
    assert_eq!(f10_709.subsampling, ChromaSubsampling::Yuv422);
    let (y_len, u_len, v_len, _) = f10_709.sample_counts();
    assert_eq!(y_len, (w * h) as usize);
    assert_eq!(u_len, ((w / 2) * h) as usize);
    assert_eq!(v_len, ((w / 2) * h) as usize);
    assert_eq!(f10_709.byte_size(), (y_len + u_len + v_len) * 2);

    let raw_bytes = f10_709.to_raw_bytes_le();
    assert_eq!(raw_bytes.len(), f10_709.byte_size());

    // 2. 10-bit 4:2:2 BT.2020 Studio Range
    let f10_2020 = rgba8_to_planar_yuv(
        &rgba,
        w,
        h,
        10,
        ChromaSubsampling::Yuv422,
        ColorMatrix::Bt2020,
        ColorRange::Studio,
    );
    assert_eq!(f10_2020.matrix, ColorMatrix::Bt2020);

    // 3. 12-bit 4:4:4 Full Range
    let f12_444 = rgba8_to_planar_yuv(
        &rgba,
        w,
        h,
        12,
        ChromaSubsampling::Yuv444,
        ColorMatrix::Bt709,
        ColorRange::Full,
    );
    assert_eq!(f12_444.bit_depth, 12);
    assert_eq!(f12_444.subsampling, ChromaSubsampling::Yuv444);
    assert_eq!(f12_444.u_plane.len(), (w * h) as usize);
    assert_eq!(f12_444.v_plane.len(), (w * h) as usize);

    // Roundtrip verification: reconstructed image matches original with high fidelity
    let recon = planar_yuv_to_rgba8(&f10_709);
    assert_eq!(recon.len(), rgba.len());
    let mut max_diff = 0i32;
    for i in (0..rgba.len()).step_by(4) {
        max_diff = max_diff
            .max((rgba[i] as i32 - recon[i] as i32).abs())
            .max((rgba[i + 1] as i32 - recon[i + 1] as i32).abs())
            .max((rgba[i + 2] as i32 - recon[i + 2] as i32).abs());
    }
    assert!(
        max_diff <= 4,
        "Planar roundtrip diff {} exceeded threshold",
        max_diff
    );
}

#[test]
fn test_real_prores_mastering_export_and_probe() {
    if !is_ffmpeg_available() {
        println!("Skipping real ProRes export test: ffmpeg/ffprobe not available");
        return;
    }

    let temp_dir =
        std::env::temp_dir().join(format!("reddart_prores_test_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).expect("Create temp dir");

    let out_mov = temp_dir.join("master_prores_hq.mov");
    let mut preset = ExportPreset::prores_422_hq();
    preset.width = 1280;
    preset.height = 720;
    preset.fps = 30.0;

    let res = ExportJob::render_to_file(&out_mov, &preset, 0.5);
    assert!(res.is_ok(), "ProRes render failed: {:?}", res);
    assert!(out_mov.exists(), "Output ProRes MOV must exist on disk");

    let probe = ExportJob::probe_file(&out_mov).expect("Probe ProRes file");
    assert!(probe.has_video, "ProRes master must contain video stream");
    assert!(probe.has_audio, "ProRes master must contain audio stream");
    assert_eq!(probe.width, Some(1280));
    assert_eq!(probe.height, Some(720));
    assert_eq!(probe.video_codec.as_deref(), Some("prores"));
    assert_eq!(probe.profile.as_deref(), Some("HQ"));
    assert_eq!(probe.pix_fmt.as_deref(), Some("yuv422p10le"));
    assert_eq!(probe.bit_depth, Some(10));
    assert_eq!(probe.audio_codec.as_deref(), Some("pcm_s24le"));
    assert_eq!(probe.audio_sample_rate, Some(48000));

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_real_prores_4444_export_and_probe() {
    if !is_ffmpeg_available() {
        println!("Skipping real ProRes 4444 export test: ffmpeg/ffprobe not available");
        return;
    }

    let temp_dir =
        std::env::temp_dir().join(format!("reddart_prores4444_test_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).expect("Create temp dir");

    let out_mov = temp_dir.join("master_prores_4444.mov");
    let mut preset = ExportPreset::prores_4444();
    preset.width = 1280;
    preset.height = 720;
    preset.fps = 30.0;

    let res = ExportJob::render_to_file(&out_mov, &preset, 0.5);
    assert!(res.is_ok(), "ProRes 4444 render failed: {:?}", res);
    assert!(out_mov.exists());

    let probe = ExportJob::probe_file(&out_mov).expect("Probe ProRes 4444 file");
    assert!(probe.has_video);
    assert_eq!(probe.video_codec.as_deref(), Some("prores"));
    assert!(
        matches!(
            probe.pix_fmt.as_deref(),
            Some("yuv444p10le") | Some("yuv444p12le")
        ),
        "Unexpected ProRes 4444 pix_fmt: {:?}",
        probe.pix_fmt
    );
    assert!(
        matches!(probe.bit_depth, Some(10) | Some(12)),
        "Unexpected ProRes 4444 bit_depth: {:?}",
        probe.bit_depth
    );

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_real_dnxhr_hqx_mxf_export_and_probe() {
    if !is_ffmpeg_available() {
        println!("Skipping real DNxHR HQX MXF export test: ffmpeg/ffprobe not available");
        return;
    }

    let temp_dir =
        std::env::temp_dir().join(format!("reddart_dnxhr_test_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).expect("Create temp dir");

    let out_mxf = temp_dir.join("master_dnxhr_hqx.mxf");
    let mut preset = ExportPreset::dnxhr_hqx().with_container_format(IntermediateContainer::Mxf);
    preset.width = 1280;
    preset.height = 720;
    preset.fps = 30.0;

    let res = ExportJob::render_to_file(&out_mxf, &preset, 0.5);
    assert!(res.is_ok(), "DNxHR HQX render failed: {:?}", res);
    assert!(out_mxf.exists(), "Output DNxHR MXF must exist on disk");

    let probe = ExportJob::probe_file(&out_mxf).expect("Probe DNxHR file");
    assert!(probe.has_video, "DNxHR master must contain video stream");
    assert!(probe.has_audio, "DNxHR master must contain audio stream");
    assert_eq!(probe.width, Some(1280));
    assert_eq!(probe.height, Some(720));
    assert_eq!(probe.video_codec.as_deref(), Some("dnxhd"));
    assert_eq!(probe.profile.as_deref(), Some("DNXHR HQX"));
    assert_eq!(probe.pix_fmt.as_deref(), Some("yuv422p10le"));
    assert_eq!(probe.bit_depth, Some(10));
    assert_eq!(probe.audio_codec.as_deref(), Some("pcm_s24le"));

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_real_dnxhr_444_export_and_probe() {
    if !is_ffmpeg_available() {
        println!("Skipping real DNxHR 444 export test: ffmpeg/ffprobe not available");
        return;
    }

    let temp_dir =
        std::env::temp_dir().join(format!("reddart_dnx444_test_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).expect("Create temp dir");

    let out_mov = temp_dir.join("master_dnxhr_444.mov");
    let mut preset = ExportPreset::dnxhr_444();
    preset.width = 1280;
    preset.height = 720;
    preset.fps = 30.0;

    let res = ExportJob::render_to_file(&out_mov, &preset, 0.5);
    assert!(res.is_ok(), "DNxHR 444 render failed: {:?}", res);
    assert!(out_mov.exists());

    let probe = ExportJob::probe_file(&out_mov).expect("Probe DNxHR 444 file");
    assert!(probe.has_video);
    assert_eq!(probe.video_codec.as_deref(), Some("dnxhd"));
    assert_eq!(probe.profile.as_deref(), Some("DNXHR 444"));
    assert_eq!(probe.pix_fmt.as_deref(), Some("yuv444p10le"));

    let _ = std::fs::remove_dir_all(&temp_dir);
}
