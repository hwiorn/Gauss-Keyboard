use gauss_keyboard::settings::{ContextScope, LayoutKey, Profile, Settings};
use std::fs;
use tempfile::tempdir;

#[test]
fn cross_device_backup_roundtrip_and_dictionary_scope() {
    let dir = tempdir().unwrap();
    let full_path = dir.path().join("backup-full.json");
    let no_dict_path = dir.path().join("backup-no-dict.json");

    let mut source = Settings {
        voice_enabled: true,
        shortcuts_enabled: true,
        shortcut_consent: true,
        clipboard_enabled: true,
        dictionary: vec!["가우스".into(), "라피치".into()],
        recent_emoji: vec!["🔥".into()],
        ..Default::default()
    };
    source.layouts.insert(
        "custom-ko".into(),
        vec![LayoutKey {
            tap: "가".into(),
            ..Default::default()
        }],
    );
    source.profiles.insert(
        "notes".into(),
        Profile {
            layout: "3-2012".into(),
            dictionary: vec!["메모".into()],
            cloud: true,
            cloud_voice: true,
            cloud_prediction: true,
            cloud_correction: true,
            context: ContextScope::Full,
            ..Default::default()
        },
    );

    source.export_file(&full_path, true).unwrap();
    source.export_file(&no_dict_path, false).unwrap();

    let raw = fs::read_to_string(&full_path).unwrap();
    for forbidden in [
        "api_key",
        "secret",
        "token",
        "password",
        "\"cloud\": true",
        "\"cloud_voice\": true",
        "\"shortcut_consent\": true",
    ] {
        assert!(!raw.contains(forbidden), "unexpected {forbidden} in export");
    }
    assert!(!raw.contains("🔥"), "recent_emoji must not transfer");

    let mut target = Settings {
        voice_enabled: true,
        shortcuts_enabled: true,
        shortcut_consent: false,
        clipboard_enabled: false,
        ..Default::default()
    };
    target.import_file(&full_path, true).unwrap();
    assert!(target.layouts.contains_key("custom-ko"));
    assert_eq!(target.dictionary, vec!["가우스", "라피치"]);
    let notes = target.profiles.get("notes").unwrap();
    assert_eq!(notes.layout, "3-2012");
    assert_eq!(notes.dictionary, vec!["메모"]);
    assert!(!notes.cloud);
    assert!(!notes.cloud_voice);
    assert_eq!(notes.context, ContextScope::None);
    assert!(!target.shortcut_consent);
    assert!(!target.clipboard_enabled);

    let mut target2 = Settings {
        dictionary: vec!["로컬단어".into()],
        ..Default::default()
    };
    target2.import_file(&no_dict_path, false).unwrap();
    assert_eq!(target2.dictionary, vec!["로컬단어"]);
    assert!(target2.layouts.contains_key("custom-ko"));
}

#[test]
fn secret_fields_rejected_and_corrupt_restore_is_atomic() {
    let dir = tempdir().unwrap();
    let mut existing = Settings {
        dictionary: vec!["유지됨".into()],
        voice_enabled: false,
        shortcuts_enabled: false,
        shortcut_consent: false,
        ..Default::default()
    };
    let baseline = existing.clone();

    let secret_payload = dir.path().join("with-secret.json");
    let mut doc: serde_json::Value = serde_json::from_str(&existing.backup().unwrap()).unwrap();
    doc["api_key"] = serde_json::Value::String("example-provider-key".into());
    fs::write(&secret_payload, serde_json::to_vec(&doc).unwrap()).unwrap();
    assert!(existing.import_file(&secret_payload, true).is_err());
    assert_eq!(existing, baseline);

    let corrupt = dir.path().join("corrupt.json");
    fs::write(&corrupt, b"{not valid json").unwrap();
    assert!(existing.import_file(&corrupt, true).is_err());
    assert_eq!(existing, baseline);

    #[cfg(unix)]
    {
        let valid_file = dir.path().join("valid.json");
        Settings::default().export_file(&valid_file, true).unwrap();
        let link = dir.path().join("link.json");
        std::os::unix::fs::symlink(&valid_file, &link).unwrap();
        assert!(existing.import_file(&link, true).is_err());
        assert_eq!(existing, baseline);
    }

    let enabled_file = dir.path().join("enabled.json");
    let enabled = Settings {
        voice_enabled: true,
        shortcuts_enabled: true,
        shortcut_consent: true,
        ..Default::default()
    };
    enabled.export_file(&enabled_file, true).unwrap();
    existing.import_file(&enabled_file, true).unwrap();
    assert!(!existing.voice_enabled);
    assert!(!existing.shortcuts_enabled);
    assert!(!existing.shortcut_consent);
}
