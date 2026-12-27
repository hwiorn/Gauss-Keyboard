use gauss_keyboard::language::LanguageEngine;
use std::{env, fs};

#[test]
fn profile_selects_only_local_confident_model_and_fails_back_to_baseline() {
    let root = env::temp_dir().join(format!("gauss-correction-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    env::set_var("XDG_DATA_HOME", &root);
    let dir = root.join("gauss/corrections");
    fs::create_dir_all(&dir).unwrap();
    let model = dir.join("demo.json");
    fs::write(&model, r#"{"version":1,"languages":{"en":{"quuxpin":100,"quuxpit":1,"zappin":50,"zappit":48,"xyzzy":2},"ko":{"기차역장":100}}}"#).unwrap();
    let mut e = LanguageEngine::default();
    assert_eq!(e.correct("quuxpim"), None);
    e.select_correction_model(Some("demo"), "en-US").unwrap();
    assert_eq!(e.correct("quuxpim").as_deref(), Some("quuxpin"));
    for w in ["quuxpit", "zappim", "xyzzx", "quuxpi한", "기차역정"] {
        assert_eq!(e.correct(w), None);
    }
    e.select_correction_model(Some("demo"), "ko").unwrap();
    assert_eq!(e.correct("기차역정").as_deref(), Some("기차역장"));
    assert_eq!(e.correct("quuxpim"), None);
    e.select_correction_model(None, "ko").unwrap();
    assert_eq!(e.correct("기차역정"), None);
    for bad in ["../demo", "MISSING", "missing", ""] {
        assert!(e.select_correction_model(Some(bad), "en").is_err());
        assert_eq!(e.correct("keybaord").as_deref(), Some("keyboard"));
    }
    e.select_correction_model(Some("demo"), "en").unwrap();
    fs::write(&model, r#"{"version":1,"languages":{"en":{"private":0}}}"#).unwrap();
    let err = e.select_correction_model(Some("demo"), "en").unwrap_err();
    assert!(!err.to_string().contains("private"));
    assert_eq!(e.correct("quuxpim"), None);
    assert_eq!(e.correct("keybaord").as_deref(), Some("keyboard"));
    fs::write(&model, r#"{"version":1,"languages":{"en":{"quuxpin":90}}}"#).unwrap();
    e.select_correction_model(Some("demo"), "en").unwrap();
    e.reject("quuxpim");
    assert_eq!(e.correct("quuxpim"), None);
    fs::remove_dir_all(root).unwrap();
}
