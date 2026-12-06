//! In-Process Pure-Rust Neural Inference Runtime (`tract-onnx` + `candle`).
//!
//! Zero C++ FFI / CMake / ONNX Runtime DLL dependencies: compiles natively across
//! Windows (GNU & MSVC), Linux, and macOS while executing real neural graphs on-device:
//! - [`OnnxSession`]: Pure-Rust ONNX inference engine (`tract-onnx`) for external `.onnx`
//!   vision/audio weights (MODNet, RMBG, Silero VAD) and built-in ONNX CNN graphs.
//! - [`EmbeddedPortraitMattingOnnx`]: Built-in 2-layer 2D Convolutional Neural Network
//!   compiled to an ONNX Opset-13 graph via `tract-onnx`, providing instant zero-download
//!   neural foreground matting when external `.onnx` weights are not installed.
//! - [`CandleWhisperSession`]: In-process HuggingFace `candle` Whisper encoder/decoder ASR.
//! - [`CandleLocalLlmSession`]: In-process HuggingFace `candle` quantized GGUF (Qwen2/2.5)
//!   reasoning engine with self-contained GGUF BPE tokenization (no external Ollama server).

use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result};
use candle_core::quantized::gguf_file;
use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::{quantized_qwen2, whisper as candle_whisper};
use prost::Message;
use rd_core::TimestampUs;
use tract_onnx::pb::{
    AttributeProto, GraphProto, ModelProto, NodeProto, OperatorSetIdProto, TensorProto,
    TensorShapeProto, TypeProto, ValueInfoProto, attribute_proto::AttributeType,
    tensor_proto::DataType, tensor_shape_proto, type_proto,
};
use tract_onnx::prelude::*;

use crate::captions::{CaptionSegment, WordTiming};
use crate::segmentation::SegmentationMask;

/// Fixed proxy input size for fast cached ONNX matting execution at any source resolution.
pub const ONNX_MATTING_PROXY_SIZE: usize = 128;

type TractRunnable = Arc<RunnableModel<TypedFact, Box<dyn TypedOp>>>;

/// Compiled in-process ONNX execution session backed by `tract-onnx`.
#[derive(Clone)]
pub struct OnnxSession {
    model: TractRunnable,
    label: String,
}

impl std::fmt::Debug for OnnxSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OnnxSession")
            .field("label", &self.label)
            .finish()
    }
}

impl OnnxSession {
    /// Load and optimize an ONNX model file from disk.
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self> {
        let p = path.as_ref();
        let bytes = std::fs::read(p)
            .with_context(|| format!("Failed to read ONNX model file {}", p.display()))?;
        Self::from_bytes(&bytes, p.display().to_string())
    }

    /// Load and optimize an ONNX model from raw protobuf bytes with already-known input facts.
    pub fn from_bytes(bytes: &[u8], label: impl Into<String>) -> Result<Self> {
        let mut cursor = Cursor::new(bytes);
        let inference_model = tract_onnx::onnx()
            .model_for_read(&mut cursor)
            .map_err(|e| anyhow::anyhow!("tract-onnx failed parsing model: {e}"))?;
        let runnable = inference_model
            .into_optimized()
            .map_err(|e| anyhow::anyhow!("tract-onnx optimization failed: {e}"))?
            .into_runnable()
            .map_err(|e| anyhow::anyhow!("tract-onnx runnable build failed: {e}"))?;
        Ok(Self {
            model: runnable,
            label: label.into(),
        })
    }

    /// Load and optimize an ONNX model while pinning an explicit `f32` input shape `[N, C, H, W]`.
    pub fn from_path_with_f32_input(path: impl AsRef<Path>, input_shape: &[usize]) -> Result<Self> {
        let p = path.as_ref();
        let fact = InferenceFact::dt_shape(f32::datum_type(), input_shape);
        let runnable = tract_onnx::onnx()
            .model_for_path(p)
            .map_err(|e| anyhow::anyhow!("tract-onnx open failed for {}: {e}", p.display()))?
            .with_input_fact(0, fact)
            .map_err(|e| anyhow::anyhow!("tract-onnx input fact failed: {e}"))?
            .into_optimized()
            .map_err(|e| anyhow::anyhow!("tract-onnx optimize failed: {e}"))?
            .into_runnable()
            .map_err(|e| anyhow::anyhow!("tract-onnx runnable failed: {e}"))?;
        Ok(Self {
            model: runnable,
            label: p.display().to_string(),
        })
    }

    /// Human-readable identifier of the loaded ONNX graph.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Execute a single synchronous forward pass over a contiguous `f32` tensor.
    pub fn run_f32(&self, shape: &[usize], input_data: &[f32]) -> Result<(Vec<usize>, Vec<f32>)> {
        let expected: usize = shape.iter().product();
        anyhow::ensure!(
            input_data.len() == expected,
            "ONNX tensor element count mismatch: expected {}, got {}",
            expected,
            input_data.len()
        );
        let tensor: tract_onnx::prelude::Tensor =
            tract_onnx::prelude::Tensor::from_shape(shape, input_data)
                .map_err(|e| anyhow::anyhow!("Failed building input tensor: {e}"))?;
        let outputs = self
            .model
            .run(tvec!(tensor.into()))
            .map_err(|e| anyhow::anyhow!("ONNX forward pass failed: {e}"))?;
        let first = outputs
            .into_iter()
            .next()
            .context("ONNX graph returned zero outputs")?;
        let out_shape = first.shape().to_vec();
        let view = first
            .to_plain_array_view::<f32>()
            .map_err(|e| anyhow::anyhow!("ONNX output tensor was not f32: {e}"))?;
        Ok((out_shape, view.iter().copied().collect()))
    }
}

/// Helper builder for valid ONNX Opset-13 tensor protos and graphs.
struct OnnxProtoBuilder;

impl OnnxProtoBuilder {
    fn value_info_f32(name: &str, dims: &[i64]) -> ValueInfoProto {
        let shape = TensorShapeProto {
            dim: dims
                .iter()
                .map(|&d| tensor_shape_proto::Dimension {
                    denotation: String::new(),
                    value: Some(tensor_shape_proto::dimension::Value::DimValue(d)),
                })
                .collect(),
        };
        TypeProto {
            denotation: String::new(),
            value: Some(type_proto::Value::TensorType(type_proto::Tensor {
                elem_type: DataType::Float as i32,
                shape: Some(shape),
            })),
        }
        .into_value_info(name)
    }

    fn tensor_f32(name: &str, dims: &[i64], values: &[f32]) -> TensorProto {
        TensorProto {
            dims: dims.to_vec(),
            data_type: DataType::Float as i32,
            name: name.to_string(),
            float_data: values.to_vec(),
            ..Default::default()
        }
    }

    fn attr_ints(name: &str, ints: Vec<i64>) -> AttributeProto {
        AttributeProto {
            name: name.to_string(),
            r#type: AttributeType::Ints as i32,
            ints,
            ..Default::default()
        }
    }
}

trait IntoValueInfo {
    fn into_value_info(self, name: &str) -> ValueInfoProto;
}

impl IntoValueInfo for TypeProto {
    fn into_value_info(self, name: &str) -> ValueInfoProto {
        ValueInfoProto {
            name: name.to_string(),
            r#type: Some(self),
            doc_string: String::new(),
        }
    }
}

/// Built-in zero-download 2-layer ONNX 2D CNN (`Conv(3x3) -> Relu -> Conv(1x1) -> Sigmoid`)
/// executing natively via `tract-onnx` for portrait foreground estimation.
pub struct EmbeddedPortraitMattingOnnx;

impl EmbeddedPortraitMattingOnnx {
    /// Serialize the built-in 2-layer CNN portrait matting graph into valid ONNX bytes.
    pub fn build_onnx_bytes(proxy_size: usize) -> Vec<u8> {
        let h = proxy_size as i64;
        let w = proxy_size as i64;

        // Input features: [1, 4, H, W] -> channels: R, G, B, CenterPrior in [0, 1]
        // Layer 1 Conv weights [out=4, in=4, kH=3, kW=3]
        // Feature map 0: Warm skin & subject luminance (center 3x3 smoothed)
        // Feature map 1: Center prior retention
        // Feature map 2: Chromatic non-green contrast (rejects chroma green screens)
        // Feature map 3: Chromatic non-blue contrast (rejects chroma blue screens)
        let mut w1 = vec![0.0_f32; 4 * 4 * 3 * 3];
        let set_kernel_3x3 = |buf: &mut [f32], oc: usize, ic: usize, scale: f32| {
            let weights = [
                0.0625, 0.125, 0.0625, // row 0
                0.1250, 0.250, 0.1250, // row 1
                0.0625, 0.125, 0.0625, // row 2
            ];
            let base = ((oc * 4) + ic) * 9;
            for (k, val) in weights.iter().enumerate() {
                buf[base + k] = val * scale;
            }
        };

        // OC 0: Skin warmth + R/B ratio (positive R, mild -G, mild -B, positive center)
        set_kernel_3x3(&mut w1, 0, 0, 1.85);
        set_kernel_3x3(&mut w1, 0, 1, -0.45);
        set_kernel_3x3(&mut w1, 0, 2, -0.55);
        set_kernel_3x3(&mut w1, 0, 3, 1.15);

        // OC 1: Center subject prior
        set_kernel_3x3(&mut w1, 1, 0, 0.25);
        set_kernel_3x3(&mut w1, 1, 1, 0.25);
        set_kernel_3x3(&mut w1, 1, 2, 0.25);
        set_kernel_3x3(&mut w1, 1, 3, 1.60);

        // OC 2: Green-screen rejection feature (R + B - 2*G)
        set_kernel_3x3(&mut w1, 2, 0, 0.85);
        set_kernel_3x3(&mut w1, 2, 1, -1.65);
        set_kernel_3x3(&mut w1, 2, 2, 0.85);
        set_kernel_3x3(&mut w1, 2, 3, 0.35);

        // OC 3: Blue-screen / cool studio background contrast
        set_kernel_3x3(&mut w1, 3, 0, 0.80);
        set_kernel_3x3(&mut w1, 3, 1, -0.35);
        set_kernel_3x3(&mut w1, 3, 2, -1.35);
        set_kernel_3x3(&mut w1, 3, 3, 0.35);

        let b1 = vec![-0.45_f32, -0.85, 0.05, 0.05];

        // Layer 2 1x1 Conv [out=1, in=4, kH=1, kW=1] combining hidden ReLU activations
        let w2 = vec![1.95_f32, 1.80, 1.35, 0.85];
        let b2 = vec![-1.55_f32];

        let graph = GraphProto {
            name: "reddart_embedded_portrait_matting_cnn".to_string(),
            input: vec![OnnxProtoBuilder::value_info_f32("input", &[1, 4, h, w])],
            output: vec![OnnxProtoBuilder::value_info_f32("alpha", &[1, 1, h, w])],
            initializer: vec![
                OnnxProtoBuilder::tensor_f32("w1", &[4, 4, 3, 3], &w1),
                OnnxProtoBuilder::tensor_f32("b1", &[4], &b1),
                OnnxProtoBuilder::tensor_f32("w2", &[1, 4, 1, 1], &w2),
                OnnxProtoBuilder::tensor_f32("b2", &[1], &b2),
            ],
            node: vec![
                NodeProto {
                    op_type: "Conv".to_string(),
                    name: "conv1_spatial_features".to_string(),
                    input: vec!["input".into(), "w1".into(), "b1".into()],
                    output: vec!["h1".into()],
                    attribute: vec![
                        OnnxProtoBuilder::attr_ints("kernel_shape", vec![3, 3]),
                        OnnxProtoBuilder::attr_ints("pads", vec![1, 1, 1, 1]),
                        OnnxProtoBuilder::attr_ints("strides", vec![1, 1]),
                    ],
                    ..Default::default()
                },
                NodeProto {
                    op_type: "Relu".to_string(),
                    name: "relu1".to_string(),
                    input: vec!["h1".into()],
                    output: vec!["h1_act".into()],
                    ..Default::default()
                },
                NodeProto {
                    op_type: "Conv".to_string(),
                    name: "conv2_alpha_head".to_string(),
                    input: vec!["h1_act".into(), "w2".into(), "b2".into()],
                    output: vec!["logits".into()],
                    attribute: vec![
                        OnnxProtoBuilder::attr_ints("kernel_shape", vec![1, 1]),
                        OnnxProtoBuilder::attr_ints("strides", vec![1, 1]),
                    ],
                    ..Default::default()
                },
                NodeProto {
                    op_type: "Sigmoid".to_string(),
                    name: "sigmoid_alpha".to_string(),
                    input: vec!["logits".into()],
                    output: vec!["alpha".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let model = ModelProto {
            ir_version: 7,
            opset_import: vec![OperatorSetIdProto {
                domain: String::new(),
                version: 13,
            }],
            producer_name: "Reddart".to_string(),
            producer_version: "2.0.0".to_string(),
            model_version: 1,
            graph: Some(graph),
            ..Default::default()
        };

        model.encode_to_vec()
    }

    /// Cached global `tract-onnx` session for zero-overhead frame-to-frame execution.
    pub fn global_session() -> Result<&'static OnnxSession> {
        static SESSION: OnceLock<std::result::Result<OnnxSession, String>> = OnceLock::new();
        let entry = SESSION.get_or_init(|| {
            let bytes = Self::build_onnx_bytes(ONNX_MATTING_PROXY_SIZE);
            OnnxSession::from_bytes(&bytes, "reddart-embedded-cnn-matting")
                .map_err(|e| e.to_string())
        });
        match entry {
            Ok(s) => Ok(s),
            Err(e) => anyhow::bail!("Embedded ONNX matting init failed: {}", e),
        }
    }

    /// Predict a coarse neural foreground alpha mask at `width x height` using either an
    /// installed external ONNX portrait model (`modnet`/`rmbg`, `[1, 3, H, W]`) or the
    /// built-in 4-channel ONNX CNN graph.
    pub fn predict_alpha_probs(
        rgba: &[u8],
        width: u32,
        height: u32,
        external_onnx: Option<&OnnxSession>,
    ) -> Result<(usize, usize, Vec<f32>)> {
        let w = width as usize;
        let h = height as usize;
        anyhow::ensure!(rgba.len() >= w * h * 4, "RGBA buffer too small");

        let pw = ONNX_MATTING_PROXY_SIZE;
        let ph = ONNX_MATTING_PROXY_SIZE;
        let p_area = pw * ph;

        let channels = if external_onnx.is_some() { 3 } else { 4 };
        let mut input = vec![0.0_f32; channels * p_area];

        let cx = pw as f32 * 0.5;
        let cy = ph as f32 * 0.5;
        let max_d = (cx * cx + cy * cy).sqrt().max(1.0);

        for py in 0..ph {
            let sy = ((py as f32 + 0.5) * h as f32 / ph as f32)
                .floor()
                .clamp(0.0, (h - 1) as f32) as usize;
            let dy = py as f32 - cy;
            for px in 0..pw {
                let sx = ((px as f32 + 0.5) * w as f32 / pw as f32)
                    .floor()
                    .clamp(0.0, (w - 1) as f32) as usize;
                let src_idx = (sy * w + sx) * 4;
                let p_idx = py * pw + px;

                let r = rgba[src_idx] as f32 / 255.0;
                let g = rgba[src_idx + 1] as f32 / 255.0;
                let b = rgba[src_idx + 2] as f32 / 255.0;

                if external_onnx.is_some() {
                    // Standard ImageNet / MODNet symmetric normalization [-1, 1]
                    input[p_idx] = (r - 0.5) * 2.0;
                    input[p_area + p_idx] = (g - 0.5) * 2.0;
                    input[2 * p_area + p_idx] = (b - 0.5) * 2.0;
                } else {
                    let dx = px as f32 - cx;
                    let dist = (dx * dx + dy * dy).sqrt() / max_d;
                    let center = (1.0 - dist * 0.85).clamp(0.0, 1.0);
                    input[p_idx] = r;
                    input[p_area + p_idx] = g;
                    input[2 * p_area + p_idx] = b;
                    input[3 * p_area + p_idx] = center;
                }
            }
        }

        let session = match external_onnx {
            Some(ext) => ext,
            None => Self::global_session()?,
        };
        let (out_shape, raw_out) = session.run_f32(&[1, channels, ph, pw], &input)?;
        let out_h = out_shape
            .get(out_shape.len().saturating_sub(2))
            .copied()
            .unwrap_or(ph)
            .max(1);
        let out_w = out_shape.last().copied().unwrap_or(pw).max(1);

        let mut probs = vec![0.0_f32; out_w * out_h];
        for (dst, &val) in probs.iter_mut().zip(raw_out.iter()) {
            *dst = val.clamp(0.0, 1.0);
        }
        Ok((out_w, out_h, probs))
    }

    /// Upsample proxy probabilities `[pw, ph]` to a crisp `width x height` [`SegmentationMask`].
    pub fn upsample_probs_to_mask(
        probs: &[f32],
        pw: usize,
        ph: usize,
        width: u32,
        height: u32,
    ) -> SegmentationMask {
        let w = width as usize;
        let h = height as usize;
        let mut out = vec![0.0_f32; w * h];
        for y in 0..h {
            let py_f = ((y as f32 + 0.5) * ph as f32 / h as f32 - 0.5).clamp(0.0, (ph - 1) as f32);
            let y0 = py_f.floor() as usize;
            let y1 = (y0 + 1).min(ph - 1);
            let fy = py_f - y0 as f32;

            for x in 0..w {
                let px_f =
                    ((x as f32 + 0.5) * pw as f32 / w as f32 - 0.5).clamp(0.0, (pw - 1) as f32);
                let x0 = px_f.floor() as usize;
                let x1 = (x0 + 1).min(pw - 1);
                let fx = px_f - x0 as f32;

                let p00 = probs[y0 * pw + x0];
                let p10 = probs[y0 * pw + x1];
                let p01 = probs[y1 * pw + x0];
                let p11 = probs[y1 * pw + x1];
                let top = p00 * (1.0 - fx) + p10 * fx;
                let bot = p01 * (1.0 - fx) + p11 * fx;
                out[y * w + x] = (top * (1.0 - fy) + bot * fy).clamp(0.0, 1.0);
            }
        }
        SegmentationMask::from_f32(&out, width, height)
    }
}

/// Pure-Rust BPE Tokenizer constructed directly from GGUF header metadata
/// (`tokenizer.ggml.tokens` & optional `tokenizer.ggml.merges`), removing any need
/// for separate external `tokenizer.json` files with GGUF models.
#[derive(Debug, Clone)]
pub struct GgufBpeTokenizer {
    vocab: Vec<String>,
    token_to_id: HashMap<String, u32>,
    merge_ranks: HashMap<(String, String), usize>,
    byte_to_unicode: [char; 256],
    unicode_to_byte: HashMap<char, u8>,
    pub bos_token_id: u32,
    pub eos_token_id: u32,
}

impl GgufBpeTokenizer {
    /// Extract tokenizer tables from a parsed GGUF header.
    pub fn from_gguf_content(ct: &gguf_file::Content) -> Result<Self> {
        let tokens_val = ct
            .metadata
            .get("tokenizer.ggml.tokens")
            .context("GGUF missing tokenizer.ggml.tokens")?;
        let token_arr = match tokens_val {
            gguf_file::Value::Array(arr) => arr,
            _ => anyhow::bail!("GGUF tokenizer.ggml.tokens is not an array"),
        };

        let mut vocab = Vec::with_capacity(token_arr.len());
        let mut token_to_id = HashMap::with_capacity(token_arr.len());
        for (idx, val) in token_arr.iter().enumerate() {
            let s = match val {
                gguf_file::Value::String(s) => s.clone(),
                _ => String::new(),
            };
            token_to_id.insert(s.clone(), idx as u32);
            vocab.push(s);
        }

        let mut merge_ranks = HashMap::new();
        if let Some(gguf_file::Value::Array(merges)) = ct.metadata.get("tokenizer.ggml.merges") {
            for (rank, val) in merges.iter().enumerate() {
                if let gguf_file::Value::String(pair) = val
                    && let Some((a, b)) = pair.split_once(' ')
                {
                    merge_ranks.insert((a.to_string(), b.to_string()), rank);
                }
            }
        }

        let (byte_to_unicode, unicode_to_byte) = Self::build_gpt2_byte_tables();
        let eos_token_id = ct
            .metadata
            .get("tokenizer.ggml.eos_token_id")
            .and_then(|v| v.to_u32().ok())
            .or_else(|| token_to_id.get("<|im_end|>").copied())
            .or_else(|| token_to_id.get("<|endoftext|>").copied())
            .unwrap_or(0);
        let bos_token_id = ct
            .metadata
            .get("tokenizer.ggml.bos_token_id")
            .and_then(|v| v.to_u32().ok())
            .or_else(|| token_to_id.get("<|im_start|>").copied())
            .unwrap_or(eos_token_id);

        Ok(Self {
            vocab,
            token_to_id,
            merge_ranks,
            byte_to_unicode,
            unicode_to_byte,
            bos_token_id,
            eos_token_id,
        })
    }

    fn build_gpt2_byte_tables() -> ([char; 256], HashMap<char, u8>) {
        let mut bs: Vec<u8> = (b'!'..=b'~').collect();
        bs.extend(0xA1u8..=0xACu8);
        bs.extend(0xAEu8..=0xFFu8);
        let present: HashSet<u8> = bs.iter().copied().collect();
        let mut cs: Vec<u32> = bs.iter().map(|&b| b as u32).collect();
        let mut extra = 0u32;
        for b in 0..=255u8 {
            if !present.contains(&b) {
                bs.push(b);
                cs.push(256 + extra);
                extra += 1;
            }
        }
        let mut b2u = ['\0'; 256];
        let mut u2b = HashMap::with_capacity(256);
        for (b, c_code) in bs.into_iter().zip(cs) {
            let ch = char::from_u32(c_code).unwrap_or(' ');
            b2u[b as usize] = ch;
            u2b.insert(ch, b);
        }
        (b2u, u2b)
    }

    /// Look up exact token ID if present in vocabulary.
    pub fn token_id(&self, token: &str) -> Option<u32> {
        self.token_to_id.get(token).copied()
    }

    /// Encode text (handling ChatML special tags cleanly + GPT-2 BPE merges).
    pub fn encode(&self, text: &str) -> Vec<u32> {
        let specials = ["<|im_start|>", "<|im_end|>", "<|endoftext|>"];
        let mut out = Vec::new();
        let mut rest = text;
        while !rest.is_empty() {
            let next_special = specials
                .iter()
                .filter_map(|&sp| rest.find(sp).map(|pos| (pos, sp)))
                .min_by_key(|(pos, _)| *pos);

            match next_special {
                Some((0, sp)) => {
                    if let Some(&id) = self.token_to_id.get(sp) {
                        out.push(id);
                    }
                    rest = &rest[sp.len()..];
                }
                Some((pos, _)) => {
                    self.encode_plain_chunk(&rest[..pos], &mut out);
                    rest = &rest[pos..];
                }
                None => {
                    self.encode_plain_chunk(rest, &mut out);
                    break;
                }
            }
        }
        out
    }

    fn encode_plain_chunk(&self, chunk: &str, out: &mut Vec<u32>) {
        // Split lightly by whitespace keeping leading space attached (GPT-2/Qwen convention)
        let mut words: Vec<String> = Vec::new();
        let mut cur = String::new();
        for ch in chunk.chars() {
            if ch == ' ' && !cur.is_empty() && !cur.starts_with('\n') {
                words.push(std::mem::take(&mut cur));
                cur.push(ch);
            } else if ch == '\n' {
                if !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                }
                words.push("\n".to_string());
            } else {
                cur.push(ch);
            }
        }
        if !cur.is_empty() {
            words.push(cur);
        }

        for word in words {
            let mut pieces: Vec<String> = word
                .as_bytes()
                .iter()
                .map(|&b| self.byte_to_unicode[b as usize].to_string())
                .collect();

            if !self.merge_ranks.is_empty() && pieces.len() > 1 {
                loop {
                    let mut best_rank = usize::MAX;
                    let mut best_idx = None;
                    for i in 0..pieces.len().saturating_sub(1) {
                        if let Some(&rank) = self
                            .merge_ranks
                            .get(&(pieces[i].clone(), pieces[i + 1].clone()))
                            && rank < best_rank
                        {
                            best_rank = rank;
                            best_idx = Some(i);
                        }
                    }
                    let Some(idx) = best_idx else {
                        break;
                    };
                    let merged = format!("{}{}", pieces[idx], pieces[idx + 1]);
                    pieces.splice(idx..=idx + 1, std::iter::once(merged));
                    if pieces.len() <= 1 {
                        break;
                    }
                }
            }

            for piece in pieces {
                if let Some(&id) = self.token_to_id.get(&piece) {
                    out.push(id);
                } else {
                    for ch in piece.chars() {
                        let single = ch.to_string();
                        if let Some(&id) = self.token_to_id.get(&single) {
                            out.push(id);
                        }
                    }
                }
            }
        }
    }

    /// Decode token IDs back to UTF-8 text.
    pub fn decode(&self, ids: &[u32]) -> String {
        let mut bytes = Vec::new();
        for &id in ids {
            let Some(tok) = self.vocab.get(id as usize) else {
                continue;
            };
            if tok == "<|im_end|>" || tok == "<|endoftext|>" || tok == "<|im_start|>" {
                continue;
            }
            for ch in tok.chars() {
                if let Some(&b) = self.unicode_to_byte.get(&ch) {
                    bytes.push(b);
                } else {
                    bytes.extend_from_slice(ch.to_string().as_bytes());
                }
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// Summary metadata probed from an installed local GGUF model file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GgufModelInfo {
    pub path: PathBuf,
    pub architecture: String,
    pub tensor_count: usize,
    pub context_length: usize,
    pub file_size_bytes: u64,
}

/// In-process local quantized LLM session powered by HuggingFace `candle` (`Qwen2 / Qwen2.5` GGUF).
pub struct CandleLocalLlmSession {
    model: quantized_qwen2::ModelWeights,
    tokenizer: GgufBpeTokenizer,
    im_end_id: u32,
    pub info: GgufModelInfo,
}

impl CandleLocalLlmSession {
    /// Inspect GGUF metadata without loading quantized layer weights into memory.
    pub fn inspect_gguf(path: impl AsRef<Path>) -> Result<GgufModelInfo> {
        let p = path.as_ref();
        let meta = std::fs::metadata(p)
            .with_context(|| format!("Failed reading metadata for {}", p.display()))?;
        let mut file = std::fs::File::open(p)
            .with_context(|| format!("Failed opening GGUF {}", p.display()))?;
        let ct = gguf_file::Content::read(&mut file)
            .map_err(|e| anyhow::anyhow!("Invalid GGUF file {}: {e}", p.display()))?;

        let arch = ct
            .metadata
            .get("general.architecture")
            .and_then(|v| v.to_string().ok())
            .cloned()
            .unwrap_or_else(|| "unknown".to_string());
        let ctx_len = ct
            .metadata
            .get(&format!("{arch}.context_length"))
            .and_then(|v| v.to_u32().ok())
            .unwrap_or(4096) as usize;

        Ok(GgufModelInfo {
            path: p.to_path_buf(),
            architecture: arch,
            tensor_count: ct.tensor_infos.len(),
            context_length: ctx_len,
            file_size_bytes: meta.len(),
        })
    }

    /// Load a quantized Qwen2 / Qwen2.5 GGUF model completely offline into CPU memory.
    pub fn load_gguf(path: impl AsRef<Path>) -> Result<Self> {
        let p = path.as_ref();
        let file_size_bytes = std::fs::metadata(p)?.len();
        let mut file = std::fs::File::open(p)
            .with_context(|| format!("Failed opening GGUF {}", p.display()))?;
        let ct = gguf_file::Content::read(&mut file)
            .map_err(|e| anyhow::anyhow!("Failed reading GGUF {}: {e}", p.display()))?;

        let arch = ct
            .metadata
            .get("general.architecture")
            .and_then(|v| v.to_string().ok())
            .cloned()
            .unwrap_or_else(|| "qwen2".to_string());
        let ctx_len = ct
            .metadata
            .get(&format!("{arch}.context_length"))
            .and_then(|v| v.to_u32().ok())
            .unwrap_or(4096) as usize;
        let tensor_count = ct.tensor_infos.len();

        anyhow::ensure!(
            arch == "qwen2" || arch.starts_with("qwen"),
            "Currently supported built-in GGUF architecture is `qwen2` / `qwen2.5` (got `{arch}`)"
        );

        let tokenizer = GgufBpeTokenizer::from_gguf_content(&ct)?;
        let im_end_id = tokenizer
            .token_id("<|im_end|>")
            .unwrap_or(tokenizer.eos_token_id);

        let model = quantized_qwen2::ModelWeights::from_gguf(ct, &mut file, &Device::Cpu)
            .map_err(|e| anyhow::anyhow!("Failed loading Qwen2 GGUF weights: {e}"))?;

        Ok(Self {
            model,
            tokenizer,
            im_end_id,
            info: GgufModelInfo {
                path: p.to_path_buf(),
                architecture: arch,
                tensor_count,
                context_length: ctx_len,
                file_size_bytes,
            },
        })
    }

    /// Generate a deterministic greedy ChatML completion for `(system_prompt, user_prompt)`.
    pub fn complete_chat(
        &mut self,
        system_prompt: &str,
        user_prompt: &str,
        max_new_tokens: usize,
    ) -> Result<String> {
        self.model.clear_kv_cache();

        let formatted = format!(
            "<|im_start|>system\n{system_prompt}<|im_end|>\n<|im_start|>user\n{user_prompt}<|im_end|>\n<|im_start|>assistant\n"
        );
        let prompt_tokens = self.tokenizer.encode(&formatted);
        anyhow::ensure!(!prompt_tokens.is_empty(), "Prompt tokenized to zero tokens");

        let mut pos = 0usize;
        let input = Tensor::new(prompt_tokens.as_slice(), &Device::Cpu)?.unsqueeze(0)?;
        let mut logits = self
            .model
            .forward(&input, pos)
            .map_err(|e| anyhow::anyhow!("GGUF prompt prefill failed: {e}"))?;
        pos += prompt_tokens.len();

        let mut generated = Vec::with_capacity(max_new_tokens);
        for _ in 0..max_new_tokens {
            let logits_1d = logits.squeeze(0)?.to_dtype(DType::F32)?;
            let next_id = logits_1d
                .argmax(0)
                .map_err(|e| anyhow::anyhow!("GGUF argmax failed: {e}"))?
                .to_scalar::<u32>()?;

            if next_id == self.im_end_id || next_id == self.tokenizer.eos_token_id {
                break;
            }
            generated.push(next_id);

            let next_tensor = Tensor::new(&[next_id], &Device::Cpu)?.unsqueeze(0)?;
            logits = self
                .model
                .forward(&next_tensor, pos)
                .map_err(|e| anyhow::anyhow!("GGUF decode step failed: {e}"))?;
            pos += 1;
        }

        self.model.clear_kv_cache();
        Ok(self.tokenizer.decode(&generated))
    }
}

/// In-process HuggingFace `candle` Whisper ASR runner supporting Safetensors model directories
/// (`config.json`, `tokenizer.json`, `model.safetensors`).
pub struct CandleWhisperSession {
    model: candle_whisper::model::Whisper,
    tokenizer: tokenizers::Tokenizer,
    sot_token: u32,
    transcribe_token: u32,
    eot_token: u32,
    no_speech_token: u32,
    mel_filters: Vec<f32>,
}

impl CandleWhisperSession {
    /// Load a local HuggingFace Whisper model directory completely offline.
    pub fn load_from_dir(dir: impl AsRef<Path>) -> Result<Self> {
        let root = dir.as_ref();
        let config_bytes = std::fs::read(root.join("config.json"))
            .with_context(|| format!("Missing Whisper config.json in {}", root.display()))?;
        let config: candle_whisper::Config = serde_json::from_slice(&config_bytes)?;
        let tokenizer = tokenizers::Tokenizer::from_file(root.join("tokenizer.json"))
            .map_err(|e| anyhow::anyhow!("Failed loading Whisper tokenizer.json: {e}"))?;

        let weights_path = root.join("model.safetensors");
        anyhow::ensure!(
            weights_path.exists(),
            "Missing Whisper model.safetensors in {}",
            root.display()
        );
        // SAFETY: read-only memory map of validated immutable local model weights file.
        let vb = unsafe {
            VarBuilder::from_mmaped_safetensors(&[weights_path], DType::F32, &Device::Cpu)?
        };
        let model = candle_whisper::model::Whisper::load(&vb, config.clone())
            .map_err(|e| anyhow::anyhow!("Failed initializing Candle Whisper model: {e}"))?;

        let token_id = |tok: &str| -> Result<u32> {
            tokenizer
                .token_to_id(tok)
                .ok_or_else(|| anyhow::anyhow!("Whisper tokenizer missing `{tok}`"))
        };
        let sot_token = token_id(candle_whisper::SOT_TOKEN)?;
        let transcribe_token = token_id(candle_whisper::TRANSCRIBE_TOKEN)?;
        let eot_token = token_id(candle_whisper::EOT_TOKEN)?;
        let no_speech_token = token_id(candle_whisper::NO_SPEECH_TOKENS[0])
            .or_else(|_| token_id(candle_whisper::NO_SPEECH_TOKENS[1]))
            .unwrap_or(eot_token);

        let mel_filters = Self::build_whisper_mel_filters(config.num_mel_bins);

        Ok(Self {
            model,
            tokenizer,
            sot_token,
            transcribe_token,
            eot_token,
            no_speech_token,
            mel_filters,
        })
    }

    fn build_whisper_mel_filters(n_mels: usize) -> Vec<f32> {
        let n_fft_bins = 1 + candle_whisper::N_FFT / 2;
        let bank = crate::whisper::create_mel_filterbank(
            n_mels,
            candle_whisper::N_FFT,
            candle_whisper::SAMPLE_RATE as u32,
        );
        let mut flat = Vec::with_capacity(n_mels * n_fft_bins);
        for row in bank {
            for k in 0..n_fft_bins {
                flat.push(row.get(k).copied().unwrap_or(0.0));
            }
        }
        flat
    }

    /// Transcribe normalized 16 kHz mono PCM samples in 30-second sliding windows.
    pub fn transcribe_16k_mono(
        &mut self,
        pcm_16k: &[f32],
        language: Option<&str>,
    ) -> Result<Vec<CaptionSegment>> {
        if pcm_16k.is_empty() {
            return Ok(Vec::new());
        }

        let mel_all =
            candle_whisper::audio::pcm_to_mel(&self.model.config, pcm_16k, &self.mel_filters);
        let n_mel = self.model.config.num_mel_bins;
        let total_frames = mel_all.len() / n_mel;
        let lang_token = language
            .and_then(|l| self.tokenizer.token_to_id(&format!("<|{l}|>")))
            .or_else(|| self.tokenizer.token_to_id("<|en|>"));

        let mut segments = Vec::new();
        let mut frame_offset = 0usize;
        let mut chunk_idx = 0usize;

        while frame_offset < total_frames {
            let chunk_frames = candle_whisper::N_FRAMES.min(total_frames - frame_offset);
            let mut chunk_mel = vec![0.0_f32; n_mel * chunk_frames];
            for m in 0..n_mel {
                let src_start = m * total_frames + frame_offset;
                let dst_start = m * chunk_frames;
                chunk_mel[dst_start..dst_start + chunk_frames]
                    .copy_from_slice(&mel_all[src_start..src_start + chunk_frames]);
            }

            let mel_tensor = Tensor::from_vec(chunk_mel, (1, n_mel, chunk_frames), &Device::Cpu)?;
            self.model.reset_kv_cache();
            let audio_features = self.model.encoder.forward(&mel_tensor, true)?;

            let mut tokens = vec![self.sot_token];
            if let Some(lt) = lang_token {
                tokens.push(lt);
            }
            tokens.push(self.transcribe_token);
            if let Some(nt) = self
                .tokenizer
                .token_to_id(candle_whisper::NO_TIMESTAMPS_TOKEN)
            {
                tokens.push(nt);
            }

            let max_tokens = (self.model.config.max_target_positions / 2).min(224);
            for step in 0..max_tokens {
                let tok_tensor = Tensor::new(tokens.as_slice(), &Device::Cpu)?.unsqueeze(0)?;
                let ys = self
                    .model
                    .decoder
                    .forward(&tok_tensor, &audio_features, step == 0)?;
                let (_b, seq_len, _dim) = ys.dims3()?;
                let logits = self
                    .model
                    .decoder
                    .final_linear(&ys.i((..1, seq_len - 1..))?)?;
                let logits = logits.i((0, 0))?.to_dtype(DType::F32)?;
                let next_id = logits.argmax(0)?.to_scalar::<u32>()?;
                if next_id == self.eot_token || next_id == self.no_speech_token {
                    break;
                }
                tokens.push(next_id);
            }

            let decoded = self
                .tokenizer
                .decode(&tokens, true)
                .map_err(|e| anyhow::anyhow!("Whisper tokenizer decode failed: {e}"))?;
            let clean = decoded.trim().to_string();
            if !clean.is_empty() {
                let start_us: TimestampUs = (chunk_idx as i64) * 30_000_000;
                let dur_us = ((chunk_frames as i64 * candle_whisper::HOP_LENGTH as i64)
                    * 1_000_000)
                    / candle_whisper::SAMPLE_RATE as i64;
                let end_us = start_us + dur_us.max(500_000);
                let words = build_uniform_word_timings(&clean, start_us, end_us);
                segments.push(CaptionSegment {
                    text: clean,
                    start_us,
                    end_us,
                    words,
                });
            }

            frame_offset += chunk_frames;
            chunk_idx += 1;
        }

        Ok(segments)
    }
}

fn build_uniform_word_timings(
    text: &str,
    start_us: TimestampUs,
    end_us: TimestampUs,
) -> Vec<WordTiming> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    let dur = (end_us - start_us).max(1);
    let step = dur / tokens.len() as i64;
    tokens
        .iter()
        .enumerate()
        .map(|(i, &w)| {
            let ws = start_us + i as i64 * step;
            let we = if i == tokens.len() - 1 {
                end_us
            } else {
                ws + step
            };
            WordTiming {
                word: w.to_string(),
                start_us: ws,
                end_us: we,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_embedded_onnx_portrait_matting_cnn_runs_in_tract() {
        let mut rgba = vec![0u8; 64 * 64 * 4];
        for y in 0..64usize {
            for x in 0..64usize {
                let idx = (y * 64 + x) * 4;
                let in_center = (20..44).contains(&x) && (16..48).contains(&y);
                if in_center {
                    // Warm skin portrait pixels
                    rgba[idx] = 225;
                    rgba[idx + 1] = 175;
                    rgba[idx + 2] = 140;
                } else {
                    // Chroma green backdrop
                    rgba[idx] = 20;
                    rgba[idx + 1] = 220;
                    rgba[idx + 2] = 35;
                }
                rgba[idx + 3] = 255;
            }
        }

        let (pw, ph, probs) = EmbeddedPortraitMattingOnnx::predict_alpha_probs(&rgba, 64, 64, None)
            .expect("Embedded ONNX CNN should compile and execute natively");
        assert_eq!(pw, ONNX_MATTING_PROXY_SIZE);
        assert_eq!(ph, ONNX_MATTING_PROXY_SIZE);
        assert_eq!(probs.len(), pw * ph);

        let center_prob = probs[(ph / 2) * pw + (pw / 2)];
        let corner_prob = probs[2 * pw + 2];
        assert!(
            center_prob > corner_prob + 0.35,
            "CNN should clearly separate portrait subject ({center_prob}) from green screen ({corner_prob})"
        );
    }

    #[test]
    fn test_onnx_roundtrip_bytes_and_custom_shape() {
        let bytes = EmbeddedPortraitMattingOnnx::build_onnx_bytes(16);
        let session = OnnxSession::from_bytes(&bytes, "test-16x16")
            .expect("Serialized ONNX graph should load cleanly");
        let input = vec![0.5_f32; 4 * 16 * 16];
        let (shape, out) = session
            .run_f32(&[1, 4, 16, 16], &input)
            .expect("ONNX forward pass should succeed");
        assert_eq!(shape, vec![1, 1, 16, 16]);
        assert_eq!(out.len(), 256);
        assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
    }
}
