use std::process::{Command, Output};

fn headless(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
        .args(args)
        .env_remove("WAYLAND_SOCKET")
        .env(
            "XDG_CONFIG_HOME",
            format!("/tmp/gauss-headless-{}", std::process::id()),
        )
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
    assert!(usage.lines().any(|line| line
        == if cfg!(feature = "gui") {
            "gui: enabled"
        } else {
            "gui: disabled"
        }));
    for flag in [
        "--keyboard",
        "--keyboard-x11",
        "--preview",
        "--settings",
        "--suggest",
        "--type",
        "--compose",
        "--diagnose",
        "--voice stream",
    ] {
        assert!(usage.contains(flag));
    }
}

#[cfg(not(feature = "gui"))]
#[test]
fn headless_build_explains_missing_gui_feature() {
    for flag in ["--keyboard", "--keyboard-x11"] {
        let result = headless(&[flag]);
        assert_eq!(result.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&result.stderr).contains("--features gui"));
    }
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

#[test]
fn explicit_profile_scopes_layout_dictionary_and_pack() {
    let base = std::env::temp_dir().join(format!("gauss-cli-profile-{}", std::process::id()));
    std::fs::create_dir(&base).unwrap();
    std::fs::create_dir(base.join("gauss")).unwrap();
    let path = base.join("gauss/settings.json");
    let pack = base.join("french.json");
    std::fs::write(&path,r#"{"profiles":{"notes":{"layout":"naratgul","dictionary":["projectneedle"]},"work":{"dictionary":["projectprivate"]}}}"#).unwrap();
    std::fs::write(&pack, r#"{"language":"fr","words":{"bonjour":90}}"#).unwrap();
    let query = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
            .args(args)
            .env("XDG_CONFIG_HOME", &base)
            .output()
            .unwrap()
    };
    let word = query(&["--profile", "notes", "--suggest", "project"]);
    let text = query(&["--profile", "notes", "--type", "8*32104"]);
    let fr = query(&[
        "--profile",
        "notes",
        "--pack",
        pack.to_str().unwrap(),
        "--suggest",
        "bonj",
    ]);
    let bad = query(&["--profile", "private-identifier", "--type", "secret"]);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(pack).unwrap();
    std::fs::remove_dir(base.join("gauss")).unwrap();
    std::fs::remove_dir(base).unwrap();
    let words = String::from_utf8(word.stdout).unwrap();
    assert!(words.contains("projectneedle"));
    assert!(!words.contains("projectprivate"));
    assert_eq!(text.stdout, "한글\n".as_bytes());
    assert!(String::from_utf8_lossy(&fr.stdout).contains("bonjour"));
    assert!(!bad.status.success() && bad.stdout.is_empty());
    let message = String::from_utf8(bad.stderr).unwrap();
    assert!(!message.contains("private-identifier") && !message.contains("secret"));
}

#[test]
fn voice_status_without_model_never_captures_audio() {
    let base = std::env::temp_dir().join(format!("gauss-cli-voice-{}", std::process::id()));
    std::fs::create_dir(&base).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
        .args(["--voice", "status"])
        .env("XDG_CONFIG_HOME", &base)
        .env("XDG_DATA_HOME", &base)
        .output()
        .unwrap();
    std::fs::remove_dir_all(base).unwrap();
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).contains("needs-model"));
}

#[cfg(feature = "gui")]
#[test]
fn gui_without_display_exits_cleanly() {
    for mode in ["--keyboard", "--keyboard-x11", "--settings", "--preview"] {
        let result = Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
            .arg(mode)
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("WAYLAND_SOCKET")
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&result.stderr).contains("panicked"));
    }
}

#[test]
fn coding_profile_keeps_identifiers_literal() {
    let result = headless(&["--profile", "terminal", "--type", "let keyName = 7;"]);
    assert_eq!(result.stdout, b"let keyName = 7;\n");
}

#[test]
fn corrupt_model_import_fails_without_exposing_path() {
    let d = tempfile::tempdir().unwrap();
    let input = d.path().join("private-path");
    std::fs::create_dir(&input).unwrap();
    std::fs::write(input.join("model.safetensors"), b"bad").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
        .args(["--voice", "import-nano"])
        .arg(input)
        .env("XDG_DATA_HOME", d.path())
        .output()
        .unwrap();
    assert!(!result.status.success());
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("verification"));
    assert!(error.contains("install: 0%"));
    assert!(!error.contains("100%"));
    assert!(!error.contains("private-path"));
}

#[test]
fn layout_and_language_exports() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("pack.json");
    std::fs::write(&input, r#"{"id":"demo","sequences":[{"keys":"k","output":"ᄀ"},{"keys":"a","output":"ᅡ"}],"chords":[{"keys":"ka","output":"가"}]}"#).unwrap();
    for mode in ["--compose-pack", "--chord-pack"] {
        assert_eq!(
            headless(&[mode, input.to_str().unwrap(), "ka"]).stdout,
            "가\n".as_bytes()
        );
    }
    assert!(headless(&["--export-pack", "fr"]).status.success());
    assert!(!headless(&["--export-pack", "bad/name"]).status.success());
}

#[test]
fn cancelled_install_does_not_access_missing_source() {
    let cancelled = std::sync::atomic::AtomicBool::new(true);
    let error =
        gauss_keyboard::model::install(Some(std::path::Path::new("/dev/null/missing")), &cancelled)
            .unwrap_err();
    assert!(error.contains("cancel"));
}

#[test]
fn disabled_voice_denies_activation_before_accessing_private_inputs() {
    let base = tempfile::tempdir().unwrap();
    let dir = base.path();
    let config = dir.join("config/gauss");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("settings.json"), r#"{"voice_enabled":false}"#).unwrap();
    // Even a regression must never reach curl in these tests.
    std::fs::write(dir.join("unusable"), b"not a directory").unwrap();
    std::fs::write(dir.join("sample"), b"offline model").unwrap();
    let invoke = |args: &[&str], home: &str| {
        Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
            .current_dir(dir)
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .env("XDG_DATA_HOME", dir.join(home))
            .args(args)
            .output()
            .unwrap()
    };
    for args in [
        &["download"][..],
        &["import-nano", "private-source"],
        &["install", "provider", "ko", "sample"],
        &["select", "provider"],
        &["stream", "ko", "private-clip", "/missing-runner"],
        &["pcm", "ko", "private-clip", "/missing-runner"],
        &["record", "ko", "1", "/missing-runner"],
    ] {
        let home = if args[0] == "download" {
            "unusable"
        } else {
            "data"
        };
        let result = invoke(&[&["--voice"][..], args].concat(), home);
        assert_eq!(result.status.code(), Some(1), "{}", args[0]);
        assert!(result.stdout.is_empty());
        assert_eq!(
            String::from_utf8_lossy(&result.stderr),
            "Voice disabled\n",
            "{}",
            args[0]
        );
        assert!(!dir.join("data").exists());
    }
    let status = invoke(&["--voice", "status"], "unusable");
    assert!(status.status.success() && status.stderr.is_empty());
    assert_eq!(status.stdout, b"disabled\n");
    assert!(invoke(&["--version"], "unusable").status.success());
}

#[test]
fn invalid_settings_do_not_start_model_installation_or_streaming() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("gauss")).unwrap();
    std::fs::write(d.path().join("gauss/settings.json"), b"{").unwrap();
    for args in [
        &["import-nano", "private-source"][..],
        &["stream", "ko", "private-clip", "/missing-runner"],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
            .env("XDG_CONFIG_HOME", d.path())
            .env("XDG_DATA_HOME", d.path().join("data"))
            .arg("--voice")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            error.contains("settings") && !error.contains("private") && !error.contains("install:")
        );
        assert!(!d.path().join("data").exists());
    }
}
