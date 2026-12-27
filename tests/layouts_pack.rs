use gauss_keyboard::layouts::{ChordState, LayoutPack};

const INPUT: &str = r#"{
 "id":"demo-old",
 "sequences":[
   {"keys":"k","output":"ᄀ","after_vowel":"ᆨ"},
   {"keys":"a","output":"ᅡ"},
   {"keys":"aa","output":"ᆞ"},
   {"keys":"n","output":"ᄂ","after_vowel":"ᆫ"},
   {"keys":"h","output":"ᄒ"},
   {"keys":"x","output":"ᄉ","after_initial":"ᅵ","after_vowel":"ᆺ","after_final":"ᄌ"},
   {"keys":"j","output":"ᇫ"},
   {"keys":"z","output":"가"}
 ],
 "chords":[{"keys":"akn","output":"간"},{"keys":"ak","output":"가"}]
}"#;

#[test]
fn sequence_and_galmadeuli_preserve_unmatched_text() {
    let pack = LayoutPack::from_json(INPUT.as_bytes()).unwrap();
    assert_eq!(pack.id(), "demo-old");
    assert_eq!(pack.compose("kan kak hax kanxa kx"), "간 각 핫 간자 기");
    assert_eq!(pack.compose("z!🌟kan"), "가!🌟간");
    assert_eq!(pack.compose("k"), "ᄀ");
    assert_eq!(pack.compose("ka"), "가");
    assert_eq!(pack.compose("kaa"), "ᄀᆞ");
    assert_eq!(pack.compose("kaaj"), "ᄀᆞᇫ");
    assert_eq!(pack.compose("kaj"), "가ᇫ");
}
#[test]
fn chords_independent_of_order_and_only_after_release() {
    let pack = LayoutPack::from_json(INPUT.as_bytes()).unwrap();
    assert_eq!(pack.compose_chord("nak").as_deref(), Some("간"));
    assert_eq!(pack.compose_chord("annk"), None);
    assert_eq!(pack.compose_chord("h"), None);
    let mut keys = ChordState::default();
    for key in ['a', 'n', 'k', 'k'] {
        keys.press(key);
    }
    assert_eq!(keys.release('n', &pack), None);
    assert_eq!(keys.release('k', &pack), None);
    assert_eq!(keys.release('a', &pack).as_deref(), Some("간"));
    assert_eq!(keys.release('a', &pack), None);
    keys.press('k');
    keys.cancel();
    keys.press('a');
    assert_eq!(keys.release('a', &pack), None);
}
#[test]
fn reject_ambiguous_unsafe_and_unbounded_data() {
    for bad in [
        r#"{"id":"a"}"#,
        r#"{"id":"a","sequences":[{"keys":"","output":"나"}]}"#,
        r#"{"id":"a","sequences":[{"keys":"a","output":"나","exec":"bad"}]}"#,
        r#"{"id":"a","sequences":[{"keys":"a","output":"나"},{"keys":"a","output":"너"}]}"#,
        r#"{"id":"a","chords":[{"keys":"ab","output":"가"},{"keys":"ba","output":"나"}]}"#,
        r#"{"id":"a","chords":[{"keys":"ab","output":"\n"}]}"#,
        r#"{"id":"../a","sequences":[{"keys":"a","output":"나"}]}"#,
    ] {
        assert!(LayoutPack::from_json(bad.as_bytes()).is_err(), "{bad}");
    }
    let padded = format!("{INPUT}{}", " ".repeat(256 * 1024));
    assert!(LayoutPack::from_json(padded.as_bytes()).is_err());
}
