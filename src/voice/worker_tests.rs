use super::*;
use std::os::unix::fs::PermissionsExt;
const FIELD: Target = Target {
    id: 7,
    generation: 2,
    sensitive: false,
};
fn wait(worker: &mut Worker) -> Vec<Update> {
    let start = Instant::now();
    let mut out = Vec::new();
    while worker.pending() {
        if let Some(x) = worker.poll() {
            out.push(x);
        }
        assert!(start.elapsed() < Duration::from_secs(6));
        thread::sleep(Duration::from_millis(5));
    }
    out
}
#[test]
fn recovery_and_privacy() {
    let mut w = Worker::default();
    let secret = Target {
        sensitive: true,
        ..FIELD
    };
    assert!(w.start(secret).is_err());
    w.defer(FIELD, "one".into());
    w.defer(FIELD, " two".into());
    assert!(w.recover(secret).is_none());
    assert!(w
        .recover(Target {
            generation: 3,
            ..FIELD
        })
        .is_none());
    assert_eq!(w.recover(FIELD).as_deref(), Some("one two"));
    w.defer(FIELD, "old".into());
    w.cancel();
    assert!(w.recover(FIELD).is_none());
}
#[test]
fn persistent_order_cancellation_and_expiry() {
    let dir = std::env::temp_dir().join(format!("gauss-worker-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let runner = dir.join("asr");
    let model = dir.join("model");
    let vad = dir.join("vad");
    std::fs::write(&model, b"data").unwrap();
    std::fs::write(
        &runner,
        r#"#!/usr/bin/python3
import sys,time
open(sys.argv[0]+'.calls','a').write('+')
time.sleep(.05)
r,w=sys.stdin.buffer,sys.stdout.buffer
w.write(b'GAS1');w.flush()
while True:
 n=int.from_bytes(r.read(4),'little')
 if not n:break
 assert r.read(2)==b'ko'
 pcm=r.read(n)
 assert len(pcm)==4
 answer=str(pcm[0]).encode()
 w.write(len(answer).to_bytes(4,'little')+answer);w.flush()
"#,
    )
    .unwrap();
    std::fs::write(
        &vad,
        r#"#!/bin/sh
cat >/dev/null
echo '{"start":0,"end":2}'
echo '{"start":2,"end":4}'
"#,
    )
    .unwrap();
    for p in [&runner, &vad] {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let mut w = Worker::default();
    let start = |w: &mut Worker| {
        w.launch(
            FIELD,
            Input::Pcm(vec![1, 0, 2, 0, 3, 0, 4, 0]),
            Config {
                runner: runner.clone(),
                model: model.clone(),
                lang: "ko".into(),
                vad: Some(vad.clone()),
            },
        )
    };
    start(&mut w).unwrap();
    assert!(start(&mut w).is_err());
    let result = wait(&mut w);
    assert_eq!(
        result,
        vec![
            Update::Loading,
            Update::Recording,
            Update::Recognizing,
            Update::Commit(FIELD, "1".into()),
            Update::Commit(FIELD, "3".into()),
            Update::Done
        ]
    );
    start(&mut w).unwrap();
    let result = wait(&mut w);
    assert!(!result.contains(&Update::Loading));
    assert_eq!(std::fs::read(runner.with_extension("calls")).unwrap(), b"+");
    w.expire(Instant::now() + Duration::from_secs(61));
    start(&mut w).unwrap();
    assert_eq!(wait(&mut w)[0], Update::Loading);
    start(&mut w).unwrap();
    w.cancel();
    start(&mut w).unwrap();
    assert_eq!(wait(&mut w).len(), 6);
    w.cancel();
    std::fs::write(&runner, "#!/bin/sh\nprintf FAIL\n").unwrap();
    start(&mut w).unwrap();
    assert!(matches!(
        wait(&mut w).as_slice(),
        [Update::Loading, Update::Failed(_)]
    ));
    w.cancel();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires explicit local ASR, VAD, quantized weights and public reference sample"]
fn reference_pcm_through_ready_worker() {
    let mut worker = Worker::default();
    let cfg = std::env::var_os("GAUSS_TEST_ASR")
        .map(PathBuf::from)
        .unwrap();
    let model = PathBuf::from(std::env::var_os("GAUSS_TEST_Q8").unwrap());
    let pcm = std::fs::read(std::env::var_os("GAUSS_TEST_PCM").unwrap()).unwrap();
    let vad = std::env::var_os("GAUSS_TEST_VAD").map(PathBuf::from);
    worker
        .launch(
            FIELD,
            Input::Pcm(pcm),
            Config {
                model,
                lang: "ko".into(),
                runner: cfg,
                vad,
            },
        )
        .unwrap();
    let start = Instant::now();
    let mut committed = false;
    while worker.pending() {
        match worker.poll() {
            Some(Update::Commit(t, text)) => {
                assert_eq!(t, FIELD);
                assert!(text.chars().any(|c| ('가'..='힣').contains(&c)));
                committed = true;
            }
            Some(Update::Failed(e)) => panic!("{e}"),
            _ => {}
        }
        assert!(start.elapsed() < Duration::from_secs(120));
        thread::sleep(Duration::from_millis(20));
    }
    assert!(committed);
}
#[test]
fn stable_only_and_scoped_preview() {
    use super::super::stream::Update as In;
    let (tx, rx) = mpsc::channel();
    let c = Arc::new(Control::default());
    let mut w = Worker::default();
    w.active = Some((c.clone(), rx));
    let other = Target {
        generation: 3,
        ..FIELD
    };
    let mut boundary = live::Boundary::new("en");
    let mut send = |e| live::publish(&mut boundary, FIELD, &c, &tx, e);
    send(In::Ready {}).unwrap();
    assert_eq!(w.poll(), Some(Update::Recording));
    send(In::Partial {
        samples: 10,
        utterance: 0,
        delta: String::new(),
        preview: "unstable".into(),
    })
    .unwrap();
    assert!(w.poll().is_none());
    assert_eq!(w.preview(FIELD), Some("unstable"));
    assert_eq!(w.preview(other), None);
    assert_eq!(
        w.preview(Target {
            sensitive: true,
            ..FIELD
        }),
        None
    );
    send(In::Partial {
        samples: 20,
        utterance: 0,
        delta: "stable".into(),
        preview: "new".into(),
    })
    .unwrap();
    assert_eq!(w.poll(), Some(Update::Commit(FIELD, "stable".into())));
    assert_eq!(w.preview(FIELD), Some("new"));
    w.stop();
    assert_eq!(w.preview(FIELD), None);
    send(In::Final {
        samples: 30,
        utterance: 0,
        delta: "tail".into(),
        preview: String::new(),
    })
    .unwrap();
    assert_eq!(w.poll(), Some(Update::Commit(FIELD, "tail".into())));
    w.cancel();
    assert!(send(In::Ready {}).is_err());
    assert!(w.poll().is_none());
}
#[test]
#[ignore = "requires local public Korean PCM and installed CPU workers"]
fn live_worker_reference() {
    let field = FIELD;
    let mut w = Worker::default();
    let get = |key| PathBuf::from(std::env::var_os(key).unwrap());
    let input = std::fs::read(get("GAUSS_TEST_PCM")).unwrap();
    for i in 0..2 {
        w.start_live(
            field,
            Input::Pcm(input.clone()),
            Config {
                model: get("GAUSS_TEST_Q8"),
                lang: "ko".into(),
                runner: get("GAUSS_TEST_ASR"),
                vad: Some(get("GAUSS_TEST_VAD")),
            },
        )
        .unwrap();
        let mut stable = String::new();
        let mut cold = false;
        let began = Instant::now();
        while w.pending() {
            match w.poll() {
                Some(Update::Loading) => cold = true,
                Some(Update::Commit(target, text)) => {
                    assert_eq!(target, field);
                    stable.push_str(&text);
                }
                Some(Update::Failed(msg)) => panic!("{msg}"),
                _ => (),
            }
            assert!(began.elapsed() < Duration::from_secs(180));
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(cold, i == 0);
        assert!(stable.chars().any(|c| ('가'..='힣').contains(&c)));
        assert_eq!(w.preview(field), None);
    }
}

#[test]
fn release_idle_keeps_pending_recovery() {
    let mut w = Worker::default();
    w.defer(FIELD, "pending".into());
    let old = w.live_cache.clone();
    w.release_idle();
    assert!(!Arc::ptr_eq(&old, &w.live_cache));
    assert_eq!(w.recover(FIELD).as_deref(), Some("pending"));
}

#[test]
fn live_short_capture_does_not_revert_to_recording() {
    let (tx, rx) = mpsc::channel();
    let mut worker = Worker::default();
    worker.active = Some((Arc::new(Control::default()), rx));
    tx.send(Update::Loading).unwrap();
    tx.send(Update::Recognizing).unwrap();
    tx.send(Update::Recording).unwrap();
    tx.send(Update::Done).unwrap();
    assert_eq!(
        wait(&mut worker),
        vec![Update::Loading, Update::Recognizing, Update::Done]
    );
}

#[test]
fn live_commits_space_words_only_across_nonempty_utterances() {
    use super::super::stream::Update as In;
    let (tx, rx) = mpsc::channel();
    let c = Control::default();
    let mut boundary = live::Boundary::new("en");
    for (utterance, delta) in [
        (0, "mater"),
        (0, "ials"),
        (1, ""),
        (2, "stud"),
        (2, "ents"),
        (3, ","),
        (4, " with"),
        (5, "others"),
        (6, "."),
    ] {
        live::publish(
            &mut boundary,
            FIELD,
            &c,
            &tx,
            In::Final {
                samples: 1,
                utterance,
                delta: delta.into(),
                preview: String::new(),
            },
        )
        .unwrap();
    }
    let mut result = String::new();
    for e in rx.try_iter() {
        let Update::Commit(t, s) = e else {
            panic!("unexpected event")
        };
        assert_eq!(t, FIELD);
        result.push_str(&s);
    }
    assert_eq!(result, "materials students, with others.");
}

#[test]
fn live_spacing_is_script_aware_and_new_per_session() {
    for (lang, first, next, expected) in [
        ("ja", "初め", "まして", "まして"),
        ("zh", "你", "好", "好"),
        ("ko", "안녕", "세계", " 세계"),
        ("en", "hello.", "World", " World"),
        ("en", "part-", "time", "time"),
        ("en", "hello ", "world", "world"),
        ("en", "people", "'s", "'s"),
    ] {
        let mut boundary = live::Boundary::new(lang);
        assert_eq!(boundary.append(8, first.into()), first);
        assert_eq!(boundary.append(9, next.into()), expected);
    }
}

#[test]
fn deferred_deltas_retain_boundaries_exactly() {
    let mut w = Worker::default();
    for delta in ["mater", "ials", " students", ",", " 한", "글"] {
        w.defer(FIELD, delta.into());
    }
    assert_eq!(
        w.recover(FIELD).as_deref(),
        Some("materials students, 한글")
    );
}

#[test]
fn microphone_needs_both_executable_helpers() {
    let d = tempfile::tempdir().unwrap();
    let exe = d.path().join("gauss-keyboard");
    let asr = exe.with_file_name("gauss-asr");
    let vad = exe.with_file_name("gauss-vad");
    assert!(sidecars(&exe).is_err());
    std::fs::copy("/usr/bin/true", &asr).unwrap();
    assert!(sidecars(&exe).is_err());
    std::fs::copy("/usr/bin/true", &vad).unwrap();
    assert!(sidecars(&exe).is_ok());
    std::fs::set_permissions(&vad, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert!(sidecars(&exe).is_err());
    std::fs::remove_file(vad.clone()).unwrap();
    std::os::unix::fs::symlink(&asr, &vad).unwrap();
    assert!(sidecars(&exe).is_err());
}

#[test]
fn poll_enforces_monotonic_phases_and_resets_on_completion() {
    let mut w = Worker::default();
    let (tx, rx) = mpsc::channel();
    w.active = Some((Arc::new(Control::default()), rx));
    tx.send(Update::Recognizing).unwrap();
    tx.send(Update::Recording).unwrap();
    tx.send(Update::Loading).unwrap();
    tx.send(Update::Done).unwrap();

    assert_eq!(w.poll(), Some(Update::Recognizing));
    assert_eq!(w.poll(), None);
    assert_eq!(w.poll(), None);
    assert_eq!(w.poll(), Some(Update::Done));
    assert_eq!(w.phase, 0);

    let (tx2, rx2) = mpsc::channel();
    w.active = Some((Arc::new(Control::default()), rx2));
    tx2.send(Update::Recording).unwrap();
    tx2.send(Update::Loading).unwrap();
    tx2.send(Update::Failed("err".into())).unwrap();

    assert_eq!(w.poll(), Some(Update::Recording));
    assert_eq!(w.poll(), None);
    assert_eq!(w.poll(), Some(Update::Failed("err".into())));
    assert_eq!(w.phase, 0);
}
