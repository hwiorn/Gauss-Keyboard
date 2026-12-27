//! Isolated Wayland transport: no DISPLAY, compositor socket, or global key injection.
use gauss_keyboard::backend::Backend;
use std::{
    os::unix::net::UnixStream,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use wayland_client::Connection;
use wayland_protocols::wp::input_method::zv1::server::{
    zwp_input_method_context_v1::{Request as Edit, ZwpInputMethodContextV1 as Context},
    zwp_input_method_v1::{Request as MethodRequest, ZwpInputMethodV1 as Method},
};
use wayland_server::{Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New};

#[derive(Default)]
struct Seat {
    method: Option<Method>,
    edits: Vec<Edit>,
}

impl GlobalDispatch<Method, ()> for Seat {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<Method>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        assert!(state.method.replace(init.init(resource, ())).is_none());
    }
}

impl Dispatch<Method, ()> for Seat {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &Method,
        request: MethodRequest,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        panic!("unexpected method request: {request:?}");
    }
}

impl Dispatch<Context, ()> for Seat {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Context,
        request: Edit,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        state.edits.push(request);
    }
}

struct Server {
    display: Display<Seat>,
    seat: Seat,
    client: Client,
}
impl Server {
    fn connect(advertise: bool) -> (Self, Result<Backend, String>) {
        let display = Display::<Seat>::new().unwrap();
        let mut handle = display.handle();
        if advertise {
            handle.create_global::<Seat, Method, _>(1, ());
        }
        let (server, client) = UnixStream::pair().unwrap();
        let mut server = Self {
            display,
            seat: Seat::default(),
            client: handle.insert_client(server, Arc::new(())).unwrap(),
        };
        let worker = thread::spawn(move || {
            Backend::from_connection(Connection::from_socket(client).unwrap())
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while !worker.is_finished() {
            assert!(
                Instant::now() < deadline,
                "IME did not complete its two roundtrips"
            );
            server.dispatch();
            thread::sleep(Duration::from_millis(1));
        }
        (server, worker.join().unwrap())
    }
    fn dispatch(&mut self) {
        self.display.dispatch_clients(&mut self.seat).unwrap();
        self.display.flush_clients().unwrap();
    }
    fn method(&self) -> &Method {
        self.seat.method.as_ref().expect("client must bind method")
    }
    fn activate(&self) -> Context {
        let ctx = self
            .client
            .create_resource::<Context, _, Seat>(&self.display.handle(), 1, ())
            .unwrap();
        self.method().activate(&ctx);
        ctx
    }
    fn edits(&mut self) -> Vec<Edit> {
        self.dispatch();
        std::mem::take(&mut self.seat.edits)
    }
}

#[test]
fn missing_global_refuses_registration() {
    let (_, status) = Server::connect(false);
    assert!(matches!(status,Err(e) if e.contains("not advertised")));
}

#[test]
fn preedit_serial_keys_and_utf8_deletion_are_wire_requests() {
    let (mut server, result) = Server::connect(true);
    let mut ime = result.unwrap();
    assert!(!ime.active());
    assert!(ime.commit("no target").is_err());
    let ctx = server.activate();
    ctx.content_type(0, 0);
    ctx.commit_state(71);
    server.dispatch();
    ime.poll().unwrap();
    assert!(ime.active() && !ime.sensitive());
    ime.preedit("ㅎ").unwrap();
    ime.preedit("한").unwrap();
    ime.commit("한").unwrap();
    ime.key(14).unwrap();
    assert!(ime.chord(&["Ctrl".into(), "A".into()]).is_err());
    let edits = server.edits();
    assert!(
        matches!(&edits[..],[
        Edit::ModifiersMap{..},
        Edit::PreeditCursor{index:3},Edit::PreeditString{serial:71,text:a,commit:ca},
        Edit::PreeditCursor{index:3},Edit::PreeditString{serial:71,text:b,commit:cb},
        Edit::CommitString{serial:71,text:c},
        Edit::Keysym{serial:71,sym:0xff08,state:1,modifiers:0,..},
        Edit::Keysym{serial:71,sym:0xff08,state:0,modifiers:0,..},
    ] if a=="ㅎ" && a==ca && b=="한" && b==cb && c=="한"),
        "{edits:?}"
    );
    ctx.surrounding_text("a 한글!".into(), 8, 8);
    ctx.commit_state(72);
    server.dispatch();
    ime.poll().unwrap();
    assert_eq!(ime.word_before(1), Some("한글"));
    assert_eq!(ime.word_before(2), Some("a 한글"));
    assert!(ime.delete_before("different").is_err());
    assert!(!ime.can_replace());
    assert!(ime.replace_before("한글", "교정").is_err());
    assert!(server.edits().is_empty());
    ime.delete_before("한글").unwrap();
    assert!(ime.delete_before("한글").is_err());
    assert!(matches!(&server.edits()[..],[
        Edit::DeleteSurroundingText{index:-6,length:6},
        Edit::CommitString{serial:72,text}
    ] if text.is_empty()));
}

#[test]
fn stale_or_private_context_does_not_receive_async_or_destructive_edits() {
    let (mut server, result) = Server::connect(true);
    let mut ime = result.unwrap();
    let first = server.activate();
    server.dispatch();
    ime.poll().unwrap();
    assert!(ime.sensitive());
    assert!(ime.commit_for(ime.generation(), "voice").is_err());
    first.content_type(0, 0);
    first.commit_state(4);
    server.dispatch();
    ime.poll().unwrap();
    let old = ime.generation();
    ime.commit_for(old, "ok").unwrap();
    assert!(
        matches!(&server.edits()[..],[Edit::ModifiersMap{..},Edit::CommitString{serial:4,text}] if text=="ok")
    );
    server.method().deactivate(&first);
    let next = server.activate();
    next.content_type(0, 0);
    next.commit_state(8);
    server.dispatch();
    assert!(ime.commit("raced").is_err());
    assert!(ime.active());
    assert!(ime.commit_for(old, "late").is_err());
    assert!(matches!(
        &server.edits()[..],
        [Edit::Destroy, Edit::ModifiersMap { .. }]
    ));
    let active = ime.generation();
    next.reset();
    server.dispatch();
    ime.poll().unwrap();
    assert!(ime.commit_for(active, "reset").is_err());
    for (hint, purpose) in [(0, 8), (0x40, 0), (0x80, 0), (0, 13), (0x400, 0)] {
        next.content_type(hint, purpose);
        next.surrounding_text("test".into(), 4, 4);
        server.dispatch();
        ime.poll().unwrap();
        assert!(ime.sensitive());
        assert_eq!(ime.word_before(1), None);
        assert!(ime.delete_before("test").is_err());
        assert!(ime.commit_for(ime.generation(), "private").is_err());
    }
    next.content_type(0, 0);
    for (cursor, anchor) in [(1, 1), (3, 0), (4, 4)] {
        next.surrounding_text("한".into(), cursor, anchor);
        server.dispatch();
        ime.poll().unwrap();
        assert_eq!(ime.word_before(1), None);
    }
    server.method().deactivate(&next);
    server.dispatch();
    assert!(ime.key(14).is_err());
    assert!(!ime.active());
    assert!(matches!(&server.edits()[..], [Edit::Destroy]));
}

#[test]
fn transport_loss_forgets_surrounding_text_and_active_target() {
    let (mut server, result) = Server::connect(true);
    let mut ime = result.unwrap();
    let ctx = server.activate();
    ctx.content_type(0, 0);
    ctx.surrounding_text("last word".into(), 9, 9);
    ctx.commit_state(11);
    server.dispatch();
    ime.poll().unwrap();
    assert_eq!(ime.word_before(1), Some("word"));
    let previous = ime.generation();
    drop(ctx);
    drop(server);
    assert!(ime.poll().is_err());
    assert!(!ime.active());
    assert!(ime.sensitive());
    assert_eq!(ime.word_before(1), None);
    assert_ne!(ime.generation(), previous);
}

#[test]
fn v1_word_delete_undo_and_fail_closed_modifier_boundary() {
    let (mut server, result) = Server::connect(true);
    let mut ime = result.unwrap();
    let ctx = server.activate();
    ctx.content_type(0, 0);
    ctx.surrounding_text("hello world".into(), 11, 11);
    ctx.commit_state(21);
    server.dispatch();
    ime.poll().unwrap();
    let _ = server.edits();

    // PreviewDelete inspects word_before without emitting any wire edit
    assert_eq!(ime.word_before(1), Some("world"));
    assert!(server.edits().is_empty());

    // DeleteWords deletes the word cleanly on V1 via delete_before
    ime.delete_before("world").unwrap();
    assert!(matches!(
        &server.edits()[..],
        [
            Edit::DeleteSurroundingText { index: -5, length: 5 },
            Edit::CommitString { serial: 21, text }
        ] if text.is_empty()
    ));

    // Undo after DeleteWords re-commits the deleted text cleanly on V1
    ime.commit("world").unwrap();
    assert!(matches!(
        &server.edits()[..],
        [Edit::CommitString { serial: 21, text }] if text == "world"
    ));

    // Protocol safety boundary: V1 rejects modified chords because KWin strips
    // modifiers on zwp_text_input_v3, and never leaks keys to unfocused targets.
    assert!(ime.chord(&["Ctrl".into(), "c".into()]).is_err());
    assert!(server.edits().is_empty());
}
