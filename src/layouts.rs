//! Layout key sequences, kept for the current preedit only. The caller resets
//! the preedit on commit. A vertical bar ends a phone multi-tap without a space.
use crate::hangul::Composer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Dubeolsik,
    Cheonjiin,
    Naratgul,
    Sebeolsik390,
}

impl Layout {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "dubeolsik" => Some(Self::Dubeolsik),
            "cheonjiin" => Some(Self::Cheonjiin),
            "naratgul" => Some(Self::Naratgul),
            "3-90" => Some(Self::Sebeolsik390),
            _ => None,
        }
    }
}

pub struct LayoutComposer {
    layout: Layout,
    keys: String,
}
impl LayoutComposer {
    pub fn new(layout: Layout) -> Self {
        Self {
            layout,
            keys: String::new(),
        }
    }
    pub fn push(&mut self, key: char) {
        self.keys.push(key);
    }
    pub fn backspace(&mut self) {
        self.keys.pop();
    }
    pub fn text(&self) -> String {
        match self.layout {
            Layout::Dubeolsik => compose(&self.keys),
            Layout::Sebeolsik390 => three_set(&self.keys),
            Layout::Cheonjiin | Layout::Naratgul => self
                .keys
                .split('|')
                .map(|s| {
                    let translated = if self.layout == Layout::Cheonjiin {
                        cheonjiin(s)
                    } else {
                        naratgul(s)
                    };
                    compose(&translated)
                })
                .collect(),
        }
    }
}

fn compose(keys: &str) -> String {
    let mut c = Composer::default();
    keys.chars().for_each(|key| c.push(key));
    c.text()
}

// 1 = vertical, 2 = dot, 3 = horizontal. Longest complete stroke first.
fn cheonjiin(mut input: &str) -> String {
    let mut keys = String::new();
    while let Some(key) = input.chars().next() {
        if let Some((pattern, value)) = [
            ("32211", "np"),
            ("3221", "nj"),
            ("1221", "O"),
            ("2211", "P"),
            ("122", "i"),
            ("221", "u"),
            ("223", "y"),
            ("322", "b"),
            ("121", "o"),
            ("211", "p"),
            ("12", "k"),
            ("21", "j"),
            ("23", "h"),
            ("32", "n"),
            ("1", "l"),
            ("2", "ㆍ"),
            ("3", "m"),
        ]
        .iter()
        .find(|(pattern, _)| input.starts_with(pattern))
        {
            input = &input[pattern.len()..];
            keys.push_str(value);
            continue;
        }
        let group = match key {
            '4' => "rzR",
            '5' => "sf",
            '6' => "exE",
            '7' => "qvQ",
            '8' => "tgT",
            '9' => "wcW",
            '0' => "da",
            _ => "",
        };
        input = &input[key.len_utf8()..];
        if group.is_empty() {
            keys.push(key);
        } else {
            let extra = input.bytes().take_while(|b| *b == key as u8).count();
            input = &input[extra..];
            keys.push(group.as_bytes()[extra % group.len()] as char);
        }
    }
    keys
}

// Naratgul rows: ㄱ ㄴ ㅏ/ㅓ, ㄹ ㅁ ㅗ/ㅜ, ㅅ ㅇ ㅣ, stroke ㅡ double.
fn naratgul(input: &str) -> String {
    let mut keys = String::new();
    for key in input.chars() {
        let previous = keys.chars().next_back();
        let next = match (previous, key) {
            (Some('k'), '3') => Some('j'),
            (Some('h'), '6') => Some('n'),
            (Some('k'), '9') => Some('o'),
            (Some('j'), '9') => Some('p'),
            (Some('i'), '9') => Some('O'),
            (Some('u'), '9') => Some('P'),
            (Some(last), '*' | '#') => {
                let cycles: &[&str] = if key == '*' {
                    &[
                        "rz", "sex", "aqv", "twc", "dg", "ki", "ju", "hy", "nb", "oO", "pP",
                    ]
                } else {
                    &["rR", "eE", "qQ", "tT", "wW", "oO", "pP"]
                };
                cycles.iter().find_map(|cycle| {
                    cycle
                        .find(last)
                        .map(|i| cycle.as_bytes()[(i + 1) % cycle.len()] as char)
                })
            }
            _ => None,
        };
        if let Some(replacement) = next {
            keys.pop();
            keys.push(replacement);
        } else if key.is_ascii_digit() {
            keys.push(b"mrskfahtdl"[(key as u8 - b'0') as usize] as char);
        } else if !matches!(key, '*' | '#') {
            keys.push(key);
        }
    }
    keys
}

// 3-90 has distinct physical onset and coda keys. Build one syllable at a
// time to prevent an explicit coda migrating onto the next syllable.
fn three_set(input: &str) -> String {
    let mut out = String::new();
    let mut cell = String::new();
    let mut stage = 0;
    for key in input.chars() {
        let (role, mapped) = match key {
            'k' => (1, "r"),
            'h' => (1, "s"),
            'u' => (1, "e"),
            'y' => (1, "f"),
            'i' => (1, "a"),
            ';' => (1, "q"),
            'n' => (1, "t"),
            'j' => (1, "d"),
            'l' => (1, "w"),
            'o' => (1, "c"),
            '0' => (1, "z"),
            '\'' => (1, "x"),
            'p' => (1, "v"),
            'm' => (1, "g"),
            'f' => (2, "k"),
            'r' => (2, "o"),
            '6' => (2, "i"),
            'R' => (2, "O"),
            't' => (2, "j"),
            'c' => (2, "p"),
            'e' => (2, "u"),
            '7' => (2, "P"),
            'v' | '/' => (2, "h"),
            '4' => (2, "y"),
            'b' | '9' => (2, "n"),
            '5' => (2, "b"),
            'g' => (2, "m"),
            '8' => (2, "ml"),
            'd' => (2, "l"),
            'x' => (3, "r"),
            'F' => (3, "R"),
            's' => (3, "s"),
            'S' => (3, "sg"),
            'A' => (3, "e"),
            'w' => (3, "f"),
            'D' => (3, "fr"),
            'C' => (3, "fa"),
            'V' => (3, "fg"),
            'z' => (3, "a"),
            '3' => (3, "q"),
            'X' => (3, "qt"),
            'q' => (3, "t"),
            '2' => (3, "T"),
            'a' => (3, "d"),
            '!' => (3, "w"),
            'Z' => (3, "c"),
            'E' => (3, "z"),
            'W' => (3, "x"),
            'Q' => (3, "v"),
            '1' => (3, "g"),
            _ => (0, ""),
        };
        if role == 1
            && stage == 1
            && cell == mapped
            && matches!(mapped, "r" | "e" | "q" | "t" | "w")
        {
            cell.make_ascii_uppercase();
            continue;
        }
        if role == 0 || role == 1 || role < stage {
            out.push_str(&compose(&cell));
            cell.clear();
        }
        if role == 0 {
            out.push(match key {
                '<' => '2',
                '>' => '3',
                'B' => '!',
                'G' => '/',
                'H' => '\'',
                'I' => '8',
                'J' => '4',
                'K' => '5',
                'L' => '6',
                'M' => '1',
                'N' => '0',
                'O' => '9',
                'P' => '>',
                'T' => ';',
                'U' => '7',
                'Y' => '<',
                _ => key,
            });
        } else {
            cell.push_str(mapped);
        }
        stage = role;
    }
    out.push_str(&compose(&cell));
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    fn input(layout: Layout, keys: &str) -> LayoutComposer {
        let mut c = LayoutComposer::new(layout);
        keys.chars().for_each(|k| c.push(k));
        c
    }
    #[test]
    fn same_word_across_layouts() {
        for (id, keys) in [
            ("dubeolsik", "gksrmf"),
            ("cheonjiin", "881254355"),
            ("naratgul", "8*32104"),
            ("3-90", "mfskgw"),
        ] {
            let mut c = input(Layout::parse(id).unwrap(), keys);
            assert_eq!(c.text(), "한글", "{id}");
            c.backspace();
            c.push(keys.chars().last().unwrap());
            assert_eq!(c.text(), "한글");
        }
        assert!(Layout::parse("unknown").is_none());
    }
    #[test]
    fn multi_tap_rewrites_only_last_key() {
        let mut c = input(Layout::Cheonjiin, "442312");
        assert_eq!(c.text(), "콰");
        c.backspace();
        assert_eq!(c.text(), "쾨");
        assert_eq!(input(Layout::Cheonjiin, "412!412").text(), "가!가");
        assert_eq!(input(Layout::Cheonjiin, "2").text(), "ㆍ");
    }
    #[test]
    fn strokes_and_doubles() {
        assert_eq!(
            input(Layout::Naratgul, "1#3 2*3 2**3 5*39").text(),
            "까 다 타 배"
        );
    }
    #[test]
    fn separate_onsets_and_finals() {
        assert_eq!(
            input(Layout::Sebeolsik390, "kfh kfs kfxf kkf").text(),
            "가ㄴ 간 각ㅏ 까"
        );
        assert_eq!(input(Layout::Sebeolsik390, "kfD kf3q").text(), "갉 값");
    }
    #[test]
    fn every_vowel_on_mobile_keypads() {
        let vowels = "ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ";
        for (layout,cases) in [(Layout::Cheonjiin,"12 121 122 1221 21 211 221 2211 23 2312 23121 231 223 32 3221 32211 321 322 3 31 1"),(Layout::Naratgul,"3 39 3* 3*9 33 339 33* 33*9 6 63 639 69 6* 66 6633 66339 669 66* 0 09 9")]{
  for (key,v) in cases.split_whitespace().zip(vowels.chars()){assert_eq!(input(layout,key).text(),v.to_string(),"{layout:?} {key}");}
 }
    }
}
