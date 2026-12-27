use gauss_keyboard::{dictionary::bundled, language::LanguageEngine};

#[test]
fn isolated_nfc_and_swipe() {
    let dictionary = bundled("fr", "café\t200\ncaféine\t80\nbonjour\t10\n".as_bytes()).unwrap();
    let e = LanguageEngine::from_dictionary("fr", &dictionary);
    assert_eq!(e.suggest("cafe\u{301}").first().unwrap(), "café");
    assert_eq!(e.swipe("cafe\u{301}").first().unwrap(), "café");
    assert_eq!(e.correct("bonjuor").as_deref(), Some("bonjour"));
    assert!(!e.suggest("keyb").iter().any(|x| x == "keyboard"));
    assert!(LanguageEngine::for_locale("not-a-locale").is_err());
}

#[test]
fn private_input_never_reorders_candidates() {
    let d = bundled("en", b"keyboard\t5\nkeypad\t4\n").unwrap();
    let mut e = LanguageEngine::from_dictionary("en", &d);
    let before = e.suggest("key");
    e.learn("keypad keypad keypad", true);
    assert_eq!(e.suggest("key"), before);
    e.learn("keypad keypad keypad", false);
    assert_eq!(e.suggest("key").first().unwrap(), "keypad");
}

#[test]
fn learned_decomposed_text_updates_normalized_word() {
    let d = bundled("fr", "café\t1\ncafe\t2\n".as_bytes()).unwrap();
    let mut e = LanguageEngine::from_dictionary("fr", &d);
    e.learn("cafe\u{301} cafe\u{301}", false);
    assert_eq!(e.suggest("caf").first().unwrap(), "café");
}

fn scoped(locale: &str, rows: &str) -> LanguageEngine {
    LanguageEngine::from_dictionary(locale, &bundled(locale, rows.as_bytes()).unwrap())
}

#[test]
fn identifiers_are_not_spelling_prompts() {
    let e = scoped("en", "alice\t2\ntom\t20\ntomorrow\t1\n");
    for token in ["@alice", "tom@", "tom1", "tom_", "alice.io"] {
        assert!(e.suggest(token).is_empty(), "{token}");
        assert_eq!(e.correct(token), None);
    }
    assert_eq!(e.suggest("tom")[0], "tomorrow");
}

#[test]
fn localized_case_and_punctuation() {
    for id in ["tr", "az"] {
        let e = scoped(id, "ışık\t7\nistiyorum\t5\n");
        assert_eq!(e.suggest("IŞ")[0], "ışık");
        assert_eq!(e.suggest("İST")[0], "istiyorum");
    }
    let fr = scoped("fr", "aujourd'hui\t7\n");
    assert_eq!(fr.suggest("aujourd’")[0], "aujourd'hui");
    assert_eq!(scoped("en", "can't\t1\n").suggest("canʼ")[0], "can't");
}

#[test]
fn glide_cannot_commit_foreign_script() {
    let mut e = scoped("ko", "keyboard\t4\n안녕\t2\n");
    e.learn("hello hello", false);
    assert!(e.swipe("keyboard").is_empty());
    assert!(e.swipe("hello").is_empty());
    assert_eq!(e.swipe("dkssud")[0], "안녕");
    let sr = scoped("sr", "hvala\t20\nхвала\t1\n");
    assert!(sr.swipe("hvala").is_empty());
    assert_eq!(sr.swipe("хвала")[0], "хвала");
}
