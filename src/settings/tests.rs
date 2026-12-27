use super::*;

#[test]
fn profiles_only_fall_back_when_an_override_is_missing() {
    let mut s = Settings::default();
    s.profiles.insert(
        "editor".into(),
        Profile {
            layout: "custom".into(),
            ..Profile::default()
        },
    );
    assert_eq!(s.profile("editor", "coding", None).layout, "custom");
    assert!(!s.profile("editor", "coding", Some("terminal")).autocorrect);
    assert!(s.profile("other", "coding", Some("unknown")).coding);
    assert!(!s.profile("other", "chat", None).cloud);
}

#[test]
fn editor_round_trip_and_private_backup() {
    let mut s = Settings::default();
    s.edit_key(
        "letters",
        0,
        LayoutKey {
            tap: "A".into(),
            flick: "1".into(),
            ..LayoutKey::default()
        },
    )
    .unwrap();
    s.edit_key(
        "letters",
        1,
        LayoutKey {
            tap: "B".into(),
            ..LayoutKey::default()
        },
    )
    .unwrap();
    s.move_key("letters", 1, 0).unwrap();
    assert_eq!(s.preview_key("letters", 1, "flick"), Some("1"));
    s.dictionary.push("Gauss".into());
    s.record_emoji("😀");
    let json = s.backup().unwrap();
    assert!(!json.contains("😀"));
    let restored = Settings::restore(&json).unwrap();
    assert_eq!(restored.layouts, s.layouts);
    assert_eq!(restored.dictionary, s.dictionary);
    assert!(Settings::restore(r#"{"api_key":"secret"}"#).is_err());
    assert!(s.move_key("letters", 2, 0).is_err());
}

#[test]
fn declarative_pack_is_validated_before_mutation() {
    let mut s = Settings::default();
    for bad in [
        r#"{"script":"bash"}"#,
        r#"{"theme":{"font_size":0}}"#,
        r#"{"theme":{"accent":"invalid"}}"#,
        r#"{"layouts":{"x":[{"tap":"a","exec":"bash"}]}}"#,
        r#"{"profiles":{"p":{"cloud":true}}}"#,
        r#"{"clipboard_enabled":true}"#,
    ] {
        assert!(s.install_extension(bad).is_err(), "{bad}");
    }
    assert_eq!(s, Settings::default());
    s.install_extension(
        r##"{"dictionary":["Gauss"],"theme":{"accent":"#AABBCC"},"gestures":{"up":"symbols"}}"##,
    )
    .unwrap();
    assert_eq!(s.theme.accent, "#AABBCC");
    assert_eq!(s.dictionary, ["Gauss"]);
}

#[test]
fn history_opt_in_pin_and_expiry() {
    let mut s = Settings::default();
    let mut h = Clipboard::default();
    h.copy(&s, "before", false, 0);
    s.clipboard_enabled = true;
    s.clipboard_ttl_seconds = 10;
    h.copy(&s, "private", true, 0);
    h.copy(&s, "Hello", false, 0);
    assert_eq!(h.search(&s, "", 1), ["Hello"]);
    assert!(h.pin(&s, "Hello", true, 1));
    h.copy(&s, "world", false, 1);
    assert_eq!(h.search(&s, "WO", 10), ["world"]);
    assert_eq!(h.search(&s, "", 11), ["Hello"]);
    s.clipboard_enabled = false;
    assert!(h.search(&s, "", 12).is_empty());
    s.clipboard_enabled = true;
    assert!(h.search(&s, "", 13).is_empty());
}

#[test]
fn private_atomic_files_and_recent_tools() {
    let dir = std::env::temp_dir().join(format!("gauss-settings-{}", std::process::id()));
    let p = dir.join("settings.json");
    let mut s = Settings::default();
    s.snippets.insert("greeting".into(), "안녕".into());
    s.record_emoji("😀");
    assert_eq!(s.search_tools("greet"), ["안녕"]);
    assert!(s.search_tools("arrow").contains(&"→".into()));
    assert_eq!(s.search_tools("")[0], "😀");
    s.save_to(&p).unwrap();
    assert_eq!(Settings::load_from(&p).unwrap(), s);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    s.theme.radius = 10000;
    assert!(s.save_to(&p).is_err());
    assert_ne!(Settings::load_from(&p).unwrap().theme.radius, 10000);
    fs::remove_file(p).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn partial_backup_preserves_destination_dictionary_and_excludes_clips() {
    let mut source = Settings::default();
    source.dictionary.push("private1".into());
    source
        .profiles
        .get_mut("terminal")
        .unwrap()
        .dictionary
        .push("private2".into());
    source
        .edit_key(
            "test",
            0,
            LayoutKey {
                tap: "g".into(),
                ..LayoutKey::default()
            },
        )
        .unwrap();
    let data = source.backup_without_dictionary().unwrap();
    assert!(!data.contains("private"));
    let mut destination = Settings::default();
    destination.dictionary.push("mine".into());
    destination.restore_without_dictionary(&data).unwrap();
    assert_eq!(destination.dictionary, ["mine"]);
    destination.remove_key("test", 0).unwrap();
    assert!(!destination.layouts.contains_key("test"));
    assert!(destination.remove_key("test", 0).is_err());
}
#[test]
fn editor_changes_data_and_backup_never_enables_new_permissions() {
    let mut s = Settings::default();
    s.primary_language("en").unwrap();
    assert_eq!(s.languages, ["en", "ko"]);
    assert!(s.add_word("  Gauss ").is_ok());
    assert!(s.add_word("Gauss").is_err());
    assert!(s.add_word("multiple\nentries").is_err());
    s.clipboard_enabled = true;
    s.profiles.get_mut("terminal").unwrap().cloud = true;
    let path = std::env::temp_dir().join(format!("gauss-export-{}.json", std::process::id()));
    s.export_file(&path, false).unwrap();
    let mut dst = Settings::default();
    dst.import_file(&path, false).unwrap();
    assert!(!dst.clipboard_enabled);
    assert!(!dst.profiles["terminal"].cloud);
    assert!(dst.dictionary.is_empty());
    assert_eq!(dst.languages[0], "en");
    fs::remove_file(&path).unwrap();
    assert!(dst.import_file(&path, false).is_err());
}
#[test]
fn enabled_pair_and_individual_policy() {
    use crate::voice::{Context, Feature, Provider};
    let mut s = Settings::default();
    s.toggle_language("fr").unwrap();
    s.primary_language("fr").unwrap();
    assert_eq!(&s.languages[..2], ["fr", "ko"]);
    s.toggle_language("ko").unwrap();
    s.toggle_language("en").unwrap();
    assert!(s.toggle_language("fr").is_err());
    let p = s.profiles.get_mut("terminal").unwrap();
    p.cloud = true;
    p.cloud_prediction = true;
    p.context = ContextScope::Full;
    let policy = p.policy("terminal");
    let fields = Context {
        full: Some("text"),
        ..Default::default()
    };
    assert_eq!(
        policy
            .plan(Feature::Prediction, "terminal", false, &fields)
            .unwrap(),
        (Provider::Byok, Some("text"))
    );
    assert_eq!(
        policy
            .plan(Feature::Voice, "terminal", false, &fields)
            .unwrap()
            .0,
        Provider::Local
    );
    assert!(policy
        .plan(Feature::Prediction, "terminal", true, &fields)
        .is_err());
    let backup = Settings::restore(&s.backup().unwrap()).unwrap();
    assert!(!backup.profiles["terminal"].cloud_prediction);
    assert_eq!(backup.profiles["terminal"].context, ContextScope::None);
    assert!(s
        .install_extension(r#"{"profiles":{"app":{"cloud_voice":true}}}"#)
        .is_err());
}
#[test]
fn categorized_tools_clipboard_controls_and_functions() {
    let mut s = Settings::default();
    s.add_snippet("hi", "안녕하세요.").unwrap();
    assert!(s.add_snippet("hi", "duplicate").is_err());
    assert!(s.emoji("rocket").contains(&"🚀".to_owned()));
    assert!(s.symbols("화살표").contains(&"→".to_owned()));
    assert!(!s.emoji("화살표").contains(&"→".to_owned()));
    s.record_emoji("🚀");
    assert_eq!(s.emoji("")[0], "🚀");
    let mut clips = Clipboard::default();
    s.clipboard_enabled = true;
    clips.copy(&s, "secret", true, 1);
    clips.copy(&s, "normal", false, 2);
    assert!(clips.pin(&s, "normal", true, 3));
    assert!(clips.is_pinned("normal"));
    assert!(clips.remove("normal"));
    assert!(clips.search(&s, "", 4).is_empty());
    clips.copy(&s, "new", false, 4);
    clips.clear();
    assert!(clips.search(&s, "", 4).is_empty());
    let p = s.profiles.get_mut("coding").unwrap();
    p.set_functions("Ctrl, Alt, Tab").unwrap();
    assert_eq!(p.functions, ["Ctrl", "Alt", "Tab"]);
    assert!(p.set_functions("Ctrl,,Tab").is_err());
}

#[test]
fn space_and_theme_roundtrip() {
    let mut s = Settings::default();
    assert!(s.theme.dark_for(true));
    assert!(!s.theme.dark_for(false));
    assert_eq!(s.theme.accent_rgb(), 0x5645d4);
    s.theme.dark = Some(false);
    assert!(!s.theme.dark_for(true));
    s.gestures.insert("up".into(), "symbols".into());
    for mode in ["language", "disabled", "cursor"] {
        s.set_space_gesture(mode).unwrap();
        assert!(s.set_space_gesture("exec").is_err());
        let loaded = Settings::restore(&s.backup().unwrap()).unwrap();
        assert_eq!(loaded.gestures["space"], mode);
        assert_eq!(loaded.gestures["up"], "symbols");
        assert_eq!(s.theme, loaded.theme);
    }
    s.gestures.insert("space".into(), "other".into());
    assert!(s.validate().is_err());
}
#[test]
fn correction_model_ids_are_bounded() {
    let mut s = Settings::default();
    for id in ["", "../../bad", "Bad", "주입", &"a".repeat(65)] {
        s.profiles.get_mut("coding").unwrap().correction_model = Some(id.into());
        assert!(s.validate().is_err());
    }
    s.profiles.get_mut("coding").unwrap().correction_model = Some("local-1_std".into());
    assert!(s.validate().is_ok());
}

#[test]
fn all_locale_pair_roundtrip() {
    let mut s = Settings::default();
    assert_eq!(crate::locale::catalogue().len(), 43);
    for locale in crate::locale::catalogue() {
        if !s.languages.iter().any(|l| l == locale.id) {
            s.toggle_language(locale.id).unwrap();
        }
        s.primary_language(locale.id).unwrap();
        assert_eq!(s.languages[0], locale.id);
    }
    s.primary_language("en@dv").unwrap();
    s.primary_language("ar").unwrap();
    let loaded = Settings::restore(&s.backup().unwrap()).unwrap();
    assert_eq!(&loaded.languages[..2], ["ar", "en@dv"]);
    assert_eq!(loaded.languages, s.languages);
    for invalid in ["ar", "unknown", ""] {
        let mut bad = loaded.clone();
        bad.languages.push(invalid.into());
        assert!(bad.validate().is_err());
    }
}
