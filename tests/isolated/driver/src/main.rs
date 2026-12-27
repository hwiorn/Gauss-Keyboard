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
        _ => (624., 624.),
    };
    let typing = [
        (52., q_y),
        (194., 775.),
        (460., 673.),
        (762., 673.),
        (158., 673.),
        (324., r_y),
        (762., 721.),
        (358., 673.),
        (460., 775.),
        (460., 673.),
    ];
    let editing = [
        (52., 624.),
        (142., 624.),
        (860., 720.),
        (232., 624.),
        (258., 543.),
        (57., 678.),
        (324., 624.),
    ];
    let mode = env::var("GAUSS_TEST_GEOMETRY").unwrap_or_default();
    let steps: &[(f64, f64)] = match mode.as_str() {
        "ja" => &[
            (663., 733.),
            (687., 656.),
            (561., 695.),
            (777., 656.),
            (663., 733.),
            (70., 583.),
        ],
        "pinyin" => &[
            (663., 724.),
            (687., 633.),
            (561., 679.),
            (57., 679.),
            (777., 633.),
            (70., 583.),
        ],
        "chewing" => &[
            (158., 695.),
            (596., 656.),
            (358., 733.),
            (860., 695.),
            (70., 583.),
        ],
        "hide" => &[
            (52., 624.),
            (700., 485.),
            (142., 624.),
            (700., 485.),
            (232., 624.),
            (700., 485.),
            (142., 624.),
            (700., 485.),
            (324., 624.),
        ],
        "select" | "cancel" | "drop" => &[(57., 678.), (560., 721.), (358., 721.)],
        "compact" => &[
            (25., 130.),
            (78., 271.),
            (180., 194.),
            (295., 194.),
            (65., 194.),
            (128., 130.),
            (295., 232.),
            (142., 194.),
            (180., 271.),
            (180., 194.),
        ],
        "reopen" | "kwrite" | "hold" => &typing[..1],
        "touch" | "hold-touch" => &[],
        "edit" | "qt" => &editing,
        _ => &typing,
    };
    for &(x, y) in steps {
        input.pointer_motion_absolute(x, y);
        conn.roundtrip()?;
        sleep(Duration::from_millis(150));
        input.button(0x110, 1);
        conn.roundtrip()?;
        sleep(Duration::from_millis(if mode == "hold" { 650 } else { 80 }));
        input.button(0x110, 0);
        conn.roundtrip()?;
    }

    if matches!(
        mode.as_str(),
        "touch" | "hold-touch" | "select" | "cancel" | "drop"
    ) {
        let frame = || -> Result<(), Box<dyn std::error::Error>> {
            input.touch_frame();
            conn.roundtrip()?;
            sleep(Duration::from_millis(100));
            Ok(())
        };

        // Let KWin advertise the transient seat before touching a key.
        input.touch_down(0, 4., 464.);
        input.touch_frame();
        conn.roundtrip()?;
        sleep(Duration::from_millis(400));
        input.touch_up(0);
        input.touch_frame();
        conn.roundtrip()?;
        sleep(Duration::from_millis(200));

        if matches!(mode.as_str(), "touch" | "hold-touch") {
            input.touch_down(0, 52., 624.);
            frame()?;
            if mode == "hold-touch" {
                sleep(Duration::from_millis(550));
            }
            input.touch_up(0);
            frame()?;
        } else {
            input.touch_down(0, 460., 775.);
            frame()?;
            input.touch_down(1, 52., 624.);
            frame()?;
            input.touch_motion(0, 428., 775.);
            frame()?;
            match mode.as_str() {
                "select" => {
                    input.touch_up(0);
                    frame()?;
                    input.touch_up(1);
                    frame()?;
                }
                "cancel" => {
                    input.touch_cancel();
                    frame()?;
                }
                _ => {}
            }
        }
    }
    Ok(())
}
