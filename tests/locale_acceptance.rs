use gauss_keyboard::{locale::catalogue, settings::Settings};
use std::{collections::BTreeSet, fs, path::Path, process::Command};
const CASES: &str = "ar qw ضص سلام سلم
az q q salam sabah
be q й мова мора
bg q я здраве зима
bs y z kuća knjiga
ca q q casa carrer
chewing ㄋㄧˇㄏㄠˇ 你好 你好 你們
cs y z škola šála
da q q øje øre
de yz zy straße stadt
el e ε κόσμος καλό
en hello hello hello home
en@dv q ' world word
eo q q ĉielo ĉambro
es q q niño noche
fa qw ضص سلام سیب
fi q q ystävä yö
fr qa aq école été
fr-ch y z gâteau gare
gd q q fàilte fìor
he er קר שלום שבת
hr y z čaj čovjek
hu y z víz világ
is q q þjóð þak
it q q caffè casa
ja nihon 日本 日本 日本語
ko gksrmf 한글 한글 한국
lt q q žodis žemė
lv q q māja māsa
mk q љ јазик јаболко
nb q q være venn
nl q q fiets feest
pinyin ni3hao3 你好 中国 中文
pl q q żaba życie
pt q q pão peixe
ro q q țară ține
ru ghbdtn привет привет пример
sl y z šola šala
sr q љ ђак ђумбир
sv q q öga öra
th w ไ ภาษา ภาพ
tr i ı ışık ılık
uk q й їжа їхати";
fn cli(dir: &Path, args: &[&str], ok: bool) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_gauss-keyboard"))
        .env_clear()
        .env("HOME", dir)
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}
#[test]
fn settings_and_compose() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let mut ids = BTreeSet::new();
    for line in CASES.lines() {
        let v: Vec<_> = line.split_whitespace().collect();
        assert_eq!(v.len(), 5);
        let id = v[0];
        assert!(ids.insert(id));
        let mut s = Settings::default();
        if !s.languages.iter().any(|l| l == id) {
            s.toggle_language(id).unwrap();
        }
        s.primary_language(id).unwrap();
        s.save_to(&path).unwrap();
        let reread = Settings::load_from(&path).unwrap();
        assert_eq!(reread.languages[0], id);
    }
    assert_eq!(ids.len(), 43);
    assert_eq!(ids, catalogue().iter().map(|l| l.id).collect());
    for line in CASES.lines() {
        let v: Vec<_> = line.split_whitespace().collect();
        assert_eq!(
            cli(dir.path(), &["--compose", "--language", v[0], v[1]], true).trim_end_matches('\n'),
            v[2],
            "{}",
            v[0]
        );
    }
    cli(
        dir.path(),
        &["--compose", "--language", "unknown", "q"],
        false,
    );
}
#[test]
fn dictionary_reopens() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    for line in CASES.lines() {
        let v: Vec<_> = line.split_whitespace().collect();
        let (id, a, b) = (v[0], v[3], v[4]);
        let prefix = a.chars().next().unwrap().to_string();
        let query = ["--dictionary", "query", id, &prefix];
        fs::write(d.join("words.tsv"), format!("{b}\t1\n{a}\t99\n")).unwrap();
        cli(d, &["--dictionary", "import", id, "words.tsv"], true);
        let ranked = cli(d, &query, true);
        assert!(ranked.lines().take(2).eq([a, b]), "{id}: {ranked}");
        fs::write(d.join("words.tsv"), format!("{b}\t9\n")).unwrap();
        cli(
            d,
            &["--dictionary", "import", id, "words.tsv", "--replace"],
            true,
        );
        let replaced = cli(d, &query, true);
        assert!(
            replaced.contains(b) && !replaced.split_whitespace().any(|w| w == a),
            "{id}: {replaced}"
        );
        cli(d, &["--dictionary", "delete", id, "--confirm"], true);
        let remaining = cli(d, &["--dictionary", "list"], true);
        assert!(
            !remaining
                .lines()
                .any(|line| line.split_whitespace().next() == Some(id)),
            "{id}: {remaining}"
        );
    }
}
#[test]
fn malformed_replacement_preserves_data() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    let path = d.join("words.tsv");
    fs::write(&path, "xylophone\t7\n").unwrap();
    cli(
        d,
        &["--dictionary", "import", "unknown", "words.tsv"],
        false,
    );
    cli(d, &["--dictionary", "import", "en", "words.tsv"], true);
    let query = ["--dictionary", "query", "en", "xy"];
    let before = cli(d, &query, true);
    assert!(before.contains("xylophone"));
    for bad in [&b"xylograph\t4\nxyz\tbad\n"[..], b"\xff", b""] {
        fs::write(&path, bad).unwrap();
        cli(
            d,
            &["--dictionary", "import", "en", "words.tsv", "--replace"],
            false,
        );
        assert_eq!(cli(d, &query, true), before);
    }
}

#[path = "isolated/dictionary.rs"]
mod dictionary;
