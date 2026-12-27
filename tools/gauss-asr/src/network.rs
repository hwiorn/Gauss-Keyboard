//! Forward pass for the fixed 450M Nano architecture. Matrix rows are time
//! steps, while each attention row stores heads consecutively.
use crate::model::{Linear, Matrix, Model};
use anyhow::{ensure, Result};
use rustfft::{num_complex::Complex32, FftPlanner};

const E: usize = 768;
const D: usize = 1024;
const HEADS: usize = 8;
const DEC: &str = "transf_decoder._decoder";

fn log_mel(model: &Model<'_>, audio: &[f32]) -> Result<Matrix> {
    let window = model.vector("preprocessor.featurizer.window", 400)?;
    let mel = model.vector("preprocessor.featurizer.fb", 128 * 257)?;
    let filters: Vec<Vec<(usize, f32)>> = mel
        .as_chunks::<257>()
        .0
        .iter()
        .map(|row| {
            row.iter()
                .copied()
                .enumerate()
                .filter(|(_, v)| *v != 0.)
                .collect()
        })
        .collect();
    let mut signal = vec![0.; audio.len() + 400];
    let mut last = 0.;
    for (sample, x) in signal[200..].iter_mut().zip(audio) {
        *sample = x - 0.97 * last;
        last = *x;
    }
    let fft = FftPlanner::new().plan_fft_forward(512);
    let frames = (audio.len() / 160).max(1);
    let mut features = Matrix::zeros((frames, 128));
    let mut buf = [Complex32::default(); 512];
    let mut scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
    for (i, mut row) in features.rows_mut().into_iter().enumerate() {
        buf.fill(Complex32::default());
        for (k, w) in window.iter().enumerate() {
            buf[k + 56].re = signal[i * 160 + k] * w;
        }
        fft.process_with_scratch(&mut buf, &mut scratch);
        for (out, filter) in row.iter_mut().zip(&filters) {
            let energy = filter
                .iter()
                .map(|(bin, weight)| buf[*bin].norm_sqr() * weight)
                .sum::<f32>();
            *out = (energy + 2f32.powi(-24)).ln();
        }
    }
    for mut bin in features.columns_mut() {
        let mean = bin.sum() / frames as f32;
        let var =
            bin.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / (frames - 1).max(1) as f32;
        bin.mapv_inplace(|v| (v - mean) / (var.sqrt() + 1e-5));
    }
    Ok(features)
}

fn silu(v: f32) -> f32 {
    v / (1. + (-v).exp())
}

// Three stride-2, 3x3 stages; stages two and three use separable kernels.
// At the interface to the flat projection the frequency axis is innermost.
fn subsample(model: &Model<'_>, mut data: Matrix) -> Result<Matrix> {
    const C: usize = 256;
    let mut freq = 128;
    for stage in [0, 2, 5] {
        let nm = format!("encoder.pre_encode.conv.{stage}");
        let w = model.vector(&format!("{nm}.weight"), C * 9)?;
        let bias = model.vector(&format!("{nm}.bias"), C)?;
        let nfreq = freq / 2;
        let steps = data.nrows() / freq;
        let mut next = Matrix::zeros((steps.div_ceil(2) * nfreq, C));
        for (index, mut dst) in next.rows_mut().into_iter().enumerate() {
            let t = index / nfreq * 2;
            let f = index % nfreq * 2;
            for c in 0..C {
                let mut x = bias[c];
                for kt in 0..3 {
                    if t + kt == 0 || t + kt > steps {
                        continue;
                    }
                    for kf in 0..3 {
                        if f + kf == 0 || f + kf > freq {
                            continue;
                        }
                        let row = (t + kt - 1) * freq + f + kf - 1;
                        x += data[(row, if stage == 0 { 0 } else { c })] * w[c * 9 + kt * 3 + kf];
                    }
                }
                dst[c] = x;
            }
        }
        if stage > 0 {
            let point = model.layer(&format!("encoder.pre_encode.conv.{}", stage + 1), C, C)?;
            next = point.project(&next);
        }
        next.mapv_inplace(silu);
        freq = nfreq;
        data = next;
    }
    let steps = data.nrows() / freq;
    let flattened = Matrix::from_shape_fn((steps, C * freq), |(t, k)| {
        data[(t * freq + k % freq, k / freq)]
    });
    Ok(model
        .layer("encoder.pre_encode.out", E, C * freq)?
        .project(&flattened))
}

fn rms(x: &mut [f32], weight: &[f32]) {
    let avg = x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
    let inv = 1. / (avg + 2.4414063e-10).sqrt();
    for (v, w) in x.iter_mut().zip(weight) {
        *v *= w * inv;
    }
}
fn rotate(head: &mut [f32], step: usize) {
    let n = head.len() / 2;
    for i in 0..n {
        let phase = step as f32 * 10000f32.powf(-(i as f32) / n as f32);
        let (s, c) = phase.sin_cos();
        let (a, b) = (head[i], head[n + i]);
        head[i] = c * a - s * b;
        head[n + i] = s * a + c * b;
    }
}

fn normalize_heads(x: &mut [f32], weight: &[f32], position: Option<usize>) {
    for head in x.chunks_exact_mut(weight.len()) {
        rms(head, weight);
        if let Some(step) = position {
            rotate(head, step);
        }
    }
}

fn normalized(x: &Matrix, w: &[f32]) -> Matrix {
    let mut result = x.clone();
    for mut row in result.rows_mut() {
        rms(row.as_slice_mut().unwrap(), w);
    }
    result
}

// GQA: adjacent query heads share a K/V head in decoder self-attention.
fn attend(
    query: &[f32],
    keys: &[f32],
    values: &[f32],
    kv_heads: usize,
    step_width: usize,
) -> Vec<f32> {
    let width = query.len() / HEADS;
    let scale = 1. / (width as f32).sqrt();
    let mut out = vec![0.; query.len()];
    let mut probs = vec![0.; keys.len() / step_width];
    for (h, q) in query.chunks_exact(width).enumerate() {
        let kidx = (h * kv_heads / HEADS) * width;
        for (score, row) in probs.iter_mut().zip(keys.chunks_exact(step_width)) {
            *score = scale
                * q.iter()
                    .zip(&row[kidx..kidx + width])
                    .map(|(a, b)| a * b)
                    .sum::<f32>();
        }
        let largest = probs.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        for s in &mut probs {
            *s = (*s - largest).exp();
        }
        let total = probs.iter().sum::<f32>();
        let head = &mut out[h * width..(h + 1) * width];
        for (p, row) in probs.iter().zip(values.chunks_exact(step_width)) {
            let a = p / total;
            for (dst, v) in head.iter_mut().zip(&row[kidx..kidx + width]) {
                *dst += a * v;
            }
        }
    }
    out
}

fn encoder_attention(model: &Model<'_>, p: &str, x: &Matrix) -> Result<Matrix> {
    let project = |k: &str| -> Result<Matrix> {
        let mut y = model
            .weights(&format!("{p}.linear_{k}.weight"), E, E)?
            .project(x);
        if k != "v" {
            let norm = model.vector(&format!("{p}.{k}_norm.weight"), E / HEADS)?;
            for (i, mut row) in y.rows_mut().into_iter().enumerate() {
                normalize_heads(row.as_slice_mut().unwrap(), &norm, Some(i))
            }
        }
        Ok(y)
    };
    let mut q = project("q")?;
    let k = project("k")?;
    let v = project("v")?;
    for mut row in q.rows_mut() {
        let qrow = row.as_slice_mut().unwrap();
        let result = attend(qrow, k.as_slice().unwrap(), v.as_slice().unwrap(), HEADS, E);
        qrow.copy_from_slice(&result);
    }
    Ok(model.layer(&format!("{p}.linear_out"), E, E)?.project(&q))
}

fn encoder_conv(model: &Model<'_>, p: &str, input: &Matrix) -> Result<Matrix> {
    let tensor = |part: &str| model.vector(&format!("{p}.{part}"), E);
    let w = model.vector(&format!("{p}.depthwise_conv.weight"), 9 * E)?;
    let bias = tensor("depthwise_conv.bias")?;
    let mean = tensor("batch_norm.running_mean")?;
    let var = tensor("batch_norm.running_var")?;
    let gamma = tensor("batch_norm.weight")?;
    let beta = tensor("batch_norm.bias")?;
    let pw = model
        .layer(&format!("{p}.pointwise_conv1"), 2 * E, E)?
        .project(input);
    let gated = Matrix::from_shape_fn(input.dim(), |(t, c)| {
        pw[(t, c)] / (1. + (-pw[(t, c + E)]).exp())
    });
    let convolved = Matrix::from_shape_fn(input.dim(), |(t, c)| {
        let mut v = bias[c];
        for j in 0..9 {
            if t + j >= 4 && t + j < 4 + gated.nrows() {
                v += gated[(t + j - 4, c)] * w[9 * c + j];
            }
        }
        silu((v - mean[c]) / (var[c] + 1e-5).sqrt() * gamma[c] + beta[c])
    });
    Ok(model
        .layer(&format!("{p}.pointwise_conv2"), E, E)?
        .project(&convolved))
}

fn encoder_ff(model: &Model<'_>, p: &str, x: &Matrix) -> Result<Matrix> {
    let up = model.layer(&format!("{p}.up_proj"), 3 * E, E)?.project(x);
    let mut gate = model.layer(&format!("{p}.gate_proj"), 3 * E, E)?.project(x);
    gate.zip_mut_with(&up, |a, b| *a = silu(*a) * b);
    Ok(model
        .layer(&format!("{p}.down_proj"), E, 3 * E)?
        .project(&gate))
}

fn encode(model: &Model<'_>, audio: &[f32]) -> Result<Matrix> {
    let mel = log_mel(model, audio)?;
    let samples = mel.len();
    let mut x = subsample(model, mel.into_shape_with_order((samples, 1))?)?;
    for i in 0..24 {
        let base = format!("encoder.layers.{i}");
        let norm = |x: &Matrix, key: &str| -> Result<Matrix> {
            Ok(normalized(
                x,
                &model.vector(&format!("{base}.norm_{key}.weight"), E)?,
            ))
        };
        let ff = encoder_ff(
            model,
            &format!("{base}.feed_forward1"),
            &norm(&x, "feed_forward1")?,
        )?;
        x.scaled_add(0.5, &ff);
        x += &encoder_attention(model, &format!("{base}.self_attn"), &norm(&x, "self_att")?)?;
        x += &encoder_conv(model, &format!("{base}.conv"), &norm(&x, "conv")?)?;
        let ff = encoder_ff(
            model,
            &format!("{base}.feed_forward2"),
            &norm(&x, "feed_forward2")?,
        )?;
        x.scaled_add(0.5, &ff);
    }
    let encoded = normalized(&x, &model.vector("encoder.final_norm.weight", E)?);
    Ok(model
        .weights(&format!("{DEC}.encoder_bridge.weight"), D, E)?
        .project(&encoded))
}

struct Attention<'a> {
    input_norm: Vec<f32>,
    q_norm: Vec<f32>,
    k_norm: Vec<f32>,
    q: Linear<'a>,
    o: Linear<'a>,
    projections: Option<(Linear<'a>, Linear<'a>)>,
    keys: Vec<f32>,
    values: Vec<f32>,
}

impl<'a> Attention<'a> {
    fn new(model: &Model<'a>, layer: &str, memory: Option<&Matrix>) -> Result<Self> {
        let (name, kv_dim) = if memory.is_some() {
            ("cross", D)
        } else {
            ("self", D / 2)
        };
        let p = format!("{layer}.{name}_attention");
        let k = model.weights(&format!("{p}.k_proj.weight"), kv_dim, D)?;
        let v = model.weights(&format!("{p}.v_proj.weight"), kv_dim, D)?;
        let k_norm = model.vector(&format!("{p}.k_norm.weight"), D / HEADS)?;
        let (projections, keys, values) = if let Some(mem) = memory {
            let mut keys = k.project(mem);
            for mut row in keys.rows_mut() {
                normalize_heads(row.as_slice_mut().unwrap(), &k_norm, None);
            }
            (
                None,
                keys.into_iter().collect(),
                v.project(mem).into_iter().collect(),
            )
        } else {
            (Some((k, v)), vec![], vec![])
        };
        Ok(Self {
            input_norm: model.vector(&format!("{layer}.{name}_norm.weight"), D)?,
            q_norm: model.vector(&format!("{p}.q_norm.weight"), D / HEADS)?,
            q: model.weights(&format!("{p}.q_proj.weight"), D, D)?,
            o: model.weights(&format!("{p}.o_proj.weight"), D, D)?,
            k_norm,
            projections,
            keys,
            values,
        })
    }

    fn apply(&mut self, x: &mut [f32], position: usize) {
        let mut y = x.to_vec();
        rms(&mut y, &self.input_norm);
        let mut q = self.q.step(&y);
        normalize_heads(
            &mut q,
            &self.q_norm,
            self.projections.as_ref().map(|_| position),
        );
        let width = if let Some((k, v)) = &self.projections {
            let mut key = k.step(&y);
            normalize_heads(&mut key, &self.k_norm, Some(position));
            self.keys.extend(key);
            self.values.extend(v.step(&y));
            D / 2
        } else {
            D
        };
        let response = attend(&q, &self.keys, &self.values, width / (D / HEADS), width);
        for (v, delta) in x.iter_mut().zip(self.o.step(&response)) {
            *v += delta;
        }
    }
}

struct DecoderBlock<'a> {
    causal: Attention<'a>,
    cross: Attention<'a>,
    norm: Vec<f32>,
    gate: Linear<'a>,
    up: Linear<'a>,
    down: Linear<'a>,
}

impl<'a> DecoderBlock<'a> {
    fn new(model: &Model<'a>, memory: &Matrix, i: usize) -> Result<Self> {
        let p = format!("{DEC}.layers.{i}");
        Ok(Self {
            causal: Attention::new(model, &p, None)?,
            cross: Attention::new(model, &p, Some(memory))?,
            norm: model.vector(&format!("{p}.ffn_norm.weight"), D)?,
            gate: model.weights(&format!("{p}.ffn.gate_proj.weight"), D * 3, D)?,
            up: model.weights(&format!("{p}.ffn.up_proj.weight"), D * 3, D)?,
            down: model.weights(&format!("{p}.ffn.down_proj.weight"), D, D * 3)?,
        })
    }
    fn apply(&mut self, x: &mut [f32], position: usize) {
        self.causal.apply(x, position);
        self.cross.apply(x, position);
        let mut normed = x.to_vec();
        rms(&mut normed, &self.norm);
        let mut y = self.gate.step(&normed);
        for (a, b) in y.iter_mut().zip(self.up.step(&normed)) {
            *a = silu(*a) * b;
        }
        for (v, delta) in x.iter_mut().zip(self.down.step(&y)) {
            *v += delta;
        }
    }
}

pub fn transcribe(model: &Model<'_>, audio: &[f32], lang: &str) -> Result<String> {
    model.decode(&infer_tokens(model, audio, lang, &[])?)
}

// Previously agreed tokens are decoder context, never generated a second time.
pub fn infer_tokens(
    model: &Model<'_>,
    audio: &[f32],
    lang: &str,
    prefix: &[usize],
) -> Result<Vec<usize>> {
    let memory = encode(model, audio)?;
    let mut layers = (0..4)
        .map(|i| DecoderBlock::new(model, &memory, i))
        .collect::<Result<Vec<_>>>()?;
    let tokens = model.weights(&format!("{DEC}.embedding.token_embedding.weight"), 16384, D)?;
    let norm = model.vector(&format!("{DEC}.final_norm.weight"), D)?;
    let mut ids = model.prompt(lang)?.to_vec();
    let start = ids.len();
    ids.extend(prefix);
    let first_prediction = ids.len();
    for position in 0..511 {
        let mut x = tokens.row(ids[position]);
        for layer in &mut layers {
            layer.apply(&mut x, position);
        }
        if position + 1 < first_prediction {
            continue;
        }
        rms(&mut x, &norm);
        let logits = tokens.step(&x);
        ensure!(
            logits.iter().all(|n| n.is_finite()),
            "non-finite recognition results"
        );
        let next = logits
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0;
        if next == 3 {
            break;
        }
        ids.push(next);
    }
    Ok(ids.split_off(start))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotary_preserves_energy_and_position_zero() {
        let mut x = [1., 0., 0., 0.];
        rotate(&mut x, 0);
        assert_eq!(x, [1., 0., 0., 0.]);
        rotate(&mut x, 1);
        assert!((x[0] - 1.0f32.cos()).abs() < 1e-6);
        assert!((x[2] - 1.0f32.sin()).abs() < 1e-6);
    }
    #[test]
    fn grouped_query_single_source_returns_each_value_twice() {
        let q = [0.; 8];
        let values = [1., 2., 3., 4.];
        assert_eq!(
            attend(&q, &[2.; 4], &values, 4, 4),
            vec![1., 1., 2., 2., 3., 3., 4., 4.]
        );
    }
    #[test]
    fn scaled_softmax_avoids_overflow() {
        let x = attend(
            &[2.; 8],
            &[1e4; 16],
            &[vec![5.; 8], vec![1.; 8]].concat(),
            8,
            8,
        );
        assert_eq!(x, vec![3.; 8]);
    }
}
