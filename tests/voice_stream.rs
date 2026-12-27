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
