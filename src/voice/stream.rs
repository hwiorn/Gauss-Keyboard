//! Bounded local recording sessions. Only stable delta is appendable; preview
//! is replaceable keyboard state. No text injection or provider fallback.
use super::local;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

type Outcome<T> = Result<T, String>;
type Chunk = Outcome<Vec<u8>>;
const TICK: Duration = Duration::from_millis(10);
const CANCEL: &str = "Recording cancelled";
const INVALID: &str = "Invalid PCM stream";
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

fn read_event<T: DeserializeOwned>(reader: &mut impl BufRead) -> Result<Option<T>, String> {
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

// Reading and writing must proceed independently: a runner may emit any
// number of events per frame, including before it consumes another frame.
struct Pipe<T> {
    child: Child,
    input: Option<SyncSender<Vec<u8>>>,
    output: Receiver<Outcome<Option<T>>>,
    stopped: bool,
}

impl<T: DeserializeOwned + Send + 'static> Pipe<T> {
    fn open(runner: &Path, args: &[&str]) -> Outcome<Self> {
        if !runner.to_str().is_some_and(local::executable) {
            return Err(TRANSPORT.into());
        }
        let mut child = Command::new(runner)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| TRANSPORT)?;
        let mut writer = child.stdin.take().ok_or(TRANSPORT)?;
        let mut reader = BufReader::new(child.stdout.take().ok_or(TRANSPORT)?);
        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(1100);
        let (events, output) = mpsc::sync_channel(8);
        let pipe = Self {
            child,
            input: Some(tx),
            output,
            stopped: false,
        };
        let errors = events.clone();
        thread::Builder::new()
            .name("gauss-pcm-writer".into())
            .spawn(move || {
                for data in rx {
                    if writer.write_all(&data).is_err() {
                        drop(errors.send(Err(TRANSPORT.into())));
                        break;
                    }
                }
            })
            .map_err(|_| TRANSPORT)?;
        thread::Builder::new()
            .name("gauss-local-events".into())
            .spawn(move || loop {
                let event = read_event(&mut reader);
                let stop = !matches!(event, Ok(Some(_)));
                if events.send(event).is_err() || stop {
                    break;
                }
            })
            .map_err(|_| TRANSPORT)?;
        Ok(pipe)
    }
    fn send(&self, chunk: Vec<u8>) -> Outcome<()> {
        self.input
            .as_ref()
            .ok_or(TRANSPORT)?
            .try_send(chunk)
            .map_err(|_| TRANSPORT.into())
    }
    fn next(&self, wait: bool) -> Outcome<Option<Option<T>>> {
        match self
            .output
            .recv_timeout(if wait { TICK } else { Duration::ZERO })
        {
            Ok(v) => v.map(Some),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(TRANSPORT.into()),
        }
    }
    fn wait(&mut self, guard: &impl Fn() -> Outcome<()>) -> Outcome<()> {
        loop {
            guard()?;
            if let Some(status) = self.child.try_wait().map_err(|_| TRANSPORT)? {
                self.stopped = true;
                return if status.success() {
                    Ok(())
                } else {
                    Err(TRANSPORT.into())
                };
            }
            thread::sleep(TICK);
        }
    }
    fn stop(&mut self) {
        if !self.stopped {
            self.stopped = true;
            self.input.take();
            drop(self.child.kill());
            drop(self.child.wait());
        }
    }
}
impl<T> Drop for Pipe<T> {
    fn drop(&mut self) {
        if !self.stopped {
            drop(self.child.kill());
            drop(self.child.wait());
        }
    }
}

fn guard(cancelled: impl Fn() -> bool) -> impl Fn() -> Outcome<()> {
    let start = Instant::now();
    move || {
        if cancelled() {
            Err(CANCEL.into())
        } else if start.elapsed() >= Duration::from_secs(180) {
            Err(TRANSPORT.into())
        } else {
            Ok(())
        }
    }
}
fn valid_chunk(len: usize, total: usize) -> Outcome<()> {
    if len > 32_000 || !len.is_multiple_of(2) || total + len > local::PCM_LIMIT {
        return Err(INVALID.into());
    }
    Ok(())
}

#[derive(Default)]
struct Cursor {
    samples: usize,
    utterance: usize,
    closed: bool,
}
#[derive(Default)]
struct Budget {
    committed: usize,
    bytes: usize,
}
impl Cursor {
    fn accept(&mut self, event: &Update, total: usize, budget: &mut Budget) -> Outcome<()> {
        let (samples, utterance, delta, preview, last) = match event {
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
        budget.bytes += delta.len() + preview.len();
        budget.committed += delta.len();
        let at_partial = last && !self.closed && self.samples > 0 && samples == self.samples;
        if utterance != self.utterance
            || samples > total
            || (samples <= self.samples && !at_partial)
            || last && !preview.is_empty()
            || budget.bytes > 1_048_576
            || budget.committed + preview.len() > MAX_TRANSCRIPT
            || delta.chars().chain(preview.chars()).any(char::is_control)
        {
            return Err(ERROR.into());
        }
        self.closed = last;
        self.samples = samples;
        self.utterance += usize::from(last);
        Ok(())
    }
}

/// A resident local runner. Drop on target cancellation; the worker also
/// discards idle instances after 60s. Each recording has its own output sink.
pub struct Session {
    pipe: Pipe<Update>,
    model: File,
    lang: String,
    runner: PathBuf,
    ready: bool,
    cursor: Cursor,
    last: Instant,
}
impl Session {
    pub fn open(runner: &Path, model: &Path, lang: &str) -> Outcome<Self> {
        if lang.len() != 2 || !lang.bytes().all(|b| b.is_ascii_lowercase()) {
            return Err(ERROR.into());
        }
        let (model, fd) = local::pinned(model)?;
        let pipe = Pipe::open(runner, &["--stream", "--model", &fd, "--language", lang])?;
        Ok(Self {
            pipe,
            model,
            lang: lang.into(),
            runner: runner.into(),
            ready: false,
            cursor: Cursor::default(),
            last: Instant::now(),
        })
    }
    pub fn matches(&mut self, runner: &Path, model: &Path, lang: &str) -> bool {
        !self.pipe.stopped
            && self.runner == runner
            && self.lang == lang
            && self.last.elapsed() < Duration::from_secs(60)
            && matches!(self.pipe.child.try_wait(), Ok(None))
            && matches!((self.model.metadata(),fs::symlink_metadata(model)),(Ok(a),Ok(b)) if b.is_file()&&a.dev()==b.dev()&&a.ino()==b.ino())
    }
    /// Send Ok(s16le bytes) as they arrive, Ok([]) for a VAD endpoint,
    /// Err(_) for capture failure. Dropping the sender ends the recording.
    pub fn listen(
        &mut self,
        frames: Receiver<Chunk>,
        cancelled: impl Fn() -> bool,
        publish: impl FnMut(Update) -> Outcome<()>,
    ) -> Outcome<()> {
        self.run(frames, cancelled, publish, false)
    }
    fn run(
        &mut self,
        frames: Receiver<Chunk>,
        cancelled: impl Fn() -> bool,
        mut publish: impl FnMut(Update) -> Outcome<()>,
        close: bool,
    ) -> Outcome<()> {
        let check = guard(cancelled);
        let result = (|| {
            if self.pipe.stopped {
                return Err(TRANSPORT.into());
            }
            while !self.ready {
                check()?;
                match self.pipe.next(true)? {
                    None => continue,
                    Some(Some(Update::Ready {})) => self.ready = true,
                    _ => return Err(ERROR.into()),
                }
            }
            check()?;
            publish(Update::Ready {})?;
            let base = self.cursor.samples;
            let mut budget = Budget::default();
            let mut bytes = 0;
            let mut ended = false;
            let mut boundary = true;
            loop {
                check()?;
                let mut wait = true;
                if !ended {
                    match frames.try_recv() {
                        Ok(Ok(chunk)) => {
                            valid_chunk(chunk.len(), bytes)?;
                            if boundary && chunk.is_empty() {
                                return Err(INVALID.into());
                            }
                            boundary = chunk.is_empty();
                            bytes += chunk.len();
                            let mut frame = Vec::with_capacity(chunk.len() + 4);
                            frame.extend((chunk.len() as u32).to_le_bytes());
                            frame.extend(chunk);
                            self.pipe.send(frame)?;
                            wait = false;
                        }
                        Ok(Err(_)) => return Err(INVALID.into()),
                        Err(TryRecvError::Empty) => (),
                        Err(TryRecvError::Disconnected) => {
                            if bytes == 0 {
                                return Err(INVALID.into());
                            }
                            if !boundary {
                                self.pipe.send(vec![0; 4])?;
                            }
                            if close {
                                self.pipe.input.take();
                            }
                            ended = true;
                        }
                    }
                }
                let total = base + bytes / 2;
                let complete = ended && self.cursor.closed && self.cursor.samples == total;
                if !close && complete {
                    break;
                }
                match self.pipe.next(wait)? {
                    None => continue,
                    Some(None) if close && complete => {
                        self.pipe.wait(&check)?;
                        break;
                    }
                    Some(None) => return Err(ERROR.into()),
                    Some(Some(event)) => {
                        self.cursor.accept(&event, total, &mut budget)?;
                        check()?;
                        publish(event)?;
                    }
                }
            }
            self.last = Instant::now();
            Ok(())
        })();
        if result.is_err() {
            self.pipe.stop();
        }
        result
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Window {
    start: usize,
    end: usize,
    #[serde(rename = "final")]
    last: bool,
}

/// Gate the live stream using Silero. Retain at most one bounded recording
/// in memory so only checked, non-overlapping speech intervals reach ASR.
pub fn with_vad(
    runner: &Path,
    input: Receiver<Chunk>,
    cancelled: impl Fn() -> bool,
    output: SyncSender<Chunk>,
) -> Outcome<()> {
    let check = guard(cancelled);
    let result: Outcome<()> = (|| {
        let mut pipe = Pipe::<Window>::open(runner, &["--model", "builtin", "--live"])?;
        let mut audio = Vec::new();
        let mut previous = 0;
        let mut open = false;
        let mut done = false;
        let mut count = 0;
        loop {
            check()?;
            let mut wait = true;
            if !done {
                match input.try_recv() {
                    Ok(Ok(chunk)) => {
                        valid_chunk(chunk.len(), audio.len())?;
                        if chunk.is_empty() {
                            return Err(INVALID.into());
                        }
                        audio.extend_from_slice(&chunk);
                        pipe.send(chunk)?;
                        wait = false;
                    }
                    Ok(Err(_)) => return Err(INVALID.into()),
                    Err(TryRecvError::Empty) => (),
                    Err(TryRecvError::Disconnected) => {
                        done = true;
                        pipe.input.take();
                    }
                }
            }
            match pipe.next(wait)? {
                None => continue,
                Some(None) if done && !open && previous > 0 => return pipe.wait(&check),
                Some(None) => return Err("Incomplete or silent VAD input".into()),
                Some(Some(w)) => {
                    count += 1;
                    if w.start < previous
                        || (open && w.start != previous)
                        || w.end < w.start
                        || w.end > audio.len() / 2
                        || (w.end == w.start && !(w.last && open))
                        || count > 1024
                    {
                        return Err("Invalid live VAD segment".into());
                    }
                    check()?;
                    for chunk in audio[w.start * 2..w.end * 2].chunks(32_000) {
                        output.try_send(Ok(chunk.to_vec())).map_err(|_| TRANSPORT)?;
                    }
                    if w.last {
                        output.try_send(Ok(vec![])).map_err(|_| TRANSPORT)?;
                    }
                    open = !w.last;
                    previous = w.end;
                }
            }
        }
    })();
    if let Err(e) = &result {
        output.try_send(Err(e.clone())).map_err(|_| TRANSPORT)?;
    }
    result
}

pub fn recognize(
    lang: &str,
    pcm: &[u8],
    runner: &str,
    publish: impl FnMut(Update) -> Outcome<()>,
) -> Outcome<()> {
    let (model, selected) = local::selected()?;
    if selected != lang || !local::executable(runner) {
        return Err("Select a matching language and absolute local runner".into());
    }
    if pcm.is_empty() || pcm.len() > local::PCM_LIMIT || !pcm.len().is_multiple_of(2) {
        return Err(INVALID.into());
    }
    let mut service = Session::open(Path::new(runner), &model, lang)?;
    let (tx, rx) = mpsc::channel();
    for frame in pcm.chunks(32_000) {
        tx.send(Ok(frame.to_vec())).map_err(|_| TRANSPORT)?;
    }
    drop(tx);
    service.run(rx, || false, publish, true)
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
