#[test]
fn previous_survives_invalid_input_and_tampering_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("dictionaries"), true).unwrap();
    let path = dir.path().join("words.txt");
    std::fs::write(&path, "café\t7\ncafe\u{301}\t9\ncat\t9").unwrap();
    let metadata = store.install("en", &path, false).unwrap();
    assert_eq!(metadata.count, 2);
    for bad in ["", "text\t0", "invalid word", "word\t4294967296"] {
        std::fs::write(&path, bad).unwrap();
        assert!(store.install("en", &path, false).is_err());
        assert_eq!(store.read("en").unwrap().0, metadata);
    }
    std::fs::write(&path, "car").unwrap();
    assert_eq!(store.install("en", &path, true).unwrap().count, 3);
    let target = store.path("en").unwrap();
    let data = std::fs::read_to_string(&target)
        .unwrap()
        .replace("cat", "cap");
    std::fs::write(&target, data).unwrap();
    assert!(store.read("en").is_err());
    assert!(store.install("en", &path, true).is_err());
    store.remove("en").unwrap();
}

#[test]
fn known() {
    let d = bundled("en", b"word\t1\nwork\t5").unwrap();
    assert_eq!(d.suggest("wo", 1), ["work"]);
    assert!(bundled("bad", b"test\t1").is_err());
}

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
    io,
    sync::Arc,
};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
type Words = BTreeMap<String, u32>;
type Rank = (u32, Reverse<usize>);
#[derive(Clone, Debug)]
pub struct Dictionary {
    locale: String,
    entries: Arc<[(String, u32)]>,
    prefix_sum: Arc<[u64]>,
    tree: Arc<[Rank]>,
}
pub(crate) fn normalize(locale: &str, text: &str) -> String {
    let turkic = matches!(locale, "tr" | "az");
    text.nfc()
        .map(|c| match c {
            'I' if turkic => 'ı',
            'İ' if turkic => 'i',
            '’' | '‘' | 'ʼ' => char::from(39),
            _ => c,
        })
        .flat_map(char::to_lowercase)
        .nfc()
        .collect()
}
impl Dictionary {
    fn build(locale: &str, words: Words) -> Self {
        let n = words.len().next_power_of_two();
        let mut tree = vec![(0, Reverse(0)); 2 * n];
        for (i, &freq) in words.values().enumerate() {
            tree[n + i] = (freq, Reverse(i));
        }
        for i in (1..n).rev() {
            tree[i] = tree[i * 2].max(tree[i * 2 + 1]);
        }
        let mut prefix_sum = Vec::with_capacity(words.len() + 1);
        prefix_sum.push(0u64);
        let mut acc = 0u64;
        for &freq in words.values() {
            acc = acc.saturating_add(u64::from(freq));
            prefix_sum.push(acc);
        }
        Self {
            locale: locale.to_owned(),
            entries: words.into_iter().collect(),
            prefix_sum: prefix_sum.into(),
            tree: tree.into(),
        }
    }
    /// O(log N) prefix frequency sum via binary search + O(1) prefix_sum range lookup.
    pub fn prefix_mass(&self, prefix: &str) -> u64 {
        if prefix.is_empty() || prefix.len() > 256 {
            return 0;
        }
        let prefix = normalize(&self.locale, prefix);
        let a = self.entries.partition_point(|(w, _)| w < &prefix);
        let b = self
            .entries
            .partition_point(|(w, _)| w < &prefix || w.starts_with(&prefix));
        self.prefix_sum[b].saturating_sub(self.prefix_sum[a])
    }
    /// Compute smoothed next-character probabilities P(c | prefix) over a small set
    /// of spatial neighbor candidates (typically 3–7 chars). Smooth Laplace backoff
    /// ensures OOV words are never fought.
    pub fn next_char_probs(&self, prefix: &str, candidates: &[char]) -> Vec<(char, f32)> {
        if candidates.is_empty() {
            return Vec::new();
        }
        let mut masses = Vec::with_capacity(candidates.len());
        let mut total_mass = 0u64;
        let mut probe = String::with_capacity(prefix.len() + 4);
        for &ch in candidates {
            probe.clear();
            probe.push_str(prefix);
            probe.push(ch);
            let m = self.prefix_mass(&probe);
            total_mass = total_mass.saturating_add(m);
            masses.push((ch, m));
        }
        let alpha = 1.0 + 0.01 * (total_mass as f64 / candidates.len() as f64);
        let denom = total_mass as f64 + alpha * candidates.len() as f64;
        masses
            .into_iter()
            .map(|(ch, m)| (ch, ((m as f64 + alpha) / denom) as f32))
            .collect()
    }
    pub fn frequency(&self, word: &str) -> Option<u32> {
        let key = normalize(&self.locale, word);
        self.entries
            .binary_search_by(|(w, _)| w.cmp(&key))
            .ok()
            .map(|i| self.entries[i].1)
    }
    pub fn iter(&self) -> impl Iterator<Item = (&str, u32)> {
        self.entries.iter().map(|(s, f)| (s.as_str(), *f))
    }
    pub fn suggest(&self, prefix: &str, limit: usize) -> Vec<String> {
        if prefix.is_empty() || prefix.len() > 256 {
            return vec![];
        }
        let prefix = normalize(&self.locale, prefix);
        let n = self.tree.len() / 2;
        let mut a = n + self.entries.partition_point(|(w, _)| w < &prefix);
        let mut b = n + self
            .entries
            .partition_point(|(w, _)| w < &prefix || w.starts_with(&prefix));
        let mut queue = BinaryHeap::new();
        while a < b {
            if a % 2 == 1 {
                queue.push((self.tree[a], a));
                a += 1;
            }
            if b % 2 == 1 {
                b -= 1;
                queue.push((self.tree[b], b));
            }
            a /= 2;
            b /= 2;
        }
        let mut out = Vec::new();
        while out.len() < limit {
            let Some((_, i)) = queue.pop() else { break };
            if i >= n {
                out.push(self.entries[i - n].0.clone());
            } else {
                for j in [2 * i, 2 * i + 1] {
                    queue.push((self.tree[j], j));
                }
            }
        }
        out
    }
}

const MAX: usize = 32 * 1024 * 1024;
fn bad(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason.to_owned())
}
fn known_locale(id: &str) -> io::Result<()> {
    crate::locale::lookup(id)
        .filter(|l| l.id == id)
        .map(|_| ())
        .ok_or_else(|| bad("unknown dictionary locale"))
}
fn valid_word(word: &str, freq: u32) -> bool {
    let join = |c: char| matches!(c, '-' | '\u{27}' | '’');
    !(freq == 0
        || word.chars().count() > 64
        || !word.starts_with(char::is_alphabetic)
        || word.ends_with(join)
        || word.ends_with('/')
        || word.contains("//")
        || !word
            .chars()
            .all(|c| c.is_alphabetic() || is_combining_mark(c) || join(c) || c == '/'))
}
// UTF-8 Hunspell subset: explicit stems only, no .aff expansion or flag aliases.
// Validate alphabetic and comma-separated numeric flags and two-letter
// morphology fields, but never retain them in the suggestion text.
fn hunspell_stem(line: &str) -> Option<String> {
    let mut columns = line.split('\t');
    let entry = columns.next()?;
    for column in columns {
        if column.trim().is_empty() {
            return None;
        }
        for field in column.split(' ').filter(|s| !s.is_empty()) {
            let (tag, value) = field.split_once(':')?;
            if tag.len() != 2
                || !tag.bytes().all(|b| b.is_ascii_alphabetic())
                || value.is_empty()
                || value.contains(char::is_control)
            {
                return None;
            }
        }
    }
    let mut chars = entry.chars();
    let mut stem = String::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if chars.next()? != '/' {
                    return None;
                }
                stem.push('/');
            }
            '/' => {
                let flags = chars.as_str();
                if flags.is_empty()
                    || !(flags.chars().all(char::is_alphabetic)
                        || flags.split(',').all(|f| {
                            f.bytes().all(|b| b.is_ascii_digit())
                                && f.parse::<u16>().is_ok_and(|n| n > 0)
                        }))
                {
                    return None;
                }
                break;
            }
            _ => stem.push(c),
        }
    }
    Some(stem)
}

fn parse(locale: &str, bytes: &[u8], dic: bool, strict: bool) -> io::Result<Words> {
    if bytes.len() > MAX {
        return Err(bad("dictionary exceeds 32 MiB"));
    }
    let input = std::str::from_utf8(bytes).map_err(|_| bad("dictionary must be UTF-8"))?;
    let mut lines = input.trim_start_matches('\u{feff}').lines().enumerate();
    let declared = if dic {
        Some(
            lines
                .next()
                .and_then(|(_, v)| v.parse::<usize>().ok())
                .ok_or_else(|| bad("expected Hunspell count"))?,
        )
    } else {
        None
    };
    let mut words = Words::new();
    let mut count = 0;
    for (i, line) in lines {
        if line.is_empty() {
            continue;
        }
        let invalid = || bad(&format!("invalid dictionary record on line {}", i + 1));
        if line.len() > 1024 {
            return Err(invalid());
        }
        let stem;
        let (raw, freq) = if dic {
            stem = hunspell_stem(line).ok_or_else(invalid)?;
            (stem.as_str(), 1)
        } else if let Some((raw, n)) = line.split_once('\t') {
            if !n.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid());
            }
            (raw, n.parse::<u32>().map_err(|_| invalid())?)
        } else if strict {
            return Err(invalid());
        } else {
            (line, 1)
        };
        let word = normalize(locale, raw);
        if (!dic && word.contains('/')) || !valid_word(&word, freq) {
            return Err(invalid());
        }
        let best = words.entry(word).or_default();
        *best = (*best).max(freq);
        count += 1;
        if count > 500_000 {
            return Err(bad("dictionary exceeds 500000 rows"));
        }
    }
    if count == 0 || declared.is_some_and(|n| n != count) {
        return Err(bad("dictionary empty or incorrect row count"));
    }
    Ok(words)
}
pub fn bundled(locale: &str, bytes: &[u8]) -> io::Result<Dictionary> {
    known_locale(locale)?;
    parse(locale, bytes, false, true).map(|words| Dictionary::build(locale, words))
}

#[test]
fn missing_source_is_not_installed() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("dictionaries"), true).unwrap();
    assert!(store
        .install("en", &dir.path().join("absent"), false)
        .is_err());
    assert_eq!(
        store.read("en").unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    assert!(store.remove("en").is_err());
}

#[test]
fn all_locales_have_a_dictionary() {
    let mut count = 0;
    for locale in crate::language::catalogue() {
        let dictionary = builtin(locale.id).unwrap_or_else(|err| panic!("{} {err}", locale.id));
        assert!(dictionary.iter().count() > 100);
        count += 1;
    }
    assert_eq!(count, 43);
}

macro_rules! lexicons {
 ($id:expr,$($locale:literal),+) => {match $id {
 $($locale=>(include_bytes!(concat!("../data/lexicons/cldr/", $locale, ".tsv")).as_slice(),include_bytes!(concat!("../data/lexicons/common/", $locale, ".tsv")).as_slice()),)+
 _=>return Err(bad("unavailable dictionary"))
 }};
}
macro_rules! aosp_lexicons {
 ($id:expr,$($locale:literal),+) => {match $id {
 $($locale=>Some(include_bytes!(concat!("../data/lexicons/aosp-latinime/", $locale, ".tsv")).as_slice()),)+
 _=>None
 }};
}
pub fn builtin(locale: &str) -> io::Result<Dictionary> {
    known_locale(locale)?;
    let (cldr, common) = lexicons!(
        locale, "ar", "az", "be", "bg", "bs", "ca", "chewing", "cs", "da", "de", "el", "en",
        "en@dv", "eo", "es", "fa", "fi", "fr-ch", "fr", "gd", "he", "hr", "hu", "is", "it", "ja",
        "ko", "lt", "lv", "mk", "nb", "nl", "pinyin", "pl", "pt", "ro", "ru", "sl", "sr", "sv",
        "th", "tr", "uk"
    );
    let mut words = parse(locale, cldr, false, true)?;
    for (word, count) in parse(locale, common, false, true)? {
        let total = words.entry(word).or_default();
        *total = total.saturating_add(count);
    }
    if let Some(aosp) = aosp_lexicons!(
        locale, "cs", "da", "de", "el", "en", "en@dv", "es", "fi", "fr-ch", "fr", "he", "hr", "it",
        "lt", "lv", "nb", "nl", "pl", "pt", "ro", "ru", "sl", "sr", "sv", "tr"
    ) {
        for (word, count) in parse(locale, aosp, false, true)? {
            let total = words.entry(word).or_default();
            *total = total.saturating_add(count);
        }
    }
    Ok(Dictionary::build(locale, words))
}
pub fn load_active(locale: &str) -> io::Result<Dictionary> {
    match load(locale) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => builtin(locale),
        other => other,
    }
}

mod store;
#[cfg(test)]
use store::Store;
pub use store::{
    import_new, install, install_checked, list, load, remove, remove_checked, Metadata,
};

#[test]
fn locale_sensitive_lookup() {
    let d = bundled("en", "can’t\t9".as_bytes()).unwrap();
    assert_eq!(d.frequency("canʼt"), Some(9));
    for locale in ["tr", "az"] {
        let d = bundled(locale, "İzmir\t5\nIrmak\t8".as_bytes()).unwrap();
        assert_eq!(d.frequency("izmir"), Some(5));
        assert_eq!(d.frequency("irmak"), None);
        assert_eq!(d.suggest("I", 2), ["ırmak"]);
        assert_eq!(d.suggest("I\u{307}", 2), ["izmir"]);
    }
}

#[test]
fn hunspell_stems_and_rejected_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("dictionaries"), true).unwrap();
    let file = dir.path().join("words.dic");
    std::fs::write(
        &file,
        "3\nstem\tpo:noun\ncat/AB\tpo:noun st:cat\nand\\/or/1,3",
    )
    .unwrap();
    let original = store.install("en", &file, false).unwrap();
    assert_eq!(
        store
            .read("en")
            .unwrap()
            .1
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["and/or", "cat", "stem"]
    );
    for invalid in [
        "bad/",
        "bad/A/B",
        "bad/2,,3",
        "bad/1,X",
        "bad/AB\\",
        "bad/AB\tgarbage",
        "bad\tpo:",
        "bad\\word",
    ] {
        std::fs::write(&file, format!("1\n{invalid}")).unwrap();
        assert!(store.install("en", &file, false).is_err(), "{invalid:?}");
        assert_eq!(store.read("en").unwrap().0, original);
    }
}
