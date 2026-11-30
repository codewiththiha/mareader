use super::*;
use crate::layers::Strided;

fn leaky_relu(x: &Tensor, slope: f64) -> Tensor {
    x.maximum(&x.affine(slope, 0.0).unwrap()).unwrap()
}

fn wave(n: usize, seed: f32) -> Vec<f32> {
    (0..n)
        .map(|i| (i as f32 * 0.37 + seed).sin() * 1.3)
        .collect()
}

fn conv(outputs: usize, inputs: usize, kernel: usize, spec: ConvSpec) -> Strided {
    let w = wave(outputs * inputs * kernel, 0.5);
    let b = wave(outputs, 2.0);
    Strided {
        weight: Tensor::from_vec(w, (outputs, inputs, kernel), &Device::Cpu).unwrap(),
        bias: Some(Tensor::from_vec(b, outputs, &Device::Cpu).unwrap()),
        spec,
        transposed: false,
    }
}

fn close(a: &[f32], b: &[f32]) {
    assert_eq!(a.len(), b.len());
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert!((x - y).abs() <= 1e-3 * (1.0 + y.abs()), "{i}: {x} vs {y}");
    }
}

fn rows_of(d: &DenseConv) -> usize {
    d.kernel * d.inputs
}

#[test]
fn dense_matches_candle_in_chunks() {
    let cases = [
        (3, 5, 3, 1, (1, 1), 40),
        (4, 3, 7, 3, (9, 9), 50),
        (2, 4, 5, 1, (0, 4), 9),
        (8, 8, 3, 5, (5, 5), 9_000),
    ];
    for (outputs, inputs, kernel, dilation, pads, len) in cases {
        let spec = ConvSpec {
            pads,
            stride: 1,
            dilation,
            groups: 1,
        };
        let c = conv(outputs, inputs, kernel, spec);
        let dense = DenseConv::new(&c.weight, c.bias.as_ref(), spec).unwrap();
        let x = Signal {
            data: wave(inputs * len, 1.0),
            channels: inputs,
            len,
        };
        let t = x.clone().into_tensor().unwrap();
        let want = c.forward(&leaky_relu(&t, 0.1)).unwrap();
        let want = Signal::from_tensor(&want).unwrap();
        let residual = Signal {
            data: wave(want.data.len(), 3.0),
            ..want.clone()
        };
        for chunk in [CHUNK_FLOATS, 7 * rows_of(&dense)] {
            let got = dense.forward_in(&x, Prep::leaky(0.1), None, chunk).unwrap();
            assert_eq!((got.channels, got.len), (want.channels, want.len));
            close(&got.data, &want.data);
            let got = dense
                .forward_in(&x, Prep::leaky(0.1), Some(&residual), chunk)
                .unwrap();
            let mut sum = want.clone();
            sum.add(&residual).unwrap();
            close(&got.data, &sum.data);
        }
    }
}

#[test]
fn depthwise_matches_candle() {
    for (channels, kernel, dilation, pads, len) in [
        (4, 3, 1, (1, 1), 20),
        (3, 5, 2, (4, 4), 31),
        (2, 3, 1, (0, 2), 4),
    ] {
        let spec = ConvSpec {
            pads,
            stride: 1,
            dilation,
            groups: channels,
        };
        let c = conv(channels, 1, kernel, spec);
        let depthwise = Depthwise::new(&c.weight, c.bias.as_ref(), spec)
            .unwrap()
            .unwrap();
        let x = Signal {
            data: wave(channels * len, 1.0),
            channels,
            len,
        };
        let want = c.forward(&x.clone().into_tensor().unwrap()).unwrap();
        let want = Signal::from_tensor(&want).unwrap();
        let got = depthwise.forward(&x).unwrap();
        assert_eq!((got.channels, got.len), (want.channels, want.len));
        close(&got.data, &want.data);
    }
    let plain = ConvSpec::default();
    let c = conv(3, 3, 3, plain);
    assert!(Depthwise::new(&c.weight, None, plain).unwrap().is_none());
}

#[test]
fn transposed_matches_candle_in_chunks() {
    for (inputs, outputs, kernel, stride, pads, len) in [
        (3, 2, 16, 8, (4, 4), 30),
        (4, 3, 4, 2, (1, 1), 9_000),
        (2, 2, 3, 1, (0, 0), 5),
    ] {
        let spec = ConvSpec {
            pads,
            stride,
            dilation: 1,
            groups: 1,
        };
        let w = wave(inputs * outputs * kernel, 0.5);
        let b = wave(outputs, 2.0);
        let c = Strided {
            weight: Tensor::from_vec(w, (inputs, outputs, kernel), &Device::Cpu).unwrap(),
            bias: Some(Tensor::from_vec(b, outputs, &Device::Cpu).unwrap()),
            spec,
            transposed: true,
        };
        let x = Signal {
            data: wave(inputs * len, 1.0),
            channels: inputs,
            len,
        };
        let t = x.clone().into_tensor().unwrap();
        let want = c.forward(&leaky_relu(&t, 0.1)).unwrap();
        let want = Signal::from_tensor(&want).unwrap();
        let up = Transposed::new(&c.weight, c.bias.as_ref(), spec).unwrap();
        for chunk in [CHUNK_FLOATS, 7 * outputs * kernel] {
            let got = up.forward_in(&x, Prep::leaky(0.1), chunk).unwrap();
            assert_eq!((got.channels, got.len), (want.channels, want.len));
            close(&got.data, &want.data);
        }
    }
}

#[test]
fn rows_fill_alike_on_one_core_or_many() {
    let width = 1000;
    let mut many = vec![0f32; 64 * width + 10];
    each_row(&mut many, width, |r, row| row.fill(r as f32));
    let rows: Vec<&[f32]> = many.chunks(width).collect();
    assert_eq!(rows.len(), 65);
    for (r, row) in rows.iter().enumerate() {
        assert!(row.iter().all(|v| *v == r as f32), "row {r}");
    }
}

#[test]
fn prep_scales_then_leaks() {
    let p = Prep {
        scale: 0.5,
        slope: Some(0.1),
    };
    assert_eq!(p.apply(4.0), 2.0);
    assert!((p.apply(-4.0) + 0.2).abs() < 1e-6);
    assert_eq!(Prep::NONE.apply(-3.0), -3.0);
}

#[test]
fn shifts_pad_with_zeros_on_both_sides() {
    let src = [1.0, 2.0, 3.0];
    let mut dst = [9.0; 5];
    shifted(&mut dst, &src, -1, Prep::NONE);
    assert_eq!(dst, [0.0, 1.0, 2.0, 3.0, 0.0]);
    shifted(&mut dst, &src, 2, Prep::NONE);
    assert_eq!(dst, [3.0, 0.0, 0.0, 0.0, 0.0]);
    shifted(&mut dst, &src, 7, Prep::NONE);
    assert_eq!(dst, [0.0; 5]);
}

#[test]
fn mismatched_shapes_are_errors() {
    let spec = ConvSpec::default();
    let c = conv(2, 3, 3, spec);
    let dense = DenseConv::new(&c.weight, c.bias.as_ref(), spec).unwrap();
    let x = Signal {
        data: vec![0.0; 8],
        channels: 2,
        len: 4,
    };
    assert!(dense.forward(&x, Prep::NONE, None).is_err());
    let mut a = x.clone();
    assert!(
        a.add(&Signal {
            len: 2,
            data: vec![0.0; 4],
            ..x
        })
        .is_err()
    );
}
