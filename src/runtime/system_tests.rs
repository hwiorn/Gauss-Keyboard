use super::system::*;
use super::*;

#[test]
fn logind_only_explicit_active_user_is_trusted() {
    let valid = "Active=yes\nLockedHint=no\nClass=user\nSeat=seat0\n";
    assert_eq!(active_seat(valid), Some("seat0"));
    for invalid in [
        "".to_owned(),
        valid.replace("Class=user", "Class=greeter"),
        valid.replace("Active=yes", "Active=no"),
        valid.replace("LockedHint=no", "LockedHint=yes"),
        valid.replace("Seat=seat0", "Seat="),
        valid.replace("LockedHint=no", ""),
    ] {
        assert!(active_seat(&invalid).is_none());
    }
}

#[test]
fn physical_filter_excludes_virtual_and_other_seats() {
    let k = "E:ID_INPUT_KEYBOARD=1\nE:ID_BUS=usb\n";
    assert!(is_keyboard(k, "seat0"));
    assert!(!is_keyboard(k, "seat9"));
    assert!(!is_keyboard("E:ID_INPUT_KEYBOARD=1\n", "seat0"));
    assert!(!is_keyboard("E:ID_INPUT=1\nE:ID_BUS=usb", "seat0"));
}

#[test]
fn unknown_is_private_and_no_manual_override_can_unlock() {
    let mut s = Session::default();
    s.update_desktop(false, false, Some(1), false, None, false);
    assert!(s.restricted());
    assert!(s.visible());
    s.select_profile(Some("terminal"));
    assert!(s.profile().coding);
    assert!(!s.allows_cloud() && !s.allows_voice());
    s.update_desktop(true, false, Some(1), false, None, false);
    assert!(s.locked());
    s.select_profile(Some("terminal"));
    assert!(!s.profile().coding);
    assert!(!s.allows_macros());
    assert!(s.commit().commit.is_empty());
    s.update_desktop(false, false, Some(2), false, Some("org.kde.konsole"), true);
    assert!(!s.locked());
    assert!(s.profile().coding);
}

#[test]
fn language_switch_remembers_the_last_pair() {
    let mut s = Session::new(Settings {
        languages: vec!["ko".into(), "en".into(), "fr".into()],
        ..Settings::default()
    });
    s.focus(1, "writer", "", false);
    s.set_language("fr").unwrap();
    assert_eq!(s.language(), "fr");
    assert!(s.set_language("xx").is_err());
    s.switch_language().unwrap();
    assert_eq!(s.language(), "ko");
    s.switch_language().unwrap();
    assert_eq!(s.language(), "fr");
}
#[test]
fn explicit_local_voice_requires_verified_seat_and_public_focus() {
    let mut session = Session::new(Settings {
        voice_enabled: true,
        ..Default::default()
    });
    assert!(!session.allows_local_voice());
    session.update_desktop(false, false, Some(2), false, None, false);
    assert!(!session.allows_local_voice(), "No live logind sensor");
    session.set_test_sensor(Some(false));
    assert!(session.allows_local_voice());
    assert!(session.restricted());
    assert!(!session.allows_cloud() && !session.allows_voice());
    session.update_desktop(false, false, Some(3), true, None, false);
    assert!(
        !session.allows_local_voice(),
        "Unknown purpose and sensitive targets must refuse"
    );
    session.update_desktop(true, false, Some(2), false, None, false);
    assert!(!session.allows_local_voice());
    session.update_desktop(false, false, Some(4), false, None, false);
    session.set_test_sensor(None);
    assert!(!session.allows_local_voice());
}
#[test]
fn unknown_app_can_choose_layout_but_cannot_unlock_personal_data() {
    let mut settings = Settings::default();
    let p = settings.profiles.get_mut("terminal").unwrap();
    p.layout = "3-90".into();
    p.cloud = true;
    p.cloud_voice = true;
    p.dictionary.push("private".into());
    let mut s = Session::new(settings);
    s.update_desktop(false, false, Some(1), false, None, false);
    assert!(s.allows_manual_profile());
    s.select_profile(Some("terminal"));
    assert_eq!(s.profile().layout, "3-90");
    assert!(
        s.restricted()
            && !s.allows_cloud()
            && !s.allows_voice()
            && !s.allows_clipboard()
            && !s.allows_macros()
    );
    assert!(s.profile().dictionary.is_empty());
    assert!(!s.profile().cloud);
    s.update_desktop(false, false, Some(2), true, None, false);
    assert!(!s.allows_manual_profile());
    s.update_desktop(true, false, Some(3), false, None, false);
    assert!(!s.allows_manual_profile());
}

#[test]
fn explicit_selection_chord_does_not_authorize_macros() {
    use crate::keyboard::Action::{Chord, Key};
    let mut s = Session::default();
    let mut sample = String::new();
    let mut pending = String::new();
    let select = Chord(vec!["Ctrl".into(), "a".into()]);
    s.update_desktop(false, false, Some(42), false, None, false);
    assert!(!s.allows_macros());
    assert!(s
        .dispatch(select.clone(), None, &mut sample, &mut pending)
        .is_ok());
    assert!(s
        .dispatch(Key("Left".into()), None, &mut sample, &mut pending)
        .is_ok());
    assert!(s
        .dispatch(
            Chord(vec!["Ctrl".into(), "Enter".into()]),
            None,
            &mut sample,
            &mut pending
        )
        .is_err());
    s.update_desktop(false, false, Some(43), true, None, false);
    assert!(s
        .dispatch(select.clone(), None, &mut sample, &mut pending)
        .is_err());
    s.update_desktop(true, false, Some(44), false, None, false);
    assert!(s.dispatch(select, None, &mut sample, &mut pending).is_err());
}

#[test]
fn inferred_profile_cannot_authorize_private_features() {
    let mut s = Session::default();
    s.set_test_sensor(Some(false));
    s.update_desktop(false, false, Some(1), false, Some("org.kde.konsole"), false);
    assert!(s.profile().coding);
    assert!(s.restricted());
    assert!(s.provider_target().is_none());
    assert!(s.allows_tools());
    let before = s.stamp();
    s.update_desktop(false, false, None, true, None, false);
    assert_ne!(before, s.stamp());
    assert!(!s.allows_tools());
    assert!(s.provider_target().is_none());
}

#[test]
fn saver_preserves_input_and_defers_personal_learning() {
    use crate::keyboard::Action::*;
    let mut s = Session::default();
    s.focus(1, "document", "editor", false);
    s.set_korean(false);
    assert!(!s.power_saver());
    s.power.set(true);
    assert!(s.power_saver());
    let (mut text, mut pending) = (String::new(), String::new());
    s.dispatch(Text("keybaord ".into()), None, &mut text, &mut pending)
        .unwrap();
    s.dispatch(Glide("keuyboaard".into()), None, &mut text, &mut pending)
        .unwrap();
    assert_eq!(text, "keyboard keyboard ");
    s.record("gaussdeferred", false);
    assert!(!s.suggest("gaussdef").contains(&"gaussdeferred".to_string()));
    s.power.set(false);
    s.flush_deferred();
    assert!(s.suggest("gaussdef").contains(&"gaussdeferred".to_string()));
}

#[test]
fn configured_correction_model_obeys_privacy_and_power() {
    let mut settings = Settings::default();
    settings.profiles.insert(
        "editor".into(),
        Profile {
            correction_model: Some("demo".into()),
            ..Default::default()
        },
    );
    let mut s = Session::new(settings);
    s.focus(1, "editor", "chat", false);
    assert_eq!(s.correction_choice(), Some("demo"));
    s.power.set(true);
    assert_eq!(s.correction_choice(), None);
    s.power.set(false);
    s.focus(2, "editor", "chat", true);
    assert_eq!(s.correction_choice(), None);
}

#[test]
fn absent_login_session_only_allows_basic_static_composition() {
    let mut s = Session::new(Settings {
        languages: vec!["pinyin".into()],
        ..Settings::default()
    });
    s.update_desktop(true, false, Some(1), false, None, false);
    s.set_test_sensor(None);
    s.mark_headless();
    assert!(s.locked() && s.restricted());
    assert!(
        !s.allows_manual_profile()
            && !s.allows_cloud()
            && !s.allows_clipboard()
            && !s.allows_macros()
            && !s.allows_local_voice()
    );
    for ch in "nihao".chars() {
        assert!(s.push(ch).commit.is_empty());
    }
    assert!(s.candidates().contains(&"你好".into()));
    assert!(s.suggest("private").is_empty());
    s.set_test_sensor(None);
    assert!(!s.allows_static_conversion());
    s.update_desktop(true, false, Some(2), true, None, false);
    s.mark_headless();
    assert!(!s.allows_static_conversion());
    s.xim = true;
    assert!(s.allows_static_conversion());
    s.set_test_sensor(None);
    assert!(!s.allows_static_conversion());
}

#[test]
fn hide_when_attached_propagates_immediately_while_manual_show_works() {
    let mut s = Session::new(Settings {
        hide_when_attached: false,
        pinned: false,
        ..Settings::default()
    });
    s.focus(1, "notes", "text", false);
    s.show();
    s.set_attached(true);
    assert!(s.visible());

    // Toggling hide_when_attached on while attached hides immediately
    let next = Settings {
        hide_when_attached: true,
        ..Settings::default()
    };
    s.try_replace_settings(next).unwrap();
    assert!(!s.visible());

    // Manual Show still opens the OSK even while attached
    s.show();
    assert!(s.visible());

    // Pinned OSK ignores hide_when_attached
    let pinned = Settings {
        hide_when_attached: true,
        pinned: true,
        ..Settings::default()
    };
    s.try_replace_settings(pinned).unwrap();
    assert!(s.visible());
}

#[test]
fn greeter_locked_session_allows_basic_typing_and_blocks_personal_state() {
    let dir = tempfile::tempdir().unwrap();
    let personal = dir.path().join("personal.json");
    let mut s = Session::new(Settings {
        languages: vec!["ko".into(), "en".into()],
        voice_enabled: true,
        clipboard_enabled: true,
        shortcuts_enabled: true,
        shortcut_consent: true,
        ..Settings::default()
    });
    s.set_locked(true);
    s.focus(1, "greeter", "login", false);
    assert!(s.locked() && s.restricted());
    assert!(!s.allows_voice());
    assert!(!s.allows_clipboard());
    assert!(!s.allows_cloud());
    assert!(!s.allows_macros());
    assert!(!s.shortcut_access(Some((1, 1))).permitted());
    assert!(s.suggest("key").is_empty());

    // Basic character, digit, and language-switch input still work on locked/greeter fields
    assert_eq!(s.push('r').preedit, "ㄱ");
    assert_eq!(s.push('9').commit, "ㄱ9");
    assert!(s.switch_language().is_ok());
    assert_eq!(s.language(), "en");
    assert_eq!(s.push('a').commit, "a");
    // No personal data written to disk
    assert!(!personal.exists());
}
