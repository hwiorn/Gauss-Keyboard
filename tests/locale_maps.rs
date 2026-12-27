use gauss_keyboard::locale::{catalogue, lookup, Mode};
#[test]
fn all_routes_are_explicit() {
    assert_eq!(catalogue().len(), 43);
    for invalid in ["", "ko-extra", "KO", "unknown", "en-US", " ko", "fr_CH"] {
        assert!(lookup(invalid).is_none(), "{invalid}");
    }
    for l in catalogue() {
        let expected = match l.id {
            "ko" => Mode::Korean,
            "chewing" | "pinyin" | "ja" => Mode::Conversion,
            _ => Mode::Direct,
        };
        assert_eq!(l.mode, expected);
        for k in "qwertyuiopasdfghjklzxcvbnm".chars() {
            for shift in [false, true] {
                assert_eq!(
                    l.key(k, shift).is_some(),
                    expected == Mode::Direct,
                    "{} {k}",
                    l.id
                );
            }
        }
        assert!(l.key('🙂', false).is_none());
    }
}
#[test]
fn native_words_can_be_entered() {
    for (id, word) in [
        ("ar", "مرحبا"),
        ("az", "dünya"),
        ("be", "дзякуй"),
        ("bg", "добро"),
        ("bs", "noć"),
        ("ca", "demà"),
        ("cs", "ráno"),
        ("da", "smør"),
        ("de", "grüße"),
        ("el", "κόσμε"),
        ("en", "world"),
        ("en@dv", "type"),
        ("eo", "ĝis"),
        ("es", "mañana"),
        ("fa", "سلام"),
        ("fi", "hyvää"),
        ("fr", "élève"),
        ("fr-ch", "forêt"),
        ("gd", "mòran"),
        ("he", "שלום"),
        ("hr", "noć"),
        ("hu", "köszönöm"),
        ("is", "góðan"),
        ("it", "città"),
        ("lt", "ačiū"),
        ("lv", "rītu"),
        ("mk", "ноќ"),
        ("nb", "vår"),
        ("nl", "één"),
        ("pl", "dziękuję"),
        ("pt", "amanhã"),
        ("ro", "mulțumesc"),
        ("ru", "привет"),
        ("sl", "noč"),
        ("sr", "ноћ"),
        ("sv", "kväll"),
        ("th", "สวัสดี"),
        ("tr", "yarın"),
        ("uk", "привіт"),
    ] {
        let locale = lookup(id).unwrap();
        let mut keys = locale.extras().to_owned();
        for k in 'a'..='z' {
            for shift in [false, true] {
                keys.push(locale.key(k, shift).unwrap());
            }
        }
        for ch in word.chars() {
            assert!(keys.contains(ch), "{id} missing {ch} in {word}");
        }
    }
}
#[test]
fn layout_specific_key_sequences() {
    for (id, press, want) in [
        ("fr", "qz", "aw"),
        ("ru", "ghbdtn", "привет"),
        ("he", "aku", "שלו"),
        ("de", "yz", "zy"),
        ("el", "geia", "γεια"),
        ("ar", "hgsghl", "السلام"),
        ("th", "jkl", "่าส"),
    ] {
        let plane = lookup(id).unwrap();
        assert_eq!(
            press
                .chars()
                .map(|c| plane.key(c, false).unwrap())
                .collect::<String>(),
            want,
            "{id}"
        );
    }
    assert_eq!(lookup("tr").unwrap().key('i', true), Some('I'));
    assert_eq!(lookup("tr").unwrap().key('i', false), Some('ı'));
}

#[test]
fn compact_thai_extras() {
    let th = lookup("th").unwrap();
    let mut seen: std::collections::HashSet<_> =
        ('a'..='z').filter_map(|k| th.key(k, false)).collect();
    assert!(th.extras().chars().all(|c| seen.insert(c)));
    assert!(th.extras().chars().count() <= 45);
}
