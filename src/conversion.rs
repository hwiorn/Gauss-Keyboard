//! Offline exact-reading IME. Rebuild preedit from raw keystrokes so deleting a
//! tone or the last key of a digraph reverses exactly one input event.
#[path = "conversion/kana.rs"]
mod kana;
use std::sync::OnceLock;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Language {
    Ja,
    Pinyin,
    Chewing,
}
impl Language {
    fn parse(id: &str) -> Option<Self> {
        match id.to_ascii_lowercase().replace('_', "-").as_str() {
            "ja" | "ja-jp" => Some(Self::Ja),
            "zh" | "zh-cn" | "zh-hans" | "pinyin" | "zh-pinyin" => Some(Self::Pinyin),
            "zh-tw" | "zh-hant" | "chewing" | "zhuyin" => Some(Self::Chewing),
            _ => None,
        }
    }
    fn lexicon(self) -> &'static [(&'static str, &'static str)] {
        type Index = OnceLock<Vec<(&'static str, &'static str)>>;
        static JA: Index = Index::new();
        static PIN: Index = Index::new();
        static ZHU: Index = Index::new();
        let (slot, data) = match self {
            Self::Ja => (&JA, include_str!("../data/lexicons/ja/readings.tsv")),
            Self::Pinyin => (&PIN, include_str!("../data/lexicons/zh/pinyin.tsv")),
            Self::Chewing => (&ZHU, include_str!("../data/lexicons/zh/chewing.tsv")),
        };
        slot.get_or_init(|| {
            data.lines()
                .filter_map(|line| {
                    let mut fields = line.split('\t');
                    Some((fields.next()?, fields.next()?))
                })
                .collect()
        })
    }
    fn accepts(self, c: char) -> bool {
        match self {
            Self::Ja => {
                c.is_ascii_alphabetic() || matches!(c,'\''|'ー'|'ぁ'..='ゖ'|'ァ'..='ヶ'|'-')
            }
            Self::Pinyin => {
                c.is_ascii_alphabetic()
                    || matches!(c, '\'' | 'ü' | 'Ü' | ':' | '0'..='5')
                    || accent(c).is_some()
            }
            Self::Chewing => zhuyin(c).is_some(),
        }
    }
}
fn accent(c: char) -> Option<(char, char)> {
    for (base, letters) in [
        ('a', "āáǎà"),
        ('e', "ēéěè"),
        ('i', "īíǐì"),
        ('o', "ōóǒò"),
        ('u', "ūúǔù"),
        ('v', "ǖǘǚǜ"),
    ] {
        if let Some(idx) = letters
            .chars()
            .position(|x| Some(x) == c.to_lowercase().next())
        {
            return Some((base, (b'1' + idx as u8) as char));
        }
    }
    None
}
fn zhuyin(c: char) -> Option<char> {
    if matches!(c, 'ㄅ'..='ㄩ' | 'ˉ' | 'ˊ' | 'ˇ' | 'ˋ' | '˙') {
        return Some(c);
    }
    let k = "1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/-6347".find(c.to_ascii_lowercase())?;
    "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄧㄨㄩㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦˊˇˋ˙"
        .chars()
        .nth(k)
}
fn phonetic(language: Language, display: &str) -> String {
    let mut key = String::new();
    let mut tone = None;
    let chars = display.chars().collect::<Vec<_>>();
    for (index, c) in chars.iter().copied().enumerate() {
        if let Some((base, t)) = accent(c) {
            if let Some(prev) = tone.take() {
                key.push(prev)
            }
            key.push(base);
            tone = Some(t);
            continue;
        }
        if language == Language::Pinyin && tone.is_some() && (!"aeiouv".contains(c) || c == '\'') {
            let tail = matches!(c, 'n' | 'g')
                && !chars
                    .get(index + 1)
                    .is_some_and(|k| "aeiouv".contains(*k) || accent(*k).is_some());
            if !tail {
                if let Some(t) = tone.take() {
                    key.push(t)
                }
            }
        }
        match c {
            '\'' => {}
            'ü' => key.push('v'),
            ':' if key.ends_with('u') => {
                key.pop();
                key.push('v')
            }
            'ˉ' => key.push('1'),
            'ˊ' => key.push('2'),
            'ˇ' => key.push('3'),
            'ˋ' => key.push('4'),
            '˙' | '0' => key.push('5'),
            _ => key.push(c),
        }
    }
    if let Some(t) = tone {
        key.push(t)
    }
    key
}
#[derive(Clone, Debug)]
pub struct Composer {
    language: Language,
    raw: String,
}
impl Composer {
    pub fn new(language: &str) -> Option<Self> {
        Some(Self {
            language: Language::parse(language)?,
            raw: String::new(),
        })
    }
    pub fn set_language(&mut self, language: &str) -> bool {
        self.reset();
        if let Some(lang) = Language::parse(language) {
            self.language = lang;
            true
        } else {
            false
        }
    }
    pub fn reset(&mut self) {
        self.raw.clear()
    }
    pub fn raw(&self) -> &str {
        &self.raw
    }
    pub fn backspace(&mut self) -> bool {
        self.raw.pop().is_some()
    }
    pub fn preedit(&self) -> String {
        match self.language {
            Language::Ja => kana::hiragana(&self.raw.replace('-', "ー")),
            Language::Pinyin => self.raw.to_lowercase(),
            Language::Chewing => self.raw.chars().filter_map(zhuyin).collect(),
        }
    }
    pub fn push(&mut self, c: char) -> String {
        if c.is_control() {
            return String::new();
        }
        if self.language.accepts(c) && !(c == ':' && !self.raw.ends_with(['u', 'U'])) {
            let commit = if self.raw.len() + c.len_utf8() > 256 {
                self.commit_raw()
            } else {
                String::new()
            };
            self.raw.push(c);
            return commit;
        }
        let mut output = self.commit();
        if c == ' ' && !output.is_empty() {
            return output;
        }
        output.push(match c {
            '.' => '。',
            ',' if self.language == Language::Ja => '、',
            ',' => '，',
            '!' => '！',
            '?' => '？',
            ':' => '：',
            ';' => '；',
            _ => c,
        });
        output
    }
    pub fn candidates(&self) -> Vec<String> {
        if self.raw.is_empty() {
            return vec![];
        }
        let preedit = self.preedit();
        let key = if self.language == Language::Ja {
            preedit.clone()
        } else {
            phonetic(self.language, &preedit)
        };
        let plain = key.replace(|c: char| c.is_ascii_digit(), "");
        let rows = self.language.lexicon();
        let mut list = Vec::new();
        for word in [key.as_str(), &plain] {
            if word.is_empty() {
                continue;
            }
            let at = rows.partition_point(|(k, _)| *k < word);
            for (_, value) in rows[at..].iter().take_while(|(k, _)| *k == word).take(12) {
                if !list.iter().any(|x: &String| x == value) {
                    list.push((*value).into());
                }
            }
            if plain == key {
                break;
            }
        }
        if self.language == Language::Ja {
            let katakana = kana::katakana(&preedit);
            for text in [preedit, katakana] {
                if !list.contains(&text) {
                    list.push(text)
                }
            }
        }
        if !list.contains(&self.raw) {
            list.push(self.raw.clone())
        }
        list
    }
    pub fn select(&mut self, index: usize) -> Option<String> {
        let selected = self.candidates().into_iter().nth(index)?;
        self.reset();
        Some(selected)
    }
    pub fn commit(&mut self) -> String {
        self.select(0).unwrap_or_default()
    }
    pub fn commit_raw(&mut self) -> String {
        std::mem::take(&mut self.raw)
    }
}
