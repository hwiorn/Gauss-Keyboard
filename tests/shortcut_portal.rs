use gauss_keyboard::runtime::shortcut::{Access, Action, Gate};

fn allowed() -> Access {
    Access {
        consent: true,
        voice: true,
        hotkeys: true,
        locked: false,
        private: false,
        field: Some((1, 1)),
    }
}

#[test]
fn deny_by_default_and_expire() {
    let a = allowed();
    for blocked in [
        Access {
            consent: false,
            ..a
        },
        Access { voice: false, ..a },
        Access {
            hotkeys: false,
            ..a
        },
        Access { locked: true, ..a },
        Access { private: true, ..a },
        Access { field: None, ..a },
    ] {
        assert!(!blocked.permitted());
    }
    let mut gate = Gate::default();
    assert_eq!(gate.event(a, "hold", true, 90), Some(Action::Start(1, 1)));
    assert_eq!(gate.event(a, "hold", true, 90), None);
    assert_eq!(gate.event(a, "hold", false, 80), None);
    assert_eq!(
        gate.check(Access {
            field: Some((1, 2)),
            ..a
        }),
        Some(Action::Cancel)
    );
    assert_eq!(gate.event(a, "hold", false, 100), None);
    assert_eq!(
        gate.event(a, "toggle", true, 120),
        Some(Action::Start(1, 1))
    );
    assert_eq!(gate.event(a, "toggle", false, 125), None);
    assert_eq!(gate.event(a, "toggle", true, 130), Some(Action::Stop));
    assert_eq!(gate.event(a, "hold", true, 150), Some(Action::Start(1, 1)));
    assert_eq!(gate.event(a, "hold", false, 160), Some(Action::Stop));
}

#[test]
fn session_hotkey_consent_revoke_disable_and_voice_off() {
    use gauss_keyboard::runtime::Session;
    use gauss_keyboard::settings::Settings;

    let settings = Settings::default();
    assert!(
        !settings.shortcut_consent,
        "consent must be deny-by-default"
    );
    assert!(settings.voice_enabled);
    assert!(settings.shortcuts_enabled);

    let mut session = Session::new(settings);
    session.focus(1, "notes", "text", false);
    let field = Some((1, 1));

    assert!(!session.shortcut_access(field).permitted());
    assert_eq!(session.handle_shortcut("toggle", true, 10, field), None);

    session.grant_shortcut_consent();
    assert!(session.shortcut_access(field).permitted());
    assert_eq!(
        session.handle_shortcut("toggle", true, 20, field),
        Some(Action::Start(1, 1))
    );
    assert_eq!(session.handle_shortcut("toggle", false, 25, field), None);
    assert_eq!(
        session.handle_shortcut("toggle", true, 30, field),
        Some(Action::Stop)
    );
    assert_eq!(session.handle_shortcut("toggle", false, 35, field), None);

    assert_eq!(
        session.handle_shortcut("hold", true, 40, field),
        Some(Action::Start(1, 1))
    );
    session.revoke_shortcut_consent();
    assert_eq!(session.check_shortcut(field), Some(Action::Cancel));
    assert!(!session.shortcut_access(field).permitted());
    assert_eq!(session.handle_shortcut("hold", true, 50, field), None);

    session.grant_shortcut_consent();
    assert_eq!(
        session.handle_shortcut("hold", true, 60, field),
        Some(Action::Start(1, 1))
    );
    session.set_shortcuts_enabled(false);
    assert_eq!(session.check_shortcut(field), Some(Action::Cancel));
    assert!(!session.shortcut_access(field).permitted());
    assert!(session.allows_voice());

    session.set_shortcuts_enabled(true);
    assert_eq!(
        session.handle_shortcut("hold", true, 70, field),
        Some(Action::Start(1, 1))
    );
    session.set_voice_enabled(false);
    assert_eq!(session.check_shortcut(field), Some(Action::Cancel));
    assert!(!session.shortcut_access(field).permitted());
    assert!(!session.allows_voice());
    assert_eq!(session.handle_shortcut("hold", true, 80, field), None);

    session.set_voice_enabled(true);
    session.focus(2, "notes", "password", true);
    assert!(!session.shortcut_access(Some((2, 2))).permitted());
    assert_eq!(
        session.handle_shortcut("hold", true, 90, Some((2, 2))),
        None
    );
}

#[cfg(feature = "gui")]
#[test]
fn private_portal() {
    use std::{
        collections::HashMap,
        io::{BufRead, BufReader},
        process::{Command, Stdio},
        time::Duration,
    };
    use zbus::{
        blocking::{connection::Builder, MessageIterator},
        zvariant::{OwnedObjectPath, Value},
    };
    struct Bus(std::process::Child);
    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut db = Bus(Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap());
    let mut addr = String::new();
    BufReader::new(db.0.stdout.take().unwrap())
        .read_line(&mut addr)
        .unwrap();
    let connect = || {
        Builder::address(addr.trim())
            .unwrap()
            .method_timeout(Duration::from_secs(3))
            .build()
            .unwrap()
    };
    let server = connect();
    let client = connect();
    let name = "org.freedesktop.portal.Desktop";
    assert!(gauss_keyboard::runtime::shortcut::Portal::register(connect(), allowed()).is_err());
    server.request_name(name).unwrap();
    let who = client.unique_name().unwrap().as_str().to_string();
    let base = "/org/freedesktop/portal/desktop";
    let sender = who[1..].replace('.', "_");
    let session = format!("{base}/session/{sender}/voice");
    let mut iter = MessageIterator::from(&server);
    let s = server.clone();
    let w = who.clone();
    let path = session.clone();
    let responder = std::thread::spawn(move || {
        for token in ["create", "bind"] {
            let m = iter
                .find_map(|m| {
                    m.ok()
                        .filter(|m| m.message_type() == zbus::message::Type::MethodCall)
                })
                .unwrap();
            let req = format!("{base}/request/{sender}/{token}");
            let mut opts = HashMap::new();
            if token == "create" {
                opts.insert("session_handle", Value::from(path.as_str()));
            } else {
                opts.insert(
                    "shortcuts",
                    Value::from(vec![
                        ("hold", HashMap::<&str, Value>::new()),
                        ("toggle", HashMap::<&str, Value>::new()),
                    ]),
                );
            }
            s.emit_signal(
                Some(w.as_str()),
                req.as_str(),
                "org.freedesktop.portal.Request",
                "Response",
                &(0u32, opts),
            )
            .unwrap();
            s.reply(&m.header(), &OwnedObjectPath::try_from(req).unwrap())
                .unwrap();
        }
    });
    let mut p = gauss_keyboard::runtime::shortcut::Portal::register(client, allowed()).unwrap();
    responder.join().unwrap();
    let send = |s: &zbus::blocking::Connection, key: &str| {
        s.emit_signal(
            Some(who.as_str()),
            base,
            "org.freedesktop.portal.GlobalShortcuts",
            "Activated",
            &(
                OwnedObjectPath::try_from(session.clone()).unwrap(),
                key,
                1u64,
                HashMap::<&str, Value>::new(),
            ),
        )
        .unwrap()
    };
    send(&connect(), "toggle");
    std::thread::sleep(Duration::from_millis(25));
    assert_eq!(p.poll(allowed()).unwrap(), None);
    send(&server, "hold");
    for _ in 0..100 {
        if let Some(a) = p.poll(allowed()).unwrap() {
            assert_eq!(a, Action::Start(1, 1));
            assert_eq!(
                p.poll(Access {
                    hotkeys: false,
                    ..allowed()
                })
                .unwrap(),
                Some(Action::Cancel)
            );
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("missing activation")
}
