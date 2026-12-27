use gauss_keyboard::layouts::{Layout, LayoutComposer};
fn typed(id: &str, raw: &str) -> String {
    let mut c = LayoutComposer::new(Layout::parse(id).unwrap());
    raw.chars().for_each(|k| c.push(k));
    c.text()
}
#[test]
fn labels_follow_the_physical_key() {
    for (id, k, expect) in [
        ("3-91", 'k', 'ㄱ'),
        ("3-91", 'Y', '5'),
        ("Dvorak", 'R', 'P'),
        ("Workman", 'R', 'W'),
        ("Cheonjiin", '4', 'ㄱ'),
        ("Naratgul", '3', 'ㅏ'),
        ("3m-Anmatae", 't', 'ㅎ'),
    ] {
        assert_eq!(Layout::parse(id).unwrap().key_label(k), Some(expect));
    }
    assert_eq!(Layout::Cheonjiin.key_label('a'), None);
}
#[test]
fn anmatae_supports_roles_and_chords() {
    assert_eq!(typed("3m-Anmatae", "tjmfi."), "한글");
    let layout = Layout::parse("3m-Anmatae").unwrap();
    assert_eq!(layout.compose_chord("mjt").as_deref(), Some("한"));
    assert_eq!(layout.compose_chord("f.i").as_deref(), Some("글"));
    assert!(layout.compose_chord("fjkt").is_none());
    assert!(layout.compose_chord("fft").is_none());
}
#[test]
fn repeated_phone_keys_separate_after_exact_threshold() {
    let mut c = LayoutComposer::new(Layout::Cheonjiin);
    for (k, t) in [('4', 200), ('1', 300), ('2', 405), ('4', 440), ('4', 1040)] {
        c.push_at(k, t);
    }
    assert_eq!(c.text(), "각ㄱ");
    c.backspace();
    assert_eq!(c.text(), "각");
}

#[test]
fn p3_and_shin_p2_choose_vowel_or_final_by_context() {
    for layout in ["3-P3", "Sin3-P2"] {
        assert_eq!(typed(layout, "mfskgw"), "한글");
        assert_eq!(typed(layout, "kff"), "갚");
        assert_eq!(typed(layout, "kkf"), "까");
        assert_eq!(typed(layout, "mfs!"), "한!");
    }
    assert_eq!(typed("3-P3", "kt kr kfc"), "개 거 갇");
    assert_eq!(typed("Sin3-P2", "kt kr kfc"), "겨 거 각");
}
