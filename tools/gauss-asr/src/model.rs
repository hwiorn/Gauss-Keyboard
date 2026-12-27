use anyhow::{ensure, Context, Result};
use ndarray::{Array2, ArrayView2};
use safetensors::{
    tensor::{Dtype, TensorView},
    SafeTensors,
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Write},
    path::Path,
};

pub const LANGUAGES: &[&str] = &[
    "ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh",
];
const CHECKPOINT: &str = "4b59b6cec716eb988ac7e2e519293d42c5ddd6c615f58914849508f6d2bedc14";
const TOKENIZER: &str = "e1d0e811976d86979b8d4320d26b52c626b45588b1d9bb39846613bdb054fee5";
// Deterministic pack for the pinned Nano checkpoint and tokenizer only.
const PACK_SHA256: &str = "9a773afada4074c0e28f4978c2abc63db32096a52229271c70e673267988eca2";
const BLOCK: usize = 64;
fn verify_pack(bytes: &[u8]) -> Result<()> {
    ensure!(
        bytes.len() == 474_323_924 && format!("{:x}", Sha256::digest(bytes)) == PACK_SHA256,
        "Q8 integrity check failed; recreate the pack from the pinned weights"
    );
    Ok(())
}
pub type Matrix = Array2<f32>;

pub fn read_limited(path: &Path, max: u64) -> Result<Vec<u8>> {
    let input = File::open(path)?;
    let info = input.metadata()?;
    ensure!(
        info.is_file() && info.len() <= max,
        "wrong model size or type"
    );
    let mut raw = Vec::with_capacity(info.len() as usize);
    input.take(max + 1).read_to_end(&mut raw)?;
    ensure!(raw.len() as u64 == info.len(), "model changed during read");
    Ok(raw)
}

fn quantize(xs: &[f32]) -> (Vec<u8>, Vec<f32>) {
    let mut packed = Vec::with_capacity(xs.len());
    let mut scales = Vec::with_capacity(xs.len() / BLOCK);
    for row in xs.as_chunks::<BLOCK>().0 {
        let max = row.iter().fold(0.0f32, |a, x| a.max(x.abs()));
        let scale = if max == 0. { 1. } else { max / 127. };
        scales.push(scale);
        packed.extend(row.iter().map(|x| (x / scale).round() as i8 as u8));
    }
    (packed, scales)
}

fn expand(q: &[u8], scales: &[f32], target: &mut [f32]) {
    for ((bytes, scale), ys) in q
        .as_chunks::<BLOCK>()
        .0
        .iter()
        .zip(scales)
        .zip(target.as_chunks_mut::<BLOCK>().0.iter_mut())
    {
        for (dst, src) in ys.iter_mut().zip(bytes) {
            *dst = *src as i8 as f32 * scale;
        }
    }
}

fn floats(data: &[u8]) -> Vec<f32> {
    data.as_chunks::<4>()
        .0
        .iter()
        .map(|v| f32::from_le_bytes([v[0], v[1], v[2], v[3]]))
        .collect()
}

fn fbytes(xs: Vec<f32>) -> Vec<u8> {
    xs.into_iter().flat_map(f32::to_le_bytes).collect()
}

pub fn pack(weights: &Path, tokenizer: &Path, output: &Path) -> Result<()> {
    ensure!(!output.try_exists()?, "output already exists");
    let parent = output
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut stage = tempfile::NamedTempFile::new_in(parent).context("cannot stage model output")?;
    let tok = read_limited(tokenizer, 3_000_000).context("cannot read tokenizer")?;
    ensure!(
        format!("{:x}", Sha256::digest(&tok)) == TOKENIZER,
        "tokenizer does not match pinned Nano revision"
    );
    let source = read_limited(weights, 912_147_414).context("cannot read Nano weights")?;
    ensure!(
        format!("{:x}", Sha256::digest(&source)) == CHECKPOINT,
        "weights do not match pinned Nano revision"
    );
    // The word-alignment side head is not on the path to transcript tokens.
    let mut data = BTreeMap::new();
    data.insert(
        "gauss.nano.q8.v1.tokenizer".to_owned(),
        (Dtype::U8, vec![tok.len()], tok),
    );
    for (name, t) in SafeTensors::deserialize(&source)?.tensors() {
        if name.starts_with("aux_ctc.") || name.ends_with("num_batches_tracked") {
            continue;
        }
        ensure!(t.dtype() == Dtype::BF16, "unexpected tensor dtype");
        let xs: Vec<f32> = t
            .data()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|v| f32::from_le_bytes([0, 0, v[0], v[1]]))
            .collect();
        let shape = t.shape();
        if shape.len() >= 2
            && shape[1] >= BLOCK
            && shape[1] % BLOCK == 0
            && shape[2..].iter().all(|&s| s == 1)
        {
            let (bytes, scales) = quantize(&xs);
            data.insert(
                format!("{name}.scales"),
                (Dtype::F32, vec![scales.len()], fbytes(scales)),
            );
            data.insert(name, (Dtype::I8, shape[..2].to_vec(), bytes));
        } else {
            data.insert(name, (Dtype::F32, shape.to_vec(), fbytes(xs)));
        }
    }
    drop(source);
    let mut views = Vec::with_capacity(data.len());
    for (name, (dtype, shape, raw)) in &data {
        views.push((name, TensorView::new(*dtype, shape.clone(), raw)?));
    }
    let encoded = safetensors::serialize(views, None)?;
    verify_pack(&encoded)?;
    stage
        .write_all(&encoded)
        .context("cannot write model data")?;
    stage
        .as_file()
        .sync_all()
        .context("cannot sync model output")?;
    stage
        .persist_noclobber(output)
        .map_err(|err| err.error)
        .context("cannot publish model output")?;
    Ok(())
}

pub struct Model<'a> {
    raw: SafeTensors<'a>,
    vocab: Vec<String>,
    first_regular: usize,
}

impl<'a> Model<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self> {
        verify_pack(bytes)?;
        let raw = SafeTensors::deserialize(bytes)?;
        let t = raw.tensor("gauss.nano.q8.v1.tokenizer")?;
        ensure!(
            t.data().len() <= 3_000_000 && format!("{:x}", Sha256::digest(t.data())) == TOKENIZER,
            "invalid Nano tokenizer"
        );
        let config: serde_json::Value = serde_json::from_slice(t.data())?;
        let dict = config["model"]["vocab"]
            .as_object()
            .context("invalid vocab")?;
        let mut vocab = vec![String::new(); 16384];
        for (s, id) in dict {
            let slot = id.as_u64().context("bad token id")? as usize;
            *vocab.get_mut(slot).context("bad token index")? = s.clone();
        }
        let first_regular = config["added_tokens"]
            .as_array()
            .context("missing tokens")?
            .iter()
            .filter(|t| t["special"].as_bool() == Some(true))
            .filter_map(|t| t["id"].as_u64())
            .max()
            .context("invalid special tokens")? as usize
            + 1;
        Ok(Self {
            raw,
            vocab,
            first_regular,
        })
    }

    pub fn prompt(&self, lang: &str) -> Result<[usize; 6]> {
        let token = format!("<|{lang}|>");
        let language = self
            .vocab
            .iter()
            .position(|s| s == &token)
            .context("missing language token")?;
        Ok([13764, 7, 4, 5, 221, language])
    }

    pub fn decode(&self, ids: &[usize]) -> Result<String> {
        let mut bytes = Vec::new();
        for &id in ids {
            if id < self.first_regular {
                continue;
            }
            let s = self.vocab.get(id).context("invalid decoder output")?;
            if let Some(hex) = s.strip_prefix("<0x").and_then(|s| s.strip_suffix('>')) {
                bytes.push(u8::from_str_radix(hex, 16)?);
            } else {
                bytes.extend(s.replace('▁', " ").as_bytes());
            }
        }
        Ok(String::from_utf8_lossy(&bytes).trim().to_owned())
    }

    pub fn vector(&self, name: &str, n: usize) -> Result<Vec<f32>> {
        let t = self.raw.tensor(name)?;
        ensure!(
            t.dtype() == Dtype::F32 && t.data().len() == n * 4,
            "bad tensor: {name}"
        );
        let xs = floats(t.data());
        ensure!(xs.iter().all(|x| x.is_finite()), "nonfinite: {name}");
        Ok(xs)
    }

    pub fn weights(&self, name: &str, rows: usize, cols: usize) -> Result<Linear<'a>> {
        let t = self.raw.tensor(name)?;
        ensure!(
            t.dtype() == Dtype::I8 && t.shape() == [rows, cols] && cols.is_multiple_of(BLOCK),
            "bad shape: {name}"
        );
        let scales = self.vector(&format!("{name}.scales"), rows * cols / BLOCK)?;
        Ok(Linear {
            rows,
            cols,
            q: t.data(),
            scales,
        })
    }
    pub fn layer(&self, name: &str, rows: usize, cols: usize) -> Result<Layer<'a>> {
        let w = self.weights(&format!("{name}.weight"), rows, cols)?;
        let bias = self.vector(&format!("{name}.bias"), rows)?;
        Ok(Layer { w, bias })
    }
}

pub struct Linear<'a> {
    rows: usize,
    cols: usize,
    q: &'a [u8],
    scales: Vec<f32>,
}

impl Linear<'_> {
    pub fn row(&self, index: usize) -> Vec<f32> {
        let offset = self.cols * index;
        let mut values = vec![0.; self.cols];
        expand(
            &self.q[offset..offset + self.cols],
            &self.scales[offset / BLOCK..],
            &mut values,
        );
        values
    }
    pub fn project(&self, x: &Matrix) -> Matrix {
        let mut weights = vec![0.; self.q.len()];
        expand(self.q, &self.scales, &mut weights);
        let w = ArrayView2::from_shape((self.rows, self.cols), &weights)
            .expect("validated matrix size");
        x.dot(&w.t())
    }
    pub fn step(&self, x: &[f32]) -> Vec<f32> {
        let mut result = Vec::with_capacity(self.rows);
        for (row, scales) in self
            .q
            .chunks_exact(self.cols)
            .zip(self.scales.chunks_exact(self.cols / BLOCK))
        {
            let mut sum = 0.;
            for ((blk, weight), inputs) in row
                .as_chunks::<BLOCK>()
                .0
                .iter()
                .zip(scales)
                .zip(x.as_chunks::<BLOCK>().0)
            {
                let mut sums = [0.; 8];
                for (a, b) in blk.as_chunks::<8>().0.iter().zip(inputs.as_chunks::<8>().0) {
                    for (j, s) in sums.iter_mut().enumerate() {
                        *s += a[j] as i8 as f32 * b[j];
                    }
                }
                sum += weight * sums.iter().sum::<f32>();
            }
            result.push(sum);
        }
        result
    }
}

pub struct Layer<'a> {
    w: Linear<'a>,
    bias: Vec<f32>,
}
impl Layer<'_> {
    pub fn project(&self, x: &Matrix) -> Matrix {
        let mut out = self.w.project(x);
        for mut y in out.rows_mut() {
            for (v, b) in y.iter_mut().zip(&self.bias) {
                *v += b;
            }
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_blocks_round_trip_with_bounded_absolute_error() {
        let values: Vec<f32> = (0..128)
            .map(|i| if i < 64 { i as f32 / 10. - 3. } else { 0. })
            .collect();
        let (bytes, scales) = quantize(&values);
        assert_eq!(scales.len(), 2);
        let mut out = [0.; 128];
        expand(&bytes, &scales, &mut out);
        for (x, y) in values.iter().zip(out) {
            assert!((x - y).abs() <= 0.014);
        }
    }
    #[test]
    fn corrupt_pack_is_rejected() {
        assert!(Model::new(&[0; 15]).is_err());
    }
}
