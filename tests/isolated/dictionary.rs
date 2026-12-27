use gauss_keyboard::{runtime::Session, settings::Settings};
use std::{env, fs, process::Command};

#[test]
fn live_dictionary() {
    if env::var_os("GAUSS_QA_CHILD").is_none() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let out = Command::new(env::current_exe().unwrap())
            .env_clear()
            .env("HOME", root)
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("GAUSS_QA_CHILD", root)
            .current_dir(root)
            .args(["--exact", "dictionary::live_dictionary", "--nocapture"])
            .output()
            .unwrap();
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
            "{out:?}"
        );
        return;
    }
    let path = env::current_dir().unwrap();
    assert_eq!(env::var_os("GAUSS_QA_CHILD").unwrap(), path.as_os_str());
    assert_eq!(
        env::var_os("XDG_DATA_HOME").unwrap(),
        path.join("data").as_os_str()
    );
    let mut session = Session::new(Settings {
        languages: vec!["en".into()],
        ..Settings::default()
    });
    session.focus(9, "synthetic-editor", "general", false);
    assert!(!session.restricted());
    let word = String::from("zxqtesttoken");
    assert!(!session.suggest("zxq").contains(&word));
    fs::write(path.join("words.tsv"), format!("{word}\t300\n")).unwrap();
    super::cli(&path, &["--dictionary", "import", "en", "words.tsv"], true);
    session.reload_dictionary().unwrap();
    assert!(session.suggest("zxq").contains(&word));
    super::cli(&path, &["--dictionary", "delete", "en", "--confirm"], true);
    session.reload_dictionary().unwrap();
    assert!(!session.suggest("zxq").contains(&word));
}
