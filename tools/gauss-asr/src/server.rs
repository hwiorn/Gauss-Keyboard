//! GAS1: readiness magic, then LE u32 byte length + ISO 639-1 code + 16 kHz
//! S16LE mono audio. Responses contain LE u32 length and UTF-8 text. There is
//! never more than one frame waiting while inference runs. Zero or EOF closes.
use crate::{decode_audio, load, model, MAX};
use anyhow::{bail, ensure, Context, Result};
use std::{
    io::{self, Read, Write},
    path::Path,
    sync::mpsc::{sync_channel, RecvTimeoutError},
    time::Duration,
};

struct Request {
    language: [u8; 2],
    pcm: Vec<u8>,
}

fn read_request(r: &mut impl Read) -> Result<Option<Request>> {
    let mut size = [0; 4];
    if r.read(&mut size[..1])? == 0 {
        return Ok(None);
    }
    r.read_exact(&mut size[1..]).context("truncated length")?;
    let bytes = u32::from_le_bytes(size) as usize;
    if bytes == 0 {
        return Ok(None);
    }
    ensure!(
        bytes <= MAX && bytes.is_multiple_of(2),
        "invalid PCM length"
    );
    let mut language = [0; 2];
    r.read_exact(&mut language).context("truncated language")?;
    ensure!(
        model::LANGUAGES
            .iter()
            .any(|lang| lang.as_bytes() == language),
        "unsupported language"
    );
    let mut pcm = vec![0; bytes];
    r.read_exact(&mut pcm).context("truncated PCM frame")?;
    Ok(Some(Request { language, pcm }))
}

pub fn requests<T: Send + 'static>(
    read: fn(&mut io::StdinLock<'_>) -> Result<Option<T>>,
) -> Result<std::sync::mpsc::Receiver<Result<Option<T>>>> {
    let (tx, rx) = sync_channel(0);
    // The worker never owns model data. If the peer stalls halfway through a
    // frame, recv_timeout lets the main process exit and release the weights.
    std::thread::Builder::new()
        .name("asr-frame-reader".into())
        .spawn(move || {
            let mut input = io::stdin().lock();
            loop {
                let frame = read(&mut input);
                let done = !matches!(frame, Ok(Some(_)));
                if tx.send(frame).is_err() || done {
                    break;
                }
            }
        })
        .context("cannot start PCM reader")?;
    Ok(rx)
}

fn process(path: &Path, timeout: Duration) -> Result<()> {
    let raw = load(path)?;
    let weights = model::Model::new(&raw)?;
    for lang in model::LANGUAGES {
        weights.prompt(lang)?;
    }
    let rx = requests(|input| read_request(input))?;
    let mut output = io::stdout().lock();
    output.write_all(b"GAS1")?;
    output.flush()?;
    loop {
        let frame = match rx.recv_timeout(timeout) {
            Ok(Ok(Some(request))) => request,
            Ok(Ok(None)) | Err(RecvTimeoutError::Timeout) => return Ok(()),
            Ok(Err(e)) => return Err(e),
            Err(RecvTimeoutError::Disconnected) => bail!("PCM reader stopped"),
        };
        let text = decode_audio(&weights, &frame.pcm, std::str::from_utf8(&frame.language)?)?;
        output.write_all(&u32::try_from(text.len())?.to_le_bytes())?;
        output.write_all(text.as_bytes())?;
        output.flush()?;
    }
}

pub fn run(path: &Path, idle: Option<&std::ffi::OsStr>) -> Result<()> {
    let value = idle.unwrap_or_else(|| std::ffi::OsStr::new("60"));
    let seconds = value
        .to_str()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|v| (1..=60).contains(v))
        .context("idle-seconds: expected 1..=60")?;
    while_connected(process(path, Duration::from_secs(seconds)))
}

pub fn while_connected(result: Result<()>) -> Result<()> {
    match result {
        Err(e)
            if e.downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) =>
        {
            Ok(())
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::read_request;
    #[test]
    fn boundaries_and_eof() {
        for bad in [
            &b"\x01"[..],
            b"\x03\0\0\0ko123",
            b"\x02\0\0\0xx12",
            b"\x02\0\0\0ko1",
            b"\xff\xff\xff\xff",
        ] {
            assert!(read_request(&mut &bad[..]).is_err());
        }
        for stop in [&b""[..], b"\0\0\0\0"] {
            assert!(read_request(&mut &stop[..]).unwrap().is_none());
        }
        for language in crate::model::LANGUAGES {
            let data = [&[2, 0, 0, 0], language.as_bytes(), &[11, 12]].concat();
            let r = read_request(&mut data.as_slice()).unwrap().unwrap();
            assert_eq!(r.language, language.as_bytes());
            assert_eq!(r.pcm, [11, 12]);
        }
    }
}
