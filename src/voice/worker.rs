use super::{local, Target};
#[path = "live.rs"]
mod live;
use std::{
    env,
    io::{Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
const TTL: Duration = Duration::from_secs(60);
type Result<T> = std::result::Result<T, String>;
#[derive(Debug, PartialEq, Eq)]
pub enum Update {
    Loading,
    Recording,
    Recognizing,
    Commit(Target, String),
    Failed(String),
    Done,
}
pub fn selected_model_ready() -> bool {
    Worker::check_ready().is_ok()
}

fn sidecars(executable: &std::path::Path) -> Result<(PathBuf, PathBuf)> {
    let helper = |name: &str| {
        let path = executable.with_file_name(name);
        if !std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() > 0)
            || !path.to_str().is_some_and(local::executable)
        {
            return Err(format!(
                "Voice setup required: install executable {name} beside gauss-keyboard"
            ));
        }
        Ok(path)
    };
    Ok((helper("gauss-asr")?, helper("gauss-vad")?))
}

fn microphone_config() -> Result<Config> {
    let (model, lang) = local::selected()?;
    let executable = env::current_exe().map_err(|_| "No program directory")?;
    let (runner, vad) = sidecars(&executable)?;
    Ok(Config {
        runner,
        model,
        lang,
        vad: Some(vad),
    })
}
struct Config {
    runner: PathBuf,
    model: PathBuf,
    lang: String,
    vad: Option<PathBuf>,
}
enum Input {
    Microphone,
    #[cfg(test)]
    Pcm(Vec<u8>),
}
#[derive(Default)]
struct Control {
    stop: AtomicBool,
    recognizing: AtomicBool,
    preview: Mutex<Option<(Target, String)>>,
    cancel: AtomicBool,
}
impl Control {
    fn check(&self) -> Result<()> {
        if self.cancel.load(Ordering::Acquire) {
            Err("Cancelled".into())
        } else {
            Ok(())
        }
    }
}
struct Process {
    child: Arc<Mutex<Child>>,
}
impl Process {
    fn watch(&self, control: Arc<Control>, capture: bool) -> Sender<()> {
        let child = self.child.clone();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let start = Instant::now();
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                rx.recv_timeout(Duration::from_millis(15))
            {
                if control.check().is_err()
                    || capture && control.stop.load(Ordering::Acquire)
                    || start.elapsed() > Duration::from_secs(if capture { 33 } else { 150 })
                {
                    if let Ok(mut c) = child.lock() {
                        let _ = c.kill();
                    }
                    break;
                }
            }
        });
        tx
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
struct Server {
    proc: Process,
    _model_file: std::fs::File,
    writer: ChildStdin,
    reader: ChildStdout,
    model: PathBuf,
}
impl Server {
    fn spawn(cfg: &Config) -> Result<Self> {
        let (_model_file, fd) = local::pinned(&cfg.model)?;
        let mut child = Command::new(&cfg.runner)
            .env_clear()
            .arg("--serve")
            .arg("--model")
            .arg(fd)
            .args(["--idle-seconds", "60"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Local gauss-asr unavailable")?;
        let writer = child.stdin.take().ok_or("ASR input unavailable")?;
        let reader = child.stdout.take().ok_or("ASR output unavailable")?;
        Ok(Self {
            _model_file,
            proc: Process {
                child: Arc::new(Mutex::new(child)),
            },
            writer,
            reader,
            model: cfg.model.clone(),
        })
    }
    fn header(&mut self) -> Result<[u8; 4]> {
        let mut h = [0; 4];
        self.reader
            .read_exact(&mut h)
            .map_err(|_| "ASR response lost")?;
        Ok(h)
    }
    fn transcribe(&mut self, pcm: &[u8], lang: &str) -> Result<String> {
        self.writer
            .write_all(&(pcm.len() as u32).to_le_bytes())
            .and_then(|_| self.writer.write_all(lang.as_bytes()))
            .and_then(|_| self.writer.write_all(pcm))
            .and_then(|_| self.writer.flush())
            .map_err(|_| "ASR request failed")?;
        let n = u32::from_le_bytes(self.header()?) as usize;
        if n > 16384 {
            return Err("ASR response too long".into());
        }
        let mut raw = vec![0; n];
        self.reader
            .read_exact(&mut raw)
            .map_err(|_| "Truncated ASR response")?;
        let text = String::from_utf8(raw).map_err(|_| "Invalid ASR response")?;
        if text.chars().any(char::is_control) {
            return Err("Invalid ASR response".into());
        }
        Ok(text)
    }
}
type Feed<'a> = &'a mut dyn FnMut(Vec<u8>) -> Result<()>;
fn capture(control: Arc<Control>, mut sink: Option<Feed<'_>>) -> Result<Vec<u8>> {
    control.check()?;
    if control.stop.load(Ordering::Acquire) {
        return Err("Stopped before recording".into());
    }
    let mut child = Command::new("/usr/bin/arecord")
        .args([
            "-q", "-t", "raw", "-f", "S16_LE", "-r", "16000", "-c", "1", "-d", "30",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Microphone unavailable: arecord")?;
    let reader = child.stdout.take().ok_or("No microphone stream")?;
    let proc = Process {
        child: Arc::new(Mutex::new(child)),
    };
    let _watch = proc.watch(control.clone(), true);
    let mut audio = Vec::new();
    let mut source = reader.take((super::MAX_AUDIO * 2 + 1) as u64);
    let mut buf = [0; 3200];
    let mut total = 0;
    loop {
        let n = source.read(&mut buf).map_err(|_| "Capture failed")?;
        if n == 0 {
            break;
        }
        control.check()?;
        total += n;
        if total > super::MAX_AUDIO * 2 || !n.is_multiple_of(2) {
            return Err("Invalid PCM frame".into());
        }
        if let Some(send) = sink.as_mut() {
            send(buf[..n].to_vec())?;
        } else {
            audio.extend_from_slice(&buf[..n]);
        }
    }
    if total == 0 {
        return Err("No audio captured".into());
    }
    let status = proc
        .child
        .lock()
        .map_err(|_| "Capture failed")?
        .wait()
        .map_err(|_| "Capture failed")?;
    control.check()?;
    if !status.success() && !control.stop.load(Ordering::Acquire) {
        return Err("Capture failed".into());
    }
    Ok(audio)
}
fn execute(
    cfg: Config,
    target: Target,
    input: Input,
    control: Arc<Control>,
    tx: &Sender<Update>,
    cached: Option<Server>,
) -> Result<Server> {
    if cfg.lang.len() != 2 || !cfg.lang.bytes().all(|c| c.is_ascii_lowercase()) {
        return Err("Unsupported model language".into());
    }
    let notify = |event| tx.send(event).map_err(|_| "Cancelled");
    control.check()?;
    let cached = cached.filter(|s| {
        s.model == cfg.model
            && s.proc
                .child
                .lock()
                .is_ok_and(|mut c| matches!(c.try_wait(), Ok(None)))
    });
    let cold = cached.is_none();
    if cold {
        notify(Update::Loading)?
    }
    let audio = match input {
        Input::Microphone => {
            let ctrl = control.clone();
            thread::spawn(move || capture(ctrl, None))
        }
        #[cfg(test)]
        Input::Pcm(bytes) => thread::spawn(move || Ok(bytes)),
    };
    let mut server = match cached {
        Some(s) => s,
        None => Server::spawn(&cfg)?,
    };
    let _watch = server.proc.watch(control.clone(), false);
    if cold && server.header()? != *b"GAS1" {
        return Err("Invalid ASR handshake".into());
    }
    control.check()?;
    if !control.stop.load(Ordering::Acquire) {
        notify(Update::Recording)?;
    }
    let bytes = audio.join().map_err(|_| "Capture thread stopped")??;
    control.check()?;
    if bytes.is_empty() || bytes.len() > super::MAX_AUDIO * 2 || !bytes.len().is_multiple_of(2) {
        return Err("Invalid microphone stream".into());
    }
    notify(Update::Recognizing)?;
    let ranges = if let Some(vad) = cfg.vad {
        local::split(&bytes, vad.to_str().ok_or("Invalid VAD path")?, "builtin")?
            .into_iter()
            .map(|s| s.start * 2..s.end * 2)
            .collect()
    } else {
        std::iter::once(0..bytes.len()).collect::<Vec<_>>()
    };
    for range in ranges {
        control.check()?;
        let text = server.transcribe(&bytes[range], &cfg.lang)?;
        control.check()?;
        if !text.trim().is_empty() {
            notify(Update::Commit(target, text))?
        }
    }
    Ok(server)
}
type Cache = Arc<Mutex<Option<(Server, Instant)>>>;
#[derive(Default)]
pub struct Worker {
    active: Option<(Arc<Control>, Receiver<Update>)>,
    phase: u8,
    cache: Cache,
    live_cache: live::Cache,
    view: Option<(Target, String)>,
    deferred: Option<(Target, String, Instant)>,
}
impl Worker {
    pub fn release_idle(&mut self) {
        if !self.pending() {
            self.cache = Cache::default();
            self.live_cache = live::Cache::default();
        }
    }
    pub fn pending(&self) -> bool {
        self.active.is_some()
    }
    pub fn check_ready() -> Result<()> {
        microphone_config().map(|_| ())
    }
    pub fn start(&mut self, target: Target) -> Result<()> {
        if target.sensitive {
            return Err("Sensitive input".into());
        }
        self.start_live(target, Input::Microphone, microphone_config()?)
    }
    pub fn start_batch(&mut self, target: Target) -> Result<()> {
        if target.sensitive {
            return Err("Sensitive input".into());
        }
        self.launch(target, Input::Microphone, microphone_config()?)
    }
    fn launch(&mut self, target: Target, input: Input, cfg: Config) -> Result<()> {
        if target.sensitive || self.pending() {
            return Err("Unavailable input target".into());
        }
        self.expire(Instant::now());
        let (tx, rx) = mpsc::channel();
        let control = Arc::new(Control::default());
        let active = control.clone();
        let cache = self.cache.clone();
        thread::Builder::new()
            .name("gauss-dictation".into())
            .spawn(move || {
                let cached = cache.lock().ok().and_then(|mut c| c.take()).map(|(s, _)| s);
                let result = execute(cfg, target, input, control.clone(), &tx, cached);
                let update = match result {
                    Ok(server) => {
                        if let Ok(mut guard) = cache.lock() {
                            *guard = Some((server, Instant::now()));
                        }
                        Update::Done
                    }
                    Err(e) => {
                        control.cancel.store(true, Ordering::Release);
                        Update::Failed(e)
                    }
                };
                let _ = tx.send(update);
            })
            .map_err(|_| "Cannot launch dictation")?;
        self.active = Some((active, rx));
        Ok(())
    }
    pub fn poll(&mut self) -> Option<Update> {
        self.expire(Instant::now());
        if let Ok(view) = self.active.as_ref()?.0.preview.try_lock() {
            self.view = view.clone();
        }
        let update = match self.active.as_ref()?.1.try_recv() {
            Ok(event) => event,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Update::Failed("Voice worker exited".into()),
        };
        // A short recording can finish while the CPU runner is still starting.
        // The two senders may race, so enforce monotonic phases at the receiver.
        let control = &self.active.as_ref()?.0;
        let rank = match &update {
            Update::Loading => 1,
            Update::Recording => 2,
            Update::Recognizing => 3,
            _ => 0,
        };
        if rank > 0 {
            if rank == 3 {
                control.recognizing.store(true, Ordering::Release);
            }
            if rank < self.phase || (rank == 2 && control.recognizing.load(Ordering::Acquire)) {
                return None;
            }
            self.phase = rank;
        }
        if matches!(update, Update::Failed(_) | Update::Done) {
            self.active = None;
            self.view = None;
            self.phase = 0;
        }
        Some(update)
    }
    pub fn stop(&self) {
        if let Some((ctrl, _)) = &self.active {
            ctrl.stop.store(true, Ordering::Release);
        }
    }
    pub fn cancel(&mut self) {
        if let Some((ctrl, _)) = self.active.take() {
            ctrl.cancel.store(true, Ordering::Release);
        }
        self.phase = 0;
        self.deferred = None;
        self.cache = Cache::default();
        self.live_cache = live::Cache::default();
        self.view = None;
    }
    fn expire(&mut self, now: Instant) {
        if let Ok(mut c) = self.live_cache.try_lock() {
            if c.as_ref()
                .is_some_and(|(_, t)| now.saturating_duration_since(*t) >= TTL)
            {
                c.take();
            }
        }
        if self
            .deferred
            .as_ref()
            .is_some_and(|(_, _, t)| now.saturating_duration_since(*t) >= TTL)
        {
            self.deferred = None;
        }
        if let Ok(mut cache) = self.cache.try_lock() {
            if cache
                .as_ref()
                .is_some_and(|(_, t)| now.saturating_duration_since(*t) >= TTL)
            {
                cache.take();
            }
        }
    }
    pub fn defer(&mut self, target: Target, text: String) {
        self.expire(Instant::now());
        if target.sensitive || text.is_empty() || text.chars().any(char::is_control) {
            return;
        }
        if let Some((t, s, _)) = &mut self.deferred {
            if target == *t {
                s.push_str(&text);
                return;
            }
        }
        self.deferred = Some((target, text, Instant::now()));
    }
    pub fn recover(&mut self, target: Target) -> Option<String> {
        self.expire(Instant::now());
        if target.sensitive || self.deferred.as_ref()?.0 != target {
            return None;
        }
        self.deferred.take().map(|(_, text, _)| text)
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel();
    }
}
#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
