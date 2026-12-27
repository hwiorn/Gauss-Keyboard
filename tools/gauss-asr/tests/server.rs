use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};

fn start(path: &Path, timeout: u64) -> Child {
    Command::new(env!("CARGO_BIN_EXE_gauss-asr"))
        .arg("--serve")
        .arg("--model")
        .arg(path)
        .arg("--idle-seconds")
        .arg(timeout.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
fn reject_idle_timeout_outside_user_limit() {
    for timeout in [0, 61] {
        let out = start(Path::new("/nonexistent-model"), timeout)
            .wait_with_output()
            .unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("expected 1..=60"));
        assert!(out.stdout.is_empty());
    }
}

fn fixtures() -> PathBuf {
    PathBuf::from(std::env::var_os("GAUSS_FIXTURES").unwrap())
}
fn ready(timeout: u64) -> Child {
    let mut child = start(&fixtures().join("cohere-nano-q8.safetensors"), timeout);
    let mut marker = [0; 4];
    child
        .stdout
        .as_mut()
        .unwrap()
        .read_exact(&mut marker)
        .unwrap();
    assert_eq!(&marker, b"GAS1");
    child
}
fn request(child: &mut Child, language: &str) -> String {
    let pcm = std::fs::read(fixtures().join(format!("{language}.pcm"))).unwrap();
    let stdin = child.stdin.as_mut().unwrap();
    stdin.write_all(&(pcm.len() as u32).to_le_bytes()).unwrap();
    stdin.write_all(language.as_bytes()).unwrap();
    stdin.write_all(&pcm).unwrap();
    let stdout = child.stdout.as_mut().unwrap();
    let mut len = [0; 4];
    stdout.read_exact(&mut len).unwrap();
    let mut bytes = vec![0; u32::from_le_bytes(len) as usize];
    stdout.read_exact(&mut bytes).unwrap();
    String::from_utf8(bytes).unwrap()
}
#[test]
#[ignore = "requires official Nano Q8 and sample clips"]
fn korean_then_english_one_resident_session() {
    let mut child = ready(60);
    assert!(request(&mut child, "ko").contains("콘서트"));
    assert!(request(&mut child, "en")
        .to_lowercase()
        .contains("students"));
    child.stdin.as_mut().unwrap().write_all(&[0; 4]).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty());
    assert!(out.stdout.is_empty());
}
#[test]
#[ignore = "requires official Nano Q8"]
fn close_or_idle_exits_without_additional_output() {
    let mut child = ready(1);
    child.stdin.as_mut().unwrap().write_all(&[4, 0, 0]).unwrap();
    for _ in 0..50 {
        if let Some(code) = child.try_wait().unwrap() {
            assert!(code.success());
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let process_exited = child.try_wait().unwrap().is_some();
    if !process_exited {
        child.kill().unwrap();
    }
    assert!(process_exited);
    let mut eof = ready(60);
    drop(eof.stdin.take());
    let out = eof.wait_with_output().unwrap();
    assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty());
}
#[test]
#[ignore = "requires official Nano Q8"]
fn invalid_request_aborts_without_stderr_content_leak() {
    for b in [
        1_120_002u32.to_le_bytes().to_vec(),
        b"\x02\0\0\0ZZsecret".to_vec(),
    ] {
        let mut child = ready(60);
        child.stdin.as_mut().unwrap().write_all(&b).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("secret"));
    }
}
#[test]
fn existing_pack_fails_before_reading_inputs() {
    let path = std::env::temp_dir().join(format!("gauss-server-{}", std::process::id()));
    std::fs::File::create_new(&path)
        .unwrap()
        .write_all(b"original")
        .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gauss-asr"))
        .args(["pack", "/invalid-model", "/invalid-tokenizer"])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"original");
    std::fs::remove_file(&path).unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("output already exists"));
}
