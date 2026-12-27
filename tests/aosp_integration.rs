use gauss_keyboard::{
    conversion::Composer,
    dictionary::builtin,
    language::LanguageEngine,
    layouts::{aosp_layout, aosp_locales, aosp_more_keys},
};

#[test]
fn aosp_wordlists_enrich_builtin_dictionaries_and_ranking() {
    // English merges en_US + en_GB (e.g., "colour" from en_GB, "the" from en_US)
    let en = builtin("en").unwrap();
    assert!(en.frequency("the").unwrap_or(0) >= 200);
    assert!(en.frequency("colour").is_some());

    // Hebrew mapped from AOSP iw_wordlist.combined.gz
    let he = builtin("he").unwrap();
    assert!(he.frequency("שלום").is_some());

    // Turkish locale-sensitive case normalization (İ->i, I->ı)
    let tr = builtin("tr").unwrap();
    assert!(tr.frequency("istanbul").is_some());

    // Portuguese merges pt_BR + pt_PT
    let pt = builtin("pt").unwrap();
    assert!(pt.frequency("obrigado").is_some());

    // Russian & French & German load cleanly into LanguageEngine
    for (locale, prefix, expect) in [
        ("fr", "bonj", "bonjour"),
        ("de", "deuts", "deutschland"),
        ("es", "grac", "gracias"),
        ("ru", "спасиб", "спасибо"),
    ] {
        let engine = LanguageEngine::for_locale(locale).unwrap();
        let hits = engine.suggest(prefix);
        assert!(
            hits.iter().any(|w| w == expect),
            "{locale} prefix {prefix:?} -> {hits:?}"
        );
    }
}

#[test]
fn aosp_layouts_more_keys_and_pack_composer_roundtrip() {
    assert!(aosp_locales().len() >= 35);

    // Long-press accents across representative AOSP locales
    assert!(aosp_more_keys("fr", "e").iter().any(|k| k == "é"));
    assert!(aosp_more_keys("de", "s").iter().any(|k| k == "ß"));
    assert!(aosp_more_keys("tr", "g").iter().any(|k| k == "ğ"));
    assert!(aosp_more_keys("ru", "е").iter().any(|k| k == "ё"));
    assert!(aosp_more_keys("unknown", "e").is_empty());

    // AZERTY (fr) resolved layout converted to declarative LayoutPack + PackComposer
    let fr = aosp_layout("fr").unwrap();
    assert_eq!(fr.layout_set, "azerty");
    let pack = fr.to_layout_pack("aosp_fr").unwrap();
    let mut composer = pack.composer();
    composer.push('q');
    composer.push('w');
    assert_eq!(composer.text(), "az");

    // QWERTZ (de) physical 'y' -> 'z'
    let de = aosp_layout("de").unwrap();
    assert_eq!(de.layout_set, "qwertz");
    let de_pack = de.to_layout_pack("aosp_de").unwrap();
    let mut de_composer = de_pack.composer();
    de_composer.push('y');
    assert_eq!(de_composer.text(), "z");

    // Spanish layout contains ñ directly in row 2
    let es = aosp_layout("es").unwrap();
    assert!(es.rows[1].iter().any(|k| k == "ñ"));
}

#[test]
fn mozc_enriched_japanese_conversion_handles_modern_katakana_and_ipadic() {
    for (reading, expected) in [
        ("nihon", "日本"),
        ("toukyou", "東京"),
        ("pasokon", "パソコン"),
        ("sumaho", "スマホ"),
        ("apuri", "アプリ"),
        ("onrain", "オンライン"),
        ("ki-bo-do", "キーボード"),
    ] {
        let mut ime = Composer::new("ja").unwrap();
        for ch in reading.chars() {
            let _ = ime.push(ch);
        }
        let cands = ime.candidates();
        assert!(
            cands.iter().any(|c| c == expected),
            "ja reading {reading:?} missing {expected} in {cands:?}"
        );
    }
}
