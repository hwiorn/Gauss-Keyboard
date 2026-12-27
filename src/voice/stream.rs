//! Explicit file input only. NDJSON delta appends once; preview replaces the
//! previous uncommitted tail. No system text injection or provider fallback.
use super::local;
use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

const ERROR: &str = "Invalid ASR stream";
const TRANSPORT: &str = "Local ASR stream failed; no retry";
const MAX_LINE: u64 = 65_536;
const MAX_TRANSCRIPT: usize = 16_384;

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Update {
    Ready {},
    Partial {
        samples: usize,
        utterance: usize,
        delta: String,
        preview: String,
    },
    Final {
        samples: usize,
        utterance: usize,
        delta: String,
        preview: String,
    },
}

fn read_event(reader: &mut impl BufRead) -> Result<Option<Update>, String> {
    let mut line = vec![];
    if reader
        .take(MAX_LINE + 1)
        .read_until(b'\n', &mut line)
        .map_err(|_| TRANSPORT)?
        == 0
    {
        return Ok(None);
    }
    if line.len() as u64 > MAX_LINE || !line.ends_with(b"\n") {
        return Err(ERROR.into());
    }
    serde_json::from_slice(&line)
        .map(Some)
        .map_err(|_| ERROR.into())
}

fn receive(
    reader: &mut impl BufRead,
    total: usize,
    publish: &mut impl FnMut(Update) -> Result<(), String>,
) -> Result<(), String> {
    let mut prior = 0;
    let mut id = 0;
    let mut closed = false;
    let mut committed = 0;
    let mut bytes = 0;
    while let Some(event) = read_event(reader)? {
        let (samples, utterance, delta, preview, last) = match &event {
            Update::Ready {} => return Err(ERROR.into()),
            Update::Partial {
                samples,
                utterance,
                delta,
                preview,
            } => (*samples, *utterance, delta, preview, false),
            Update::Final {
                samples,
                utterance,
                delta,
                preview,
            } => (*samples, *utterance, delta, preview, true),
        };
        bytes += delta.len() + preview.len();
        committed += delta.len();
        let final_at_partial = last && !closed && prior > 0 && samples == prior;
        if utterance != id
            || samples > total
            || (samples <= prior && !final_at_partial)
            || last && !preview.is_empty()
            || bytes > 1_048_576
            || committed + preview.len() > MAX_TRANSCRIPT
            || delta.chars().chain(preview.chars()).any(char::is_control)
        {
            return Err(ERROR.into());
        }
        closed = last;
        prior = samples;
        if last {
            id += 1;
        }
        publish(event)?;
    }
    if !closed || prior != total {
        return Err(ERROR.into());
    }
    Ok(())
}

// Keep the trusted runner under direct supervision. Killing an outer timeout
// wrapper would leave the actual recognizer running with the PCM pipe open.
fn supervise(mut child: Child, cancel: Receiver<()>) -> io::Result<bool> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.success());
        }
        if start.elapsed() >= Duration::from_secs(180)
            || !matches!(
                cancel.recv_timeout(Duration::from_millis(25)),
                Err(RecvTimeoutError::Timeout)
            )
        {
            let killed = child.kill();
            child.wait()?;
            killed?;
            return Ok(false);
        }
    }
}

/// Receive ordered events for one recording. A GUI consumer must check the
/// original target's generation before appending each delta and on cancellation.
pub fn recognize(
    lang: &str,
    pcm: &[u8],
    runner: &str,
    mut publish: impl FnMut(Update) -> Result<(), String>,
) -> Result<(), String> {
    let (model, selected) = local::selected()?;
    if selected != lang || !local::executable(runner) {
        return Err("Select a matching language and absolute local runner".into());
    }
    if pcm.is_empty() || pcm.len() > local::PCM_LIMIT || !pcm.len().is_multiple_of(2) {
        return Err("Expected 16 kHz mono s16le, up to 30s".into());
    }
    let (_file, fd) = local::pinned(&model)?;
    let mut child = Command::new(runner)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .args(["--stream", "--model", &fd, "--language", lang])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| TRANSPORT)?;
    let mut writer = child.stdin.take().ok_or(TRANSPORT)?;
    let mut reader = BufReader::new(child.stdout.take().ok_or(TRANSPORT)?);
    thread::scope(|scope| {
        let (cancel, stop) = mpsc::channel();
        let supervisor = scope.spawn(move || supervise(child, stop));
        if !matches!(read_event(&mut reader)?, Some(Update::Ready {})) {
            return Err(ERROR.to_owned());
        }
        publish(Update::Ready {})?;
        // The runner can emit multiple results before consuming the next frame.
        let producer = scope.spawn(move || -> io::Result<()> {
            for frame in pcm.chunks(32_000) {
                writer.write_all(&(frame.len() as u32).to_le_bytes())?;
                writer.write_all(frame)?;
            }
            writer.write_all(&0u32.to_le_bytes())
        });
        let result = receive(&mut reader, pcm.len() / 2, &mut publish);
        drop(reader);
        // Disconnection wakes the supervisor before the blocked writer joins.
        if result.is_err() {
            drop(cancel);
        }
        let written = matches!(producer.join(), Ok(Ok(())));
        let success = matches!(supervisor.join(), Ok(Ok(true)));
        result?;
        if !written || !success {
            return Err(TRANSPORT.into());
        }
        Ok(())
    })
}

pub fn cli(lang: &str, file: &str, runner: &str) -> Result<(), String> {
    let limit = local::PCM_LIMIT as u64;
    let mut pcm = Vec::new();
    local::regular(Path::new(file), limit)
        .and_then(|data| data.take(limit + 1).read_to_end(&mut pcm))
        .map_err(|_| "Invalid PCM stream input")?;
    let mut out = io::stdout().lock();
    recognize(lang, &pcm, runner, |event| {
        serde_json::to_writer(&mut out, &event).map_err(|_| "Stream output failed")?;
        out.write_all(b"\n")
            .and_then(|_| out.flush())
            .map_err(|_| "Stream output failed".into())
    })
}
