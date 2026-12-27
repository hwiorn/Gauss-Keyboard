use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read};
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pack {
    language: String,
    words: BTreeMap<String, u32>,
    #[serde(default)]
    keys: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
struct Candidate {
    frequency: u32,
    keys: String,
    path: Vec<char>,
}

#[derive(Clone, Debug)]
pub struct LanguageEngine {
    words: BTreeMap<String, Candidate>,
    follows: BTreeMap<String, BTreeMap<String, u32>>,
    rejected: BTreeSet<String>,
}

impl Default for LanguageEngine {
    fn default() -> Self {
        let mut engine = Self {
            words: BTreeMap::new(),
            follows: BTreeMap::new(),
            rejected: BTreeSet::new(),
        };
        for (i,word) in "keyboard hello world gauss rust linux input typing key keys keyboards type thank you language test word laptop school computer email spell writing 안녕 안녕하세요 한글 키보드 가우스 오늘은 학교에서 친구들을 만났습니다 감사합니다 입력 자판 테스트".split_whitespace().enumerate() {
            engine.add(word,100-i as u32,None);
        }
        engine
    }
}

const PACK_LIMIT: u64 = 8 * 1024 * 1024;

fn valid(word: &str) -> bool {
    !word.is_empty()
        && word.chars().count() <= 64
        && word
            .chars()
            .all(|ch| ch.is_alphabetic() || matches!(ch, '-' | '\'' | '’'))
        && word.chars().any(char::is_alphabetic)
}

fn bad_pack() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid language pack")
}

impl LanguageEngine {
    fn add(&mut self, word: &str, frequency: u32, keys: Option<&String>) {
        let seq = keys.map_or_else(|| physical(word), |s| s.to_lowercase());
        self.words.insert(
            word.to_lowercase(),
            Candidate {
                frequency,
                path: trace(&seq),
                keys: seq,
            },
        );
    }

    /// JSON: {"language":"fr","words":{"bonjour":90},"keys":{"bonjour":"bonjour"}}.
    pub fn load_pack(&mut self, path: &Path) -> io::Result<()> {
        let file = std::fs::File::open(path)?;
        if !file.metadata()?.is_file() {
            return Err(bad_pack());
        }
        self.import(file)
    }

    fn import(&mut self, reader: impl Read) -> io::Result<()> {
        let mut bytes = Vec::new();
        reader.take(PACK_LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > PACK_LIMIT {
            return Err(bad_pack());
        }
        let pack: Pack = serde_json::from_slice(&bytes).map_err(|_| bad_pack())?;
        if pack.language.is_empty()
            || pack.language.len() > 35
            || !pack
                .language
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || pack.words.is_empty()
            || self.words.len() + pack.words.len() > 100_000
            || pack.words.iter().any(|(word, f)| !valid(word) || *f == 0)
            || pack
                .keys
                .iter()
                .any(|(word, key)| !pack.words.contains_key(word) || !valid(key))
        {
            return Err(bad_pack());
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
        let last = last.to_lowercase();
        let context = previous
            .split_whitespace()
            .next_back()
            .unwrap_or("")
            .to_lowercase();
        let next = self.follows.get(&context);
        let key = physical(&last);
        let mut hits = Vec::new();
        for (word, entry) in &self.words {
            let weight = next.and_then(|w| w.get(word)).copied().unwrap_or_default();
            let class = if last.is_empty() {
                if weight == 0 {
                    continue;
                }
                0
            } else if word == &last {
                0
            } else if entry.keys == key {
                1
            } else if word.starts_with(&last) {
                2
            } else if entry.keys.starts_with(&key) {
                3
            } else if last.len() >= 3 && single_edit(&last, word) {
                4
            } else {
                continue;
            };
            hits.push((
                class,
                std::cmp::Reverse(weight),
                std::cmp::Reverse(entry.frequency),
                word,
            ));
        }
        hits.sort_unstable();
        hits.into_iter()
            .take(5)
            .map(|(_, _, _, w)| w.clone())
            .collect()
    }

    pub fn correct(&self, word: &str) -> Option<String> {
        let len = word.chars().count();
        if !(5..=64).contains(&len)
            || !valid(word)
            || word.to_lowercase() != word
            || self.words.contains_key(word)
            || self.rejected.contains(word)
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
                            'a'..='z' => 1,
                            '가'..='힣' | 'ㄱ'..='ㅣ' => 2,
                            _ => 4,
                        }
                })
        };
        let script = scripts(word);
        if !script.is_power_of_two() {
            return None;
        }
        let mut matches = self
            .words
            .iter()
            .filter(|(other, entry)| {
                entry.frequency >= 3 && single_edit(word, other) && scripts(other) == script
            })
            .map(|(key, _)| key);
        let hit = matches.next()?;
        matches.next().is_none().then(|| hit.clone())
    }

    pub fn reject(&mut self, word: &str) {
        if valid(word) {
            self.rejected.insert(word.to_lowercase());
        }
    }

    pub fn learn(&mut self, text: &str, private: bool) {
        if private {
            return;
        }
        let mut previous = None;
        for token in text.split_whitespace() {
            if !valid(token) {
                previous = None;
                continue;
            }
            let word = token.to_lowercase();
            if let Some(c) = self.words.get_mut(&word) {
                c.frequency = c.frequency.saturating_add(1);
            } else if self.words.len() < 100_000 {
                self.add(&word, 1, None);
            } else {
                previous = None;
                continue;
            }
            if let Some(prev) = previous {
                let pairs = self.follows.entry(prev).or_default();
                if pairs.len() < 128 || pairs.contains_key(&word) {
                    let n = pairs.entry(word.clone()).or_default();
                    *n = n.saturating_add(1);
                }
            }
            previous = Some(word);
        }
    }

    /// Ordered keys crossed by the finger, expressed as key labels (not pixels).
    pub fn swipe(&self, keys: &str) -> Vec<String> {
        if keys.is_empty() || keys.chars().count() > 256 {
            return Vec::new();
        }
        let path = trace(&physical(keys));
        let mut scores = Vec::new();
        for (word, entry) in &self.words {
            if entry.path.first() != path.first() || entry.path.last() != path.last() {
                continue;
            }
            let allowance = path.len() / 3;
            if entry.path.len().abs_diff(path.len()) > allowance {
                continue;
            }
            let edits = distance(&entry.path, &path);
            if edits <= allowance {
                scores.push((edits, std::cmp::Reverse(entry.frequency), word));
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
