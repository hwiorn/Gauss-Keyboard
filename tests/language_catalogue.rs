use gauss_keyboard::language::{catalogue, export_builtin, LanguageEngine};
use std::{collections::BTreeSet, fs, process::Command};

#[test]
fn inherited_pack_integrity_and_isolated_roundtrip() {
    let ids="ar az be bg bs ca chewing cs da de el en en@dv eo es fa fi fr fr-ch gd he hr hu is it ja ko lt lv mk nb nl pinyin pl pt ro ru sl sr sv th tr uk";
    assert_eq!(
        catalogue().iter().map(|l| l.id).collect::<BTreeSet<_>>(),
        ids.split_whitespace().collect()
    );
    assert_eq!(catalogue().len(), ids.split_whitespace().count());
    for locale in catalogue() {
        let json = export_builtin(locale.id).unwrap();
        let data: serde_json::Value = serde_json::from_slice(&json).unwrap();
        assert_eq!(data["language"], locale.language);
        assert!(!locale.layout.is_empty() && !locale.input.is_empty());
        assert_eq!(locale.rtl, matches!(locale.id, "he" | "ar" | "fa"));
        assert!(
            data["bigrams"].as_object().unwrap().len() >= 4,
            "{}",
            locale.id
        );
        let mut engine = LanguageEngine::empty();
        engine.install_builtin(locale.id).unwrap();
        for (word, key) in data["keys"].as_object().unwrap() {
            let key = key.as_str().unwrap();
            assert!(
                engine.swipe(key).contains(word),
                "{} {word} {key}",
                locale.id
            );
            assert!(engine.suggest(key).contains(word), "{} {word}", locale.id);
        }
    }
    assert!(export_builtin("../../home").is_err());
}

#[test]
fn cli_and_multiscript() {
    let mut e = LanguageEngine::empty();
    for id in ["el", "ar", "ja", "pinyin", "chewing", "ko"] {
        e.install_builtin(id).unwrap();
    }
    for (keys, target) in [
        ("kalimera", "καλημέρα"),
        ("marhaba", "مرحبا"),
        ("konnichiwa", "こんにちは"),
        ("nihao", "你好"),
        ("dkssud", "안녕"),
    ] {
        assert!(e.suggest(keys).iter().any(|w| w == target), "{keys}");
    }
    let p = std::env::temp_dir().join(format!("gauss-pack-{}.json", std::process::id()));
    fs::write(&p, export_builtin("el").unwrap()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
        .arg("--pack")
        .arg(&p)
        .args(["--swipe", "kalimera"])
        .output()
        .unwrap();
    fs::remove_file(p).unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout)
        .unwrap()
        .contains("καλημέρα"));
}
