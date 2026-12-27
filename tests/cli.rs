use std::process::{Command, Output};

fn headless(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
        .args(args)
        .env_remove("WAYLAND_SOCKET")
        .env("WAYLAND_DISPLAY", "/dev/null/gauss-test")
        .output()
        .expect("run gauss-keyboard")
}

#[test]
fn version_without_compositor() {
    let result = headless(&["--version"]);
    assert!(result.status.success());
    assert_eq!(
        result.stdout,
        concat!("gauss-keyboard ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
    );
}

#[test]
fn compose_without_compositor() {
    for (keys, text) in [
        ("gksrmf", "한글\n"),
        ("dkssud 42!", "안녕 42!\n"),
        ("rkRk", "가까\n"),
    ] {
        let result = headless(&["--compose", keys]);
        assert!(result.status.success());
        assert_eq!(result.stdout, text.as_bytes());
        assert!(result.stderr.is_empty());
    }
}

#[test]
fn usage_errors_do_not_echo_input() {
    for args in [
        &[][..],
        &["--typo"],
        &["--compose"],
        &["--compose", ""],
        &["--compose", "민감"],
        &["--compose", "a\nb"],
        &["--diagnose", "extra"],
    ] {
        let result = headless(args);
        assert_eq!(result.status.code(), Some(2));
        assert!(result.stdout.is_empty());
        let error = String::from_utf8(result.stderr).unwrap();
        assert!(error.contains("Usage:"));
        assert!(!error.contains("민감"));
    }
}

#[test]
fn missing_display_is_not_success() {
    let result = headless(&["--diagnose"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    assert!(!result.stderr.is_empty());
    assert!(!String::from_utf8_lossy(&result.stderr).contains("panicked"));
}
