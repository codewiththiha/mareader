use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

struct TempOnnx(PathBuf);

impl TempOnnx {
    fn write(bytes: &[u8]) -> Result<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("mareader-onnx-{}-{id}.onnx", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, bytes).map_err(candle_core::Error::Io)?;
        Ok(Self(path))
    }
}

impl Drop for TempOnnx {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn dequantise(
    name: &str,
    q: &[f32],
    scale: &[f32],
    zero: &[f32],
    columns: bool,
) -> Result<Vec<f32>> {
    let mut out = q.to_vec();
    dequantise_in_place(name, &mut out, scale, zero, columns)?;
    Ok(out)
}

#[test]
fn halves_widen_exactly() {
    assert_eq!(half(0x3c00), 1.0);
    assert_eq!(half(0xc000), -2.0);
    assert_eq!(half(0x3555), 0.333_251_95);
    assert_eq!(half(0x0001), 5.960_464_5e-8);
    assert_eq!(half(0x8000).to_bits(), (-0.0f32).to_bits());
    assert!(half(0x7c00).is_infinite() && half(0x7e00).is_nan());
}

#[test]
fn quantised_values_come_back_per_tensor_or_per_slice() {
    let q = [0.0, 128.0, 255.0, 10.0];
    let one = dequantise("w", &q, &[0.5], &[128.0], false).unwrap();
    assert_eq!(one, [-64.0, 0.0, 63.5, -59.0]);
    let two = dequantise("w", &q, &[1.0, 2.0], &[0.0, 10.0], false).unwrap();
    assert_eq!(two, [0.0, 128.0, 490.0, 0.0]);
    let cols = dequantise("w", &q, &[1.0, 2.0], &[0.0, 10.0], true).unwrap();
    assert_eq!(cols, [0.0, 236.0, 255.0, 0.0]);
    let shared = dequantise("w", &q, &[1.0, 2.0], &[10.0], false).unwrap();
    assert_eq!(shared, [-10.0, 118.0, 490.0, 0.0]);
    assert!(dequantise("w", &q, &[1.0; 3], &[0.0; 3], false).is_err());
    assert!(dequantise("w", &q, &[1.0], &[], false).is_err());
}

#[test]
fn export_paths_become_the_model_own() {
    let cases = [
        (
            "/bert/encoder/albert_layer_groups.0/albert_layers.0/attention/query_7/MatMul",
            "bert.encoder.albert_layer_groups.0.albert_layers.0.attention.query",
        ),
        (
            "/text_encoder/cnn.0/cnn.0.1/LayerNormalization",
            "text_encoder.cnn.0.1",
        ),
        ("/text_encoder/lstm/LSTM", "text_encoder.lstm"),
        (
            "/text_encoder/lstms.2/LSTM_quant",
            "predictor.text_encoder.lstms.2",
        ),
        ("/lstm/LSTM", "predictor.lstm"),
        ("/shared/LSTM", "predictor.shared"),
        (
            "/duration_proj/linear_layer/MatMul",
            "predictor.duration_proj.linear_layer",
        ),
        (
            "/decoder/generator/m_source/l_linear/MatMul",
            "decoder.generator.m_source.l_linear",
        ),
        ("/bert_encoder/MatMul", "bert_encoder"),
        (
            "/encoder/text_encoder/cnn.0/cnn.0.0/Conv_quant",
            "text_encoder.cnn.0.0",
        ),
        ("/encoder/F0.1/pool/ConvTranspose", "predictor.F0.1.pool"),
        ("/encoder/N_proj/Conv_quant", "predictor.N_proj"),
        (
            "/encoder/predictor/text_encoder/lstms.0/LSTM_quant",
            "predictor.text_encoder.lstms.0",
        ),
        (
            "/decoder/decoder/asr_res/asr_res.0/Conv_quant",
            "decoder.asr_res.0",
        ),
    ];
    for (node, module) in cases {
        assert_eq!(module_of(node).as_deref(), Some(module), "{node}");
    }
    assert_eq!(module_of("MatMul_3"), None);
    assert_eq!(module_of("/encoder/Constant"), None);
}

fn put(n: u64, out: &mut Vec<u8>) {
    let mut n = n;
    while n >= 0x80 {
        out.push((n as u8) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn bytes(field: u64, body: &[u8], out: &mut Vec<u8>) {
    put((field << 3) | 2, out);
    put(body.len() as u64, out);
    out.extend_from_slice(body);
}

fn int(field: u64, v: u64, out: &mut Vec<u8>) {
    put(field << 3, out);
    put(v, out);
}

fn init(name: &str, dims: &[u64], dtype: u64, raw: &[u8]) -> Vec<u8> {
    let mut t = Vec::new();
    dims.iter().for_each(|&d| int(1, d, &mut t));
    int(2, dtype, &mut t);
    bytes(8, name.as_bytes(), &mut t);
    bytes(9, raw, &mut t);
    t
}

fn floats(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn op(name: &str, op: &str, inputs: &[&str], output: &str) -> Vec<u8> {
    let mut n = Vec::new();
    inputs.iter().for_each(|i| bytes(1, i.as_bytes(), &mut n));
    bytes(2, output.as_bytes(), &mut n);
    bytes(3, name.as_bytes(), &mut n);
    bytes(4, op.as_bytes(), &mut n);
    n
}

fn model(parts: &[(u64, Vec<u8>)]) -> Vec<u8> {
    let mut g = Vec::new();
    parts.iter().for_each(|(f, b)| bytes(*f, b, &mut g));
    let mut m = Vec::new();
    int(1, 8, &mut m);
    bytes(7, &g, &mut m);
    m
}

fn values(t: &Tensor) -> Vec<f32> {
    t.flatten_all().unwrap().to_vec1().unwrap()
}

#[test]
fn weights_take_the_model_names_widened_and_turned() {
    let q = "/bert/encoder/albert_layer_groups.0/albert_layers.0/attention/query";
    let bytes = model(&[
        (
            5,
            init("kmodel.a.fc.weight_quantized", &[2, 1], INT8, &[2, 0xfe]),
        ),
        (
            5,
            init("kmodel.a.fc.weight_scale", &[], FLOAT, &floats(&[0.5])),
        ),
        (5, init("kmodel.a.fc.weight_zero_point", &[], INT8, &[0])),
        (
            1,
            op(
                "/a/fc/MatMul_quant",
                "MatMulInteger",
                &["x", "kmodel.a.fc.weight_quantized"],
                "y",
            ),
        ),
        (
            5,
            init("onnx::MatMul_9", &[1, 2], FLOAT16, &[0, 0x3c, 0, 0xc0]),
        ),
        (1, op("cast", "Cast", &["onnx::MatMul_9"], "w32")),
        (1, op(&format!("{q}/MatMul"), "MatMul", &["x", "w32"], "y1")),
        (
            1,
            op(&format!("{q}_1/MatMul"), "MatMul", &["x", "w32"], "y2"),
        ),
        (5, init("kmodel.b.bias", &[2], FLOAT, &floats(&[1.0, 2.0]))),
        (5, init("/Constant_output_0", &[1], FLOAT, &floats(&[3.0]))),
        (
            5,
            init("kmodel.n.0.norm.weight", &[2], FLOAT, &floats(&[0.5, 0.25])),
        ),
        (
            1,
            op(
                "/n.0/norm/InstanceNormalization",
                "InstanceNormalization",
                &["x", "kmodel.n.0.norm.weight"],
                "z0",
            ),
        ),
        (
            1,
            op(
                "/n.1/norm/InstanceNormalization",
                "InstanceNormalization",
                &["x", "kmodel.n.0.norm.weight"],
                "z1",
            ),
        ),
    ]);
    let (named, layers) = names(&bytes).unwrap();
    assert_eq!(layers, 2);
    let fc = &named["a.fc.weight"];
    assert_eq!((fc.dims(), values(fc)), (&[1, 2][..], vec![1.0, -1.0]));
    let qw = &named["bert.encoder.albert_layer_groups.0.albert_layers.0.attention.query.weight"];
    assert_eq!((qw.dims(), values(qw)), (&[2, 1][..], vec![1.0, -2.0]));
    assert_eq!(values(&named["b.bias"]), [1.0, 2.0]);
    assert_eq!(values(&named["n.1.norm.weight"]), [0.5, 0.25]);
    assert_eq!(named.len(), 5, "{:?}", named.keys().collect::<Vec<_>>());
    assert!(names(&bytes[..bytes.len() - 3]).is_err());
}

#[test]
fn kokoro_exports_share_zero_points_and_scale_columns() {
    let w = "/encoder/text_encoder/cnn.0/Mul_output_0";
    let fc = "decoder.decoder.encode.norm1.fc.weight";
    let bytes = model(&[
        (
            5,
            init(&format!("{w}_quantized"), &[2, 1, 1], UINT8, &[3, 5]),
        ),
        (5, init(&format!("{w}_scale"), &[], FLOAT, &floats(&[2.0]))),
        (5, init("/other_zero_point", &[], UINT8, &[1])),
        (
            1,
            op(
                "/encoder/text_encoder/cnn.0/cnn.0.0/Conv_quant",
                "ConvInteger",
                &["x", &format!("{w}_quantized"), "xz", "/other_zero_point"],
                "y",
            ),
        ),
        (5, init(&format!("{fc}_quantized"), &[1, 2], INT8, &[2, 2])),
        (
            5,
            init(&format!("{fc}_scale"), &[2], FLOAT, &floats(&[1.0, 3.0])),
        ),
        (5, init(&format!("{fc}_zero_point"), &[2], INT8, &[0, 0])),
        (
            1,
            op(
                "/decoder/decoder/encode/norm1/fc/Gemm_MatMul_quant",
                "MatMulInteger",
                &["x", &format!("{fc}_quantized")],
                "z",
            ),
        ),
        (
            5,
            init("encoder.bert_encoder.bias", &[1], FLOAT, &floats(&[7.0])),
        ),
    ]);
    let named = weights(&bytes).unwrap();
    let conv = &named["text_encoder.cnn.0.0.weight"];
    assert_eq!(
        (conv.dims(), values(conv)),
        (&[2, 1, 1][..], vec![4.0, 8.0])
    );
    let fc = &named["decoder.encode.norm1.fc.weight"];
    assert_eq!((fc.dims(), values(fc)), (&[2, 1][..], vec![2.0, 6.0]));
    assert_eq!(values(&named["bert_encoder.bias"]), [7.0]);
    assert_eq!(named.len(), 3, "{:?}", named.keys().collect::<Vec<_>>());
    let temp = TempOnnx::write(&bytes).unwrap();
    let streamed = weights_file(&temp.0).unwrap();
    assert_eq!(streamed.len(), named.len());
    for (k, v) in &named {
        assert_eq!(values(&streamed[k]), values(v), "{k}");
    }
}

#[test]
fn lstm_gates_reorder_and_biases_split() {
    let w = Weight {
        dims: vec![1, 4, 1],
        values: vec![1.0, 2.0, 3.0, 4.0],
    };
    let mut out = HashMap::new();
    lstm("m", 1, w, false, &mut out).unwrap();
    let ih: Vec<f32> = out["m.weight_ih_l0"]
        .flatten_all()
        .unwrap()
        .to_vec1()
        .unwrap();
    assert_eq!(ih, [1.0, 3.0, 4.0, 2.0]);
    let b = Weight {
        dims: vec![1, 8],
        values: (1..=8).map(|v| v as f32).collect(),
    };
    lstm("m", 3, b, false, &mut out).unwrap();
    let hh: Vec<f32> = out["m.bias_hh_l0"].to_vec1().unwrap();
    assert_eq!(hh, [5.0, 7.0, 8.0, 6.0]);
    let q = Weight {
        dims: vec![1, 1, 4],
        values: vec![1.0, 2.0, 3.0, 4.0],
    };
    lstm("q", 2, q, true, &mut out).unwrap();
    let hh: Vec<f32> = out["q.weight_hh_l0"]
        .flatten_all()
        .unwrap()
        .to_vec1()
        .unwrap();
    assert_eq!(hh, [1.0, 3.0, 4.0, 2.0]);
}
