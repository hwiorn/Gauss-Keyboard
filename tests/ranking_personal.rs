use gauss_keyboard::language::LanguageEngine;
use std::{fs, io::ErrorKind};

#[test]
fn stale_writer_cannot_replace_another_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("personal.json");
    let mut first = LanguageEngine::empty();
    first.learn("base", false);
    first.save_personal(&path).unwrap();
    let mut second = LanguageEngine::empty();
    second.load_personal(&path).unwrap();
    first.learn("winner", false);
    first.save_personal(&path).unwrap();
    let won = fs::read(&path).unwrap();
    second.learn("stale", false);
    assert_eq!(
        second.save_personal(&path).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    assert_eq!(fs::read(&path).unwrap(), won);
}

#[test]
fn full_dictionary_makes_room_but_keeps_frequent_words() {
    let mut e = LanguageEngine::empty();
    e.learn("anchor anchor anchor", false);
    for n in 0..8191 {
        let letter = char::from_u32(0x4e00 + n).unwrap();
        e.learn(&letter.to_string(), false);
    }
    e.learn("newcomer newcomer newcomer", false);
    assert_eq!(e.suggest("newcom"), ["newcomer"]);
    assert_eq!(e.suggest("anch"), ["anchor"]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("personal.json");
    e.save_personal(&path).unwrap();
    e.load_personal(&path).unwrap();
}

#[test]
fn resetting_one_snapshot_prevents_resurrection() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("personal.json");
    let mut e = LanguageEngine::empty();
    e.learn("learned", false);
    e.save_personal(&path).unwrap();
    let mut stale = e.clone();
    let mut updated = LanguageEngine::empty();
    updated.learn("injected", false);
    updated.take_personal_from(&mut e);
    assert_eq!(updated.suggest("lea"), ["learned"]);
    assert!(updated.suggest("inj").is_empty());
    assert!(e.suggest("lea").is_empty());
    updated.clear_personal(&path).unwrap();
    assert!(updated.suggest("lea").is_empty());
    assert_eq!(
        stale.save_personal(&path).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    stale.load_personal(&path).unwrap();
    assert!(stale.suggest("lea").is_empty());
}
