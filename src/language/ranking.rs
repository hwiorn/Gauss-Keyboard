use super::{Candidate, LanguageEngine};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};

fn signature<T: Hash + ?Sized>(value: &T) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

// Include the intact token as well as one-deletion variants. A collision
// merely proposes an extra candidate: single_edit verifies the actual text.
fn signatures(text: &str) -> impl Iterator<Item = u64> + '_ {
    std::iter::once(signature(text)).chain(text.char_indices().map(|(i, ch)| {
        let mut key = String::with_capacity(text.len());
        key.push_str(&text[..i]);
        key.push_str(&text[i + ch.len_utf8()..]);
        signature(&key)
    }))
}

#[derive(Debug, Clone, Default)]
pub(super) struct Index {
    names: Vec<String>,
    prefixes: HashMap<u64, Vec<u32>>,
    edits: Vec<(u64, u32)>,
    paths: HashMap<(char, char, usize), Vec<u32>>,
    exact: HashMap<u64, Vec<u32>>,
    pub total: u64,
}

impl Index {
    pub fn build(words: &BTreeMap<String, Candidate>) -> Self {
        let mut index = Self::default();
        let mut sorted: Vec<_> = words.iter().filter(|(_, c)| c.frequency > 0).collect();
        sorted.sort_by_key(|(_, c)| Reverse(c.frequency));
        for (word, c) in sorted {
            let id = index.names.len() as u32;
            index.names.push(word.clone());
            index.total += u64::from(c.frequency);
            index.edits.extend(signatures(word).map(|k| (k, id)));
            for seq in std::iter::once(word).chain(c.paths.keys()) {
                for (i, ch) in seq.char_indices() {
                    let bucket = index
                        .prefixes
                        .entry(signature(&seq[..i + ch.len_utf8()]))
                        .or_default();
                    if bucket.len() < 16 && bucket.last() != Some(&id) {
                        bucket.push(id)
                    }
                }
            }
            for path in c.paths.values() {
                if let (Some(a), Some(b)) = (path.first(), path.last()) {
                    index
                        .paths
                        .entry((*a, *b, path.len()))
                        .or_default()
                        .push(id);
                    index.exact.entry(signature(path)).or_default().push(id);
                }
            }
        }
        index.edits.sort_unstable();
        index
    }

    fn names<'a>(&'a self, ids: impl Iterator<Item = &'a u32>) -> impl Iterator<Item = &'a String> {
        ids.map(|&id| &self.names[id as usize])
    }
    pub fn prefix<'a>(&'a self, text: &str) -> impl Iterator<Item = &'a String> {
        self.names(self.prefixes.get(&signature(text)).into_iter().flatten())
    }
    pub fn edits<'a>(&'a self, text: &str) -> Option<BTreeSet<&'a String>> {
        let mut candidates = BTreeSet::new();
        for key in signatures(text) {
            let start = self.edits.partition_point(|&(k, _)| k < key);
            for &(_, id) in self.edits[start..].iter().take_while(|&&(k, _)| k == key) {
                candidates.insert(&self.names[id as usize]);
                // Never autocorrect if a dense collision set would leave ambiguity.
                if candidates.len() > 512 {
                    return None;
                }
            }
        }
        Some(candidates)
    }

    pub fn swipe<'a>(&'a self, path: &[char]) -> BTreeSet<&'a String> {
        let mut ids = BTreeSet::new();
        if let (Some(&a), Some(&b)) = (path.first(), path.last()) {
            ids.extend(
                self.exact
                    .get(&signature(path))
                    .into_iter()
                    .flatten()
                    .take(32),
            );
            for delta in 0..=path.len() / 3 {
                for length in [path.len() - delta, path.len() + delta] {
                    ids.extend(
                        self.paths
                            .get(&(a, b, length))
                            .into_iter()
                            .flatten()
                            .take(96),
                    );
                    if ids.len() >= 192 {
                        break;
                    }
                }
                if ids.len() >= 192 {
                    break;
                }
            }
        }
        self.names(ids.into_iter()).collect()
    }
}

impl LanguageEngine {
    pub fn for_locale(locale: &str) -> std::io::Result<Self> {
        let dictionary = crate::dictionary::load_active(locale)?;
        Ok(Self::from_dictionary(locale, &dictionary))
    }
    pub fn from_dictionary(locale: &str, dictionary: &crate::dictionary::Dictionary) -> Self {
        let mut e = Self::empty();
        e.locale = locale.to_owned();
        for (word, n) in dictionary.iter() {
            e.add(word, n, None);
        }
        e.index();
        e
    }
    pub(super) fn normalize(&self, text: &str) -> String {
        crate::dictionary::normalize(&self.locale, text)
    }

    // Glide commits the first result, including learned words.
    pub(super) fn native_word(&self, word: &str) -> bool {
        word.chars()
            .filter(|c| c.is_alphabetic())
            .all(|c| match self.locale.as_str() {
                "" => true,
                "ko" => matches!(c as u32,0xac00..=0xd7a3|0x3131..=0x3163),
                "be" | "bg" | "mk" | "ru" | "sr" | "uk" => matches!(c as u32, 0x400..=0x52f),
                "el" => matches!(c as u32,0x370..=0x3ff|0x1f00..=0x1fff),
                "ar" | "fa" => matches!(c as u32, 0x600..=0x6ff),
                "he" => matches!(c as u32, 0x590..=0x5ff),
                "th" => matches!(c as u32, 0xe00..=0xe7f),
                "ja" => matches!(c as u32,0x3040..=0x30ff|0x3400..=0x9fff),
                "chewing" | "pinyin" => matches!(c as u32, 0x3400..=0x9fff),
                _ => c.is_ascii_alphabetic() || matches!(c as u32,0xc0..=0x24f|0x1e00..=0x1eff),
            })
    }

    pub(super) fn index(&self) -> &Index {
        self.index.get_or_init(|| Index::build(&self.words))
    }
}
