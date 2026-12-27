use super::*;
const FIELD: Target = Target {
    id: 7,
    generation: 1,
    sensitive: false,
};
const OTHER: Target = Target { id: 8, ..FIELD };
fn model(mode: Mode) -> Model {
    Model {
        id: "nano".into(),
        languages: vec!["ko".into()],
        quantized: true,
        mode,
    }
}
fn setup(mode: Mode) -> (Voice, Session) {
    let mut v = Voice::default();
    assert_eq!(v.begin(Trigger::Tap, FIELD, "ko"), Err(Error::NeedsModel));
    v.select(model(mode)).unwrap();
    assert_eq!(v.state(), State::Idle);
    assert_eq!(v.begin(Trigger::Tap, FIELD, "fr"), Err(Error::Unsupported));
    let s = v.begin(Trigger::Tap, FIELD, "ko").unwrap();
    (v, s)
}
#[test]
fn cold_audio_cancel_and_unload() {
    let (mut v, s) = setup(Mode::Streaming);
    assert_eq!(v.state(), State::LoadingRecording);
    v.buffer(s, &[42, -5]).unwrap();
    assert_eq!(v.ready(s).unwrap(), [42, -5]);
    assert_eq!(v.state(), State::Listening);
    v.end(s, 10).unwrap();
    v.tick(60_009);
    assert!(v.loaded());
    v.tick(60_010);
    assert!(!v.loaded());
    v.configure(true, false);
    assert_eq!(v.begin(Trigger::Shortcut, FIELD, "ko"), Err(Error::Blocked));
    let next = v.begin(Trigger::Hold, FIELD, "ko").unwrap();
    assert!(v.ready(s).is_err());
    assert!(v.buffer(next, &vec![1; MAX_AUDIO + 1]).is_err());
    assert!(v.ready(next).is_err());
    v.configure(false, true);
    assert_eq!(v.state(), State::Off);
}
#[test]
fn focus_change_never_retargets() {
    for (elapsed, locked, ok) in [
        (59_999, false, true),
        (60_000, false, false),
        (1, true, false),
    ] {
        let (mut v, s) = setup(Mode::Streaming);
        v.ready(s).unwrap();
        assert_eq!(
            v.event(s, Event::Partial("ㅎ")).unwrap(),
            Effect::Preedit(FIELD, "ㅎ".into())
        );
        v.focus(Some(OTHER), 10);
        assert_eq!(v.state(), State::Finishing);
        assert!(v.buffer(s, &[4]).is_err());
        let Effect::Commit(commit) = v.event(s, Event::Final("한")).unwrap() else {
            panic!()
        };
        assert_eq!(commit.target(), FIELD);
        v.failed(commit, 20).unwrap();
        v.end(s, 20).unwrap();
        if locked {
            v.lock();
        }
        assert!(v.recover(OTHER, 21).is_none());
        assert_eq!(v.recover(FIELD, 20 + elapsed).is_some(), ok);
        assert!(v.recover(FIELD, 20 + elapsed).is_none());
    }
}
#[test]
fn segmented_and_simulated() {
    let (mut v, s) = setup(Mode::Batch);
    v.ready(s).unwrap();
    assert!(v.event(s, Event::Partial("no")).is_err());
    assert!(matches!(
        v.event(s, Event::VadSegment("발화")),
        Ok(Effect::Commit(_))
    ));
    v.cancel();
    let (mut v, s) = setup(Mode::Simulated);
    v.ready(s).unwrap();
    assert_eq!(
        v.event(s, Event::Partial("a")).unwrap(),
        Effect::Preview("a".into())
    );
    assert!(v.event(s, Event::Final("x\n")).is_err());
    assert!(matches!(
        v.event(s, Event::Final("stable")),
        Ok(Effect::Commit(_))
    ));
    v.lock();
    assert!(v.event(s, Event::Final("late")).is_err());
}
#[test]
fn privacy_and_no_retry() {
    let fields = Context {
        selection: Some("abc"),
        nearby: None,
        full: Some("abc def"),
    };
    let mut policy = Policy::default();
    assert_eq!(
        policy
            .plan(Feature::Voice, "editor", false, &fields)
            .unwrap(),
        (Provider::Local, None)
    );
    let mut rule = Rule {
        provider: Provider::Byok,
        consent: false,
        scope: Scope::Full,
        allow_full: true,
    };
    policy.set(Feature::Voice, "editor", rule);
    assert!(policy
        .plan(Feature::Voice, "editor", false, &fields)
        .is_err());
    rule.consent = true;
    policy.set(Feature::Voice, "editor", rule);
    assert!(policy
        .plan(Feature::Voice, "editor", true, &fields)
        .is_err());
    assert_eq!(
        policy
            .plan(Feature::Voice, "editor", false, &fields)
            .unwrap(),
        (Provider::Byok, Some("abc def"))
    );
    assert_eq!(
        policy
            .plan(Feature::Prediction, "editor", false, &fields)
            .unwrap(),
        (Provider::Local, None)
    );
    assert_eq!(
        policy
            .plan(Feature::Voice, "other", false, &fields)
            .unwrap(),
        (Provider::Local, None)
    );
    let mut calls = 0;
    assert_eq!(
        policy.request(Feature::Voice, "editor", false, &fields, |_, _| {
            calls += 1;
            Err::<String, _>(Error::Provider)
        }),
        Err(Error::Provider)
    );
    assert_eq!(calls, 1);
}
#[test]
fn scoped_memory_and_style() {
    let mut c = Corrections::default();
    assert!(!c.learn("app", "code", "가우스", "Gauss", true));
    assert!(c.learn("app", "code", "가우스", "Gauss", false));
    assert_eq!(c.apply("app", "code", "가우스"), "Gauss");
    assert_eq!(c.apply("app", "mail", "가우스"), "가우스");
    assert!(c.undo());
    assert_eq!(c.apply("app", "code", "가우스"), "가우스");
    let mut style = Styler::new(Style::Whole);
    assert!(style.push("hello ", false, |_| panic!()).is_none());
    assert_eq!(
        style.push("world", true, |_| Err(Error::Provider)),
        Some("hello world".into())
    );
}

#[test]
fn one_late_final_per_session() {
    for mode in [Mode::Streaming, Mode::Batch, Mode::Simulated] {
        let (mut v, s) = setup(mode);
        v.ready(s).unwrap();
        v.focus(None, 10);
        let late = || {
            if mode == Mode::Batch {
                Event::VadSegment("final")
            } else {
                Event::Final("final")
            }
        };
        assert!(v.event(s, late()).is_ok());
        v.focus(None, 11);
        assert!(v.event(s, late()).is_err());
        v.lock();
        assert!(v.event(s, late()).is_err());
    }
}

#[test]
fn reject_reused_or_sensitive_target() {
    for target in [
        Target {
            generation: 2,
            ..FIELD
        },
        Target {
            sensitive: true,
            ..FIELD
        },
    ] {
        let (mut v, s) = setup(Mode::Streaming);
        v.ready(s).unwrap();
        v.focus(Some(target), 10);
        assert_eq!(v.state(), State::Finishing);
        let Effect::Commit(c) = v.event(s, Event::Final("old")).unwrap() else {
            panic!()
        };
        assert_eq!(c.text_for(target), None);
        assert_eq!(c.text_for(FIELD), Some("old"));
        v.failed(c, 11).unwrap();
        v.end(s, 12).unwrap();
        assert!(v.recover(target, 13).is_none());
        v.lock();
        assert!(v.recover(FIELD, 14).is_none());
    }
}
