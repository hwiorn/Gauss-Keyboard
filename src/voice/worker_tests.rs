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
    w.defer(FIELD, "two".into());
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
