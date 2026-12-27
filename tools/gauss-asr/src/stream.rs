//! Local agreement over growing windows, not native model streaming.
//! Stdin: little-endian byte length + 16 kHz mono PCM16; zero marks an
//! external VAD boundary; EOF flushes the last utterance. For each JSON line
//! append only delta and replace (never append) the transient preview.
use crate::{load, model, network, server, MAX};
use anyhow::{bail, ensure, Context, Result};
use serde_json::json;
use std::{
    io::{self, Read, Write},
    path::Path,
    sync::mpsc::RecvTimeoutError,
    time::Duration,
};

const RATE: usize = 16_000;
const QUIET: usize = RATE * 5 / 4;
// Geometric spacing bounds cumulative compute despite the growing context.
const AT: [usize; 5] = [
    RATE * 7 / 5,
    RATE * 3,
    RATE * 32 / 5,
    RATE * 68 / 5,
    RATE * 144 / 5,
];

#[derive(Default)]
struct Agreement {
    last: Vec<usize>,
    fixed_len: usize,
    inserted: String,
}
impl Agreement {
    fn fixed(&self) -> &[usize] {
        &self.last[..self.fixed_len]
    }
    fn publish(
        &mut self,
        ids: Vec<usize>,
        done: bool,
        render: impl Fn(&[usize]) -> Result<String>,
    ) -> Result<(String, String)> {
        ensure!(
            ids.starts_with(self.fixed()),
            "decoder changed confirmed tokens"
        );
        let common = self
            .last
            .iter()
            .zip(&ids)
            .take_while(|(a, b)| a == b)
            .count();
        let mut stable = if done {
            ids.len()
        } else {
            common
                .min(ids.len().min(self.last.len()).saturating_sub(2))
                .max(self.fixed_len)
        };
        let full = render(&ids)?;
        ensure!(!done || !full.contains('�'), "incomplete final character");
        // Byte fallback can split a Unicode character over token boundaries.
        let next = loop {
            if stable == self.fixed_len {
                break self.inserted.clone();
            }
            let part = render(&ids[..stable])?;
            if done || (!part.contains('�') && full.starts_with(&part)) {
                break part;
            }
            stable -= 1;
        };
        let delta = next
            .strip_prefix(&self.inserted)
            .context("changed confirmed text")?
            .to_owned();
        let preview = full
            .strip_prefix(&next)
            .context("invalid provisional text")?
            .to_owned();
        self.inserted = next;
        self.fixed_len = stable;
        self.last = ids;
        Ok((delta, preview))
    }
}

#[derive(Default)]
struct Window {
    samples: Vec<f32>,
    quiet: usize,
    voiced: usize,
    decoded: usize,
    agreement: Agreement,
}
impl Window {
    fn recognize(
        &mut self,
        infer: impl FnOnce(&[f32], &[usize]) -> Result<Vec<usize>>,
    ) -> Result<Vec<usize>> {
        if !self.has_speech() {
            return Ok(Vec::new());
        }
        // A VAD boundary or EOF can land on the most recent checkpoint.
        if self.decoded == self.samples.len() {
            return Ok(self.agreement.last.clone());
        }
        let ids = infer(&self.samples, self.agreement.fixed())?;
        self.decoded = self.samples.len();
        Ok(ids)
    }
    fn has_speech(&self) -> bool {
        self.voiced >= RATE / 50
    }
    fn push(&mut self, sample: i16) -> bool {
        // Keep 200ms of leading quiet, not an entire window of dead air.
        if self.voiced == 0 && sample.unsigned_abs() <= 16 && self.samples.len() >= RATE / 5 {
            return false;
        }
        self.samples.push(sample as f32 / 32768.);
        if sample.unsigned_abs() <= 16 {
            self.quiet += 1
        } else {
            self.quiet = 0;
            self.voiced += 1;
        }
        self.samples.len() >= MAX / 2 || (self.voiced >= RATE / 10 && self.quiet >= QUIET)
    }
}

fn read_frame(input: &mut impl Read) -> Result<Option<Vec<u8>>> {
    let mut header = [0; 4];
    if input.read(&mut header[..1])? == 0 {
        return Ok(None);
    }
    input
        .read_exact(&mut header[1..])
        .context("truncated frame header")?;
    let size = u32::from_le_bytes(header) as usize;
    ensure!(
        size <= MAX && size.is_multiple_of(2),
        "invalid PCM frame length"
    );
    let mut data = vec![0; size];
    input.read_exact(&mut data).context("truncated PCM frame")?;
    Ok(Some(data))
}

#[derive(Default)]
struct Stream {
    window: Window,
    utterance: u64,
    samples: u64,
}

impl Stream {
    fn emit(
        &mut self,
        m: &model::Model<'_>,
        lang: &str,
        out: &mut impl Write,
        finalize: bool,
    ) -> Result<()> {
        if self.window.samples.is_empty() {
            return Ok(());
        }
        let ids = self
            .window
            .recognize(|pcm, confirmed| network::infer_tokens(m, pcm, lang, confirmed))?;
        let (delta, preview) = self
            .window
            .agreement
            .publish(ids, finalize, |ids| m.decode(ids))?;
        let message = json!({
            "kind": if finalize { "final" } else { "partial" },
            "delta": delta,
            "preview": preview,
            "samples": self.samples,
            "utterance": self.utterance
        });
        writeln!(out, "{message}")?;
        out.flush()?;
        if finalize {
            self.utterance += 1;
            self.window = Window::default();
        }
        Ok(())
    }

    fn process(
        &mut self,
        m: &model::Model<'_>,
        lang: &str,
        out: &mut impl Write,
        frame: &[u8],
    ) -> Result<()> {
        if frame.is_empty() {
            return self.emit(m, lang, out, true);
        }
        for sample in frame.as_chunks::<2>().0 {
            self.samples += 1;
            let boundary = self.window.push(i16::from_le_bytes(*sample));
            if boundary || AT.contains(&self.window.samples.len()) {
                self.emit(m, lang, out, boundary)?;
            }
        }
        Ok(())
    }
}

pub fn run(path: &Path, lang: &str) -> Result<()> {
    server::while_connected(process(path, lang))
}

fn process(path: &Path, lang: &str) -> Result<()> {
    ensure!(model::LANGUAGES.contains(&lang), "unsupported language");
    let raw = load(path)?;
    let m = model::Model::new(&raw)?;
    m.prompt(lang)?;
    let rx = server::requests(|r| read_frame(r))?;
    let mut output = io::stdout().lock();
    writeln!(output, "{}", json!({"kind":"ready"}))?;
    output.flush()?;
    let mut stream = Stream::default();
    loop {
        match rx.recv_timeout(Duration::from_secs(60)) {
            Ok(Ok(Some(frame))) => stream.process(&m, lang, &mut output, &frame)?,
            Ok(Ok(None)) | Err(RecvTimeoutError::Timeout) => {
                return stream.emit(&m, lang, &mut output, true)
            }
            Ok(Err(error)) => return Err(error),
            Err(RecvTimeoutError::Disconnected) => bail!("PCM reader stopped"),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hold_back_last_two_tokens_and_reject_rewrites() {
        let mut a = Agreement::default();
        let render = |ids: &[usize]| {
            Ok(ids
                .iter()
                .map(|&i| char::from_u32(i as u32).unwrap())
                .collect::<String>())
        };
        let first = a.publish(vec![65, 66, 67, 68], false, render).unwrap();
        assert_eq!(first, ("".into(), "ABCD".into()));
        let next = a.publish(vec![65, 66, 67, 69, 70], false, render).unwrap();
        assert_eq!(next, ("AB".into(), "CEF".into()));
        assert_eq!(a.fixed(), &[65, 66]);
        assert!(a.publish(vec![70, 65], false, render).is_err());
        let done = a
            .publish(vec![65, 66, 67, 71, 72, 73], true, render)
            .unwrap();
        assert_eq!(done, ("CGHI".into(), "".into()));
    }
    #[test]
    fn flush_keeps_repeated_words_without_duplicate_overlap() {
        let mut a = Agreement::default();
        let render = |ids: &[usize]| Ok("말 ".repeat(ids.len()).trim_end().to_owned());
        let x = a.publish(vec![1; 4], false, render).unwrap();
        let y = a.publish(vec![1; 6], false, render).unwrap();
        let z = a.publish(vec![1; 6], true, render).unwrap();
        assert_eq!(x.0 + &y.0 + &z.0, "말 말 말 말 말 말");
    }
    #[test]
    fn externally_delimited_frames_are_bounded() {
        for bad in [
            &b"\x03"[..],
            b"\x02\0\0\0x",
            b"\x03\0\0\0xyz",
            b"\xff\xff\xff\x7f",
        ] {
            assert!(read_frame(&mut &bad[..]).is_err());
        }
        assert_eq!(read_frame(&mut &b"\0\0\0\0"[..]).unwrap(), Some(vec![]));
        assert_eq!(read_frame(&mut &b""[..]).unwrap(), None);
    }
    #[test]
    fn quiet_lead_in_does_not_use_up_decode_checkpoints() {
        let mut w = Window::default();
        for _ in 0..RATE * 3 {
            assert!(!w.push(0));
        }
        assert!(w.samples.len() <= RATE / 5);
        for _ in 0..140 {
            assert!(!w.push(27));
        }
        assert!(!w.has_speech());
        for _ in 0..RATE / 10 {
            assert!(!w.push(27));
        }
        assert!(w.has_speech());
    }
    #[test]
    fn a_partial_followed_immediately_by_a_flush_needs_no_second_decode() {
        let mut w = Window::default();
        for _ in 0..RATE {
            w.push(999);
        }
        assert_eq!(w.recognize(|_, _| Ok(vec![1, 2, 3])).unwrap(), &[1, 2, 3]);
        w.agreement.last = vec![1, 2, 3];
        assert_eq!(
            w.recognize(|_, _| panic!("redundant decode")).unwrap(),
            &[1, 2, 3]
        );
        w.push(900);
        assert_eq!(w.recognize(|_, _| Ok(vec![3, 2, 1])).unwrap(), &[3, 2, 1]);
    }

    #[test]
    fn split_utf8_bytes_cannot_enter_the_committed_text() {
        let mut a = Agreement::default();
        let render = |ids: &[usize]| {
            Ok(
                String::from_utf8_lossy(&ids.iter().map(|v| *v as u8).collect::<Vec<_>>())
                    .into_owned(),
            )
        };
        let ids = "문장"
            .as_bytes()
            .iter()
            .copied()
            .map(usize::from)
            .collect::<Vec<_>>();
        a.publish(ids.clone(), false, render).unwrap();
        assert_eq!(
            a.publish(ids.clone(), false, render).unwrap(),
            ("문".into(), "장".into())
        );
        assert!(a.publish(ids[..4].to_vec(), true, render).is_err());
        assert_eq!(
            a.publish(ids, true, render).unwrap(),
            ("장".into(), String::new())
        );
    }

    #[test]
    fn segmentation_respects_thresholds_and_context() {
        let mut w = Window::default();
        for _ in 0..QUIET * 2 {
            assert!(!w.push(0));
        }
        for _ in 0..4000 {
            assert!(!w.push(i16::MAX));
        }
        for _ in 0..QUIET - 1 {
            assert!(!w.push(0));
        }
        assert!(w.push(0));
        let mut w = Window::default();
        for _ in 0..MAX / 2 - 1 {
            assert!(!w.push(100));
        }
        assert!(w.push(100));
    }
}
