use super::*;
use crate::keyboard::Action::*;

fn send(
    s: &mut Session,
    text: &mut String,
    pending: &mut String,
    action: crate::keyboard::Action,
) -> String {
    s.dispatch(action, None, text, pending).unwrap()
}

#[test]
fn keyboard_preview_matches_composition_and_clears_on_focus_loss() {
    let (mut s, mut text, mut pending) = (Session::default(), String::new(), String::new());
    s.focus(1, "preview", "general", false);
    assert!(s.is_korean());
    send(&mut s, &mut text, &mut pending, Text("gksrmf".into()));
    assert_eq!(pending, "한글");
    send(&mut s, &mut text, &mut pending, Text(" ".into()));
    assert_eq!(text, "한글 ");
    s.set_korean(false);
    send(&mut s, &mut text, &mut pending, Text("keyb".into()));
    assert!(s.candidates().contains(&"keyboard".into()));
    send(
        &mut s,
        &mut text,
        &mut pending,
        SelectSuggestion("keyboard".into()),
    );
    assert_eq!(text, "한글 keyboard ");
    assert_eq!(
        send(&mut s, &mut text, &mut pending, PreviewDelete(1)),
        "keyboard "
    );
    assert_eq!(text, "한글 keyboard ");
    send(&mut s, &mut text, &mut pending, DeleteWords(1));
    assert_eq!(text, "한글 ");
    send(&mut s, &mut text, &mut pending, Undo);
    assert_eq!(text, "한글 keyboard ");
    s.focus(2, "preview", "general", true);
    assert!(s.candidates().is_empty());
    assert!(s.dispatch(Undo, None, &mut text, &mut pending).is_err());
    assert_eq!(text, "한글 keyboard ");
}

#[test]
fn glide_backspace_restores_choices_without_retyping() {
    let mut s = Session::default();
    let (mut text, mut pending) = (String::new(), String::new());
    s.focus(1, "preview", "general", false);
    s.set_language("en").unwrap();
    send(&mut s, &mut text, &mut pending, Glide("keuyboaard".into()));
    assert_eq!(text, "keyboard ");
    send(&mut s, &mut text, &mut pending, Key("Backspace".into()));
    assert_eq!(text, "");
    assert!(s.candidates().contains(&"keyboard".into()));
    send(
        &mut s,
        &mut text,
        &mut pending,
        SelectSuggestion("keyboard".into()),
    );
    assert_eq!(text, "keyboard ");
}

#[test]
fn english_auto_spacing_punctuation_collapse_and_non_spaced_suppression() {
    let mut s = Session::default();
    let (mut text, mut pending) = (String::new(), String::new());
    s.focus(1, "notes", "text", false);
    s.set_language("en").unwrap();

    // Consecutive English glides auto-space between words
    send(&mut s, &mut text, &mut pending, Glide("keuyboaard".into()));
    send(&mut s, &mut text, &mut pending, Glide("keuyboaard".into()));
    assert_eq!(text, "keyboard keyboard ");

    // Closing punctuation collapses the auto-inserted trailing space
    send(&mut s, &mut text, &mut pending, Text(".".into()));
    assert_eq!(text, "keyboard keyboard.");

    // Suggestion + closing punctuation collapses trailing space
    text.clear();
    send(&mut s, &mut text, &mut pending, Text("keyb".into()));
    send(
        &mut s,
        &mut text,
        &mut pending,
        SelectSuggestion("keyboard".into()),
    );
    assert_eq!(text, "keyboard ");
    send(&mut s, &mut text, &mut pending, Text(",".into()));
    assert_eq!(text, "keyboard,");

    // URL/email category suppresses auto-spacing
    text.clear();
    s.focus(2, "browser", "url", false);
    s.set_language("en").unwrap();
    send(&mut s, &mut text, &mut pending, Text("keyb".into()));
    send(
        &mut s,
        &mut text,
        &mut pending,
        SelectSuggestion("keyboard".into()),
    );
    assert_eq!(text, "keyboard");

    // Coding profile suppresses auto-spacing
    text.clear();
    s.focus(3, "terminal", "terminal", false);
    s.set_language("en").unwrap();
    assert!(!s.allows_auto_space());

    // Non-spaced CJK (Japanese) suppresses auto-spacing
    let mut ja = Session::new(Settings {
        languages: vec!["ja".into()],
        ..Settings::default()
    });
    ja.focus(4, "notes", "text", false);
    assert!(!ja.allows_auto_space());
}

#[test]
fn physical_key_flushes_pending_composition_and_hides_unless_pinned() {
    let mut s = Session::default();
    s.focus(1, "notes", "text", false);
    s.show();
    assert!(s.visible());
    assert_eq!(s.push('r').preedit, "ㄱ");
    assert_eq!(s.push('k').preedit, "가");

    // Physical keyboard activity hides OSK and flushes pending Hangul composition
    s.physical_key();
    assert!(!s.visible());
    assert_eq!(s.commit().commit, "");

    // Pinned OSK stays visible on physical key, but still flushes pending composition
    s.pin(true);
    assert!(s.visible());
    assert_eq!(s.push('r').preedit, "ㄱ");
    s.physical_key();
    assert!(s.visible());
    assert_eq!(s.commit().commit, "");
}

#[test]
fn correction_and_restore_preserve_literal_in_terminal() {
    let (mut s, mut text, mut pending) = (Session::default(), String::new(), String::new());
    s.focus(1, "preview", "chat", false);
    s.set_korean(false);
    send(&mut s, &mut text, &mut pending, Text("keybaord ".into()));
    assert_eq!(text, "keyboard ");
    send(&mut s, &mut text, &mut pending, Undo);
    assert_eq!(text, "keybaord ");
    s.focus(2, "terminal", "terminal", false);
    send(&mut s, &mut text, &mut pending, Text("keybaord ".into()));
    assert_eq!(text, "keybaord keybaord ");
}
#[test]
fn mobile_profile_drives_digits() {
    let mut settings = Settings::default();
    settings.profiles.insert(
        "phone".into(),
        Profile {
            layout: "cheonjiin".into(),
            ..Profile::default()
        },
    );
    let mut s = Session::new(settings);
    s.focus(5, "phone", "", false);
    let (mut sample, mut pending) = (String::new(), String::new());
    send(&mut s, &mut sample, &mut pending, Text("412".into()));
    assert_eq!(pending, "가");
}

#[test]
fn saved_words_exclude_sensitive_private_and_stale_fields() {
    let dir = std::env::temp_dir().join(format!("gauss-rt-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("personal.json");
    let (mut text, mut pending) = (String::new(), String::new());
    {
        let mut s = Session::default();
        s.enable_personal_at(path.clone()).unwrap();
        s.focus(1, "normal", "", false);
        s.set_korean(false);
        send(
            &mut s,
            &mut text,
            &mut pending,
            Text("gausslexeme obsoletetoken".into()),
        );
        s.focus(2, "password", "", true);
        send(&mut s, &mut text, &mut pending, Text(" secretword ".into()));
        s.focus(3, "terminal", "terminal", false);
        send(&mut s, &mut text, &mut pending, Text("codeterm ".into()));
    }
    let data = std::fs::read_to_string(&path).unwrap();
    assert!(data.contains("gausslexeme"));
    for secret in ["secretword", "codeterm", "obsoletetoken"] {
        assert!(!data.contains(secret));
    }
    let mut s = Session::default();
    s.enable_personal_at(path.clone()).unwrap();
    s.focus(1, "normal", "", false);
    assert!(s.suggest("gausslex").is_empty());
    s.set_language("en").unwrap();
    assert!(s.suggest("gausslex").contains(&"gausslexeme".to_string()));
    drop(s);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conversion_public_static_selection_and_privacy_reset() {
    for (id, keys, expected) in [
        ("ja", "nihon", "日本"),
        ("pinyin", "nihao", "你好"),
        ("chewing", "ㄋㄧㄏㄠ", "你好"),
    ] {
        let mut s = Session::new(Settings {
            languages: vec![id.into()],
            ..Default::default()
        });
        let (mut text, mut pending) = (String::new(), String::new());
        s.update_desktop(false, false, Some(1), false, None, false);
        send(&mut s, &mut text, &mut pending, Text(keys.into()));
        assert!(text.is_empty() && !pending.is_empty(), "{id}");
        assert!(s.candidates().contains(&expected.into()), "{id}");
        send(
            &mut s,
            &mut text,
            &mut pending,
            SelectSuggestion(expected.into()),
        );
        assert_eq!(text, expected);
        assert!(pending.is_empty() && s.restricted() && !s.allows_cloud());
        send(&mut s, &mut text, &mut pending, Text(keys.into()));
        send(&mut s, &mut text, &mut pending, Key("Backspace".into()));
        assert_eq!(text, expected);
        s.push(keys.chars().last().unwrap());
        assert_eq!(s.push(' ').commit, expected);
        for c in keys.chars() {
            s.push(c);
        }
        s.focus(2, "", "", true);
        assert!(s.candidates().is_empty() && s.commit().commit.is_empty());
        assert_eq!(s.push('q').commit, "q");
        s.focus(3, "", "", false);
        s.push('q');
        s.set_locked(true);
        s.set_locked(false);
        s.focus(4, "", "", false);
        assert!(s.commit().commit.is_empty());
    }
}

#[test]
fn registry_rejects_invalid_and_normalizes_direct_input() {
    let mut s = Session::new(Settings {
        languages: vec!["fr".into(), "xx".into()],
        ..Default::default()
    });
    s.focus(1, "app", "", false);
    assert!(s.set_language("xx").is_err());
    let (mut text, mut pending) = (String::new(), String::new());
    send(&mut s, &mut text, &mut pending, Text("e\u{301}".into()));
    assert_eq!(text, "é");
}

#[test]
fn every_registered_language_is_selectable_and_async_dictionary_is_scoped() {
    let languages: Vec<String> = crate::locale::catalogue()
        .iter()
        .map(|l| l.id.to_string())
        .collect();
    assert_eq!(languages.len(), 43);
    let mut s = Session::new(Settings {
        languages: languages.clone(),
        ..Default::default()
    });
    s.focus(1, "app", "", false);
    for id in &languages {
        s.set_language(id).unwrap();
        assert_eq!(s.language(), id);
        assert_eq!(s.is_rtl(), crate::locale::lookup(id).unwrap().rtl);
    }
    assert_eq!(s.settings.languages, languages);
    s.set_language("en").unwrap();
    let dict = crate::dictionary::bundled("en", b"qxyzruntime\t42\n").unwrap();
    let model = LanguageEngine::from_dictionary("en", &dict);
    assert!(s.install_dictionary("fr", model.clone()).is_err());
    s.install_dictionary("en", model).unwrap();
    assert!(s.suggest("qxyz").contains(&"qxyzruntime".into()));
    s.reload_dictionary().unwrap();
    assert!(!s.suggest("qxyz").contains(&"qxyzruntime".into()));
    assert!(s
        .try_replace_settings(Settings {
            languages: vec!["invalid".into()],
            ..Default::default()
        })
        .is_err());
    assert_eq!(s.language(), "en");
}
#[test]
fn failed_optional_model_is_not_a_cache_hit() {
    let mut s = Session::default();
    s.focus(1, "app", "", false);
    s.profile.correction_model = Some("gauss-missing-runtime-fixture".into());
    s.refresh_correction();
    assert!(s.correction_key.is_none());
}
#[test]
fn language_switch_preserves_last_syllable_and_restricts_swipe() {
    let mut s = Session::default();
    s.focus(1, "app", "", false);
    let (mut text, mut pending) = (String::new(), String::new());
    assert!(s
        .dispatch(Glide("keuyboaard".into()), None, &mut text, &mut pending)
        .is_err());
    s.push('r');
    s.push('k');
    assert_eq!(s.set_language("en").unwrap().commit, "가");
}

#[test]
fn primary_change_waits_for_preedit_commit() {
    let mut s = Session::default();
    s.focus(1, "editor", "", false);
    s.push('r');
    s.push('k');
    s.replace_settings(Settings {
        languages: vec!["en".into(), "ko".into()],
        ..Default::default()
    });
    assert_eq!(s.set_language("en").unwrap().commit, "가");
    assert!(s.commit().commit.is_empty());
}
#[test]
fn dictionary_updates_preserve_learning_and_refuse_stale_locale_results() {
    let mut s = Session::default();
    s.focus(1, "test", "", false);
    s.set_language("en").unwrap();
    s.record("xyzaapersonal", false);
    let epoch = s.dictionary_epoch();
    s.install_dictionary_at("en", epoch, LanguageEngine::empty())
        .unwrap();
    assert!(s.suggest("xyzaa").contains(&"xyzaapersonal".into()));
    assert!(s
        .install_dictionary_at("en", epoch, LanguageEngine::empty())
        .is_err());
    s.reload_dictionary().unwrap();
    assert!(s.suggest("xyzaa").contains(&"xyzaapersonal".into()));
    let previous = s.dictionary_epoch();
    s.set_language("ko").unwrap();
    assert!(s.suggest("xyzaa").is_empty());
    s.set_language("en").unwrap();
    assert!(s
        .install_dictionary_at("en", previous, LanguageEngine::empty())
        .is_err());
    assert!(s.suggest("xyzaa").contains(&"xyzaapersonal".into()));
}

#[test]
fn xim_only_exposes_static_converted_words() {
    let mut s = Session::new(Settings {
        languages: vec!["pinyin".into()],
        ..Settings::default()
    });
    s.update_desktop(false, false, Some(1), true, None, false);
    assert!(!s.allows_static_conversion());
    s.xim = true;
    assert!(s.allows_static_conversion() && s.restricted());
    for c in "nihao".chars() {
        assert!(s.push(c).commit.is_empty());
    }
    let words = s.candidates();
    assert!(words.contains(&"你好".into()));
    assert!(!words.contains(&"nihao".into()));
    assert!(!s.allows_cloud() && !s.allows_manual_profile());
    let mut sample = String::new();
    let mut pending = String::new();
    assert!(s
        .dispatch(
            SelectSuggestion("nihao".into()),
            None,
            &mut sample,
            &mut pending
        )
        .is_err());
    send(
        &mut s,
        &mut sample,
        &mut pending,
        SelectSuggestion("你好".into()),
    );
    assert_eq!(sample, "你好");
    s.set_locked(true);
    assert!(!s.allows_static_conversion());
    s.set_locked(false);
    s.focus(2, "password", "", true);
    assert_eq!(s.push('n').commit, "n");
}
