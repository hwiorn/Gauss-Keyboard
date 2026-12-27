use rustvani_vad::SileroVad;
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

#[cfg(test)]
mod tests;

const FRAME: usize = 512; // 32 ms at 16 kHz.
const PAD: u64 = 1536;
const MIN_VOICE: u64 = 1536;
const HANGOVER: u64 = 5632;
const MAX_WINDOW: u64 = 320_000; // Avoid unbounded utterances if speech never pauses.

#[derive(Default)]
struct Gate {
    cursor: u64,
    onset: Option<u64>,
    last_voice: u64,
    voiced: u64,
    boundary: u64,
    continuing: bool,
}

impl Gate {
    fn push(&mut self, probability: f32, samples: u64) -> Option<(u64, u64)> {
        let frame_start = self.cursor;
        self.cursor += samples;
        if probability >= 0.5 || (self.onset.is_some() && probability >= 0.35) {
            self.onset.get_or_insert(frame_start);
            self.last_voice = self.cursor;
            self.voiced += samples;
        }
        let onset = self.onset?;
        if self.cursor - self.last_voice >= HANGOVER {
            return self.finish();
        }
        let start = onset.saturating_sub(PAD).max(self.boundary);
        if self.last_voice >= start + MAX_WINDOW {
            self.boundary = start + MAX_WINDOW;
            self.onset = Some(self.boundary);
            self.continuing = true;
            return Some((start, self.boundary));
        }
        None
    }

    fn finish(&mut self) -> Option<(u64, u64)> {
        let onset = self.onset.take()?;
        let keep = self.continuing || self.voiced >= MIN_VOICE;
        self.voiced = 0;
        self.continuing = false;
        if !keep || self.last_voice <= onset {
            return None;
        }
        let start = onset.saturating_sub(PAD).max(self.boundary);
        self.boundary = (self.last_voice + PAD)
            .min(self.cursor)
            .min(start + MAX_WINDOW);
        Some((start, self.boundary))
    }
}

fn emit(out: &mut impl Write, (start, end): (u64, u64)) -> io::Result<()> {
    writeln!(out, "{{\"start\":{start},\"end\":{end}}}")?;
    out.flush()
}

fn process(vad: &mut SileroVad, mut pcm: impl Read, mut out: impl Write) -> io::Result<()> {
    let mut gate = Gate::default();
    loop {
        let mut bytes = [0u8; FRAME * 2];
        let mut used = 0;
        while used < bytes.len() {
            match pcm.read(&mut bytes[used..]) {
                Ok(0) => break,
                Ok(n) => used += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        if used == 0 {
            break;
        }
        if used % 2 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "incomplete PCM16 sample",
            ));
        }
        let probability = vad
            .infer(&bytes)
            .map_err(|_| io::Error::other("Silero inference failed"))?;
        if !(0.0..=1.0).contains(&probability) {
            return Err(io::Error::other("invalid speech probability"));
        }
        if let Some(segment) = gate.push(probability, (used / 2) as u64) {
            emit(&mut out, segment)?;
        }
    }
    if let Some(segment) = gate.finish() {
        emit(&mut out, segment)?;
    }
    Ok(())
}

fn load_model(path: &Path) -> Result<SileroVad, &'static str> {
    if path == Path::new("builtin") {
        return SileroVad::new().map_err(|_| "cannot load built-in Silero weights");
    }
    if !path.is_absolute() {
        return Err("use builtin or an absolute model path");
    }
    const LEN: u64 = 309_633 * 4;
    let err = "expected flat finite f32le Silero 16kHz weights";
    let info = path.symlink_metadata().map_err(|_| err)?;
    if !info.is_file() || info.len() != LEN {
        return Err(err);
    }
    let mut blob = Vec::new();
    File::open(path)
        .and_then(|f| f.take(LEN + 1).read_to_end(&mut blob))
        .map_err(|_| err)?;
    if blob.len() as u64 != LEN
        || !blob
            .as_chunks::<4>()
            .0
            .iter()
            .all(|v| f32::from_le_bytes(*v).is_finite())
    {
        return Err(err);
    }
    SileroVad::from_bytes(&blob).map_err(|_| err)
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let path = match args.as_slice() {
        [] => Path::new("builtin"),
        [flag, path] if flag == "--model" => Path::new(path),
        _ => return Err("usage: gauss-vad [--model builtin|/path/to/silero_vad.bin]".into()),
    };
    let mut model = load_model(path)?;
    process(&mut model, io::stdin().lock(), io::stdout().lock()).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("gauss-vad: {e}");
            ExitCode::FAILURE
        }
    }
}
