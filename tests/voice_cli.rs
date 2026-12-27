#![cfg(target_os = "linux")]
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::PathBuf,
    process::{Command, Output},
};
struct Fixture(PathBuf);
impl Fixture {
    fn new(id: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("gauss-voice-{id}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("pcm"), [0, 0, 255, 127, 0, 128, 0, 0]).unwrap();
        fs::write(dir.join("model"), b"fixture payload").unwrap();
        Self(dir)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
            .current_dir(&self.0)
            .env("XDG_DATA_HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("PRIVATE_TEST", "secret")
            .arg("--voice")
            .args(args)
            .output()
            .unwrap()
    }
    fn runner(&self, script: &str) -> String {
        let path = self.0.join("runner");
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path.to_str().unwrap().to_owned()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
#[test]
fn catalog_and_pcm_transport() {
    let f = Fixture::new("pcm");
    assert!(String::from_utf8(f.run(&["status"]).stdout)
        .unwrap()
        .contains("needs-model"));
    let r=f.runner(r#"[ "$1" = "--model" ] && [ "$(cat "$2")" = "fixture payload" ] && [ "$3" = "--language" ] && [ "$4" = ko ] && [ -z "${PRIVATE_TEST:-}" ] && [ "$(wc -c)" -eq 8 ] || exit 20
printf 'PCM 계약 확인'"#);
    assert!(f.run(&["install", "a", "ko", "model"]).status.success());
    assert!(f.run(&["install", "b", "en", "model"]).status.success());
    assert!(f.run(&["select", "a"]).status.success());
    fs::remove_file(f.0.join("model")).unwrap();
    assert!(String::from_utf8(f.run(&["status"]).stdout)
        .unwrap()
        .contains("ready: a ko"));
    let o = f.run(&["pcm", "ko", "pcm", &r]);
    assert!(o.status.success(), "{:?}", o.stderr);
    assert_eq!(String::from_utf8(o.stdout).unwrap().trim(), "PCM 계약 확인");
    assert!(!f.run(&["pcm", "en", "pcm", &r]).status.success());
    assert!(!f.run(&["select", "../a"]).status.success());
}
#[test]
fn reject_invalid_or_disabled_before_capture() {
    let f = Fixture::new("bad");
    let r = f.runner("echo secret >&2; echo secret; exit 2");
    for id in ["../x", "", "/tmp/key"] {
        assert!(!f.run(&["install", id, "ko", "model"]).status.success());
    }
    symlink("model", f.0.join("link")).unwrap();
    assert!(!f.run(&["install", "x", "ko", "link"]).status.success());
    assert!(f.run(&["install", "x", "ko", "model"]).status.success());
    assert!(!f.run(&["install", "x", "ko", "model"]).status.success());
    let o = f.run(&["pcm", "ko", "pcm", &r]);
    assert!(!o.status.success());
    assert!(o.stdout.is_empty() && !String::from_utf8(o.stderr).unwrap().contains("secret"));
    let r = f.runner("cat >/dev/null; echo sent");
    for n in [0, 1, 960002] {
        fs::write(f.0.join("bad"), vec![0; n]).unwrap();
        assert!(!f.run(&["pcm", "ko", "bad", &r]).status.success());
    }
    fs::create_dir_all(f.0.join("config/gauss")).unwrap();
    fs::write(
        f.0.join("config/gauss/settings.json"),
        r#"{"voice_enabled":false}"#,
    )
    .unwrap();
    assert!(!f.run(&["pcm", "ko", "pcm", &r]).status.success());
    assert!(!f.run(&["install", "off", "ko", "model"]).status.success());
    assert!(!f.run(&["select", "x"]).status.success());
}
#[test]
fn segment_ranges_use_samples_and_reject_overlap() {
    let f = Fixture::new("vad");
    let asr = f.runner("wc -c");
    let vad = f.0.join("vad");
    let model = f.0.join("model");
    let cmd = [
        "pcm",
        "ko",
        "pcm",
        &asr,
        "--vad",
        vad.to_str().unwrap(),
        model.to_str().unwrap(),
    ];
    assert!(f.run(&["install", "x", "ko", "model"]).status.success());
    for (second, ok) in [(2, true), (1, false)] {
        fs::write(
            &vad,
            format!(
                r#"#!/bin/sh
cat >/dev/null
echo '{{"start":0,"end":2}}'
echo '{{"start":{second},"end":4}}'
"#
            ),
        )
        .unwrap();
        fs::set_permissions(&vad, fs::Permissions::from_mode(0o700)).unwrap();
        let out = f.run(&cmd);
        assert_eq!(out.status.success(), ok);
        if ok {
            assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "4 4");
        }
    }
}

#[test]
fn official_model_id_cannot_be_shadowed_by_local_file() {
    let f = Fixture::new("model-reserved");
    assert!(!f
        .run(&["install", "cohere-transcribe-2.0-nano", "ko", "model"])
        .status
        .success());
    assert!(!f
        .run(&["select", "cohere-transcribe-2.0-nano", "zz"])
        .status
        .success());
}

#[test]
fn linked_catalog_directory_refused() {
    let f = Fixture::new("unsafe-dir");
    fs::create_dir(f.0.join("gauss")).unwrap();
    fs::create_dir(f.0.join("outside")).unwrap();
    symlink(f.0.join("outside"), f.0.join("gauss/voice")).unwrap();
    assert!(!f.run(&["install", "model", "ko", "model"]).status.success());
    assert!(!f.0.join("outside/model.model").exists());
}
