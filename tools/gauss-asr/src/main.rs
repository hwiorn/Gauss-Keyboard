//! Offline CPU runner for Cohere Transcribe 2 Nano. No networking or audio devices.
mod model;
mod network;

use anyhow::{bail, ensure, Context, Result};
use std::{
    io::{self, Read, Write},
    path::Path,
};

fn recognize(path: &Path, language: &str) -> Result<()> {
    ensure!(model::LANGUAGES.contains(&language), "unsupported language");
    ensure!(path.is_absolute(), "model path must be absolute");
    const MAX: usize = 35 * 16_000 * 2;
    let mut data = Vec::new();
    io::stdin().take(MAX as u64 + 1).read_to_end(&mut data)?;
    ensure!(
        !data.is_empty() && data.len() <= MAX && data.len().is_multiple_of(2),
        "expected maximum 35s non-empty PCM, mono 16 kHz s16le"
    );
    let audio: Vec<f32> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|x| i16::from_le_bytes(*x) as f32 / 32768.)
        .collect();
    let raw = model::read_limited(path, 474_323_924).context("cannot read model")?;
    let weights = model::Model::new(&raw)?;
    let transcript = network::transcribe(&weights, &audio, language)?;
    io::stdout().lock().write_all(transcript.as_bytes())?;
    Ok(())
}

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match &args[..] {
        [mode, weights, tokenizer, output] if mode == "pack" => {
            model::pack(weights.as_ref(), tokenizer.as_ref(), output.as_ref())
        }
        [flag, model, lang, language] if flag == "--model" && lang == "--language" => recognize(
            model.as_ref(),
            language.to_str().context("invalid language")?,
        ),
        _ => bail!(
            "usage: gauss-asr pack WEIGHTS TOKENIZER OUTPUT | \
             gauss-asr --model ABSOLUTE_Q8_PACK --language LANG < PCM_S16LE_16K"
        ),
    }
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("gauss-asr: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
