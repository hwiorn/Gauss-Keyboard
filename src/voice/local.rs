use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::fd::AsRawFd,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
const MAX_MODEL: u64 = 2_147_483_648;
fn token(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 96
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        && !v.starts_with('.')
}
fn root() -> Result<PathBuf, String> {
    let dir = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|v| PathBuf::from(v).join(".local/share")))
        .filter(|p| p.is_absolute())
        .map(|v| v.join("gauss/voice"))
        .ok_or("No data directory")?;
    for path in dir.ancestors().take(2) {
        match fs::symlink_metadata(path) {
            Ok(m) if !m.is_dir() => return Err("Invalid catalog path".into()),
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err("Cannot check catalog path".into())
            }
            _ => {}
        }
    }
    Ok(dir)
}
pub(super) fn regular(path: &Path, max: u64) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || !(1..=max).contains(&meta.len()) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(file)
}
pub(super) fn pinned(path: &Path) -> Result<(File, String), String> {
    let file = regular(path, MAX_MODEL).map_err(|_| "Invalid model file")?;
    let fd = format!("/proc/{}/fd/{}", std::process::id(), file.as_raw_fd());
    Ok((file, fd))
}
fn atomic(path: &Path, mut reader: impl Read, limit: u64, replace: bool) -> io::Result<()> {
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .mode(0o600)
        .write(true)
        .open(&tmp)?;
    let result = (|| {
        let n = io::copy(&mut reader.by_ref().take(limit + 1), &mut file)?;
        if !(1..=limit).contains(&n) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        file.sync_all()?;
        if replace {
            return fs::rename(&tmp, path);
        }
        fs::hard_link(&tmp, path)
    })();
    if !replace || result.is_err() {
        fs::remove_file(tmp)?;
    }
    result
}
fn get(dir: &Path, id: &str) -> Result<(PathBuf, String), String> {
    if let Some((name, lang)) = id.split_once('@') {
        if name != crate::model::ID
            || ![
                "ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh",
            ]
            .contains(&lang)
        {
            return Err("Unsupported language".into());
        }
        let dir = crate::model::installed().ok_or("Install the verified Nano model first")?;
        return Ok((dir.join(crate::model::FILE), lang.into()));
    }
    if !token(id) || id == crate::model::ID {
        return Err("Invalid model id".into());
    }
    let p = dir.join(format!("{id}.model"));
    regular(&p, MAX_MODEL).map_err(|_| "Invalid model")?;
    let mut lang = String::new();
    regular(&dir.join(format!("{id}.lang")), 96)
        .and_then(|f| f.take(97).read_to_string(&mut lang))
        .map_err(|_| "Missing language")?;
    if !token(&lang) {
        return Err("Invalid language".into());
    }
    Ok((p, lang))
}
pub fn cli(args: &[String]) -> Result<String, String> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    if !crate::settings::Settings::load()
        .map_err(|_| "Invalid settings")?
        .voice_enabled
    {
        return if args == ["status"] {
            Ok("disabled".into())
        } else {
            Err("Voice disabled".into())
        };
    }
    let dir = root()?;
    let selected = dir.join("selected");
    match args.as_slice() {
        ["install", id, lang, file] if token(id) && token(lang) && *id != crate::model::ID => {
            fs::create_dir_all(&dir).map_err(|_| "Cannot create model directory")?;
            let path = dir.join(format!("{id}.model"));
            let source =
                regular(Path::new(file), MAX_MODEL).map_err(|_| "Expected a local model file")?;
            atomic(&path, source, MAX_MODEL, false)
                .map_err(|_| "Model exists or install failed")?;
            if atomic(&dir.join(format!("{id}.lang")), lang.as_bytes(), 96, false).is_err() {
                fs::remove_file(path).map_err(|_| "Cannot undo incomplete model install")?;
                return Err("Model metadata install failed".into());
            }
            atomic(&selected, id.as_bytes(), 96, true)
                .map_err(|_| "Installed, selection failed")?;
            return Ok(format!("ready: {id} {lang}"));
        }
        ["select", id] | ["select", id, _] if *id == crate::model::ID => {
            let lang = args.get(2).copied().unwrap_or("ko");
            let entry = format!("{id}@{lang}");
            get(&dir, &entry)?;
            fs::create_dir_all(&dir).map_err(|_| "Cannot create model directory")?;
            atomic(&selected, entry.as_bytes(), 96, true).map_err(|_| "Cannot select model")?;
            return Ok(format!("ready: {id} {lang}"));
        }
        ["select", id] if token(id) => {
            let (_, lang) = get(&dir, id)?;
            atomic(&selected, id.as_bytes(), 96, true).map_err(|_| "Cannot select model")?;
            return Ok(format!("ready: {id} {lang}"));
        }
        _ => (),
    }
    let mut id = String::new();
    match regular(&selected, 96).and_then(|f| f.take(97).read_to_string(&mut id)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound && args == ["status"] => {
            return Ok(
                "needs-model: install a quantized model with --voice install ID LANG MODEL_FILE"
                    .into(),
            )
        }
        Err(_) => return Err("No valid selected model".into()),
        Ok(_) => (),
    }
    let (model, lang) = get(&dir, &id)?;
    let id = id.split_once('@').map_or(id.as_str(), |(name, _)| name);
    match args.as_slice() {
        ["status"] => Ok(format!("ready: {id} {lang}")),
        [mode @ ("pcm" | "record"), expected, source, runner, options @ ..]
            if *expected == lang =>
        {
            recognize(mode, &model, &lang, source, runner, options)
        }
        _ => Err("Invalid voice command or unsupported language".into()),
    }
}
use std::{
    os::unix::fs::PermissionsExt,
    process::{Command, Stdio},
    thread,
};
pub(super) const PCM_LIMIT: usize = super::MAX_AUDIO * 2;
pub(super) fn executable(path: &str) -> bool {
    Path::new(path).is_absolute()
        && fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}
/// Only explicit, trusted executables; the child inherits no credentials. Not a sandbox.
fn run(
    exe: &str,
    args: &[&str],
    input: &[u8],
    limit: usize,
    seconds: u32,
) -> Result<Vec<u8>, String> {
    let mut child = Command::new("/usr/bin/timeout")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .args(["-k", "2", &seconds.to_string(), exe])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Local audio process unavailable")?;
    let mut writer = child.stdin.take().ok_or("No input pipe")?;
    let reader = child.stdout.take().ok_or("No output pipe")?;
    let mut output = vec![];
    let transport = thread::scope(|scope| {
        let w = scope.spawn(move || writer.write_all(input));
        let read = reader.take((limit + 1) as u64).read_to_end(&mut output);
        let written = w.join();
        read.is_ok() && matches!(written, Ok(Ok(())))
    });
    let status = child.wait().map_err(|_| "Cannot wait for local process")?;
    if !status.success() || !transport || output.len() > limit {
        return Err("Local audio process failed; no retry".into());
    }
    Ok(output)
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Segment {
    pub(super) start: usize,
    pub(super) end: usize,
}
pub(super) fn split(input: &[u8], runner: &str, model: &str) -> Result<Vec<Segment>, String> {
    let _file;
    let model = if model == "builtin" {
        model
    } else {
        _file = pinned(Path::new(model))?;
        _file.1.as_str()
    };
    let raw = run(runner, &["--model", model], input, 16384, 40)?;
    let mut segments = Vec::new();
    let mut prev = 0;
    for line in std::str::from_utf8(&raw)
        .map_err(|_| "Invalid VAD output")?
        .lines()
    {
        let segment: Segment = serde_json::from_str(line).map_err(|_| "Invalid segment")?;
        if segment.start < prev
            || segment.end <= segment.start
            || segment.end > input.len() / 2
            || segments.len() >= 64
        {
            return Err("Invalid segment bounds".into());
        }
        prev = segment.end;
        segments.push(segment)
    }
    if segments.is_empty() {
        return Err("No speech detected".into());
    }
    Ok(segments)
}
fn recognize(
    mode: &str,
    model: &Path,
    lang: &str,
    source: &str,
    runner: &str,
    options: &[&str],
) -> Result<String, String> {
    if !executable(runner) {
        return Err("Explicit absolute local runner required".into());
    }
    let vad = match options {
        [] => None,
        ["--vad", path, weights]
            if executable(path)
                && (*weights == "builtin"
                    || Path::new(weights).is_absolute()
                        && regular(Path::new(weights), MAX_MODEL).is_ok()) =>
        {
            Some((*path, *weights))
        }
        _ => return Err("Invalid VAD arguments".into()),
    };
    let (_model_file, fd) = pinned(model)?;
    let model = fd.as_str();
    let samples = if mode == "record" {
        let duration = source
            .parse::<u32>()
            .ok()
            .filter(|s| (1..=30).contains(s))
            .ok_or("Specify 1–30 seconds")?;
        if !executable("/usr/bin/arecord") {
            return Err("Install ALSA arecord".into());
        }
        eprintln!("recording: microphone active, maximum {duration}s");
        run(
            "/usr/bin/arecord",
            &[
                "-q", "-t", "raw", "-f", "S16_LE", "-r", "16000", "-c", "1", "-d", source,
            ],
            &[],
            PCM_LIMIT,
            duration + 5,
        )?
    } else {
        let mut raw = Vec::new();
        regular(Path::new(source), PCM_LIMIT as u64)
            .and_then(|f| f.take(PCM_LIMIT as u64 + 1).read_to_end(&mut raw))
            .map_err(|_| "Invalid PCM input")?;
        raw
    };
    if samples.is_empty() || samples.len() > PCM_LIMIT || !samples.len().is_multiple_of(2) {
        return Err("Expected 16 kHz mono s16le, up to 30s".into());
    }
    let segments = match vad {
        Some((path, weights)) => split(&samples, path, weights)?,
        None => vec![Segment {
            start: 0,
            end: samples.len() / 2,
        }],
    };
    let mut result = Vec::new();
    for s in segments {
        eprintln!("recognizing: local runner, microphone off");
        let raw = run(
            runner,
            &["--model", model, "--language", lang],
            &samples[s.start * 2..s.end * 2],
            16384,
            120,
        )?;
        let transcript = std::str::from_utf8(&raw)
            .map_err(|_| "Invalid transcript")?
            .trim_end_matches(['\r', '\n']);
        if transcript.trim().is_empty() || transcript.chars().any(char::is_control) {
            return Err("Empty or invalid transcript".into());
        }
        result.push(transcript.to_owned());
    }
    Ok(result.join(" "))
}

pub(super) fn selected() -> Result<(PathBuf, String), String> {
    if !crate::settings::Settings::load()
        .map_err(|_| "Invalid settings")?
        .voice_enabled
    {
        return Err("Voice disabled".into());
    }
    let dir = root()?;
    let mut id = String::new();
    regular(&dir.join("selected"), 96)
        .and_then(|f| f.take(97).read_to_string(&mut id))
        .map_err(|_| "No selected model")?;
    get(&dir, &id)
}
