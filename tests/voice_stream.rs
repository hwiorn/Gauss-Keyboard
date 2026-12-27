#![cfg(target_os = "linux")]

use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    process::{Command, Output},
};
struct Sandbox(tempfile::TempDir);
impl Sandbox {
    fn new() -> Self {
        let s = Self(tempfile::tempdir().unwrap());
        fs::write(s.0.path().join("input"), [0, 0, 2, 0, 255, 127, 0, 128]).unwrap();
        fs::write(s.0.path().join("model"), b"payload").unwrap();
        assert!(s.run(&["install", "demo", "ko", "model"]).status.success());
        assert!(s.run(&["select", "demo"]).status.success());
        s
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
            .current_dir(self.0.path())
            .env("XDG_DATA_HOME", self.0.path())
            .env("XDG_CONFIG_HOME", self.0.path().join("config"))
            .env("PRIVATE_TEST", "secret")
            .arg("--voice")
            .args(args)
            .output()
            .unwrap()
    }

    fn runner(&self, program: &str) -> String {
        let path = self.0.path().join("runner");
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{program}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path.to_str().unwrap().to_owned()
    }
}

#[test]
fn stream_frames_pcm_then_flushes_partial_and_final_exactly_once() {
    let s = Sandbox::new();
    let r = s.runner(
        r#"
test "$1" = "--stream"
test "$2" = "--model" && test "$(cat "$3")" = payload
test "$4" = "--language" && test "$5" = ko
test -z "${PRIVATE_TEST:-}"
echo '{"kind":"ready"}'
test "$(od -An -v -tx1 | tr -d ' \n')" = "0800000000000200ff7f008000000000"
echo '{"kind":"partial","samples":2,"utterance":0,"delta":"가","preview":"나"}'
echo '{"kind":"final","samples":4,"utterance":0,"delta":"다","preview":""}'
"#,
    );
    let out = s.run(&["stream", "ko", "input", &r]);
    assert!(out.status.success(), "{:?}", out.stderr);
    let lines: Vec<serde_json::Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["kind"], "ready");
    assert_eq!(lines[1]["preview"], "나");
    assert_eq!(lines[1]["delta"], "가");
    assert_eq!(lines[2]["delta"], "다");
}

#[test]
fn stream_rejects_invalid_transport_and_control_characters() {
    let s = Sandbox::new();
    let final_line = r#"{"kind":"final","samples":4,"utterance":0,"delta":"ok","preview":""}"#;
    for invalid in [
        "secret",
        r#"{"kind":"ready"}"#,
        r#"{"kind":"partial","samples":2,"utterance":0,"delta":"abc","preview":"unconfirmed"}"#,
        r#"{"kind":"final","samples":4,"utterance":0,"delta":"secret\n","preview":""}"#,
        r#"{"kind":"final","samples":5,"utterance":0,"delta":"secret","preview":""}"#,
        r#"{"kind":"final","samples":4,"utterance":2,"delta":"secret","preview":""}"#,
        &format!("{final_line}\n{final_line}"),
    ] {
        let exe = s.runner(&format!(
            "echo '{{\"kind\":\"ready\"}}'\ncat >/dev/null\nprintf '%s\\n' '{invalid}'"
        ));
        let out = s.run(&["stream", "ko", "input", &exe]);
        assert!(!out.status.success(), "{invalid}");
        assert!(!String::from_utf8_lossy(&out.stderr).contains("secret"));
        assert!(!String::from_utf8_lossy(&out.stdout).contains("secret"));
    }
}

#[test]
fn stream_enforces_session_file_and_language_before_runner_launch() {
    let s = Sandbox::new();
    let r = s.runner("touch invoked; exit 3");
    symlink("input", s.0.path().join("symlink")).unwrap();
    fs::write(s.0.path().join("bad"), [0, 1, 0]).unwrap();
    for (lang, file, runner) in [
        ("ko", "bad", r.as_str()),
        ("ko", "symlink", &r),
        ("en", "input", &r),
        ("ko", "input", "./runner"),
    ] {
        assert!(!s.run(&["stream", lang, file, runner]).status.success());
    }
    fs::create_dir_all(s.0.path().join("config/gauss")).unwrap();
    fs::write(
        s.0.path().join("config/gauss/settings.json"),
        br#"{"voice_enabled":false}"#,
    )
    .unwrap();
    assert!(!s.run(&["stream", "ko", "input", &r]).status.success());
    assert!(!s.0.path().join("invoked").exists());
}

#[test]
fn cancelled_observer_stops_runner_even_with_a_blocked_writer() {
    // Isolate model/settings environment from the other tests in this binary.
    const TEST_RUNNER: &str = "GAUSS_TEST_STREAM_CANCEL_RUNNER";
    if let Ok(runner) = std::env::var(TEST_RUNNER) {
        use gauss_keyboard::voice::stream::{recognize, Update};
        let mut seen = 0;
        let start = std::time::Instant::now();
        let result = recognize("ko", &vec![0; 960_000], &runner, |event| {
            seen += 1;
            if matches!(event, Update::Ready {}) {
                Ok(())
            } else {
                Err("focus changed".into())
            }
        });
        assert_eq!(result.unwrap_err(), "focus changed");
        assert_eq!(seen, 2);
        assert!(start.elapsed().as_secs() < 3);
        return;
    }
    let s = Sandbox::new();
    let r = s.runner(
        r#"echo '{"kind":"ready"}'
echo '{"kind":"partial","samples":2,"utterance":0,"delta":"가","preview":"나"}'
exec sleep 5"#,
    );
    let test = std::env::current_exe().unwrap();
    let status = Command::new(test)
        .arg("--exact")
        .arg("cancelled_observer_stops_runner_even_with_a_blocked_writer")
        .env("XDG_DATA_HOME", s.0.path())
        .env("XDG_CONFIG_HOME", s.0.path().join("config"))
        .env(TEST_RUNNER, r)
        .status()
        .unwrap();
    assert!(status.success());
}

use gauss_keyboard::voice::stream::{with_vad, Session, Update};
use std::{
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};

#[test]
fn live_events_before_eof_and_repeated_warm_sessions() {
    let s = Sandbox::new();
    let model = s.0.path().join("model");
    let r = s.runner(r#"echo '{"kind":"ready"}'
for i in 0 1; do
 test "$(dd bs=8 count=1 iflag=fullblock status=none | od -An -v -tx1 | tr -d ' \n')" = 0400000001020304
 echo "{\"kind\":\"partial\",\"samples\":$((i*2+2)),\"utterance\":$i,\"delta\":\"ok\",\"preview\":\"pending\"}"
 test "$(dd bs=4 count=1 iflag=fullblock status=none | od -An -v -tx1 | tr -d ' \n')" = 00000000
 echo "{\"kind\":\"final\",\"samples\":$((i*2+2)),\"utterance\":$i,\"delta\":\"!\",\"preview\":\"\"}"
done
exec cat >/dev/null"#);
    let mut live = Session::open(Path::new(&r), &model, "ko").unwrap();
    for _ in 0..2 {
        assert!(live.matches(Path::new(&r), &model, "ko"));
        assert!(!live.matches(Path::new(&r), &model, "en"));
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(vec![1, 2, 3, 4])).unwrap();
        let mut held = Some(tx);
        let mut ready = 0;
        let mut text = String::new();
        let start = Instant::now();
        live.listen(
            rx,
            || start.elapsed() > Duration::from_secs(3),
            |ev| {
                match ev {
                    Update::Ready {} => ready += 1,
                    Update::Partial { delta, preview, .. } => {
                        text += &delta;
                        assert_eq!(preview, "pending");
                        drop(held.take());
                    }
                    Update::Final { delta, .. } => text += &delta,
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(ready, 1);
        assert_eq!(text, "ok!");
    }
    fs::rename(&model, s.0.path().join("old")).unwrap();
    fs::write(&model, b"payload").unwrap();
    assert!(!live.matches(Path::new(&r), &model, "ko"));
}

#[test]
fn live_capture_cancels_during_load_and_rejects_malformed_input() {
    let s = Sandbox::new();
    let model = s.0.path().join("model");
    for data in [vec![], vec![1], vec![0; 960_002]] {
        let r = s.runner("echo '{\"kind\":\"ready\"}'\nexec cat >/dev/null");
        let mut live = Session::open(Path::new(&r), &model, "ko").unwrap();
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(data)).unwrap();
        drop(tx);
        let start = Instant::now();
        assert!(live
            .listen(rx, || start.elapsed() > Duration::from_secs(2), |_| Ok(()))
            .is_err());
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(!live.matches(Path::new(&r), &model, "ko"));
    }
    let r = s.runner("exec sleep 5");
    let mut live = Session::open(Path::new(&r), &model, "ko").unwrap();
    let (_tx, rx) = mpsc::channel();
    let start = Instant::now();
    assert!(live
        .listen(
            rx,
            || start.elapsed() > Duration::from_millis(70),
            |_| panic!("must not publish")
        )
        .is_err());
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn live_vad_forwards_only_authorized_ranges_before_eof() {
    let s = Sandbox::new();
    let r = s.runner(
        r#"test "$1" = --model && test "$2" = builtin
dd bs=8 count=1 iflag=fullblock status=none >/dev/null
echo '{"start":1,"end":2,"final":false}'
echo '{"start":2,"end":3,"final":true}'
cat >/dev/null
exit 0"#,
    );
    let (tx, rx) = mpsc::channel();
    let (out, result) = mpsc::sync_channel(4);
    let join = std::thread::spawn(move || with_vad(Path::new(&r), rx, || false, out));
    tx.send(Ok(vec![1, 2, 3, 4, 5, 6, 7, 8])).unwrap();
    for chunk in [vec![3, 4], vec![5, 6], vec![]] {
        assert_eq!(
            result
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .unwrap(),
            chunk
        );
    }
    drop(tx);
    join.join().unwrap().unwrap();
}

#[test]
fn live_vad_fails_closed_on_overrun_overlap_gap_or_unfinished_speech() {
    let s = Sandbox::new();
    let first = r#"{"start":0,"end":2,"final":false}"#;
    for (windows, accepted) in [
        (r#"{"start":0,"end":5,"final":true}"#.into(), false),
        (r#"{"start":0,"end":0,"final":true}"#.into(), false),
        (
            format!("{first}\n{{\"start\":1,\"end\":3,\"final\":true}}"),
            true,
        ),
        (
            format!("{first}\n{{\"start\":3,\"end\":4,\"final\":true}}"),
            true,
        ),
        (first.to_owned(), true),
    ] {
        let r = s.runner(&format!("cat >/dev/null\nprintf '%s\\n' '{windows}'"));
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(vec![1, 2, 3, 4, 5, 6, 7, 8])).unwrap();
        drop(tx);
        let (out, result) = mpsc::sync_channel(6);
        assert!(with_vad(Path::new(&r), rx, || false, out).is_err());
        if accepted {
            assert_eq!(result.recv().unwrap().unwrap(), vec![1, 2, 3, 4]);
        }
        assert!(result.recv().unwrap().is_err());
        assert!(result.recv().is_err());
    }
}
