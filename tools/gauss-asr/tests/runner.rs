use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn command() -> Command {
    Command::new(env!("CARGO_BIN_EXE_gauss-asr"))
}

fn recognize(model: &Path, lang: &str, input: &[u8]) -> Output {
    let mut child = command()
        .arg("--model")
        .arg(model)
        .arg("--language")
        .arg(lang)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let write = child.stdin.take().unwrap().write_all(input);
    let output = child.wait_with_output().unwrap();
    // An invalid request may be rejected before the sender finishes writing.
    if let Err(e) = write {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe);
        assert!(!output.status.success());
    }
    output
}

#[test]
fn invalid_audio_and_language_do_not_transcribe() {
    for (language, pcm, why) in [
        ("ko", vec![], "PCM"),
        ("en", vec![1, 2, 3], "PCM"),
        ("zz", vec![1, 2], "language"),
        ("ko", vec![1; 16000 * 2 * 35 + 2], "PCM"),
        ("ko", vec![10, 2, 10, 2], "model"),
    ] {
        let result = recognize(Path::new("/nonexistent-model"), language, &pcm);
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8_lossy(&result.stderr).contains(why));
    }
}

#[test]
fn unknown_arguments_do_not_leak_values() {
    let out = command()
        .args(["--private", "confidential"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!String::from_utf8_lossy(&out.stderr).contains("confidential"));
}

#[test]
fn packing_unknown_weights_does_not_overwrite_existing_file() {
    let path = std::env::temp_dir().join(format!("gauss-asr-{}", std::process::id()));
    std::fs::File::create_new(&path)
        .unwrap()
        .write_all(b"original")
        .unwrap();
    let out = command()
        .arg("pack")
        .arg(&path)
        .arg(&path)
        .arg(&path)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert_eq!(std::fs::read(&path).unwrap(), b"original");
    std::fs::remove_file(path).unwrap();
}

#[test]
#[ignore = "requires GAUSS_FIXTURES with the public Nano Q8 pack and official FLEURS PCM clips"]
fn real_english_and_korean_speech() {
    let dir = std::path::PathBuf::from(std::env::var_os("GAUSS_FIXTURES").unwrap());
    let model = dir.join("cohere-nano-q8.safetensors");
    for (lang, clip_words) in [
        ("ko", &["투어", "콘서트", "공연", "취소"][..]),
        ("en", &["blogs", "students", "analytical"][..]),
    ] {
        let audio = std::fs::read(dir.join(format!("{lang}.pcm"))).unwrap();
        let out = recognize(&model, lang, &audio);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let transcript = String::from_utf8(out.stdout).unwrap().to_lowercase();
        for word in clip_words {
            assert!(transcript.contains(word), "expected {word} in {transcript}");
        }
    }
}

#[test]
fn damaged_model_reports_validation_failure() {
    let mut path = std::env::temp_dir();
    path.push(format!("gauss-damaged-{}", std::process::id()));
    std::fs::File::create_new(&path)
        .unwrap()
        .write_all(&[0; 128])
        .unwrap();
    let out = recognize(&path, "ko", &[0, 1, 2, 3]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    std::fs::remove_file(&path).unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("Q8 integrity"));
}

#[test]
#[ignore = "requires GAUSS_FIXTURES with quantized Nano pack"]
fn silence_is_not_transcribed() {
    let dir = std::path::PathBuf::from(std::env::var_os("GAUSS_FIXTURES").unwrap());
    let out = recognize(
        &dir.join("cohere-nano-q8.safetensors"),
        "ko",
        &vec![0; 32000],
    );
    assert!(out.status.success());
    assert!(
        out.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}
