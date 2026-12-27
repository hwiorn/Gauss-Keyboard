//! Incremental modern Korean two-set composition, independent of the desktop IME.

// Initial consonants and vowels follow Unicode syllable order. Index zero in
// the final table denotes an open syllable.
const INITIALS: &[u8] = b"rRseEfaqQtTdwWczxvg";
const JAMO: [char; 19] = [
    'ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ',
    'ㅌ', 'ㅍ', 'ㅎ',
];
const FINALS: &[u8] = b"_rR_s__ef_______aq_tTdwczxvg";
const CLUSTERS: [(u8, u8, u8); 11] = [
    (1, 9, 3),
    (4, 12, 5),
    (4, 18, 6),
    (8, 0, 9),
    (8, 6, 10),
    (8, 7, 11),
    (8, 9, 12),
    (8, 16, 13),
    (8, 17, 14),
    (8, 18, 15),
    (17, 9, 18),
];

fn vowel(key: u8) -> Option<u8> {
    b"koiOjpuPh___yn___bm_l"
        .iter()
        .position(|&v| v == key)
        .map(|i| i as u8)
}

fn combine(first: u8, second: u8) -> Option<u8> {
    match (first, second) {
        (8, 0) => Some(9),
        (8, 1) => Some(10),
        (8, 20) => Some(11),
        (13, 4) => Some(14),
        (13, 5) => Some(15),
        (13, 20) => Some(16),
        (18, 20) => Some(19),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Preedit {
    Initial(u8),
    Vowel(u8),
    Syllable(u8, u8, u8),
}

impl Preedit {
    fn render(self) -> char {
        match self {
            Self::Initial(i) => JAMO[i as usize],
            Self::Vowel(v) => {
                char::from_u32(0x314F + u32::from(v)).expect("valid compatibility vowel")
            }
            Self::Syllable(i, v, f) => {
                let offset = (u32::from(i) * 21 + u32::from(v)) * 28 + u32::from(f);
                char::from_u32(0xAC00 + offset).expect("valid modern Hangul syllable")
            }
        }
    }

    fn from_char(ch: char) -> Option<Self> {
        let code = ch as u32;
        if (0xAC00..=0xD7A3).contains(&code) {
            let offset = code - 0xAC00;
            let i = (offset / 588) as u8;
            let v = ((offset / 28) % 21) as u8;
            let f = (offset % 28) as u8;
            Some(Self::Syllable(i, v, f))
        } else if let Some(i) = JAMO.iter().position(|&j| j == ch) {
            Some(Self::Initial(i as u8))
        } else if (0x314F..=0x3163).contains(&code) {
            Some(Self::Vowel((code - 0x314F) as u8))
        } else {
            None
        }
    }
}

fn dubeolsik_byte(key: char) -> Option<u8> {
    if key.is_ascii_alphabetic() {
        return Some(match key {
            'R' | 'E' | 'Q' | 'T' | 'W' | 'O' | 'P' => key,
            _ => key.to_ascii_lowercase(),
        } as u8);
    }
    if let Some(i) = JAMO.iter().position(|&j| j == key) {
        return Some(INITIALS[i]);
    }
    let code = key as u32;
    if (0x314F..=0x3163).contains(&code) {
        let v = (code - 0x314F) as usize;
        let b = b"koiOjpuPh___yn___bm_l"[v];
        if b != b'_' {
            return Some(b);
        }
    }
    None
}

/// Static O(1) Hangul jamo transition prior based on the current composing preedit.
/// Accepts either Dubeolsik ASCII keys (e.g. 'r', 'k') or compatibility jamo ('ㄱ', 'ㅏ').
pub fn jamo_transition_prior(preedit: Option<char>, key: char) -> f32 {
    let Some(byte) = dubeolsik_byte(key) else {
        return 0.25;
    };
    let is_v = vowel(byte);
    let is_i = INITIALS.iter().position(|&b| b == byte).map(|i| i as u8);
    let is_f = FINALS.iter().position(|&b| b == byte).map(|i| i as u8);
    let state = preedit.and_then(Preedit::from_char);
    match state {
        None | Some(Preedit::Vowel(_)) => {
            if is_v.is_some() {
                0.18
            } else {
                0.82
            }
        }
        Some(Preedit::Initial(_)) => {
            if is_v.is_some() {
                0.90
            } else {
                0.10
            }
        }
        Some(Preedit::Syllable(_, v, 0)) => {
            if let Some(v2) = is_v {
                if combine(v, v2).is_some() {
                    0.72
                } else {
                    0.15
                }
            } else if is_f.is_some() {
                0.65
            } else {
                0.35
            }
        }
        Some(Preedit::Syllable(_, _, t)) => {
            if is_v.is_some() {
                // Vowel yeoneum (연음) splits final consonant cleanly into next syllable
                0.70
            } else if let Some(i2) = is_i {
                if CLUSTERS.iter().any(|&(a, b, _)| a == t && b == i2) {
                    0.75
                } else {
                    0.50
                }
            } else {
                0.50
            }
        }
    }
}

/// Each undo record stores only a UTF-8 cut point and the old composing cell.
#[derive(Default)]
pub struct Composer {
    prefix: String,
    preedit: Option<Preedit>,
    undo: Vec<(usize, Option<Preedit>)>,
}

impl Composer {
    pub fn push(&mut self, key: char) {
        self.undo.push((self.prefix.len(), self.preedit));
        if !key.is_ascii_alphabetic() {
            self.flush();
            self.prefix.push(key);
            return;
        }
        let key = match key {
            'R' | 'E' | 'Q' | 'T' | 'W' | 'O' | 'P' => key,
            _ => key.to_ascii_lowercase(),
        } as u8;
        if let Some(v) = vowel(key) {
            self.add_vowel(v);
        } else {
            let i = INITIALS
                .iter()
                .position(|&x| x == key)
                .expect("non-vowel ASCII letter");
            self.add_initial(i as u8);
        }
    }

    fn flush(&mut self) {
        if let Some(cell) = self.preedit.take() {
            self.prefix.push(cell.render());
        }
    }

    fn add_initial(&mut self, next: u8) {
        if let Some(Preedit::Syllable(i, v, f)) = self.preedit {
            let coda = if f == 0 {
                FINALS
                    .iter()
                    .position(|&x| x == INITIALS[next as usize])
                    .map(|x| x as u8)
            } else {
                CLUSTERS
                    .iter()
                    .find(|&&(a, b, _)| (a, b) == (f, next))
                    .map(|&(_, _, c)| c)
            };
            if let Some(c) = coda {
                self.preedit = Some(Preedit::Syllable(i, v, c));
                return;
            }
        }
        self.flush();
        self.preedit = Some(Preedit::Initial(next));
    }

    fn add_vowel(&mut self, v: u8) {
        use Preedit::*;
        let merged = match self.preedit {
            Some(Initial(i)) => Some(Syllable(i, v, 0)),
            Some(Vowel(first)) => combine(first, v).map(Vowel),
            Some(Syllable(i, first, 0)) => combine(first, v).map(|m| Syllable(i, m, 0)),
            Some(Syllable(i, first, f)) => {
                // Move the final consonant to the new syllable, splitting a cluster.
                let (left, next) = CLUSTERS
                    .iter()
                    .find(|&&(_, _, c)| c == f)
                    .map(|&(a, b, _)| (a, b))
                    .unwrap_or_else(|| {
                        let index = INITIALS
                            .iter()
                            .position(|&x| x == FINALS[f as usize])
                            .expect("simple final");
                        (0, index as u8)
                    });
                self.prefix.push(Syllable(i, first, left).render());
                Some(Syllable(next, v, 0))
            }
            None => None,
        };
        if merged.is_none() {
            self.flush();
        }
        self.preedit = merged.or(Some(Vowel(v)));
    }

    pub fn backspace(&mut self) {
        if let Some((len, preedit)) = self.undo.pop() {
            self.prefix.truncate(len);
            self.preedit = preedit;
        }
    }

    pub fn text(&self) -> String {
        let mut out = self.prefix.clone();
        if let Some(cell) = self.preedit {
            out.push(cell.render());
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::Composer;

    fn typed(keys: &str) -> Composer {
        let mut composer = Composer::default();
        for key in keys.chars() {
            composer.push(key);
        }
        composer
    }

    #[test]
    fn every_modern_syllable_from_standard_keys() {
        let mut expected = '가' as u32;
        for onset in "rRseEfaqQtTdwWczxvg".chars() {
            for medial in "k o i O j p u P h hk ho hl y n nj np nl b m ml l".split_whitespace() {
                for coda in
                    " r R rt s sw sg e f fr fa fq ft fx fv fg a q qt t T d w c z x v g".split(' ')
                {
                    let keys = format!("{onset}{medial}{coda}");
                    assert_eq!(
                        typed(&keys).text(),
                        char::from_u32(expected).unwrap().to_string(),
                        "{keys}"
                    );
                    expected += 1;
                }
            }
        }
        assert_eq!(expected, '힣' as u32 + 1);
    }

    #[test]
    fn resyllabification_is_reversible() {
        let mut c = typed("rkqtk");
        for expected in ["갑사", "값", "갑", "가", "ㄱ", "", ""] {
            assert_eq!(c.text(), expected);
            c.backspace();
        }
        assert_eq!(typed("rksk").text(), "가나");
        assert_eq!(typed("rkEk").text(), "가따");
        assert_eq!(typed("rkRk").text(), "가까");
    }

    #[test]
    fn compound_vowels_and_nonletters() {
        let mut c = typed("gksrmf 123!?🍎 rhk");
        for expected in ["과", "고", "ㄱ", ""] {
            assert_eq!(c.text(), format!("한글 123!?🍎 {expected}"));
            c.backspace();
        }
        assert_eq!(c.text(), "한글 123!?🍎");
        c.backspace();
        assert_eq!(c.text(), "한글 123!?");
        assert_eq!(typed("hk!GKS").text(), "ㅘ!한");
        assert_eq!(typed("가r").text(), "가ㄱ");
    }
}
