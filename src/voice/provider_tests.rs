use super::*;
use std::net::TcpListener;
fn fixture(code: u16) -> (String, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    let loc = url.clone();
    let handle = thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut body = String::new();
        let mut data = [0; 4096];
        loop {
            let n = conn.read(&mut data).unwrap();
            assert!(n > 0);
            body.push_str(std::str::from_utf8(&data[..n]).unwrap());
            if let Some((h, b)) = body.split_once("\r\n\r\n") {
                if h.lines()
                    .filter_map(|s| {
                        s.to_lowercase()
                            .strip_prefix("content-length: ")
                            .map(str::to_owned)
                    })
                    .any(|s| s.parse::<usize>() == Ok(b.len()))
                {
                    break;
                }
            }
        }
        let json = r#"{"choices":[{"message":{"content":"clean"}}]}"#;
        write!(conn,"HTTP/1.1 {code} response\r\nContent-Length: {}\r\nLocation: {loc}\r\nConnection: close\r\n\r\n{json}",json.len()).unwrap();
        drop(conn);
        listener.set_nonblocking(true).unwrap();
        thread::sleep(Duration::from_millis(40));
        assert!(listener.accept().is_err());
        body
    });
    (url, handle)
}
#[test]
fn endpoint_policy() {
    for url in [
        "http://example.com",
        "http://127.0.0.1.example.com",
        "http://inner@127.0.0.1",
        "http://127.0.0.1/?secret",
        "https://user:key@x",
        "http://127.0.0.1:abc",
    ] {
        assert!(check_url(&format!("{url}/v1/chat/completions"), false).is_err());
    }
    assert!(check_url("https://example.com/v1/chat/completions", true).is_ok());
    assert!(check_url("http://127.0.0.1/v1/chat/completions", true).is_err());
}
#[test]
fn local_only_no_redirect_or_retry() {
    for code in [200, 307, 429, 500] {
        let (endpoint, check) = fixture(code);
        let g = Grant {
            endpoint,
            model: "local".into(),
            byok: false,
        };
        let payload = body(Feature::Correction, "typed", Some("selected")).unwrap();
        let sent = post(&g, None, &payload);
        if code == 200 {
            assert_eq!(sent.unwrap(), "clean");
        } else {
            assert!(sent.is_err())
        }
        let request = check.join().unwrap();
        assert!(request.contains("selected") && request.contains("typed"));
        assert!(!request.to_lowercase().contains("authorization:"));
    }
}
#[test]
fn payload_context_and_abort() {
    let mut p = Profile::default();
    let fields = Context {
        selection: Some("chosen"),
        nearby: Some("secret"),
        full: Some("hidden"),
    };
    let g = Grant {
        endpoint: "https://example.com/v1/chat/completions".into(),
        model: "name".into(),
        byok: true,
    };
    let make = |profile: &Profile| prepare(profile, &g, Feature::Correction, "typed", &fields);
    assert!(make(&p).is_err());
    p.cloud = true;
    p.cloud_voice = true;
    assert!(make(&p).is_err());
    p.cloud_correction = true;
    p.context = ContextScope::Selection;
    let payload = make(&p).unwrap();
    assert!(
        payload.contains("chosen") && !payload.contains("secret") && !payload.contains("hidden")
    );
    assert!(dispatch(&AtomicBool::new(true), || panic!("after cancel")).is_err());
    let mut session = Session::default();
    session.focus(1, "editor", "", true);
    assert!(TextJob::start(&session, Feature::Voice, "x", &fields).is_err());
    session.set_locked(true);
    assert!(TextJob::start(&session, Feature::Voice, "x", &fields).is_err());
}

#[test]
fn credential_must_be_private_and_bound_to_endpoint() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("gauss-credential-test-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("test.json");
    let path = file.with_extension("key");
    let mut g = Grant {
        endpoint: "https://example.invalid/v1/chat/completions".into(),
        model: "test".into(),
        byok: true,
    };
    fs::write(&path, format!("{}\nfixture-only\n", g.endpoint)).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(key(&file, &g).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(key(&file, &g).unwrap().is_some());
    g.endpoint = "https://other.invalid/v1/chat/completions".into();
    assert!(key(&file, &g).is_err());
    fs::remove_dir_all(dir).unwrap();
}
