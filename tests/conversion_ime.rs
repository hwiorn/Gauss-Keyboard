#[path = "../src/conversion.rs"]
mod conversion;
use conversion::Composer;
fn typed(lang: &str, text: &str) -> Composer {
    let mut engine = Composer::new(lang).unwrap();
    for c in text.chars() {
        assert_eq!(engine.push(c), "", "unexpected commit for {text}")
    }
    engine
}
#[test]
fn incremental() {
    let mut e = typed("ja", "ky");
    assert_eq!(e.preedit(), "ky");
    e.push('o');
    assert_eq!(e.preedit(), "きょ");
    assert!(e.backspace());
    assert_eq!(e.preedit(), "ky");
    assert_eq!(e.commit_raw(), "ky");
    assert!(!e.backspace());
    for (r, k) in [
        ("konnichiha", "こんにちは"),
        ("gakkou", "がっこう"),
        ("matcha", "まっちゃ"),
        ("konnya", "こんにゃ"),
        ("kon'ya", "こんや"),
        ("shin'you", "しんよう"),
        ("shashin", "しゃしん"),
        ("ryokou", "りょこう"),
        ("nn", "ん"),
        ("ニホン", "にほん"),
        ("ん", "ん"),
    ] {
        assert_eq!(typed("ja", r).preedit(), k, "{r}");
    }
}
#[test]
fn lexical_selection() {
    for (lang, keys, out) in [
        ("ja", "nihon", "日本"),
        ("ja", "とうきょう", "東京"),
        ("ja", "kanji", "漢字"),
        ("pinyin", "ni3hao3", "你好"),
        ("zh-CN", "Nǐhǎo", "你好"),
        ("pinyin", "zhong'guo", "中国"),
        ("chewing", "ㄋㄧˇㄏㄠˇ", "你好"),
        ("zh-TW", "su3cl3", "你好"),
        ("chewing", "ㄓㄨㄥㄍㄨㄛˊ", "中國"),
    ] {
        let mut e = typed(lang, keys);
        assert_eq!(e.select(usize::MAX), None);
        let list = e.candidates();
        let index = list
            .iter()
            .position(|x| x == out)
            .unwrap_or_else(|| panic!("{lang} {keys}: {list:?}"));
        assert_eq!(e.select(index).as_deref(), Some(out));
        assert_eq!(e.raw(), "");
    }
}
#[test]
fn transitions() {
    assert!(Composer::new("en").is_none());
    let mut e = typed("pinyin", "nihao");
    assert_eq!(e.push('!'), "你好！");
    assert!(e.set_language("ja"));
    assert_eq!(e.raw(), "");
    e.push('k');
    assert!(!e.set_language("none"));
    assert!(e.raw().is_empty());
    e.push('a');
    e.reset();
    assert!(e.candidates().is_empty());
    assert_eq!(e.push('。'), "。");
    assert!(e.set_language("zh-TW"));
    assert_eq!(e.push('🙂'), "🙂");
}
#[test]
fn preserve_reading() {
    assert_eq!(typed("pinyin", "Qzz").commit(), "Qzz");
    assert_eq!(typed("chewing", "su3cl3").preedit(), "ㄋㄧˇㄏㄠˇ");
    assert!(typed("ja", "nihon")
        .candidates()
        .contains(&"ニホン".to_string()));
}
#[test]
fn exact_tone_first() {
    for (l, k, v) in [
        ("pinyin", "mā", "妈"),
        ("pinyin", "ma3", "马"),
        ("pinyin", "nǐhǎo", "你好"),
        ("pinyin", "ni3hao3", "你好"),
        ("chewing", "ㄋㄧˇㄏㄠˇ", "你好"),
        ("chewing", "ㄇㄚˇ", "馬"),
        ("chewing", "ㄇㄚˉ", "媽"),
    ] {
        assert_eq!(typed(l, k).commit(), v, "{k}");
    }
}
