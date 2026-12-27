use gauss_keyboard::layouts::{Layout, LayoutComposer, LayoutPack};

#[test]
fn modern_designs_distinguish_vowels_and_finals() {
    for (id, end) in [("3-2011", "갋"), ("3-2012", "갉")] {
        let mut c = LayoutComposer::new(Layout::parse(id).unwrap());
        for k in "kr kt kT jdE kfC kfD".chars() {
            c.push(k);
        }
        assert_eq!(c.text(), format!("거 개 걔 잊 갘 {end}"));
        c.backspace();
        assert!(c.text().ends_with('가'));
    }
    let mut c = LayoutComposer::new(Layout::parse("3-2012").unwrap());
    for k in ";fV".chars() {
        c.push(k);
    }
    assert_eq!(c.text(), "밖");
}

const DEMO: &str = r#"{"id":"jamo","fillers":true,"sequences":[
{"keys":"k","output":"ᄀ","after_vowel":"ᆨ"},
{"keys":"a","output":"ᅡ"},{"keys":"aa","output":"ᆞ"},
{"keys":"z","output":"ᇫ"},{"keys":"aaaaaaaaaaaaaaaa","output":"ힰ"}]}"#;

#[test]
fn missing_jamo_and_extended_vowels() {
    let p = LayoutPack::from_json(DEMO.as_bytes()).unwrap();
    assert_eq!(p.compose("k a z kz kaa"), "ᄀᅠ ᅟᅡ ᅟᅠᇫ ᄀᅠᇫ ᄀᆞ");
    assert_eq!(p.compose("kak"), "각");
    assert_eq!(p.compose("ka\u{11a7}"), "가\u{11a7}");
    assert_eq!(p.compose("kaힰ"), "가ힰ");
}
#[test]
fn edits_match_full_replay() {
    let p = LayoutPack::from_json(DEMO.as_bytes()).unwrap();
    let mut s = p.composer();
    let mut input = String::new();
    for c in "kaakaakak 가🙂z kaaaaaaaaaaaaaaaaka".repeat(3).chars() {
        input.push(c);
        s.push(c);
        assert_eq!(s.text(), p.compose(&input));
    }
    while input.pop().is_some() {
        s.backspace();
        assert_eq!(s.text(), p.compose(&input));
    }
    s.backspace();
    assert_eq!(s.text(), "");
}

#[test]
#[ignore = "explicit timing experiment on remote worker"]
fn measure_edits() {
    use std::{hint::black_box, time::Instant};
    let p = LayoutPack::from_json(DEMO.as_bytes()).unwrap();
    let mut s = p.composer();
    let mut keys = "kak ".repeat(512);
    for k in keys.chars() {
        s.push(k);
    }
    let start = Instant::now();
    for _ in 0..100 {
        keys.push('a');
        black_box(p.compose(&keys));
        keys.pop();
    }
    let full = start.elapsed();
    let start = Instant::now();
    for _ in 0..100 {
        s.push('a');
        black_box(s.text());
        s.backspace();
    }
    let partial = start.elapsed();
    assert_eq!(p.compose(&keys), s.text());
    eprintln!("2048-byte prefix, 100 edits: full={full:?} incremental={partial:?}");
}

#[test]
fn declarative_pack_rejects_malformed_and_executable_payloads() {
    use gauss_keyboard::layouts::LayoutPack;

    for payload in [
        r#"{"id":"evil","sequences":[{"keys":"a","output":"가"}],"exec":"sh -c id"}"#,
        r#"{"id":"evil","sequences":[{"keys":"a","output":"가","script":"alert(1)"}]}"#,
        r#"{"id":"evil","sequences":[{"keys":"a","output":"가"}],"command":"/bin/sh"}"#,
        r#"{"id":"evil","chords":[{"keys":"ab","output":"가","hook":"rm -rf /"}]}"#,
        r#"{"id":"../evil","sequences":[{"keys":"a","output":"가"}]}"#,
        r#"{"id":"bad;id","sequences":[{"keys":"a","output":"가"}]}"#,
        r#"{"id":"empty","sequences":[],"chords":[]}"#,
        r#"{"id":"ctrl","sequences":[{"keys":"a","output":"\u0000"}]}"#,
        r#"{"id":"space","sequences":[{"keys":"a b","output":"가"}]}"#,
    ] {
        assert!(
            LayoutPack::from_json(payload.as_bytes()).is_err(),
            "expected pack rejection for: {payload}"
        );
    }

    let huge = format!(
        r#"{{"id":"huge","sequences":[{{"keys":"a","output":"{}"}}]}}"#,
        "가".repeat(100_000)
    );
    assert!(LayoutPack::from_json(huge.as_bytes()).is_err());
}

#[test]
fn ohi8_layouts_work_in_session_and_cli() {
    use gauss_keyboard::runtime::Session;
    use gauss_keyboard::settings::{Profile, Settings};
    use std::process::Command;

    let mut settings = Settings::default();
    settings.profiles.insert(
        "ohi11".into(),
        Profile {
            layout: "3-2011".into(),
            ..Default::default()
        },
    );
    settings.profiles.insert(
        "ohi12".into(),
        Profile {
            layout: "3-2012".into(),
            ..Default::default()
        },
    );

    let mut session = Session::new(settings);
    session.focus(1, "ohi11", "text", false);
    session.select_profile(Some("ohi11"));
    assert_eq!(session.profile().layout, "3-2011");

    session.select_profile(Some("ohi12"));
    assert_eq!(session.profile().layout, "3-2012");

    for (id, keys) in [("3-2011", "kfD"), ("3-2012", "kfF")] {
        let out = Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
            .args(["--compose", id, keys])
            .output()
            .unwrap();
        assert!(out.status.success(), "{id} failed: {:?}", out.stderr);
        assert!(!String::from_utf8_lossy(&out.stdout).trim().is_empty());
    }
}
