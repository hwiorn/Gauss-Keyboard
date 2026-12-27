use std::{
    io::Write,
    process::{Command, Stdio},
};
const BIN: &str = env!("CARGO_BIN_EXE_gauss-vad");

#[test]
fn builtin_and_empty_audio_are_supported() {
    let result = Command::new(BIN)
        .args(["--model", "builtin"])
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(result.stdout.is_empty());
    assert!(result.stderr.is_empty());
}

#[test]
fn reject_unknown_args_and_invalid_model_without_echoing_input() {
    for args in [
        vec!["--record"],
        vec!["--model"],
        vec!["--model", "private.bin"],
        vec!["--model", "/no-such-dir/private.bin"],
    ] {
        let result = Command::new(BIN).args(args).output().unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&result.stderr).contains("private"));
    }
}

#[test]
fn reject_truncated_sample() {
    let mut child = Command::new(BIN)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&[0, 1, 2]).unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("PCM"));
}
