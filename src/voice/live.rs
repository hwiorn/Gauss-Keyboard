use super::*;
use crate::voice::stream;
pub(super) type Cache = Arc<Mutex<Option<(stream::Session, Instant)>>>;
// A VAD endpoint starts a new, independently trimmed transcript. Recreate
// only the missing word separator, never a gap inside one token stream.
pub(super) struct Boundary {
    spaced: bool,
    previous: Option<(usize, char)>,
}
impl Boundary {
    pub(super) fn new(lang: &str) -> Self {
        Self {
            spaced: !matches!(lang, "ja" | "zh"),
            previous: None,
        }
    }

    pub(super) fn append(&mut self, utterance: usize, mut delta: String) -> String {
        let Some(first) = delta.chars().next() else {
            return delta;
        };
        if self.spaced
            && first.is_alphanumeric()
            && self.previous.is_some_and(|(id, last)| {
                id != utterance && (last.is_alphanumeric() || ".,;:!?…)]}’”".contains(last))
            })
        {
            delta.insert(0, ' ');
        }
        self.previous = delta.chars().next_back().map(|c| (utterance, c));
        delta
    }
}
pub(super) fn publish(
    boundary: &mut Boundary,
    target: Target,
    c: &Control,
    tx: &Sender<Update>,
    event: stream::Update,
) -> Result<()> {
    c.check()?;
    if target.sensitive {
        return Err("Sensitive target".into());
    }
    let send = |e| tx.send(e).map_err(|_| "Cancelled".to_owned());
    match event {
        stream::Update::Ready {} => {
            if !c.stop.load(Ordering::Acquire) && !c.recognizing.load(Ordering::Acquire) {
                send(Update::Recording)?;
            }
        }
        stream::Update::Partial {
            delta,
            preview,
            utterance,
            ..
        }
        | stream::Update::Final {
            delta,
            preview,
            utterance,
            ..
        } => {
            if delta.chars().chain(preview.chars()).any(char::is_control) {
                return Err("Unsafe transcript".into());
            }
            let mut view = c.preview.lock().map_err(|_| "Preview unavailable")?;
            *view = (!preview.is_empty() && !c.stop.load(Ordering::Acquire))
                .then_some((target, preview));
            drop(view);
            if !delta.is_empty() {
                send(Update::Commit(target, boundary.append(utterance, delta)))?;
            }
        }
    }
    Ok(())
}
type Frames = mpsc::SyncSender<Result<Vec<u8>>>;
fn feed(input: Input, ctrl: Arc<Control>, tx: Frames) -> Result<()> {
    let mut send = |frame: Vec<u8>| {
        tx.try_send(Ok(frame))
            .map_err(|_| "Audio queue unavailable".to_string())
    };
    let result = match input {
        Input::Microphone => capture(ctrl.clone(), Some(&mut send)).map(|_| ()),
        #[cfg(test)]
        Input::Pcm(raw) => raw.chunks(3200).try_for_each(|chunk| {
            ctrl.check()?;
            send(chunk.to_vec())
        }),
    };
    if let Err(e) = &result {
        let _ = tx.try_send(Err(e.clone()));
    }
    result
}
fn run(
    cache: Cache,
    cfg: Config,
    target: Target,
    input: Input,
    control: Arc<Control>,
    tx: &Sender<Update>,
) -> Result<()> {
    control.check()?;
    let mut cached = cache
        .lock()
        .map_err(|_| "Cache unavailable")?
        .take()
        .map(|(s, _)| s);
    let mut service = if cached
        .as_mut()
        .is_some_and(|s| s.matches(&cfg.runner, &cfg.model, &cfg.lang))
    {
        cached.take().ok_or("ASR unavailable")?
    } else {
        tx.send(Update::Loading).map_err(|_| "Cancelled")?;
        stream::Session::open(&cfg.runner, &cfg.model, &cfg.lang)?
    };
    let (audio, rx) = mpsc::sync_channel(1100);
    let ctrl = control.clone();
    let feedback = tx.clone();
    let feed = thread::spawn(move || {
        let result = feed(input, ctrl.clone(), audio);
        if ctrl.check().is_ok() {
            ctrl.recognizing.store(true, Ordering::Release);
            let _ = feedback.send(Update::Recognizing);
        }
        result
    });
    let mut vad_thread = None;
    let frames = if let Some(vad) = cfg.vad {
        let (out, ready) = mpsc::sync_channel(1100);
        let c = control.clone();
        vad_thread = Some(thread::spawn(move || {
            stream::with_vad(&vad, rx, || c.check().is_err(), out)
        }));
        ready
    } else {
        rx
    };
    let mut boundary = Boundary::new(&cfg.lang);
    let result = service.listen(
        frames,
        || control.check().is_err(),
        |event| publish(&mut boundary, target, &control, tx, event),
    );
    if result.is_err() {
        control.cancel.store(true, Ordering::Release);
    }
    let source = feed.join().map_err(|_| "Audio thread failed")?;
    if let Some(vad) = vad_thread {
        vad.join().map_err(|_| "VAD thread failed")??;
    }
    source?;
    result?;
    control.check()?;
    *cache.lock().map_err(|_| "Cache unavailable")? = Some((service, Instant::now()));
    Ok(())
}
impl Worker {
    pub fn preview(&self, target: Target) -> Option<&str> {
        let ctrl = &self.active.as_ref()?.0;
        if target.sensitive
            || ctrl.stop.load(Ordering::Acquire)
            || ctrl.cancel.load(Ordering::Acquire)
        {
            return None;
        }
        self.view
            .as_ref()
            .filter(|(t, _)| *t == target)
            .map(|(_, s)| s.as_str())
    }
    pub(super) fn start_live(&mut self, target: Target, input: Input, cfg: Config) -> Result<()> {
        if target.sensitive || self.pending() {
            return Err("Unavailable input target".into());
        }
        self.expire(Instant::now());
        let (tx, rx) = mpsc::channel();
        let control = Arc::new(Control::default());
        let active = control.clone();
        let cache = self.live_cache.clone();
        thread::Builder::new()
            .name("gauss-live".into())
            .spawn(move || {
                let result = run(cache, cfg, target, input, control.clone(), &tx);
                let update = match result {
                    Ok(()) => Update::Done,
                    Err(e) => {
                        control.cancel.store(true, Ordering::Release);
                        Update::Failed(e)
                    }
                };
                let _ = tx.send(update);
            })
            .map_err(|_| "Cannot launch speech")?;
        self.active = Some((active, rx));
        Ok(())
    }
}
