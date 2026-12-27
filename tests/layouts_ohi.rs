use gauss_keyboard::layouts::{Layout, LayoutComposer};

fn text(name: &str, raw: &str) -> String {
    let mut c = LayoutComposer::new(Layout::parse(name).expect("named layout"));
    raw.chars().for_each(|k| c.push(k));
    c.text()
}
#[test]
fn final_three_set_has_distinct_clusters_and_punctuation() {
    assert_eq!(text("3-91", "mfskgw"), "한글");
    assert_eq!(text("3-91", "kfE kfD kfT kfV kf@"), "갅 갋 갌 갃 갉");
    assert_eq!(text("3-91", "YUIOPHJKL:"), "5678901234");
    assert_eq!(text("3-91", "kfR kG BNM"), "갏 걔 ?-\"");
    assert_eq!(text("3-91", "B!"), "?ㄲ");
    assert_eq!(text("3-90", "kfD"), "갉");
    assert_eq!(text("2-KSX5002", "gksrmf"), "한글");
}
#[test]
fn english_layouts_preserve_case_and_non_ascii() {
    assert_eq!(text("QWERTY", "qWe!한글"), "qWe!한글");
    assert_eq!(text("Dvorak", "qwerty QWERTY"), "',.pyf \"<>PYF");
    assert_eq!(text("Colemak", "qwerty QWERTY"), "qwfpgj QWFPGJ");
    assert_eq!(text("Workman", "qwerty QWERTY"), "qdrwbj QDRWBJ");
}
#[test]
fn timed_taps_are_reversible_without_losing_delayed_vowels() {
    let mut c = LayoutComposer::new(Layout::Cheonjiin);
    c.push_at('4', 0);
    c.push_at('4', 599);
    assert_eq!(c.text(), "ㅋ");
    c.push_at('4', 1199);
    assert_eq!(c.text(), "ㅋㄱ");
    c.backspace();
    c.push_at('1', 2500);
    c.push_at('2', 2550);
    assert_eq!(c.text(), "카");
    let mut n = LayoutComposer::new(Layout::Naratgul);
    n.push_at('3', 1);
    n.push_at('3', 601);
    assert_eq!(n.text(), "ㅏㅏ");
    assert_eq!(text("naratgul", "33"), "ㅓ");
    assert_eq!(text("cheonjiin", "4|4"), "ㄱㄱ");
}
#[test]
fn filter_raw_keys_before_composition() {
    assert!(Layout::Sebeolsik390.accepts(';'));
    assert!(Layout::Cheonjiin.accepts('4'));
    assert!(!Layout::Cheonjiin.accepts('A'));
    assert!(Layout::Naratgul.accepts('*'));
    assert!(!Layout::Dubeolsik.accepts('1'));
}
