use std::path::Path;
use std::process::{Command, Output};

fn command(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
        .current_dir(dir)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("XDG_DATA_HOME", dir.join("data"))
        .args(args)
        .output()
        .unwrap()
}
fn ok(dir: &Path, args: &[&str]) -> String {
    let out = command(dir, args);
    assert!(
        out.status.success(),
        "{}: {}",
        args[0],
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    String::from_utf8(out.stdout).unwrap()
}
fn rejected(dir: &Path, args: &[&str]) {
    let out = command(dir, args);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());
    assert!(!String::from_utf8_lossy(&out.stderr).contains("private"));
}

#[test]
fn list_and_compose_every_builtin_without_a_display() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let help = ok(dir, &["--help"]);
    for name in [
        "--languages",
        "--compose --language",
        "--dictionary",
        "--confirm",
        "--replace",
        "--starter",
    ] {
        assert!(help.contains(name), "missing {name}");
    }
    let listing = ok(dir, &["--languages"]);
    assert_eq!(listing.lines().count(), 44);
    for locale in gauss_keyboard::language::catalogue() {
        let id = locale.id;
        let row = listing
            .lines()
            .find(|s| s.split_whitespace().next() == Some(id))
            .unwrap();
        assert!(row.contains(if locale.rtl { "RTL" } else { "LTR" }));
        let (input, expected) = match id {
            "ko" => ("gksrmf", "한글"),
            "ja" => ("nihon", "日本"),
            "pinyin" => ("ni3hao3", "你好"),
            "chewing" => ("ㄋㄧˇㄏㄠˇ", "你好"),
            "ar" => ("q", "ض"),
            "ru" => ("q", "й"),
            "de" => ("yz", "zy"),
            "en" => ("Key", "Key"),
            _ => ("q", ""),
        };
        let text = ok(dir, &["--compose", "--language", id, input]);
        assert!(!text.trim().is_empty(), "{id}");
        if !expected.is_empty() {
            assert_eq!(text.trim_end(), expected, "{id}");
        }
    }
    assert_eq!(ok(dir, &["--compose", "qwerty", "abc"]), "abc\n");
}

#[test]
fn unknown_locales_and_invalid_keys_are_not_fallback_input() {
    let d = tempfile::tempdir().unwrap();
    for args in [
        &["--compose", "--language"][..],
        &["--compose", "--language", "not-private", "input"],
        &["--compose", "--language", "en", ""],
        &["--compose", "--language", "en", "private\nline"],
        &["--dictionary", "query", "../private", "prefix"],
        &["--dictionary", "query", "en", "private\tword"],
        &["--dictionary", "query", "en", ""],
        &["--dictionary", "delete", "en"],
    ] {
        rejected(d.path(), args);
    }
}

#[test]
fn importing_merging_and_deleting_require_explicit_destructive_intent() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    std::fs::write(dir.join("original.txt"), "gaussalpha\ngaussbeta\n").unwrap();
    std::fs::write(dir.join("weights.tsv"), "gaussgamma\t7\n").unwrap();
    let dict = |args: &[&str]| ok(dir, &[&["--dictionary"][..], args].concat());
    let query = || dict(&["query", "en", "gauss"]);
    let starter = dict(&["query", "en", "gauss", "--starter"]);
    let initial = dict(&["list"]);
    assert_eq!(query(), starter);
    dict(&["import", "en", "original.txt"]);
    assert!(query().contains("gaussalpha"));
    let listing = dict(&["list"]);
    assert!(listing
        .lines()
        .any(|x| x.split_whitespace().next() == Some("en")));
    assert!(!listing.contains("gaussalpha"));
    assert_eq!(dict(&["query", "en", "gauss", "--starter"]), starter);
    rejected(dir, &["--dictionary", "import", "en", "weights.tsv"]);
    rejected(dir, &["--dictionary", "delete", "en"]);
    rejected(dir, &["--dictionary", "merge", "en", "private.file"]);
    assert!(query().contains("gaussalpha"));
    dict(&["merge", "en", "weights.tsv"]);
    assert!(query().contains("gaussalpha") && query().contains("gaussgamma"));
    dict(&["import", "en", "weights.tsv", "--replace"]);
    assert!(!query().contains("gaussalpha") && query().contains("gaussgamma"));
    dict(&["delete", "en", "--confirm"]);
    assert_eq!(query(), starter);
    assert_eq!(dict(&["list"]), initial);
}
