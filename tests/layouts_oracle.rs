//! Offline oracle replay; see docs/research/ohi-coverage.md. No executable
//! content or third-party keyboard data is loaded by the test runner.
use gauss_keyboard::layouts::{Layout, LayoutComposer, LayoutPack};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    source: String,
    revision: String,
    cases: Vec<Trial>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trial {
    id: String,
    keys: String,
    expected: String,
    #[serde(default)]
    chord: bool,
}

#[test]
fn parity_runner_detects_wrong_or_unverifiable_evidence() {
    for data in [
        r#"{"source":"self","revision":"handwritten","cases":[{"id":"3-90","keys":"mfskgw","expected":"한굴"}]}"#,
        r#"{"source":"self","revision":"handwritten","cases":[{"id":"fake","keys":"k","expected":"ㄱ"}]}"#,
        r#"{"source":"https://ohi.pat.im/","revision":"","cases":[]}"#,
    ] {
        assert!(replay(data, None).is_err());
    }
}

#[test]
fn parity_runner_uses_fixture_not_product_to_define_expected_values() {
    replay(
        r#"{"source":"self","revision":"handwritten","cases":[
    {"id":"2-KSX5002","keys":"gksrmf","expected":"한글"},
    {"id":"3-90","keys":"mfskgw","expected":"한글"},
    {"id":"3-91","keys":"kfE","expected":"갅"},
    {"id":"QWERTY","keys":"qwe","expected":"qwe"},
    {"id":"Dvorak","keys":"qwe","expected":"',."},
    {"id":"Colemak","keys":"qwe","expected":"qwf"},
    {"id":"Workman","keys":"qwe","expected":"qdr"}]}"#,
        None,
    )
    .unwrap();
    if let Some(path) = std::env::var_os("GAUSS_OHI_EVIDENCE") {
        let data = std::fs::read_to_string(path).unwrap();
        let pack = std::env::var_os("GAUSS_OHI_PACK")
            .map(|p| LayoutPack::from_json(&std::fs::read(p).unwrap()).unwrap());
        replay(&data, pack.as_ref()).unwrap();
    }
}
fn replay(data: &str, pack: Option<&LayoutPack>) -> Result<(), String> {
    let evidence: Evidence = serde_json::from_str(data).map_err(|e| e.to_string())?;
    if evidence.source.trim().is_empty()
        || evidence.revision.trim().is_empty()
        || evidence.cases.is_empty()
    {
        return Err("reference source, revision and trials required".into());
    }
    for (i, trial) in evidence.cases.iter().enumerate() {
        let result = if let Some(layout) = pack.filter(|p| p.id() == trial.id) {
            if trial.chord {
                layout.compose_chord(&trial.keys).ok_or("unmapped chord")?
            } else {
                layout.compose(&trial.keys)
            }
        } else {
            if trial.chord {
                return Err("chord requires matching pack".into());
            }
            let mut c = LayoutComposer::new(Layout::parse(&trial.id).ok_or("unknown layout")?);
            trial.keys.chars().for_each(|key| c.push(key));
            c.text()
        };
        if result != trial.expected {
            return Err(format!(
                "{} {} case {}: scalar mismatch, got {:?} expected {:?}",
                evidence.revision,
                trial.id,
                i,
                result.chars().map(u32::from).collect::<Vec<_>>(),
                trial.expected.chars().map(u32::from).collect::<Vec<_>>()
            ));
        }
    }
    Ok(())
}
