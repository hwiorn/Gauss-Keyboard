#![cfg(feature = "x11-input")]
use gauss_keyboard::x11_input::XimHandler;
use std::num::NonZeroU16;
use xim::{
    InputContext, InputStyle, Request, ServerCore, ServerError, ServerHandler, UserInputContext,
};

#[derive(Default)]
struct Wire(Vec<(u32, Request)>);
impl ServerCore for Wire {
    type XEvent = ();
    fn deserialize_event(&self, _: &xim::XEvent) {}
    fn send_req(&mut self, w: u32, r: Request) -> Result<(), ServerError> {
        self.0.push((w, r));
        Ok(())
    }
}
fn client(window: u32, style: InputStyle) -> UserInputContext<InputStyle> {
    UserInputContext::new(
        InputContext::new(
            window,
            NonZeroU16::MIN,
            NonZeroU16::MIN,
            "ko_KR.UTF-8".into(),
        ),
        style,
    )
}
#[test]
fn callbacks_commit_only_to_live_generation() {
    let mut h = XimHandler::default();
    let mut w = Wire::default();
    let mut a = client(101, InputStyle::PREEDIT_CALLBACKS);
    let mut b = client(202, InputStyle::PREEDIT_NOTHING);
    h.handle_set_focus(&mut w, &mut a).unwrap();
    let old = h.focus().unwrap();
    assert!(h.preedit(&mut w, old, "한").unwrap());
    assert!(h.commit(&mut w, old, "한국").unwrap());
    assert!(matches!(
        w.0.first(),
        Some((101, Request::PreeditStart { .. }))
    ));
    assert!(w
        .0
        .iter()
        .any(|(id, r)| *id == 101 && matches!(r, Request::PreeditDone { .. })));
    assert!(matches!(w.0.last(), Some((101, Request::Commit { .. }))));
    h.handle_set_focus(&mut w, &mut b).unwrap();
    h.handle_unset_focus(&mut w, &mut a).unwrap();
    let next = h.focus().unwrap();
    assert!(!h.commit(&mut w, old, "stale").unwrap());
    let count = w.0.len();
    assert!(h.preedit(&mut w, next, "한글").unwrap());
    assert_eq!(w.0.len(), count);
    assert!(!h.preedit(&mut w, old, "late").unwrap());
    assert!(h.commit(&mut w, next, "다").unwrap());
    assert!(matches!(w.0.last(), Some((202, Request::Commit { .. }))));
    h.handle_destroy_ic(&mut w, b).unwrap();
    assert!(h.focus().is_none());
    h.handle_set_focus(&mut w, &mut a).unwrap();
    assert!(!h.commit(&mut w, old, "replay").unwrap());
}
#[test]
fn reset_revokes_pending_and_bounds_text() {
    let mut w = Wire::default();
    let mut h = XimHandler::default();
    let mut a = client(101, InputStyle::PREEDIT_CALLBACKS);
    h.handle_set_focus(&mut w, &mut a).unwrap();
    let old = h.focus().unwrap();
    assert!(!h.commit(&mut w, old, "\0bad").unwrap());
    assert!(!h.commit(&mut w, old, &"한".repeat(80000)).unwrap());
    assert!(w.0.is_empty());
    h.preedit(&mut w, old, "한").unwrap();
    assert_eq!(h.handle_reset_ic(&mut w, &mut a).unwrap(), "한");
    assert!(!h.commit(&mut w, old, "stale").unwrap());
    h.handle_unset_focus(&mut w, &mut a).unwrap();
    assert!(h.focus().is_none());
}

#[test]
fn xim_wire_text_and_reactivation() {
    let mut h = XimHandler::default();
    let mut w = Wire::default();
    let mut a = client(100, InputStyle::PREEDIT_CALLBACKS);
    h.handle_set_focus(&mut w, &mut a).unwrap();
    let token = h.focus().unwrap();
    assert!(h.commit(&mut w, token, "한字é").unwrap());
    let Some((
        100,
        Request::Commit {
            data: xim::CommitData::Chars { commited, .. },
            ..
        },
    )) = w.0.last()
    else {
        panic!("expected compound text commit")
    };
    assert_eq!(commited, b"\x1b%G\xed\x95\x9c\xe5\xad\x97\xc3\xa9\x1b%@");
    h.deactivate(&mut w).unwrap();
    assert!(!h.commit(&mut w, token, "late").unwrap());
}
#[test]
fn session_is_transportable() {
    fn check<T: Send + Sync>() {}
    check::<gauss_keyboard::x11_input::XimSession>();
}

#[test]
fn unidentified_same_ic_update_revokes_pending_preedit() {
    let mut h = XimHandler::default();
    let mut w = Wire::default();
    let mut a = client(101, InputStyle::PREEDIT_CALLBACKS);
    h.handle_set_focus(&mut w, &mut a).unwrap();
    let old = h.focus().unwrap();
    h.preedit(&mut w, old, "한").unwrap();
    h.handle_set_ic_values(&mut w, &mut a).unwrap();
    assert!(h.focus().is_none());
    assert!(matches!(
        w.0.last(),
        Some((101, Request::PreeditDone { .. }))
    ));
    assert!(!h.commit(&mut w, old, "late").unwrap());
    assert_eq!(h.handle_reset_ic(&mut w, &mut a).unwrap(), "");
    h.handle_set_focus(&mut w, &mut a).unwrap();
    assert_ne!(h.focus(), Some(old));
    assert!(!h.preedit(&mut w, old, "stale").unwrap());
}
