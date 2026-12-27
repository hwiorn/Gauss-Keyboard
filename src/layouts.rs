//! Layout key sequences, kept for the current preedit only. The caller resets
//! the preedit on commit. A vertical bar ends a phone multi-tap without a space.
use crate::hangul::Composer;
mod aosp;
mod mobile_ko;
mod pack;
pub use aosp::{aosp_layout, aosp_locales, aosp_more_keys, AospLayout};
pub use mobile_ko::{OpenMoaDir, OpenMoaGesture};
pub use pack::{ChordState, LayoutPack, PackComposer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Dubeolsik,
    DubeolsikMobile,
    OpenMoa,
    Cheonjiin,
    CheonjiinPlus,
    CheonjiinBottom,
    CheonjiinSide,
    CheonjiinFlick,
    Naratgul,
    NaratgulPlus,
    NaratgulFlick,
    Sky2,
    Vega,
    Danmoeum,
    Motorola,
    Sebeolsik390,
    Sebeolsik391,
    Year2011,
    Year2012,
    Sun1990,
    FinalNoShift,
    Anmatae,
    P3,
    ShinP2,
    Qwerty,
    Dvorak,
    Colemak,
    Workman,
}

impl Layout {
    pub fn key_label(self, key: char) -> Option<char> {
        if !self.accepts(key) {
            return None;
        }
        let mut single = LayoutComposer::new(self);
        single.push(key);
        match (self, key) {
            (Self::Naratgul | Self::NaratgulPlus | Self::NaratgulFlick | Self::Sky2, '*') => {
                Some('획')
            }
            (Self::Naratgul | Self::NaratgulPlus | Self::NaratgulFlick | Self::Sky2, '#') => {
                Some('쌍')
            }
            (Self::Motorola, '#') => Some('한'),
            _ => single.text().chars().next(),
        }
    }
    /// A chord has one key per articulation region. Unsupported multi-key
    /// variants are rejected rather than reordered into unrelated syllables.
    pub fn compose_chord(self, keys: &str) -> Option<String> {
        if self != Self::Anmatae || keys.is_empty() {
            return None;
        }
        let mut regions = [None; 3];
        for k in keys.chars() {
            let (role, _) = anmatae_key(k)?;
            regions[role].replace(k).is_none().then_some(())?;
        }
        Some(anmatae(&regions.iter().flatten().collect::<String>()))
    }
    pub fn accepts(self, key: char) -> bool {
        match self {
            Self::Dubeolsik | Self::DubeolsikMobile | Self::Danmoeum => key.is_ascii_alphabetic(),
            Self::Cheonjiin | Self::CheonjiinSide => key.is_ascii_digit(),
            Self::CheonjiinBottom | Self::Naratgul | Self::Sky2 | Self::Vega | Self::Motorola => {
                key.is_ascii_digit() || matches!(key, '*' | '#')
            }
            Self::CheonjiinPlus | Self::NaratgulPlus => {
                key.is_ascii_alphanumeric() || matches!(key, '*' | '#')
            }
            Self::OpenMoa | Self::CheonjiinFlick | Self::NaratgulFlick => key.is_ascii_graphic(),
            _ => key.is_ascii_graphic(),
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Dubeolsik => "dubeolsik",
            Self::DubeolsikMobile => "dubeolsik-mobile",
            Self::OpenMoa => "openmoa",
            Self::Cheonjiin => "cheonjiin",
            Self::CheonjiinPlus => "cheonjiin-plus",
            Self::CheonjiinBottom => "cheonjiin-bottom",
            Self::CheonjiinSide => "cheonjiin-side",
            Self::CheonjiinFlick => "cheonjiin-flick",
            Self::Naratgul => "naratgul",
            Self::NaratgulPlus => "naratgul-plus",
            Self::NaratgulFlick => "naratgul-flick",
            Self::Sky2 => "sky2",
            Self::Vega => "vega",
            Self::Danmoeum => "danmoeum",
            Self::Motorola => "motorola",
            Self::Sebeolsik390 => "3-90",
            Self::Sebeolsik391 => "3-91",
            Self::Year2011 => "3-2011",
            Self::Year2012 => "3-2012",
            Self::Sun1990 => "3-sun1990",
            Self::FinalNoShift => "3-91_noshift",
            Self::Anmatae => "3m-anmatae",
            Self::P3 => "3-p3",
            Self::ShinP2 => "sin3-p2",
            Self::Qwerty => "qwerty",
            Self::Dvorak => "dvorak",
            Self::Colemak => "colemak",
            Self::Workman => "workman",
        }
    }
    pub fn from_id(name: &str) -> Option<Self> {
        Self::parse(name)
    }
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "dubeolsik" | "2-ksx5002" => Some(Self::Dubeolsik),
            "dubeolsik-mobile" => Some(Self::DubeolsikMobile),
            "openmoa" => Some(Self::OpenMoa),
            "cheonjiin" => Some(Self::Cheonjiin),
            "cheonjiin-plus" => Some(Self::CheonjiinPlus),
            "cheonjiin-bottom" => Some(Self::CheonjiinBottom),
            "cheonjiin-side" => Some(Self::CheonjiinSide),
            "cheonjiin-flick" => Some(Self::CheonjiinFlick),
            "naratgul" => Some(Self::Naratgul),
            "naratgul-plus" => Some(Self::NaratgulPlus),
            "naratgul-flick" => Some(Self::NaratgulFlick),
            "sky2" => Some(Self::Sky2),
            "vega" => Some(Self::Vega),
            "danmoeum" => Some(Self::Danmoeum),
            "motorola" => Some(Self::Motorola),
            "3-sun1990" => Some(Self::Sun1990),
            "3-91_noshift" => Some(Self::FinalNoShift),
            "3-2011" => Some(Self::Year2011),
            "3-2012" => Some(Self::Year2012),
            "3-90" => Some(Self::Sebeolsik390),
            "3-91" => Some(Self::Sebeolsik391),
            "3-p3" => Some(Self::P3),
            "sin3-p2" => Some(Self::ShinP2),
            "3m-anmatae" => Some(Self::Anmatae),
            "qwerty" => Some(Self::Qwerty),
            "dvorak" => Some(Self::Dvorak),
            "colemak" => Some(Self::Colemak),
            "workman" => Some(Self::Workman),
            _ => None,
        }
    }
}

pub struct LayoutComposer {
    layout: Layout,
    keys: String,
    taps: Vec<(usize, Option<u64>)>,
}
impl LayoutComposer {
    pub fn new(layout: Layout) -> Self {
        Self {
            layout,
            keys: String::new(),
            taps: Vec::new(),
        }
    }
    pub fn push(&mut self, key: char) {
        self.taps.push((self.keys.len(), None));
        self.keys.push(key);
    }

    /// Monotonic timestamps in ms. A long pause separates repeated keys,
    /// never a consonant from the next vowel. Raw push uses explicit '|'.
    pub fn push_at(&mut self, key: char, elapsed_ms: u64) {
        let repeated = match self.layout {
            Layout::Cheonjiin | Layout::CheonjiinFlick => matches!(key, '0' | '4'..='9'),
            Layout::CheonjiinBottom => matches!(key, '1'..='7'),
            Layout::CheonjiinSide => matches!(key, '0' | '1' | '2' | '4' | '5' | '7' | '8'),
            Layout::Naratgul | Layout::NaratgulFlick => matches!(key, '3' | '6'),
            Layout::Sky2 | Layout::Vega | Layout::Motorola => {
                key.is_ascii_digit() || matches!(key, '*' | '#')
            }
            Layout::DubeolsikMobile | Layout::CheonjiinPlus | Layout::Danmoeum => {
                matches!(
                    key,
                    'q' | 'w' | 'e' | 'r' | 't' | 'o' | 'p' | 'h' | 'u' | 'y' | 'n'
                )
            }
            _ => false,
        };
        let start = self.keys.len();
        if repeated
            && self.keys.ends_with(key)
            && self
                .taps
                .last()
                .and_then(|t| t.1)
                .is_some_and(|previous| elapsed_ms < previous || elapsed_ms - previous >= 600)
        {
            self.keys.push('|');
        }
        self.taps.push((start, Some(elapsed_ms)));
        self.keys.push(key);
    }
    pub fn backspace(&mut self) {
        if let Some((offset, _)) = self.taps.pop() {
            self.keys.truncate(offset);
        }
    }
    pub fn text(&self) -> String {
        match self.layout {
            Layout::Dubeolsik => compose(&self.keys),
            Layout::DubeolsikMobile => self
                .keys
                .split('|')
                .map(mobile_ko::dubeolsik_mobile)
                .collect(),
            Layout::OpenMoa => self.keys.split('|').map(mobile_ko::openmoa).collect(),
            Layout::CheonjiinPlus => self
                .keys
                .split('|')
                .map(mobile_ko::cheonjiin_plus)
                .collect(),
            Layout::CheonjiinBottom => self
                .keys
                .split('|')
                .map(mobile_ko::cheonjiin_bottom)
                .collect(),
            Layout::CheonjiinSide => self
                .keys
                .split('|')
                .map(mobile_ko::cheonjiin_side)
                .collect(),
            Layout::CheonjiinFlick => self
                .keys
                .split('|')
                .map(mobile_ko::cheonjiin_flick)
                .collect(),
            Layout::NaratgulPlus => self.keys.split('|').map(mobile_ko::naratgul_plus).collect(),
            Layout::NaratgulFlick => self
                .keys
                .split('|')
                .map(mobile_ko::naratgul_flick)
                .collect(),
            Layout::Sky2 => mobile_ko::sky2(&self.keys),
            Layout::Vega => mobile_ko::vega(&self.keys),
            Layout::Danmoeum => self.keys.split('|').map(mobile_ko::danmoeum).collect(),
            Layout::Motorola => mobile_ko::motorola(&self.keys),
            Layout::Sebeolsik390 | Layout::Sebeolsik391 => {
                three_set(&self.keys, self.layout == Layout::Sebeolsik391)
            }
            Layout::Year2011 | Layout::Year2012 => {
                revised_three(&self.keys, self.layout == Layout::Year2011)
            }
            Layout::P3 | Layout::ShinP2 => galma(&self.keys, self.layout == Layout::ShinP2),
            Layout::Sun1990 => sun1990(&self.keys),
            Layout::FinalNoShift => final_no_shift(&self.keys),
            Layout::Anmatae => anmatae(&self.keys),
            Layout::Qwerty => self.keys.clone(),
            Layout::Dvorak => latin(
                &self.keys,
                b"',.pyfgcrl/=aoeuidhtns-;qjkxbmwvz[]",
                b"\"<>PYFGCRL?+AOEUIDHTNS_:QJKXBMWVZ{}",
            ),
            Layout::Colemak => latin(
                &self.keys,
                b"qwfpgjluy;[]arstdhneio'zxcvbkm,./-=",
                b"QWFPGJLUY:{}ARSTDHNEIO\"ZXCVBKM<>?_+",
            ),
            Layout::Workman => latin(
                &self.keys,
                b"qdrwbjfup;[]ashtgyneoi'zxmcvkl,./-=",
                b"QDRWBJFUP:{}ASHTGYNEOI\"ZXMCVKL<>?_+",
            ),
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

fn latin(input: &str, plain: &[u8; 35], shift: &[u8; 35]) -> String {
    const L: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,./-=";
    const U: &str = "QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>?_+";
    input
        .chars()
        .map(|k| {
            L.find(k)
                .map(|i| plain[i] as char)
                .or_else(|| U.find(k).map(|i| shift[i] as char))
                .unwrap_or(k)
        })
        .collect()
}

// Modern lower row roles from the MIT unim reference. Keep explicit
// onsets and finals separate even when their glyphs are identical.
fn anmatae_key(k: char) -> Option<(usize, char)> {
    [
        ("qwertasdfg", "atsfgqwerd"),
        ("yuiophjkl;", "uimybjklhn"),
        ("zxcvbnm,./", "weqrdtsafg"),
    ]
    .iter()
    .enumerate()
    .find_map(|(role, (row, values))| row.find(k).map(|i| (role, values.as_bytes()[i] as char)))
}
fn anmatae(keys: &str) -> String {
    let mut result = String::new();
    let mut segment = String::new();
    let mut previous = 0;
    for k in keys.chars() {
        if let Some((role, value)) = anmatae_key(k) {
            if role == 0 || role < previous {
                result.push_str(&compose(&segment));
                segment.clear();
            }
            segment.push(value);
            previous = role;
        } else {
            result.push_str(&compose(&segment));
            segment.clear();
            result.push(k);
        }
    }
    result.push_str(&compose(&segment));
    result
}

// Resolve dual-purpose keys by syllable position; each row maps a physical
// key to a two-set token. A leading vowel prefix can take a second medial.
fn galma(input: &str, shin: bool) -> String {
    let mut result = String::new();
    let mut segment = String::new();
    let mut stage = 0;
    let (initials, vowels, finals) = if shin {
        ("khuyi;njlo/pm'", "fewqrctsvxbagdz", "csgwzeqxavbtrfd")
    } else {
        ("khuyi;njlo0pm'", "ft6Trce7v4b5gd8", "xscwz3q2av1refd")
    };
    let lookup = |row: &str, values: &str, k: char| {
        row.chars()
            .position(|c| c == k)
            .map(|i| values.as_bytes()[i] as char)
    };
    for k in input.chars() {
        let onset = lookup(initials, "rsefaqtdwczvgx", k);
        let vowel = match (shin, k, stage) {
            (true, '/', 1) | (false, '/', _) => Some('h'),
            (true, 'o', 1) | (false, '9', _) => Some('n'),
            (true, 'i', 1) => Some('m'),
            _ => lookup(vowels, "koiOjpuPhynbml_", k),
        };
        let tail = lookup(
            finals,
            if shin {
                "rsefaqtTdwczxvg"
            } else {
                "rsefaqtTdwzcxvg"
            },
            k,
        );
        let selected = if stage >= 2 && tail.is_some() {
            tail.map(|x| (3, x))
        } else if stage == 1 && vowel.is_some() {
            vowel.map(|x| (2, x))
        } else {
            onset
                .map(|x| (1, x))
                .or_else(|| vowel.map(|x| (2, x)))
                .or_else(|| tail.map(|x| (3, x)))
        };
        if let Some((role, v)) = selected {
            if role == 1
                && stage == 1
                && segment.starts_with(v)
                && segment.len() == 1
                && "reqtw".contains(v)
            {
                segment.make_ascii_uppercase();
                continue;
            }
            if role == 1 || role < stage {
                result.push_str(&compose(&segment));
                segment.clear();
            }
            if v == '_' {
                segment.push_str("ml")
            } else {
                segment.push(v);
            }
            stage = role;
        } else {
            result.push_str(&compose(&segment));
            segment.clear();
            result.push(k);
            stage = 0;
        }
    }
    result.push_str(&compose(&segment));
    result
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

fn final_symbol(key: char) -> char {
    match key {
        'Y' => '5',
        'U' => '6',
        'I' => '7',
        'O' => '8',
        'P' => '9',
        'H' => '0',
        'J' => '1',
        'K' => '2',
        'L' => '3',
        ':' => '4',
        'B' => '?',
        'N' => '-',
        'M' => '"',
        '<' => ',',
        '>' => '.',
        '?' => '!',
        '~' => '※',
        '^' => '=',
        '&' => '“',
        '*' => '”',
        '(' => '\'',
        ')' => '~',
        '_' => ';',
        '+' => '<',
        '|' => '\\',
        '`' => '*',
        '-' => ')',
        '=' => '>',
        '\\' => ':',
        '[' => '(',
        ']' => '<',
        '{' => '%',
        '}' => '/',
        '"' => '·',
        _ => key,
    }
}

// 3-90 and 3-91 have distinct physical onset and coda keys. Build one syllable at a
// time to prevent an explicit coda migrating onto the next syllable.
// No-shift layouts encode either a relocated key or an explicit key pair.
// Reduce them to already tested three-set articulation, not two-set guesses.
fn sun1990(input: &str) -> String {
    let mut physical = String::new();
    for key in input.chars() {
        physical.push(match key {
            '9' => '0',
            '0' => 'R',
            '/' => 'A',
            '-' => '!',
            '=' => 'Z',
            '\\' => 'E',
            '[' => 'W',
            ']' => 'Q',
            k => k,
        });
    }
    three_set(&physical, false)
}

fn final_no_shift(input: &str) -> String {
    let mut keys = input.chars().peekable();
    let mut physical = String::new();
    while let Some(k) = keys.next() {
        let following = keys.peek().copied();
        let replacement = match (k, following) {
            ('k', Some('j')) | ('j', Some('k')) => Some("kk"),
            ('u', Some('i')) | ('i', Some('u')) => Some("uu"),
            (';', Some('l')) | ('l', Some(';')) => Some(";;"),
            ('n', Some('m')) | ('m', Some('n')) => Some("nn"),
            ('l', Some('k')) | ('k', Some('l')) => Some("ll"),
            ('/' | '9', Some('f')) => Some("vf"),
            ('/' | '9', Some('r')) => Some("vr"),
            ('/' | '9', Some('t')) => Some("bt"),
            ('/' | '9', Some('c')) => Some("bc"),
            ('/' | '9', Some('g')) => Some("G"),
            ('/', Some('e')) => Some("7"),
            ('/', Some('v')) => Some("8"),
            ('/', Some('b')) => Some("bd"),
            ('[', Some(ch)) => match ch {
                '1' => Some("!"),
                '2' => Some("@"),
                '3' => Some("#"),
                'q' => Some("Q"),
                'w' => Some("W"),
                'a' => Some("A"),
                's' => Some("S"),
                'z' => Some("Z"),
                'x' => Some("X"),
                '4' => Some("F"),
                '5' => Some("wW"),
                'e' => Some("E"),
                'r' => Some("R"),
                't' => Some("T"),
                'd' => Some("D"),
                'f' => Some("$"),
                'c' => Some("C"),
                _ => None,
            },
            _ => None,
        };
        if let Some(mapped) = replacement {
            physical.push_str(mapped);
            keys.next();
        } else {
            match k {
                '/' => physical.push_str("vd"),
                '9' => physical.push_str("bd"),
                _ => physical.push(k),
            }
        }
    }
    three_set(&physical, true)
}

// Modern revisions share vowel and simple-final positions. Do not
// translate unverified shifted punctuation through the older layouts.
fn revised_three(input: &str, year2011: bool) -> String {
    let mut out = String::new();
    let mut run = String::new();
    for k in input.chars() {
        let mapped = match k {
            'r' => 't',
            't' => 'r',
            'T' => 'R',
            'E' => '!',
            'C' => 'E',
            'F' => 'C',
            'R' => 'V',
            'D' if year2011 => {
                run.push_str("w3");
                continue;
            }
            'D' => 'D',
            'V' if !year2011 => 'F',
            'A' | 'S' | 'X' | 'W' | 'Q' | 'Z' | 'a'..='z' | '0'..='9' | ';' | '\'' | '/' => k,
            _ => {
                out.push_str(&three_set(&run, false));
                run.clear();
                out.push(k);
                continue;
            }
        };
        run.push(mapped);
    }
    out.push_str(&three_set(&run, false));
    out
}

fn three_set(input: &str, final_layout: bool) -> String {
    let mut out = String::new();
    let mut cell = String::new();
    let mut stage = 0;
    for key in input.chars() {
        let (role, mapped) = match key {
            '!' if final_layout => (3, "R"),
            '@' if final_layout => (3, "fr"),
            '#' if final_layout => (3, "w"),
            '$' if final_layout => (3, "fa"),
            '%' if final_layout => (3, "fg"),
            'E' if final_layout => (3, "sw"),
            'D' if final_layout => (3, "fq"),
            'T' if final_layout => (3, "ft"),
            'V' if final_layout => (3, "rt"),
            'C' if final_layout => (3, "z"),
            'G' if final_layout => (2, "O"),
            'R' if final_layout => (3, "fg"),
            'F' if final_layout => (3, "fv"),
            'Y' | 'U' | 'I' | 'O' | 'P' | 'H' | 'J' | 'K' | 'L' | ':' | 'B' if final_layout => {
                (0, "")
            }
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
            out.push(if final_layout {
                final_symbol(key)
            } else {
                match key {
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
                }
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
