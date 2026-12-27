use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    time::Instant,
};

#[test]
fn stream_rejects_invalid_language_before_opening_model() {
    let result = Command::new(env!("CARGO_BIN_EXE_gauss-asr"))
        .args(["--stream", "--model", "/missing", "--language", "untrusted"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    let message = String::from_utf8_lossy(&result.stderr);
    assert!(message.contains("unsupported language"));
    assert!(!message.contains("untrusted"));
    assert!(result.stdout.is_empty());
}

#[test]
#[ignore = "requires public Nano Q8 pack and official FLEURS PCM clips"]
fn repeated_decode_never_publishes_preview_as_a_new_prefix() {
    let dir = std::path::PathBuf::from(std::env::var_os("GAUSS_FIXTURES").unwrap());
    for (lang, keywords) in [
        ("ko", &[("투어", 1), ("콘서트", 1), ("취소", 1)][..]),
        (
            "en",
            &[("blogs", 1), ("students", 2), ("analytical", 1)][..],
        ),
    ] {
        let audio = std::fs::read(dir.join(format!("{lang}.pcm"))).unwrap();
        let expected_samples = (audio.len() / 2) as u64;
        let mut child = Command::new(env!("CARGO_BIN_EXE_gauss-asr"))
            .args(["--stream", "--model"])
            .arg(dir.join("cohere-nano-q8.safetensors"))
            .args(["--language", lang])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut sink = child.stdin.take().unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap()).lines();
        let ready: Value = serde_json::from_str(&reader.next().unwrap().unwrap()).unwrap();
        assert_eq!(ready["kind"], "ready");
        let start = Instant::now();
        let sender = std::thread::spawn(move || {
            for block in audio.chunks(6400) {
                sink.write_all(&(block.len() as u32).to_le_bytes()).unwrap();
                sink.write_all(block).unwrap();
            }
            if lang == "ko" {
                sink.write_all(&[0; 4]).unwrap();
            }
        });
        let mut samples = 0;
        let mut transcript = String::new();
        let mut first_event = None;
        let mut stable_at = None;
        let mut ended = 0;
        for line in reader {
            let event: Value = serde_json::from_str(&line.unwrap()).unwrap();
            let current = event["samples"].as_u64().unwrap();
            assert!(current >= samples);
            assert_eq!(event["utterance"].as_u64().unwrap(), ended);
            samples = current;
            let delta = event["delta"].as_str().unwrap();
            let preview = event["preview"].as_str().unwrap();
            match event["kind"].as_str().unwrap() {
                "partial" => {
                    if !preview.is_empty() {
                        first_event.get_or_insert(start.elapsed());
                    }
                    if !delta.is_empty() {
                        stable_at.get_or_insert(start.elapsed());
                    }
                }
                "final" => {
                    ended += 1;
                    assert!(preview.is_empty());
                }
                kind => panic!("unexpected record: {kind}"),
            }
            assert!(!delta.contains('�'));
            transcript.push_str(delta);
        }
        sender.join().unwrap();
        assert_eq!(samples, expected_samples);
        assert!(child.wait().unwrap().success());
        eprintln!(
            "{lang}: first={first_event:?} stable={stable_at:?} total={:?} finals={ended}",
            start.elapsed()
        );
        assert!(first_event.is_some() && stable_at.is_some() && ended >= 1);
        for &(word, count) in keywords {
            assert_eq!(
                transcript.to_lowercase().matches(word).count(),
                count,
                "unexpected occurrence count of {word}"
            );
        }
    }
}

#[test]
#[ignore = "requires public Nano Q8 pack"]
fn dropped_reader_is_a_clean_shutdown() {
    let dir = std::path::PathBuf::from(std::env::var_os("GAUSS_FIXTURES").unwrap());
    let mut child = Command::new(env!("CARGO_BIN_EXE_gauss-asr"))
        .args(["--stream", "--model"])
        .arg(dir.join("cohere-nano-q8.safetensors"))
        .args(["--language", "ko"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty());
}
