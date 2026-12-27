//! Offline CPU runner for Cohere Transcribe 2 Nano. No networking or audio devices.
mod model;
mod network;
mod server;
mod stream;

use anyhow::{bail, ensure, Context, Result};
use std::{
    io::{self, Read, Write},
    path::Path,
};

const MAX: usize = 35 * 16_000 * 2;

fn load(path: &Path) -> Result<Vec<u8>> {
    ensure!(path.is_absolute(), "model path must be absolute");
    model::read_limited(path, 474_323_924).context("cannot read model")
}

fn decode_audio(weights: &model::Model<'_>, data: &[u8], language: &str) -> Result<String> {
    let audio: Vec<f32> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|x| i16::from_le_bytes(*x) as f32 / 32768.)
        .collect();
    network::transcribe(weights, &audio, language)
}

fn recognize(path: &Path, language: &str) -> Result<()> {
    ensure!(model::LANGUAGES.contains(&language), "unsupported language");
    let mut data = Vec::new();
    io::stdin().take(MAX as u64 + 1).read_to_end(&mut data)?;
    ensure!(
        !data.is_empty() && data.len() <= MAX && data.len().is_multiple_of(2),
        "expected maximum 35s non-empty PCM, mono 16 kHz s16le"
    );
    let raw = load(path)?;
    let weights = model::Model::new(&raw)?;
    let transcript = decode_audio(&weights, &data, language)?;
    io::stdout().lock().write_all(transcript.as_bytes())?;
    Ok(())
}

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match &args[..] {
        [mode, flag, model, key, lang]
            if mode == "--stream" && flag == "--model" && key == "--language" =>
        {
            stream::run(
                model.as_ref(),
                lang.to_str().context("unsupported language")?,
            )
        }
        [mode, flag, model] if mode == "--serve" && flag == "--model" => {
            server::run(model.as_ref(), None)
        }
        [mode, flag, model, option, seconds]
            if mode == "--serve" && flag == "--model" && option == "--idle-seconds" =>
        {
            server::run(model.as_ref(), Some(seconds))
        }
        [mode, weights, tokenizer, output] if mode == "pack" => {
            model::pack(weights.as_ref(), tokenizer.as_ref(), output.as_ref())
        }
        [flag, model, lang, language] if flag == "--model" && lang == "--language" => recognize(
            model.as_ref(),
            language.to_str().context("invalid language")?,
        ),
        _ => bail!(
            "usage: gauss-asr pack WEIGHTS TOKENIZER OUTPUT | \
             gauss-asr --model ABSOLUTE_Q8_PACK --language LANG < PCM_S16LE_16K | \
             gauss-asr --serve --model ABSOLUTE_Q8_PACK [--idle-seconds 1..60] | \
             gauss-asr --stream --model ABSOLUTE_Q8_PACK --language LANG"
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
