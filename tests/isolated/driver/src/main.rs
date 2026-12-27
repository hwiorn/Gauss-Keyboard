//! Drive fixed pointer clicks on the test-only 1280x800 KWin virtual output.
use std::{env, os::unix::net::UnixStream, path::Path, thread::sleep, time::Duration};
use wayland_client::{
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::wl_registry,
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

struct Test;
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Test {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(Test: ignore OrgKdeKwinFakeInput);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = env::current_dir()?;
    if root.parent() != Some(Path::new("/tmp"))
        || !root
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("gauss-nested-")
        || env::var("WAYLAND_DISPLAY")? != "gauss-test"
        || root.join("runtime") != Path::new(&env::var("XDG_RUNTIME_DIR")?)
    {
        return Err("only isolated KWin test sessions are accepted".into());
    }
    let sock = root.join("runtime/gauss-test");
    if sock.canonicalize()? != sock
        || !std::fs::read_to_string("ime.log")?
            .contains("activate(new id zwp_input_method_context_v1")
    {
        return Err("isolated editor not connected".into());
    }
    let conn = Connection::from_socket(UnixStream::connect(&sock)?)?;
    let (globals, q) = registry_queue_init::<Test>(&conn)?;
    let input: OrgKdeKwinFakeInput = globals.bind(&q.handle(), 3..=5, ())?;
    input.authenticate(
        "Gauss integration test".into(),
        "Test q and Hangul on isolated virtual display".into(),
    );
    conn.roundtrip()?;
    let (q_y, r_y) = match env::var("GAUSS_TEST_GEOMETRY").as_deref() {
        Ok("legacy") => (592., 624.),
        Ok("regression") => (592., 604.),
        _ => (638., 638.),
    };
    for (x, y) in [
        (52., q_y),
        (194., 775.),
        (460., 673.),
        (762., 673.),
        (158., 673.),
        (324., r_y),
        (762., 717.),
        (358., 673.),
        (460., 775.),
        (460., 673.),
    ] {
        input.pointer_motion_absolute(x, y);
        conn.roundtrip()?;
        sleep(Duration::from_millis(150));
        input.button(0x110, 1);
        conn.roundtrip()?;
        sleep(Duration::from_millis(80));
        input.button(0x110, 0);
        conn.roundtrip()?;
    }
    Ok(())
}
