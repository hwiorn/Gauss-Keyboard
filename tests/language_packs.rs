use gauss_keyboard::language::LanguageEngine;
use std::{fs, path::PathBuf};
struct Scratch(PathBuf);
impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("gauss-lang-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn bundled_languages_predict_correct_and_swipe() {
    let engine = LanguageEngine::default();
    for (prompt, word, keys, typo) in [
        ("hello wo", "world", "world", "wrold"),
        ("오늘은 학교", "학교에서", "gkrrydptj", "학교에소"),
        ("bon ma", "matin", "matin", "matni"),
        ("buenos dí", "días", "dias", "dísa"),
        ("guten mo", "morgen", "morgen", "mrogen"),
        ("buona se", "sera", "sera", "srea"),
        ("доброе ут", "утро", "enhj", "утор"),
    ] {
        assert_eq!(
            engine.suggest(prompt).first().map(String::as_str),
            Some(word),
            "{prompt}"
        );
        assert_eq!(
            engine.swipe(keys).first().map(String::as_str),
            Some(word),
            "{keys}"
        );
        assert_eq!(engine.correct(typo).as_deref(), Some(word), "{typo}");
    }
    assert!(engine.suggest("ghbdtn").contains(&"привет".to_string()));
    assert!(engine.suggest("руддщ").contains(&"hello".to_string()));
    assert_eq!(engine.correct("ghbdtn"), None);
}

#[test]
fn context_resolves_prefix_and_rejects_unknown_edges() {
    let dir = Scratch::new("model");
    let pack = dir.0.join("model.json");
    let mut e = LanguageEngine::default();
    fs::write(&pack,r#"{"language":"en","words":{"rabbit":120,"race":8,"run":5},"bigrams":{"run":{"race":11}}}"#).unwrap();
    e.load_pack(&pack).unwrap();
    assert_eq!(e.suggest("ra")[0], "rabbit");
    assert_eq!(e.suggest("run ra")[0], "race");
    fs::write(
        &pack,
        r#"{"language":"en","words":{"unknownterm":1},"bigrams":{"unknownterm":{"missing":3}}}"#,
    )
    .unwrap();
    assert!(e.load_pack(&pack).is_err());
    assert!(!e.suggest("unknownt").contains(&"unknownterm".to_string()));
}

#[test]
fn personal_counts_roundtrip_skip_private_and_restore_once() {
    let dir = Scratch::new("memory");
    let path = dir.0.join("personal.json");
    let mut original = LanguageEngine::default();
    original.learn("hiddenquasar privateword", true);
    original.learn("orbital forecastterm", false);
    original.learn("orbital forecastterm", false);
    original.reject("keybaord");
    original.save_personal(&path).unwrap();
    let blob = fs::read_to_string(&path).unwrap();
    for forbidden in [
        "hiddenquasar",
        "privateword",
        "orbital forecastterm",
        "학교에서",
    ] {
        assert!(!blob.contains(forbidden));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let mut restored = LanguageEngine::default();
    restored.load_personal(&path).unwrap();
    restored.load_personal(&path).unwrap();
    restored.save_personal(&path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), blob);
    assert_eq!(restored.suggest("orbital ")[0], "forecastterm");
    assert_eq!(restored.correct("keybaord"), None);
    fs::write(&path, "corrupt").unwrap();
    assert!(restored.load_personal(&path).is_err());
    assert_eq!(restored.suggest("orbital ")[0], "forecastterm");
}

#[test]
#[cfg(unix)]
fn unsafe_paths_rejected_and_foreign_data_preserved() {
    use std::os::unix::fs::symlink;
    let dir = Scratch::new("links");
    let target = dir.0.join("target");
    let link = dir.0.join("link");
    let mut e = LanguageEngine::default();
    fs::write(&target, b"foreign bytes").unwrap();
    symlink(&target, &link).unwrap();
    assert!(e.load_personal(&link).is_err());
    assert!(e.save_personal(&link).is_err());
    assert!(e.save_personal(&target).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"foreign bytes");
    assert!(e.load_pack(&dir.0).is_err());
    let parent = dir.0.join("alias");
    symlink(&dir.0, &parent).unwrap();
    assert!(e.save_personal(&parent.join("new")).is_err());
    assert!(!dir.0.join("new").exists());
}

#[test]
fn oversized_packs_and_giant_input_fail_closed() {
    let dir = Scratch::new("large");
    let pack = dir.0.join("large.json");
    fs::File::create(&pack)
        .unwrap()
        .set_len(8 * 1024 * 1024 + 1)
        .unwrap();
    let mut e = LanguageEngine::default();
    assert!(e.load_pack(&pack).is_err());
    let huge = "a".repeat(100_000);
    assert!(e.suggest(&huge).is_empty());
    assert!(e.swipe(&huge).is_empty());
    assert!(e.correct(&huge).is_none());
    assert_eq!(e.suggest("keyb")[0], "keyboard");
}
