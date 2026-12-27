use super::{bad_pack, single_edit, storage, valid, LanguageEngine};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    env,
    io::{self, Read},
    path::PathBuf,
};

type Vocabulary = BTreeMap<String, u32>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Model {
    version: u8,
    languages: BTreeMap<String, Vocabulary>,
}

impl LanguageEngine {
    /// Load a language-specific slice of a local unigram model. Never retain the
    /// previous profile's vocabulary if the new selection fails.
    pub fn select_correction_model(&mut self, id: Option<&str>, language: &str) -> io::Result<()> {
        self.correction.clear();
        let Some(id) = id else { return Ok(()) };
        if !(1..=64).contains(&id.len())
            || !id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
        {
            return Err(bad_pack());
        }
        let root = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute())
                    .map(|p| p.join(".local/share"))
            })
            .ok_or_else(bad_pack)?;
        let file = storage::open_file(&root.join("gauss/corrections").join(format!("{id}.json")))?;
        const LIMIT: u64 = 1024 * 1024;
        let mut bytes = Vec::new();
        file.take(LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err(bad_pack());
        }
        let mut model: Model = serde_json::from_slice(&bytes).map_err(|_| bad_pack())?;
        if model.version != 1
            || model.languages.len() > 64
            || model.languages.iter().any(|(code, words)| {
                !(2..=8).contains(&code.len())
                    || !code.bytes().all(|b| b.is_ascii_lowercase())
                    || !(1..=8192).contains(&words.len())
                    || words.iter().any(|(word, count)| {
                        !valid(word) || word.to_lowercase() != *word || *count == 0
                    })
            })
        {
            return Err(bad_pack());
        }
        let code = language
            .split('-')
            .next()
            .ok_or_else(bad_pack)?
            .to_ascii_lowercase();
        self.correction = model.languages.remove(&code).ok_or_else(bad_pack)?;
        Ok(())
    }

    // None = no evidence: defer to the baseline. Some(None) = explicit
    // abstention for known words, ambiguous alternatives, or low support.
    pub(super) fn model_decision(
        &self,
        word: &str,
        same_script: impl Fn(&str) -> bool,
    ) -> Option<Option<String>> {
        if self.correction.contains_key(word) {
            return Some(None);
        }
        let mut best = None;
        let mut weight = 0u64;
        // Equal single-edit likelihood; reserve eight observations for no edit.
        let mut total = 8u64;
        for (candidate, &count) in &self.correction {
            if single_edit(word, candidate) && same_script(candidate) {
                let count = u64::from(count);
                total += count;
                if count > weight {
                    weight = count;
                    best = Some(candidate);
                }
            }
        }
        best.map(|candidate| (weight * 10 >= total * 9).then(|| candidate.clone()))
    }
}
