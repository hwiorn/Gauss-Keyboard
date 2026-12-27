//! Pinned optional assets. Neither launch nor model discovery triggers network I/O.
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

pub const ID: &str = "cohere-transcribe-2.0-nano";
pub const FILE: &str = "cohere-nano-q8.safetensors";
const BASE:&str="https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano/resolve/d99838e261282b5198596c33d7a106ca66230ff0";
struct Artifact {
    name: &'static str,
    size: u64,
    digest: &'static str,
}
const MODEL: Artifact = Artifact {
    name: "model.safetensors",
    size: 912147414,
    digest: "4b59b6cec716eb988ac7e2e519293d42c5ddd6c615f58914849508f6d2bedc14",
};
const VOCAB: Artifact = Artifact {
    name: "tokenizer.json",
    size: 1816684,
    digest: "e1d0e811976d86979b8d4320d26b52c626b45588b1d9bb39846613bdb054fee5",
};
const Q8: Artifact = Artifact {
    name: FILE,
    size: 474323924,
    digest: "9a773afada4074c0e28f4978c2abc63db32096a52229271c70e673267988eca2",
};
const VERIFY: &str = "Model verification failed";
fn root() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".local/share"))
        })
        .map(|p| p.join("gauss/models"))
}
pub fn installed() -> Option<PathBuf> {
    let path = root()?.join(ID);
    let meta = fs::symlink_metadata(path.join(FILE)).ok()?;
    (fs::symlink_metadata(&path).ok()?.is_dir() && meta.is_file() && meta.len() == Q8.size)
        .then_some(path)
}
fn check(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Model installation cancelled".into())
    } else {
        Ok(())
    }
}
fn verify(
    path: &Path,
    spec: &Artifact,
    cancel: &AtomicBool,
    mut report: impl FnMut(u8),
) -> Result<(), String> {
    let m = fs::symlink_metadata(path).map_err(|_| VERIFY)?;
    if !m.is_file() || m.len() != spec.size {
        return Err(VERIFY.into());
    }
    let mut file = fs::File::open(path).map_err(|_| VERIFY)?;
    let mut hash = Sha256::new();
    let mut seen = 0;
    let mut buf = vec![0; 128 * 1024];
    loop {
        check(cancel)?;
        let n = file.read(&mut buf).map_err(|_| VERIFY)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        seen += n as u64;
        report((seen * 100 / spec.size) as u8);
    }
    if hash
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
        != spec.digest
    {
        return Err(VERIFY.into());
    }
    Ok(())
}
fn execute(cmd: &mut Command, cancel: &AtomicBool, msg: &str) -> Result<(), String> {
    check(cancel)?;
    let mut child = cmd
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| msg)?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => return check(cancel),
            Ok(Some(_)) => return Err(msg.into()),
            Ok(None)
                if !cancel.load(Ordering::Relaxed)
                    && start.elapsed() < Duration::from_secs(1800) =>
            {
                thread::sleep(Duration::from_millis(80))
            }
            _ => {
                let killed = child.kill();
                child.wait().map_err(|_| msg)?;
                killed.map_err(|_| msg)?;
                check(cancel)?;
                return Err(msg.into());
            }
        }
    }
}
fn fetch(
    src: Option<&Path>,
    dir: &Path,
    a: &Artifact,
    cancel: &AtomicBool,
    report: impl FnMut(u8),
) -> Result<(), String> {
    let dest = dir.join(a.name);
    if let Some(s) = src {
        let from = s.join(a.name);
        let m = fs::symlink_metadata(&from).map_err(|_| VERIFY)?;
        if !m.is_file() || m.len() != a.size {
            return Err(VERIFY.into());
        }
        let mut input = fs::File::open(from).map_err(|_| VERIFY)?.take(a.size + 1);
        let mut output = fs::File::create_new(&dest).map_err(|_| VERIFY)?;
        let mut buf = vec![0; 128 * 1024];
        loop {
            check(cancel)?;
            let n = input.read(&mut buf).map_err(|_| VERIFY)?;
            if n == 0 {
                break;
            }
            output.write_all(&buf[..n]).map_err(|_| VERIFY)?;
        }
    } else {
        execute(
            Command::new("/usr/bin/curl")
                .args([
                    "--disable",
                    "--proto",
                    "=https",
                    "--proto-redir",
                    "=https",
                    "--fail",
                    "--location",
                    "--max-redirs",
                    "4",
                    "--connect-timeout",
                    "15",
                    "--max-filesize",
                ])
                .arg(a.size.to_string())
                .arg("--output")
                .arg(&dest)
                .arg(format!("{BASE}/{}", a.name)),
            cancel,
            "HTTPS download failed",
        )?;
    }
    verify(&dest, a, cancel, report)
}
fn install_at(
    root: &Path,
    src: Option<&Path>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u8),
) -> Result<PathBuf, String> {
    check(cancel)?;
    progress(0);
    check(cancel)?;
    let dst = root.join(ID);
    if fs::symlink_metadata(&dst).is_ok() {
        return Err("Model directory already exists".into());
    }
    let io = "Cannot stage model";
    fs::create_dir_all(root).map_err(|_| io)?;
    let work = tempfile::tempdir_in(root).map_err(|_| io)?;
    let dir = work.path();
    fetch(src, dir, &MODEL, cancel, |part| progress(1 + part / 2))?;
    fetch(src, dir, &VOCAB, cancel, |part| progress(52 + part / 33))?;
    progress(56);
    let publish = dir.join("verified");
    fs::create_dir(&publish).map_err(|_| io)?;
    let q = publish.join(FILE);
    let exe = env::current_exe()
        .map_err(|_| io)?
        .with_file_name("gauss-asr");
    execute(
        Command::new(exe)
            .arg("pack")
            .arg(dir.join(MODEL.name))
            .arg(dir.join(VOCAB.name))
            .arg(&q),
        cancel,
        "Local gauss-asr conversion failed",
    )?;
    verify(&q, &Q8, cancel, |part| progress(66 + part / 3))?;
    check(cancel)?;
    fs::rename(&publish, &dst).map_err(|_| "Cannot activate model")?;
    progress(100);
    Ok(dst)
}
pub fn install(source: Option<&Path>, cancel: &AtomicBool) -> Result<PathBuf, String> {
    install_with_progress(source, cancel, |_| {})
}
/// Phase-weighted completion. 100 is emitted only after the verified directory is published.
pub fn install_with_progress(
    source: Option<&Path>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u8),
) -> Result<PathBuf, String> {
    let mut last = None;
    install_at(&root().ok_or("No data directory")?, source, cancel, |pct| {
        if last != Some(pct) {
            last = Some(pct);
            progress(pct);
        }
    })
}

#[test]
fn verify_equal_length_corruption() {
    let fixture = tempfile::NamedTempFile::new().unwrap();
    let spec = Artifact {
        name: "fixture",
        size: 3,
        digest: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };
    let cancel = AtomicBool::new(false);
    std::fs::write(fixture.path(), b"abc").unwrap();
    assert!(verify(fixture.path(), &spec, &cancel, |_| {}).is_ok());
    std::fs::write(fixture.path(), b"abd").unwrap();
    assert!(verify(fixture.path(), &spec, &cancel, |_| {}).is_err());
}

#[test]
fn existing_install_survives_conflict() {
    let tmp = tempfile::tempdir().unwrap();
    let destination = tmp.path().join(ID);
    std::fs::create_dir(&destination).unwrap();
    std::fs::write(destination.join(FILE), b"keep").unwrap();
    assert!(install_at(
        tmp.path(),
        Some(tmp.path()),
        &AtomicBool::new(false),
        |_| {}
    )
    .is_err());
    assert_eq!(std::fs::read(destination.join(FILE)).unwrap(), b"keep");
}
