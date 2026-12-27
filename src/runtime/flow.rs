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
    assert_eq!(text, "한글 keyboard");
    assert_eq!(
        send(&mut s, &mut text, &mut pending, PreviewDelete(1)),
        "keyboard"
    );
    assert_eq!(text, "한글 keyboard");
    send(&mut s, &mut text, &mut pending, DeleteWords(1));
    assert_eq!(text, "한글 ");
    send(&mut s, &mut text, &mut pending, Undo);
    assert_eq!(text, "한글 keyboard");
    s.focus(2, "preview", "general", true);
    assert!(s.candidates().is_empty());
    assert!(s.dispatch(Undo, None, &mut text, &mut pending).is_err());
    assert_eq!(text, "한글 keyboard");
}

#[test]
fn glide_backspace_restores_choices_without_retyping() {
    let mut s = Session::default();
    let (mut text, mut pending) = (String::new(), String::new());
    s.focus(1, "preview", "general", false);
    send(&mut s, &mut text, &mut pending, Glide("keuyboaard".into()));
    assert_eq!(text, "keyboard");
    send(&mut s, &mut text, &mut pending, Key("Backspace".into()));
    assert_eq!(text, "");
    assert!(s.candidates().contains(&"keyboard".into()));
    send(
        &mut s,
        &mut text,
        &mut pending,
        SelectSuggestion("keyboard".into()),
    );
    assert_eq!(text, "keyboard");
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
    assert!(s.suggest("gausslex").contains(&"gausslexeme".to_string()));
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
