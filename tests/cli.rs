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

#[test]
fn help_lists_complete_entrypoints() {
    let result = headless(&["--help"]);
    assert!(result.status.success());
    let usage = String::from_utf8(result.stdout).unwrap();
    for flag in [
        "--keyboard",
        "--preview",
        "--settings",
        "--suggest",
        "--type",
        "--compose",
        "--diagnose",
    ] {
        assert!(usage.contains(flag));
    }
}

#[cfg(not(feature = "gui"))]
#[test]
fn headless_build_explains_missing_gui_feature() {
    let result = headless(&["--keyboard"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("--features gui"));
}

#[test]
fn type_text_via_session() {
    let result = headless(&["--type", "gksrmf"]);
    assert!(result.status.success());
    assert_eq!(result.stdout, "한글\n".as_bytes());
}

#[test]
fn show_candidates_and_swipe_results() {
    for args in [["--suggest", "keyb"], ["--swipe", "keyboard"]] {
        let result = headless(&args);
        assert!(result.status.success());
        let output = String::from_utf8(result.stdout).unwrap();
        assert!(output.lines().any(|word| word == "keyboard"));
    }
}

#[cfg(not(feature = "gui"))]
#[test]
fn headless_settings_never_exports_implicit_data() {
    let result = headless(&["--settings"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
}

#[test]
fn compose_layouts_and_reject_unknown() {
    for (layout, keys) in [
        ("cheonjiin", "881254355"),
        ("naratgul", "8*32104"),
        ("3-90", "mfskgw"),
    ] {
        assert_eq!(
            headless(&["--compose", layout, keys]).stdout,
            "한글\n".as_bytes()
        );
    }
    assert_eq!(
        headless(&["--compose", "invalid", "abc"]).status.code(),
        Some(2)
    );
}

#[test]
fn explicit_backup_and_pack_load_failure() {
    let backup = Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
        .arg("--export-settings")
        .env("XDG_CONFIG_HOME", "/tmp/gauss-nonexistent-test-config")
        .output()
        .unwrap();
    assert!(backup.status.success());
    assert!(serde_json::from_slice::<serde_json::Value>(&backup.stdout)
        .unwrap()
        .is_object());
    let result = headless(&["--pack", "/dev/null/xyz", "--suggest", "keyb"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
}

#[test]
fn type_respects_profile_and_redacts_invalid_settings() {
    let base = std::env::temp_dir().join(format!("gauss-cli-test-{}", std::process::id()));
    std::fs::create_dir(&base).unwrap();
    std::fs::create_dir(base.join("gauss")).unwrap();
    let path = base.join("gauss/settings.json");
    let typed = || {
        Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
            .args(["--type", "881254355"])
            .env("XDG_CONFIG_HOME", &base)
            .output()
            .unwrap()
    };
    std::fs::write(
        &path,
        r#"{"profiles":{"gauss-keyboard":{"layout":"cheonjiin"}}}"#,
    )
    .unwrap();
    let ok = typed();
    std::fs::write(&path, r#"{"private-key-do-not-log":true}"#).unwrap();
    let bad = typed();
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(base.join("gauss")).unwrap();
    std::fs::remove_dir(base).unwrap();
    assert_eq!(ok.stdout, "한글\n".as_bytes());
    assert_eq!(bad.status.code(), Some(1));
    assert!(bad.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&bad.stderr).contains("private-key-do-not-log"));
}
