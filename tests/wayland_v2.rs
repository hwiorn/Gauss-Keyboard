//! A private in-process compositor: no real desktop or virtual-keyboard endpoint.
use gauss_keyboard::backend::Backend;
use std::{
    os::unix::net::UnixStream,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use wayland_client::Connection;
use wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::{
    ContentHint, ContentPurpose,
};
use wayland_protocols_misc::zwp_input_method_v2::server::{
    zwp_input_method_manager_v2::{Request as Register, ZwpInputMethodManagerV2 as Manager},
    zwp_input_method_v2::{Request as Edit, ZwpInputMethodV2 as Method},
};
use wayland_server::{
    protocol::wl_seat::{Request as SeatRequest, WlSeat},
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New,
};

#[derive(Default)]
struct Server {
    ime: Option<Method>,
    edits: Vec<Edit>,
}
impl GlobalDispatch<Manager, ()> for Server {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        r: New<Manager>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(r, ());
    }
}
impl GlobalDispatch<WlSeat, ()> for Server {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        r: New<WlSeat>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(r, ());
    }
}
impl Dispatch<WlSeat, ()> for Server {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlSeat,
        event: SeatRequest,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        panic!("unexpected seat request: {event:?}");
    }
}
impl Dispatch<Manager, ()> for Server {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Manager,
        event: Register,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let Register::GetInputMethod { input_method, .. } = event {
            assert!(state.ime.replace(init.init(input_method, ())).is_none());
        }
    }
}
impl Dispatch<Method, ()> for Server {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Method,
        event: Edit,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        state.edits.push(event);
    }
}

struct Harness {
    display: Display<Server>,
    state: Server,
}
impl Harness {
    fn start() -> (Self, Backend, Method) {
        let display = Display::<Server>::new().unwrap();
        let mut handle = display.handle();
        handle.create_global::<Server, Manager, _>(1, ());
        handle.create_global::<Server, WlSeat, _>(1, ());
        let (server, client) = UnixStream::pair().unwrap();
        handle.insert_client(server, Arc::new(())).unwrap();
        let mut harness = Self {
            display,
            state: Server::default(),
        };
        let worker = thread::spawn(move || {
            Backend::from_connection(Connection::from_socket(client).unwrap())
        });
        let deadline = Instant::now() + Duration::from_secs(4);
        while !worker.is_finished() {
            assert!(Instant::now() < deadline);
            harness.dispatch();
            thread::sleep(Duration::from_millis(1));
        }
        let backend = worker.join().unwrap().unwrap();
        let ime = harness
            .state
            .ime
            .clone()
            .expect("seat-bound input-method-v2");
        (harness, backend, ime)
    }
    fn dispatch(&mut self) {
        self.display.dispatch_clients(&mut self.state).unwrap();
        self.display.flush_clients().unwrap();
    }
    fn edits(&mut self) -> Vec<Edit> {
        self.dispatch();
        std::mem::take(&mut self.state.edits)
    }
}
#[test]
fn seat_registration_done_serial_and_utf8_edits() {
    let (mut s, mut b, m) = Harness::start();
    m.activate();
    m.content_type(ContentHint::empty(), ContentPurpose::Normal);
    s.dispatch();
    b.poll().unwrap();
    assert!(!b.active());
    assert!(b.commit("too soon").is_err());
    m.done();
    s.dispatch();
    b.poll().unwrap();
    assert!(b.active() && !b.sensitive());
    b.preedit("한").unwrap();
    b.commit("한글").unwrap();
    m.surrounding_text("x 한글".into(), 8, 8);
    m.done();
    s.dispatch();
    b.poll().unwrap();
    assert_eq!(b.word_before(1), Some("한글"));
    b.delete_before("한글").unwrap();
    assert!(b.chord(&["Ctrl".into(), "S".into()]).is_err());
    let edits = s.edits();
    assert!(
        matches!(&edits[..],[
 Edit::SetPreeditString{text:a,cursor_begin:3,cursor_end:3},
 Edit::Commit{serial:1}, Edit::CommitString{text:b},Edit::Commit{serial:1},
 Edit::DeleteSurroundingText{before_length:6,after_length:0},Edit::Commit{serial:2},
 ] if a=="한" && b=="한글"),
        "{edits:?}"
    );
}
#[test]
fn inactive_private_races_and_unavailable_fail_closed() {
    let (mut s, mut b, m) = Harness::start();
    m.activate();
    m.content_type(ContentHint::empty(), ContentPurpose::Pin);
    m.done();
    s.dispatch();
    b.poll().unwrap();
    assert!(b.sensitive());
    assert!(b.commit_for(b.generation(), "secret").is_err());
    m.deactivate();
    m.done();
    m.activate();
    m.content_type(ContentHint::empty(), ContentPurpose::Terminal);
    m.done();
    s.dispatch();
    b.poll().unwrap();
    assert!(!b.sensitive());
    assert!(b.terminal());
    let token = b.generation();
    b.commit_for(token, "ok").unwrap();
    m.deactivate();
    s.dispatch();
    assert!(b.commit("raced").is_err());
    m.done();
    m.activate();
    m.done();
    s.dispatch();
    b.poll().unwrap();
    assert!(b.sensitive());
    assert!(b.commit_for(token, "old").is_err());
    assert!(
        matches!(&s.edits()[..],[Edit::CommitString{text},Edit::Commit{serial:3}] if text=="ok")
    );
    m.unavailable();
    s.dispatch();
    assert!(b.poll().is_err());
    assert!(!b.active());
    assert!(b.commit("denied").is_err());
}

#[test]
fn pending_private_transition_blocks_access_and_backspace_is_utf8_safe() {
    let (mut s, mut b, m) = Harness::start();
    m.activate();
    m.surrounding_text("한글".into(), 6, 6);
    m.content_type(ContentHint::empty(), ContentPurpose::Normal);
    m.done();
    s.dispatch();
    b.poll().unwrap();
    b.key(14).unwrap();
    assert!(matches!(
        &s.edits()[..],
        [
            Edit::DeleteSurroundingText {
                before_length: 3,
                after_length: 0
            },
            Edit::Commit { serial: 1 },
        ]
    ));
    m.surrounding_text("한".into(), 3, 3);
    m.done();
    s.dispatch();
    b.poll().unwrap();
    assert_eq!(b.word_before(1), Some("한"));
    m.content_type(ContentHint::empty(), ContentPurpose::Password);
    s.dispatch();
    b.poll().unwrap();
    assert!(b.sensitive());
    assert_eq!(b.word_before(1), None);
    assert!(b.delete_before("한").is_err());
    m.done();
    s.dispatch();
    b.poll().unwrap();
    assert!(b.sensitive());
    assert!(s.edits().is_empty());
}

#[test]
fn native_grapheme_delete_and_multiline_only_return() {
    let (mut s, mut b, m) = Harness::start();
    m.activate();
    m.content_type(ContentHint::empty(), ContentPurpose::Normal);
    m.surrounding_text("e\u{301}👩‍💻".into(), 3, 3);
    m.done();
    s.dispatch();
    b.poll().unwrap();
    assert!(b.key(28).is_err());
    b.key(14).unwrap();
    m.surrounding_text("👩‍💻".into(), 0, 0);
    m.done();
    s.dispatch();
    b.poll().unwrap();
    b.key(111).unwrap();
    assert!(b.key(111).is_err());
    m.content_type(ContentHint::Multiline, ContentPurpose::Normal);
    m.done();
    s.dispatch();
    b.poll().unwrap();
    b.key(28).unwrap();
    let edits = s.edits();
    assert!(matches!(&edits[..],[
      Edit::DeleteSurroundingText{before_length:3,after_length:0},Edit::Commit{serial:1},
      Edit::DeleteSurroundingText{before_length:0,after_length:11},Edit::Commit{serial:2},
      Edit::CommitString{text},Edit::Commit{serial:3},
    ] if text=="\n"));
}

#[test]
fn capabilities_name_protocol_limitations() {
    let (_, b, _) = Harness::start();
    assert!(b.capability_notice().contains("v2"));
    assert!(b.capability_notice().contains("shortcuts"));
}

#[test]
fn atomic_replace_validates_before_delete_and_rejects_focus_switch() {
    let (mut s, mut b, m) = Harness::start();
    m.activate();
    m.content_type(ContentHint::empty(), ContentPurpose::Normal);
    m.surrounding_text("x 한글".into(), 8, 8);
    m.done();
    s.dispatch();
    b.poll().unwrap();
    assert!(b.can_replace());
    for invalid in ["\0", "\n", &"x".repeat(2001)] {
        assert!(b.replace_before("한글", invalid).is_err());
    }
    assert!(b.replace_before("other", "text").is_err());
    assert!(s.edits().is_empty());
    b.replace_before("한글", "교정").unwrap();
    assert!(matches!(&s.edits()[..], [
        Edit::DeleteSurroundingText { before_length: 6, after_length: 0 },
        Edit::CommitString { text },
        Edit::Commit { serial: 1 }
    ] if text == "교정"));
    assert!(b.replace_before("한글", "repeat").is_err());
    m.surrounding_text("word".into(), 4, 4);
    m.done();
    s.dispatch();
    b.poll().unwrap();
    m.deactivate();
    m.done();
    m.activate();
    m.content_type(ContentHint::empty(), ContentPurpose::Normal);
    m.surrounding_text("word".into(), 4, 4);
    m.done();
    s.dispatch();
    assert!(b.replace_before("word", "late").is_err());
    assert!(s.edits().is_empty());
}
