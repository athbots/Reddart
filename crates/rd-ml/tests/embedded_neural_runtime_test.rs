//! Integration verification for Reddart v2.0 Pure-Rust Embedded Neural Runtime (`tract-onnx` + `candle`).

use rd_ml::{
    CompositeBackground, EmbeddedPortraitMattingOnnx, LocalModelKind, ModelManager,
    ONNX_MATTING_PROXY_SIZE, OnnxSession, PortraitMattingConfig, PortraitMattingEngine,
    VirtualGreenScreen,
};

#[test]
fn test_embedded_onnx_cnn_compiles_executes_and_separates_portrait_foreground() {
    let w = 64u32;
    let h = 64u32;
    let mut frame = vec![0u8; (w * h * 4) as usize];

    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let in_subject = (20..44).contains(&x) && (16..48).contains(&y);
            if in_subject {
                frame[idx] = 228;
                frame[idx + 1] = 170;
                frame[idx + 2] = 135;
            } else {
                // Studio green screen backdrop
                frame[idx] = 15;
                frame[idx + 1] = 215;
                frame[idx + 2] = 30;
            }
            frame[idx + 3] = 255;
        }
    }

    let (pw, ph, probs) = EmbeddedPortraitMattingOnnx::predict_alpha_probs(&frame, w, h, None)
        .expect("Built-in ONNX CNN graph should compile & infer cleanly");
    assert_eq!(pw, ONNX_MATTING_PROXY_SIZE);
    assert_eq!(ph, ONNX_MATTING_PROXY_SIZE);

    let upsampled = EmbeddedPortraitMattingOnnx::upsample_probs_to_mask(&probs, pw, ph, w, h);
    assert!(
        upsampled.get_alpha(32, 32) > 190,
        "Portrait center confidence too low: {}",
        upsampled.get_alpha(32, 32)
    );
    assert!(
        upsampled.get_alpha(2, 2) < 60,
        "Backdrop corner leak too high: {}",
        upsampled.get_alpha(2, 2)
    );

    // End-to-end PortraitMattingEngine + VirtualGreenScreen pipeline check
    let mut vgs = VirtualGreenScreen::new(PortraitMattingConfig {
        multi_scale: false,
        temporal_smooth: 0.0,
        ..Default::default()
    });
    let mut composited = vec![0u8; (w * h * 4) as usize];
    vgs.process_frame(
        &frame,
        w,
        h,
        CompositeBackground::SolidColor([12, 24, 210, 255]),
        &mut composited,
    );
    let corner_px = ((2 * w + 2) * 4) as usize;
    assert!(composited[corner_px + 2] > 180);

    // Explicitly verify direct PortraitMattingEngine instantiation also reports healthy neural runtime
    let mut engine = PortraitMattingEngine::new(PortraitMattingConfig::default());
    let direct_mask = engine.segment_frame(&frame, w, h);
    assert!(direct_mask.get_alpha(32, 32) > 190);
}

#[test]
fn test_onnx_binary_serialization_roundtrip_and_model_catalog_sha256() {
    let bytes = EmbeddedPortraitMattingOnnx::build_onnx_bytes(32);
    assert!(bytes.len() > 200);

    let session = OnnxSession::from_bytes(&bytes, "roundtrip-32x32")
        .expect("ONNX session should deserialize cleanly from bytes");
    assert_eq!(session.label(), "roundtrip-32x32");

    let zeros = vec![0.0_f32; 4 * 32 * 32];
    let (shape, probs) = session
        .run_f32(&[1, 4, 32, 32], &zeros)
        .expect("Zero input forward pass should succeed");
    assert_eq!(shape, vec![1, 1, 32, 32]);
    assert_eq!(probs.len(), 32 * 32);

    // Model catalog covers Whisper, ONNX Matting, and Built-In GGUF LLM Brain
    let full = ModelManager::full_catalog();
    assert!(full.iter().any(|m| m.kind == LocalModelKind::WhisperTinyEn));
    assert!(full.iter().any(|m| m.kind == LocalModelKind::OnnxMatting));
    assert!(
        full.iter()
            .any(|m| m.kind == LocalModelKind::LocalLlmQwen05B)
    );
    assert!(
        full.iter()
            .any(|m| m.kind == LocalModelKind::LocalLlmQwen15B)
    );

    // Verify SHA-256 verification helper against a temporary artifact
    let tmp = std::env::temp_dir().join("reddart_onnx_sha_test.onnx");
    std::fs::write(&tmp, &bytes).unwrap();
    let hex = ModelManager::sha256_file(&tmp).expect("SHA-256 digest should compute");
    assert_eq!(hex.len(), 64);
    assert!(ModelManager::verify_file_sha256(&tmp, &hex).unwrap());
    assert!(!ModelManager::verify_file_sha256(&tmp, "0000").unwrap());
    let _ = std::fs::remove_file(&tmp);
}
