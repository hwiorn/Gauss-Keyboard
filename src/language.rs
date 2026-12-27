use serde::Deserialize;
use std::collections::BTreeMap;
mod catalogue;
mod ranking;
use std::collections::BTreeSet;
use unicode_normalization::UnicodeNormalization;
mod correction;
mod storage;
pub use catalogue::{catalogue, export_builtin, Locale};
use std::io::{self, Read};
use std::path::Path;
use storage::{Counts, Transitions};

#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Pack {
    language: String,
    words: BTreeMap<String, u32>,
    #[serde(default)]
    keys: BTreeMap<String, String>,
    #[serde(default)]
    bigrams: Transitions,
}

#[derive(Clone, Debug)]
struct Candidate {
    frequency: u32,
    paths: BTreeMap<String, Vec<char>>,
}

#[derive(Clone, Debug)]
pub struct LanguageEngine {
    locale: String,
    dictionary: Option<crate::dictionary::Dictionary>,
    index: std::sync::OnceLock<ranking::Index>,
    words: BTreeMap<String, Candidate>,
    follows: Transitions,
    personal: Counts,
    snapshot: Option<(std::path::PathBuf, u64)>,
    correction: BTreeMap<String, u32>,
}

impl Default for LanguageEngine {
    fn default() -> Self {
        // Each line is an independent, authored utterance. Never form a
        // transition across a sentence or language boundary.
        let mut training = Counts::default();
        for line in include_str!("language/phrases.txt").lines() {
            training.record(line);
        }
        let mut engine = Self {
            locale: String::new(),
            dictionary: None,
            index: Default::default(),
            words: BTreeMap::new(),
            follows: training.bigrams,
            personal: Counts::default(),
            snapshot: None,
            correction: BTreeMap::new(),
        };
        for (word, freq) in training.words {
            engine.add(&word, freq, None);
        }
        for locale in catalogue() {
            let pack = locale.pack();
            for (word, frequency) in pack.words {
                let freq = engine
                    .words
                    .get(&word)
                    .map_or(frequency, |entry| entry.frequency);
                engine.add(&word, freq, pack.keys.get(&word));
            }
            for (word, next) in pack.bigrams {
                let row = engine.follows.entry(word).or_default();
                for (w, n) in next {
                    row.entry(w).or_insert(n);
                }
            }
        }
        engine
    }
}

const PACK_LIMIT: u64 = 8 * 1024 * 1024;

fn valid(word: &str) -> bool {
    !word.is_empty()
        && word.chars().count() <= 64
        && word.chars().all(|ch| {
            ch.is_alphabetic()
                || matches!(ch,'ฺ'|'่'..='๎'|'ั'|'ิ'..='ู')
                || matches!(ch, '-' | '\'' | '’')
        })
        && word.chars().any(char::is_alphabetic)
}

fn bad_pack() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid language pack")
}

impl LanguageEngine {
    pub fn empty() -> Self {
        Self {
            locale: String::new(),
            dictionary: None,
            index: Default::default(),
            words: BTreeMap::new(),
            follows: Transitions::new(),
            personal: Counts::default(),
            snapshot: None,
            correction: BTreeMap::new(),
        }
    }
    fn add(&mut self, word: &str, frequency: u32, keys: Option<&String>) {
        if frequency > 0 {
            self.index.take();
        }
        let seq = keys.map_or_else(|| physical(word), |s| s.to_lowercase());
        let entry = self
            .words
            .entry(word.to_lowercase())
            .or_insert_with(|| Candidate {
                frequency,
                paths: BTreeMap::new(),
            });
        entry.frequency = frequency;
        entry.paths.insert(seq.clone(), trace(&seq));
    }

    /// JSON: {"language":"fr","words":{"bonjour":90},"keys":{"bonjour":"bonjour"}}.
    pub fn load_pack(&mut self, path: &Path) -> io::Result<()> {
        let file = storage::open_file(path)?;
        self.import(file)
    }

    fn import(&mut self, reader: impl Read) -> io::Result<()> {
        let mut bytes = Vec::new();
        reader.take(PACK_LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > PACK_LIMIT {
            return Err(bad_pack());
        }
        let pack: Pack = serde_json::from_slice(&bytes).map_err(|_| bad_pack())?;
        if !pack
            .language
            .split('-')
            .all(|s| !s.is_empty() && s.len() <= 8)
            || !pack.language.starts_with(|c: char| c.is_ascii_alphabetic())
            || pack.bigrams.iter().any(|(prev, next)| {
                !pack.words.contains_key(prev)
                    || next
                        .iter()
                        .any(|(word, n)| !pack.words.contains_key(word) || *n == 0)
            })
            || pack.language.is_empty()
            || pack.language.len() > 35
            || !pack
                .language
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || pack.words.is_empty()
            || self.words.len() + pack.words.len() > 100_000
            || pack.words.iter().any(|(word, f)| !valid(word) || *f == 0)
            || pack.keys.iter().any(|(word, key)| {
                !pack.words.contains_key(word)
                    || key.is_empty()
                    || key.chars().count() > 256
                    || key.chars().any(|c| c.is_control() || c.is_whitespace())
            })
        {
            return Err(bad_pack());
        }
        for (previous, next) in pack.bigrams {
            let pairs = self.follows.entry(previous.to_lowercase()).or_default();
            for (word, n) in next {
                pairs.insert(word.to_lowercase(), n);
            }
        }
        for (word, f) in pack.words {
            self.add(&word, f, pack.keys.get(&word));
        }
        Ok(())
    }

    /// Return ranked candidates without modifying the supplied text or layout.
    pub fn suggest(&self, input: &str) -> Vec<String> {
        let (previous, last) = input
            .rsplit_once(char::is_whitespace)
            .unwrap_or(("", input));
        if last.chars().count() > 64 {
            return Vec::new();
        }
        let word_like = last.chars().all(|ch| {
            ch.is_alphabetic()
                || unicode_normalization::char::is_combining_mark(ch)
                || matches!(ch, '-' | '\'' | '’' | '‘' | 'ʼ')
        });
        let last = self.normalize(last);
        let context = previous
            .split_whitespace()
            .next_back()
            .unwrap_or("")
            .to_lowercase();
        let next = self.follows.get(&context);
        let learned = self.personal.bigrams.get(&context);

        let idx = self.index();
        let total = idx.total
            + self
                .personal
                .words
                .values()
                .map(|n| u64::from(*n))
                .sum::<u64>();
        let key = physical(&last);
        let mut hits = Vec::new();
        let mut possible: BTreeSet<_> = if word_like {
            next.into_iter()
                .chain(learned)
                .flat_map(|row| row.keys())
                .collect()
        } else {
            BTreeSet::new()
        };
        if !last.is_empty() {
            possible.extend(idx.prefix(&key));
            if word_like {
                possible.extend(idx.prefix(&last));
                possible.extend(self.personal.words.keys());
                if last.len() >= 3 {
                    possible.extend(idx.edits(&last).unwrap_or_default());
                }
                if let Some((name, _)) = self.words.get_key_value(&last) {
                    possible.insert(name);
                }
            }
        }
        for candidate in possible {
            let Some((word, entry)) = self.words.get_key_value(candidate) else {
                continue;
            };
            let weight: u64 = next
                .into_iter()
                .chain(learned)
                .filter_map(|row| row.get(word))
                .map(|n| u64::from(*n))
                .sum();
            // Bigram posterior with a unigram prior. Rank without floating
            // point by cancelling the common denominator (N(context)+1)*N.
            let count = u64::from(entry.frequency)
                + u64::from(*self.personal.words.get(word).unwrap_or(&0));
            let score = u128::from(weight) * u128::from(total) + u128::from(count);
            let class = if last.is_empty() {
                if weight == 0 {
                    continue;
                }
                0
            } else if word_like && word.starts_with(&last) {
                0
            } else if entry.paths.contains_key(&key) {
                1
            } else if entry.paths.keys().any(|k| k.starts_with(&key)) {
                3
            } else if word_like && last.len() >= 3 && single_edit(&last, word) {
                4
            } else {
                continue;
            };
            let personal_context = learned.is_some_and(|row| row.contains_key(word));
            let echo = matches!(self.locale.as_str(), "en" | "en@dv")
                && word == &last
                && word.len() <= 3
                && weight == 0
                && !self.personal.words.contains_key(word);
            hits.push((
                (class, !personal_context, echo),
                std::cmp::Reverse(score),
                word,
            ));
        }
        hits.sort_unstable();
        hits.into_iter()
            .take(5)
            .map(|(_, _, w)| w.clone())
            .collect()
    }

    pub fn correct(&self, word: &str) -> Option<String> {
        let normalized = word.nfc().collect::<String>();
        let word = normalized.as_str();
        let len = word.chars().count();
        if !(4..=64).contains(&len)
            || !valid(word)
            || word.to_lowercase() != word
            || self.words.contains_key(word)
            || self.personal.rejected.contains(word)
        {
            return None;
        }
        // Only repeated evidence can trigger replacement. Layout conversions
        // remain suggestions, never automatic edits to mixed-script input.
        let scripts = |s: &str| {
            s.chars()
                .filter(|c| c.is_alphabetic())
                .fold(0u8, |flags, c| {
                    flags
                        | match c {
                            'a'..='z' | 'À'..='ɏ' => 1,
                            'а'..='я' | 'ё' => 8,
                            '가'..='힣' | 'ㄱ'..='ㅣ' => 2,
                            _ => 4,
                        }
                })
        };
        let script = scripts(word);
        if !script.is_power_of_two() {
            return None;
        }
        if let Some(decision) = self.model_decision(word, |other| scripts(other) == script) {
            return decision;
        }
        let mut names = self.index().edits(word)?;
        names.extend(self.personal.words.keys());
        let mut matches = names
            .into_iter()
            .filter_map(|name| self.words.get_key_value(name))
            .filter(|(other, entry)| {
                (entry.frequency > 0
                    || self.personal.words.get(*other).copied().unwrap_or_default() >= 3)
                    && (len > 4 || other.chars().count() == len)
                    && single_edit(word, other)
                    && scripts(other) == script
            })
            .map(|(key, _)| key);
        let hit = matches.next()?;
        matches.next().is_none().then(|| hit.clone())
    }

    pub fn reject(&mut self, word: &str) {
        let normalized = word.nfc().collect::<String>();
        let word = normalized.as_str();
        if valid(word) && self.personal.rejected.len() < 8192 {
            self.personal.rejected.insert(word.to_lowercase());
        }
    }

    pub fn learn(&mut self, text: &str, private: bool) {
        if private {
            return;
        }
        let normalized = self.normalize(text);
        let text = normalized.as_str();
        for expired in self.personal.record(text) {
            if self
                .words
                .get(&expired)
                .is_some_and(|entry| entry.frequency == 0)
            {
                self.words.remove(&expired);
            }
        }
        for token in text.split_whitespace() {
            let word = token.to_lowercase();
            if self.personal.words.contains_key(&word) && !self.words.contains_key(&word) {
                self.add(&word, 0, None);
            }
        }
    }

    /// Ordered keys crossed by the finger, expressed as key labels (not pixels).
    pub fn swipe(&self, keys: &str) -> Vec<String> {
        if keys.is_empty() || keys.chars().count() > 256 {
            return Vec::new();
        }
        let path = trace(&physical(&self.normalize(keys)));
        if path.len() > 256 {
            return Vec::new();
        }
        let mut scores = Vec::new();
        let mut candidates = self.index().swipe(&path);
        candidates.extend(self.personal.words.keys());
        for candidate in candidates {
            let Some((word, entry)) = self.words.get_key_value(candidate) else {
                continue;
            };
            if !self.native_word(word) {
                continue;
            }
            let allowance = (path.len() / 3).min(8);
            let Some(edits) = entry
                .paths
                .values()
                .filter(|candidate| {
                    candidate.first() == path.first()
                        && candidate.last() == path.last()
                        && candidate.len().abs_diff(path.len()) <= allowance
                })
                .map(|candidate| distance(candidate, &path))
                .min()
            else {
                continue;
            };
            if edits <= allowance {
                let freq = entry
                    .frequency
                    .saturating_add(self.personal.words.get(word).copied().unwrap_or_default());
                scores.push((edits, std::cmp::Reverse(freq), word));
            }
        }
        scores.sort_unstable();
        scores
            .into_iter()
            .take(5)
            .map(|(_, _, w)| w.clone())
            .collect()
    }
}

fn trace(keys: &str) -> Vec<char> {
    let mut chars: Vec<_> = keys.chars().collect();
    chars.dedup();
    chars
}

fn single_edit(a: &str, b: &str) -> bool {
    let mut left = a.chars();
    let mut right = b.chars();
    loop {
        match (left.next(), right.next()) {
            (None, None) => return false,
            (Some(x), Some(y)) if x == y => continue,
            (Some(x), Some(y)) => {
                let mut l = left.clone();
                let mut r = right.clone();
                return left.as_str() == right.as_str()
                    || (l.next() == Some(y)
                        && (l.as_str() == right.as_str()
                            || (r.next() == Some(x) && l.as_str() == r.as_str())))
                    || (right.next() == Some(x) && left.as_str() == right.as_str());
            }
            _ => return left.as_str().is_empty() && right.as_str().is_empty(),
        }
    }
}

fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<_> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let prior = row[j + 1];
            row[j + 1] = (prior + 1)
                .min(row[j] + 1)
                .min(diagonal + usize::from(x != y));
            diagonal = prior;
        }
    }
    row[b.len()]
}

// Unicode modern Hangul syllables: 19 initials × 21 medials × 28 finals.
fn physical(word: &str) -> String {
    const L: [&str; 19] = [
        "r", "R", "s", "e", "E", "f", "a", "q", "Q", "t", "T", "d", "w", "W", "c", "z", "x", "v",
        "g",
    ];
    const V: [&str; 21] = [
        "k", "o", "i", "O", "j", "p", "u", "P", "h", "hk", "ho", "hl", "y", "n", "nj", "np", "nl",
        "b", "m", "ml", "l",
    ];
    const T: [&str; 28] = [
        "", "r", "R", "rt", "s", "sw", "sg", "e", "f", "fr", "fa", "fq", "ft", "fx", "fv", "fg",
        "a", "q", "qt", "t", "T", "d", "w", "c", "z", "x", "v", "g",
    ];
    let mut out = String::new();
    for ch in word.chars() {
        match ch {
            '가'..='힣' => {
                let code = ch as usize - '가' as usize;
                out.push_str(L[code / 588]);
                out.push_str(V[code / 28 % 21]);
                out.push_str(T[code % 28]);
            }
            'ㅏ'..='ㅣ' => out.push_str(V[ch as usize - 'ㅏ' as usize]),
            'ㄱ'..='ㅎ' => {
                if let Some(i) = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ"
                    .chars()
                    .position(|c| c == ch)
                {
                    out.push_str(L[i]);
                } else if let Some(i) = "ㄱㄲㄳㄴㄵㄶㄷㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅄㅅㅆㅇㅈㅊㅋㅌㅍㅎ"
                    .chars()
                    .position(|c| c == ch)
                {
                    out.push_str(T[i + 1]);
                }
            }
            'а'..='я' | 'ё' => {
                let index = if ch == 'ё' {
                    32
                } else {
                    ch as usize - 'а' as usize
                };
                out.push(b"f,dult;pbqrkvyjghcnea[wxio]sm'.z`"[index] as char);
            }
            'á' | 'à' | 'â' | 'ä' => out.push('a'),
            'é' | 'è' | 'ê' | 'ë' => out.push('e'),
            'í' | 'ì' | 'î' | 'ï' => out.push('i'),
            'ó' | 'ò' | 'ô' | 'ö' => out.push('o'),
            'ú' | 'ù' | 'û' | 'ü' => out.push('u'),
            'ñ' => out.push('n'),
            'ç' => out.push('c'),
            _ => out.push(ch),
        }
    }
    out.to_lowercase()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_language_candidates_and_high_confidence_only() {
        let mut engine = LanguageEngine::default();
        assert_eq!(engine.suggest("my keyb")[0], "keyboard");
        assert_eq!(engine.suggest("dkssud")[0], "안녕");
        assert_eq!(engine.suggest("ㅗ디ㅣㅐ")[0], "hello");
        assert_eq!(engine.correct("dkssud"), None);
        assert_eq!(engine.correct("keybaord").as_deref(), Some("keyboard"));
        assert_eq!(engine.correct("hello"), None);
        assert_eq!(engine.correct("helo"), None);
        engine.reject("keybaord");
        assert_eq!(engine.correct("keybaord"), None);
    }

    #[test]
    fn low_confidence_and_cross_script_matches_are_not_rewritten() {
        let mut engine = LanguageEngine::default();
        assert_eq!(engine.correct("안녕하세여").as_deref(), Some("안녕하세요"));
        assert_eq!(engine.correct("key보oard"), None);
        engine.learn("quuxpin", false);
        assert_eq!(engine.correct("quuxpim"), None);
        engine.learn("quuxpin quuxpin", false);
        assert_eq!(engine.correct("quuxpim").as_deref(), Some("quuxpin"));
        engine.learn("quuxpip quuxpip quuxpip", false);
        assert_eq!(engine.correct("quuxpim"), None);
    }

    #[test]
    fn swipe_supports_eojeol_repetition_and_noise() {
        let engine = LanguageEngine::default();
        assert_eq!(engine.swipe("keyboard")[0], "keyboard");
        assert_eq!(engine.swipe("keuyboaard")[0], "keyboard");
        assert_eq!(engine.swipe("helo")[0], "hello");
        assert_eq!(engine.swipe("gkrrydptj")[0], "학교에서");
        assert_eq!(engine.swipe("학교에서")[0], "학교에서");
        assert!(engine.swipe("").is_empty());
        assert!(engine.swipe("!@#").is_empty());
    }

    #[test]
    fn personal_frequency_and_private_suppression() {
        let mut engine = LanguageEngine::default();
        engine.learn("gauss personalword", true);
        assert!(!engine.suggest("pers").iter().any(|w| w == "personalword"));
        engine.learn("gauss personalword", false);
        assert_eq!(engine.suggest("gauss ")[0], "personalword");
        assert_eq!(engine.suggest("pers")[0], "personalword");
        engine.learn("gauss 123456", false);
        assert!(engine.suggest("123").is_empty());
    }

    #[test]
    fn external_pack_and_invalid_pack_atomicity() {
        let mut engine = LanguageEngine::default();
        let load = |engine: &mut LanguageEngine, body: &str| engine.import(body.as_bytes());
        load(&mut engine, r#"{"language":"fr","words":{"bonjour":90}}"#).unwrap();
        assert_eq!(engine.suggest("bon")[0], "bonjour");
        assert_eq!(engine.swipe("bonjour")[0], "bonjour");
        load(
            &mut engine,
            r#"{"language":"el","words":{"γειά":75},"keys":{"γειά":"geia"}}"#,
        )
        .unwrap();
        assert_eq!(engine.suggest("geia")[0], "γειά");
        assert_eq!(engine.swipe("geia")[0], "γειά");
        assert!(load(
            &mut engine,
            r#"{"language":"fr","words":{"bonbon":20,"bad\nkey":10}}"#
        )
        .is_err());
        assert!(!engine.suggest("bon").iter().any(|w| w == "bonbon"));
        assert!(load(&mut engine, r#"{"language":"de","words":{},"exec":"x"}"#).is_err());
        assert!(engine.load_pack(Path::new("missing-pack-998877")).is_err());
    }
}
