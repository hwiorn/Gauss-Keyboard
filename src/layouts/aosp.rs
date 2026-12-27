//! Pure-data AOSP LatinIME (Apache-2.0) declarative layouts and long-press moreKeys.
use super::LayoutPack;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, sync::OnceLock};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AospLayout {
    pub layout_set: String,
    pub rows: Vec<Vec<String>>,
    pub more_keys: BTreeMap<String, Vec<String>>,
}

const QWERTY_ROWS: [&str; 3] = ["qwertyuiop[]", "asdfghjkl;'", "zxcvbnm,./"];

#[derive(Serialize)]
struct PackSeq {
    keys: String,
    output: String,
}

#[derive(Serialize)]
struct PackDoc {
    id: String,
    sequences: Vec<PackSeq>,
}

impl AospLayout {
    /// Convert this AOSP layout's alphabet rows into a validated declarative `LayoutPack`
    /// keyed by physical US-QWERTY positions.
    pub fn to_layout_pack(&self, id: &str) -> io::Result<LayoutPack> {
        let mut sequences = Vec::new();
        for (row_idx, row) in self.rows.iter().take(3).enumerate() {
            let physical = QWERTY_ROWS[row_idx];
            for (phys, output) in physical.chars().zip(row.iter()) {
                if !output.is_empty() && !output.chars().any(char::is_control) {
                    sequences.push(PackSeq {
                        keys: phys.to_string(),
                        output: output.clone(),
                    });
                }
            }
        }
        let doc = PackDoc {
            id: id.to_owned(),
            sequences,
        };
        let bytes = serde_json::to_vec(&doc).map_err(io::Error::other)?;
        LayoutPack::from_json(&bytes)
    }
}

fn table() -> &'static BTreeMap<String, AospLayout> {
    static TABLE: OnceLock<BTreeMap<String, AospLayout>> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("../../data/layouts/aosp/layouts.json"))
            .expect("embedded AOSP layouts JSON must be valid")
    })
}

pub fn aosp_layout(locale: &str) -> Option<&'static AospLayout> {
    table().get(locale)
}

pub fn aosp_more_keys(locale: &str, key: &str) -> &'static [String] {
    aosp_layout(locale)
        .and_then(|layout| layout.more_keys.get(key))
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

pub fn aosp_locales() -> Vec<&'static str> {
    table().keys().map(String::as_str).collect()
}
