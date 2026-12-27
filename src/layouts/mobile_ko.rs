//! Clean-room pure-Rust state machines for 12 Korean mobile & Dubeolsik layouts:
//! `openmoa`, `cheonjiin-plus`, `cheonjiin-bottom`, `cheonjiin-side`,
//! `cheonjiin-flick`, `naratgul-plus`, `naratgul-flick`, `sky2`, `vega`,
//! `danmoeum`, `motorola`, and `dubeolsik-mobile`.
use super::{cheonjiin, compose, naratgul};

/// 8-way directional sectors for the MIT OpenMoa drag vowel engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMoaDir {
    Right,
    DownRight,
    Down,
    DownLeft,
    Left,
    UpLeft,
    Up,
    UpRight,
}

impl OpenMoaDir {
    /// Classify a screen-space drag delta `(+x right, +y down)` into one of 8 sectors.
    /// Returns `None` inside the 8px deadzone or on non-finite input.
    pub fn from_delta(dx: f32, dy: f32) -> Option<Self> {
        if !dx.is_finite() || !dy.is_finite() || dx * dx + dy * dy < 64.0 {
            return None;
        }
        let deg = dy.atan2(dx).to_degrees();
        Some(if (-22.5..22.5).contains(&deg) {
            Self::Right
        } else if (22.5..67.5).contains(&deg) {
            Self::DownRight
        } else if (67.5..112.5).contains(&deg) {
            Self::Down
        } else if (112.5..157.5).contains(&deg) {
            Self::DownLeft
        } else if !(-157.5..157.5).contains(&deg) {
            Self::Left
        } else if (-157.5..-112.5).contains(&deg) {
            Self::UpLeft
        } else if (-112.5..-67.5).contains(&deg) {
            Self::Up
        } else {
            Self::UpRight
        })
    }

    /// Deterministic single-char token for `LayoutComposer` (`openmoa`).
    pub fn token(self) -> char {
        match self {
            Self::Right => '>',
            Self::Left => '<',
            Self::Up => '^',
            Self::Down => '_',
            Self::DownRight | Self::DownLeft => '3',
            Self::UpRight | Self::UpLeft => '1',
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MoaVowel {
    A,   // ㅏ (k)
    Ae,  // ㅐ (o)
    Ya,  // ㅑ (i)
    Yae, // ㅒ (O)
    Eo,  // ㅓ (j)
    E,   // ㅔ (p)
    Yeo, // ㅕ (u)
    Ye,  // ㅖ (P)
    O,   // ㅗ (h)
    Wa,  // ㅘ (hk)
    Wae, // ㅙ (ho)
    Oe,  // ㅚ (hl)
    Yo,  // ㅛ (y)
    U,   // ㅜ (n)
    Wo,  // ㅝ (nj)
    We,  // ㅞ (np)
    Wi,  // ㅟ (nl)
    Yu,  // ㅠ (b)
    Eu,  // ㅡ (m)
    Ui,  // ㅢ (ml)
    I,   // ㅣ (l)
}

impl MoaVowel {
    fn from_token(tok: char) -> Option<Self> {
        match tok {
            '>' => Some(Self::A),
            '<' => Some(Self::Eo),
            '^' => Some(Self::O),
            '_' => Some(Self::U),
            '3' => Some(Self::Eu),
            '1' => Some(Self::I),
            _ => None,
        }
    }

    fn step(self, tok: char) -> Option<Self> {
        use MoaVowel::*;
        Some(match (self, tok) {
            (A, '<' | '1') => Ae,
            (Ae, '>') => Ya,
            (Ya, '<' | '1') => Yae,
            (Eo, '>' | '1') => E,
            (E, '<') => Yeo,
            (Yeo, '>' | '1') => Ye,
            (O, '>') => Wa,
            (O, '_' | '1') => Oe,
            (Wa, '<' | '1') => Wae,
            (Oe, '^') => Yo,
            (U, '<') => Wo,
            (U, '^' | '1') => Wi,
            (Wo, '>' | '1') => We,
            (Wi, '_') => Yu,
            (Eu, '1') => Ui,
            _ => return None,
        })
    }

    fn dubeolsik(self) -> &'static str {
        use MoaVowel::*;
        match self {
            A => "k",
            Ae => "o",
            Ya => "i",
            Yae => "O",
            Eo => "j",
            E => "p",
            Yeo => "u",
            Ye => "P",
            O => "h",
            Wa => "hk",
            Wae => "ho",
            Oe => "hl",
            Yo => "y",
            U => "n",
            Wo => "nj",
            We => "np",
            Wi => "nl",
            Yu => "b",
            Eu => "m",
            Ui => "ml",
            I => "l",
        }
    }
}

/// Stateful 8-way chained drag vowel processor for OpenMoa.
#[derive(Clone, Debug, Default)]
pub struct OpenMoaGesture {
    state: Option<MoaVowel>,
    tokens: String,
}

impl OpenMoaGesture {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_dir(&mut self, dir: OpenMoaDir) -> bool {
        let tok = dir.token();
        match self.state {
            None => {
                self.state = MoaVowel::from_token(tok);
                self.tokens.push(tok);
                self.state.is_some()
            }
            Some(cur) => {
                if let Some(next) = cur.step(tok) {
                    self.state = Some(next);
                    self.tokens.push(tok);
                    true
                } else {
                    false
                }
            }
        }
    }

    pub fn push_delta(&mut self, dx: f32, dy: f32) -> Option<OpenMoaDir> {
        let dir = OpenMoaDir::from_delta(dx, dy)?;
        self.push_dir(dir).then_some(dir)
    }

    /// Dubeolsik jamo keys representing the composed vowel (e.g. `"ho"` for `ㅙ`).
    pub fn vowel_keys(&self) -> Option<&'static str> {
        self.state.map(MoaVowel::dubeolsik)
    }

    /// Deterministic token sequence suitable for `LayoutComposer::new(Layout::OpenMoa)`.
    pub fn tokens(&self) -> &str {
        &self.tokens
    }
}

fn is_dubeolsik_consonant(c: char) -> bool {
    matches!(
        c,
        'r' | 'R'
            | 's'
            | 'e'
            | 'E'
            | 'f'
            | 'a'
            | 'q'
            | 'Q'
            | 't'
            | 'T'
            | 'd'
            | 'w'
            | 'W'
            | 'c'
            | 'z'
            | 'x'
            | 'v'
            | 'g'
    )
}

/// OpenMoa translator: 19 direct consonants + 8-way chained directional drags
/// (`> < ^ _ 1 3`) + fallback Cheonjiin vowel keys (`1=ㅣ, 2=ㆍ, 3=ㅡ`).
pub(super) fn openmoa(input: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == ';' {
            i += 1;
            continue;
        }
        if is_dubeolsik_consonant(ch) {
            out.push(ch);
            i += 1;
            continue;
        }
        // Fallback Cheonjiin vowel run whenever `2` (ㆍ) appears in a 1/2/3 sequence.
        if matches!(ch, '1'..='3') {
            let mut j = i;
            let mut has_dot = false;
            while j < chars.len() && matches!(chars[j], '1'..='3') {
                if chars[j] == '2' {
                    has_dot = true;
                }
                j += 1;
            }
            if has_dot {
                let run: String = chars[i..j].iter().collect();
                out.push_str(&cheonjiin(&run));
                i = j;
                continue;
            }
        }
        if let Some(mut v) = MoaVowel::from_token(ch) {
            i += 1;
            while i < chars.len() {
                if let Some(next) = v.step(chars[i]) {
                    v = next;
                    i += 1;
                } else {
                    break;
                }
            }
            out.push_str(v.dubeolsik());
            continue;
        }
        out.push(ch);
        i += 1;
    }
    compose(&out)
}

/// Merge a newly produced simple vowel with the preceding simple vowel in `out`
/// when they form a standard Korean compound vowel.
fn push_compound_vowel(out: &mut String, vowel: char) {
    let merged = match (out.chars().last(), vowel) {
        (Some('k'), 'l') => Some('o'), // ㅏ + ㅣ = ㅐ
        (Some('i'), 'l') => Some('O'), // ㅑ + ㅣ = ㅒ
        (Some('j'), 'l') => Some('p'), // ㅓ + ㅣ = ㅔ
        (Some('u'), 'l') => Some('P'), // ㅕ + ㅣ = ㅖ
        _ => None,
    };
    if let Some(m) = merged {
        out.pop();
        out.push(m);
        return;
    }
    // ㅘ(hk)+ㅣ=ㅙ(ho), ㅝ(nj)+ㅣ=ㅞ(np)
    if vowel == 'l' && out.ends_with("hk") {
        out.pop();
        out.push('o');
        return;
    }
    if vowel == 'l' && out.ends_with("nj") {
        out.pop();
        out.push('p');
        return;
    }
    out.push(vowel);
}

fn add_stroke(out: &mut String) {
    let Some(last) = out.pop() else { return };
    let next = match last {
        'r' => 'z', // ㄱ -> ㅋ
        's' => 'e', // ㄴ -> ㄷ
        'e' => 'x', // ㄷ -> ㅌ
        'a' => 'q', // ㅁ -> ㅂ
        'q' => 'v', // ㅂ -> ㅍ
        't' => 'w', // ㅅ -> ㅈ
        'w' => 'c', // ㅈ -> ㅊ
        'd' => 'g', // ㅇ -> ㅎ
        'k' => 'i', // ㅏ -> ㅑ
        'j' => 'u', // ㅓ -> ㅕ
        'h' => 'y', // ㅗ -> ㅛ
        'n' => 'b', // ㅜ -> ㅠ
        'o' => 'O', // ㅐ -> ㅒ
        'p' => 'P', // ㅔ -> ㅖ
        other => other,
    };
    out.push(next);
}

fn make_tense(out: &mut String) -> bool {
    let Some(last) = out.pop() else { return false };
    let next = match last {
        'r' => 'R',
        'e' => 'E',
        'q' => 'Q',
        't' => 'T',
        'w' => 'W',
        other => {
            out.push(other);
            return false;
        }
    };
    out.push(next);
    true
}

/// Cheonjiin-Plus: 14 split consonants (double-tap ㄱ/ㄷ/ㅂ/ㅅ/ㅈ -> ㄲ/ㄸ/ㅃ/ㅆ/ㅉ)
/// + Cheonjiin `1=ㅣ, 2=ㆍ, 3=ㅡ` vowel automaton.
pub(super) fn cheonjiin_plus(input: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if matches!(ch, '1'..='3') {
            let mut j = i;
            while j < chars.len() && matches!(chars[j], '1'..='3') {
                j += 1;
            }
            let run: String = chars[i..j].iter().collect();
            out.push_str(&cheonjiin(&run));
            i = j;
            continue;
        }
        if matches!(ch, 'r' | 'e' | 'q' | 't' | 'w') && i + 1 < chars.len() && chars[i + 1] == ch {
            out.push(ch.to_ascii_uppercase());
            i += 2;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    compose(&out)
}

/// Cheonjiin-Bottom: vowels on bottom row (`*:ㅣ, 0:ㆍ, #:ㅡ`), consonants on `1..7`.
pub(super) fn cheonjiin_bottom(input: &str) -> String {
    let remapped: String = input
        .chars()
        .map(|c| match c {
            '*' => '1',
            '0' => '2',
            '#' => '3',
            '1' => '4',
            '2' => '5',
            '3' => '6',
            '4' => '7',
            '5' => '8',
            '6' => '9',
            '7' => '0',
            other => other,
        })
        .collect();
    compose(&cheonjiin(&remapped))
}

/// Cheonjiin-Side: left/center consonants (`1,2,4,5,7,8,0`) + right-column vowels (`3:ㅣ, 6:ㆍ, 9:ㅡ`).
pub(super) fn cheonjiin_side(input: &str) -> String {
    let remapped: String = input
        .chars()
        .map(|c| match c {
            '3' => '1',
            '6' => '2',
            '9' => '3',
            '1' => '4',
            '2' => '5',
            '4' => '6',
            '5' => '7',
            '7' => '8',
            '8' => '9',
            '0' => '0',
            other => other,
        })
        .collect();
    compose(&cheonjiin(&remapped))
}

/// Cheonjiin-Flick: 3×4 Cheonjiin positions with 1-stroke directional flick tokens
/// (`^`=2nd consonant, `_`=tense consonant, and `2>`=ㅏ, `2<`=ㅓ, `2^`=ㅗ, `2_`=ㅜ).
pub(super) fn cheonjiin_flick(input: &str) -> String {
    let mut mapped = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        match (ch, next) {
            ('2', Some('>')) => {
                mapped.push_str("12");
                i += 2;
            }
            ('2', Some('<')) => {
                mapped.push_str("21");
                i += 2;
            }
            ('2', Some('^')) => {
                mapped.push_str("23");
                i += 2;
            }
            ('2', Some('_')) => {
                mapped.push_str("32");
                i += 2;
            }
            ('4', Some('^')) => {
                mapped.push_str("44");
                i += 2;
            }
            ('4', Some('_')) => {
                mapped.push_str("444");
                i += 2;
            }
            ('5', Some('^')) => {
                mapped.push_str("55");
                i += 2;
            }
            ('6', Some('^')) => {
                mapped.push_str("66");
                i += 2;
            }
            ('6', Some('_')) => {
                mapped.push_str("666");
                i += 2;
            }
            ('7', Some('^')) => {
                mapped.push_str("77");
                i += 2;
            }
            ('7', Some('_')) => {
                mapped.push_str("777");
                i += 2;
            }
            ('8', Some('^')) => {
                mapped.push_str("88");
                i += 2;
            }
            ('8', Some('_')) => {
                mapped.push_str("888");
                i += 2;
            }
            ('9', Some('^')) => {
                mapped.push_str("99");
                i += 2;
            }
            ('9', Some('_')) => {
                mapped.push_str("999");
                i += 2;
            }
            ('0', Some('^')) => {
                mapped.push_str("00");
                i += 2;
            }
            _ => {
                mapped.push(ch);
                i += 1;
            }
        }
    }
    compose(&cheonjiin(&mapped))
}

/// Naratgul-Plus: direct split vowels (`k:ㅏ, j:ㅓ, h:ㅗ, n:ㅜ, l:ㅣ, m:ㅡ`) +
/// Naratgeul consonants (`1:ㄱ, 2:ㄴ, 4:ㄹ, 5:ㅁ, 7:ㅅ, 8:ㅇ`) + `*` 획추가 + `#` 쌍자음.
pub(super) fn naratgul_plus(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        match ch {
            '1' => out.push('r'),
            '2' => out.push('s'),
            '4' => out.push('f'),
            '5' => out.push('a'),
            '7' => out.push('t'),
            '8' => out.push('d'),
            'k' | 'j' | 'h' | 'n' | 'l' | 'm' => push_compound_vowel(&mut out, ch),
            '*' => add_stroke(&mut out),
            '#' => {
                let _ = make_tense(&mut out);
            }
            other => out.push(other),
        }
    }
    compose(&out)
}

/// Naratgul-Flick: 3×4 Naratgeul positions with flick Up (`^`) = 획추가,
/// flick Down (`_`) = 쌍자음 or secondary vowel (`3_`=ㅓ, `6_`=ㅜ).
pub(super) fn naratgul_flick(input: &str) -> String {
    let mut expanded = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        match (ch, next) {
            ('3', Some('_')) => {
                expanded.push_str("33");
                i += 2;
            }
            ('6', Some('_')) => {
                expanded.push_str("66");
                i += 2;
            }
            (c, Some('^')) if matches!(c, '1'..='8') => {
                expanded.push(c);
                expanded.push('*');
                i += 2;
            }
            (c, Some('_')) if matches!(c, '1' | '2' | '5' | '7') => {
                expanded.push(c);
                expanded.push('#');
                i += 2;
            }
            _ => {
                expanded.push(ch);
                i += 1;
            }
        }
    }
    compose(&naratgul(&expanded))
}

/// Helper for cyclic multi-tap 12-key phone layouts (SKY-II, VEGA, Motorola).
fn cyclic_lookup(table: &[(char, &'static str)], key: char) -> Option<&'static str> {
    table
        .iter()
        .find_map(|&(k, vals)| (k == key).then_some(vals))
}

fn push_jamo_or_vowel(out: &mut String, jamo: char) {
    if matches!(
        jamo,
        'k' | 'i' | 'j' | 'u' | 'h' | 'y' | 'n' | 'b' | 'm' | 'l'
    ) {
        push_compound_vowel(out, jamo);
    } else {
        out.push(jamo);
    }
}

/// TTA SKY-II 12-key:
/// `1:ㄱㅋ(ㄲ), 2:ㄴㄹ, 3:ㄷㅌ(ㄸ), 4:ㅂㅍ(ㅃ), 5:ㅅㅎ(ㅆ), 6:ㅈㅊ(ㅉ), 7:ㅇㅁ,
///  8:ㅏㅓ, 9:ㅗㅜ, 0:ㅡㅣ, *:획추가, #:쌍자음/구분`.
pub(super) fn sky2(input: &str) -> String {
    const TABLE: &[(char, &str)] = &[
        ('1', "rzR"),
        ('2', "sf"),
        ('3', "exE"),
        ('4', "qvQ"),
        ('5', "tgT"),
        ('6', "wcW"),
        ('7', "da"),
        ('8', "kj"),
        ('9', "hn"),
        ('0', "ml"),
    ];
    let mut out = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '|' {
            i += 1;
            continue;
        }
        if ch == '*' {
            add_stroke(&mut out);
            i += 1;
            continue;
        }
        if ch == '#' {
            let _ = make_tense(&mut out);
            i += 1;
            continue;
        }
        if let Some(cycle) = cyclic_lookup(TABLE, ch) {
            let mut run = 1;
            while i + run < chars.len() && chars[i + run] == ch {
                run += 1;
            }
            let picked = cycle.as_bytes()[(run - 1) % cycle.len()] as char;
            push_jamo_or_vowel(&mut out, picked);
            i += run;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    compose(&out)
}

/// Pantech VEGA 12-key:
/// `1:ㄱㅋㄲ, 2:ㅣㅡ, 3:ㅏㅑ, 4:ㄷㅌㄸ, 5:ㄴㄹ, 6:ㅓㅕ,
///  7:ㅁㅅㅆ, 8:ㅂㅍㅃ, 9:ㅗㅛ, *:ㅇㅎ, 0:ㅜㅠ, #:ㅈㅊㅉ`.
pub(super) fn vega(input: &str) -> String {
    const TABLE: &[(char, &str)] = &[
        ('1', "rzR"),
        ('2', "lm"),
        ('3', "ki"),
        ('4', "exE"),
        ('5', "sf"),
        ('6', "ju"),
        ('7', "atT"),
        ('8', "qvQ"),
        ('9', "hy"),
        ('*', "dg"),
        ('0', "nb"),
        ('#', "wcW"),
    ];
    let mut out = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '|' {
            i += 1;
            continue;
        }
        if let Some(cycle) = cyclic_lookup(TABLE, ch) {
            let mut run = 1;
            while i + run < chars.len() && chars[i + run] == ch {
                run += 1;
            }
            let picked = cycle.as_bytes()[(run - 1) % cycle.len()] as char;
            push_jamo_or_vowel(&mut out, picked);
            i += run;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    compose(&out)
}

/// 20-key Mobile Danmoeum:
/// 14 consonants (`q:ㅂ w:ㅈ e:ㄷ r:ㄱ t:ㅅ a:ㅁ s:ㄴ d:ㅇ f:ㄹ g:ㅎ z:ㅋ x:ㅌ c:ㅊ v:ㅍ`),
/// 6 simple vowels (`y:ㅗ u:ㅓ h:ㅏ j:ㅣ n:ㅜ m:ㅡ`),
/// double-tap tense (`qq→ㅃ`..`tt→ㅆ`), double-tap y-vowels (`hh→ㅑ, uu→ㅕ, yy→ㅛ, nn→ㅠ`),
/// and compound vowels.
pub(super) fn danmoeum(input: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        // Double-tap tense consonants
        if matches!(ch, 'q' | 'w' | 'e' | 'r' | 't') && next == Some(ch) {
            out.push(ch.to_ascii_uppercase());
            i += 2;
            continue;
        }
        // Double-tap y-vowels
        match (ch, next) {
            ('h', Some('h')) => {
                push_compound_vowel(&mut out, 'i'); // ㅑ
                i += 2;
                continue;
            }
            ('u', Some('u')) => {
                push_compound_vowel(&mut out, 'u'); // ㅕ
                i += 2;
                continue;
            }
            ('y', Some('y')) => {
                push_compound_vowel(&mut out, 'y'); // ㅛ
                i += 2;
                continue;
            }
            ('n', Some('n')) => {
                push_compound_vowel(&mut out, 'b'); // ㅠ
                i += 2;
                continue;
            }
            _ => {}
        }
        match ch {
            'y' => push_compound_vowel(&mut out, 'h'), // ㅗ
            'u' => push_compound_vowel(&mut out, 'j'), // ㅓ
            'h' => push_compound_vowel(&mut out, 'k'), // ㅏ
            'j' => push_compound_vowel(&mut out, 'l'), // ㅣ
            'n' => push_compound_vowel(&mut out, 'n'), // ㅜ
            'm' => push_compound_vowel(&mut out, 'm'), // ㅡ
            other => out.push(other),
        }
        i += 1;
    }
    compose(&out)
}

/// Motorola Korea 3×4:
/// `1:ㄱㅋ, 2:ㄴㅁ, 3:ㅏㅓ, 4:ㄷㅌ, 5:ㄹ, 6:ㅗㅜ, 7:ㅂㅍ, 8:ㅅ, 9:ㅣㅡ, *:ㅈㅊ, 0:ㅇㅎ,
///  #:한(Shift/획추가·쌍자음/야여요유)`.
pub(super) fn motorola(input: &str) -> String {
    const TABLE: &[(char, &str)] = &[
        ('1', "rz"),
        ('2', "sa"),
        ('3', "kj"),
        ('4', "ex"),
        ('5', "f"),
        ('6', "hn"),
        ('7', "qv"),
        ('8', "t"),
        ('9', "lm"),
        ('*', "wc"),
        ('0', "dg"),
    ];
    let mut out = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '|' {
            i += 1;
            continue;
        }
        if ch == '#' {
            if !make_tense(&mut out) {
                add_stroke(&mut out);
            }
            i += 1;
            continue;
        }
        if let Some(cycle) = cyclic_lookup(TABLE, ch) {
            let mut run = 1;
            while i + run < chars.len() && chars[i + run] == ch {
                run += 1;
            }
            let picked = cycle.as_bytes()[(run - 1) % cycle.len()] as char;
            push_jamo_or_vowel(&mut out, picked);
            i += run;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    compose(&out)
}

/// Mobile Dubeolsik: standard KS X 5002 Dubeolsik + double-tap Shift emulation
/// (`qq→ㅃ, ww→ㅉ, ee→ㄸ, rr→ㄲ, tt→ㅆ, oo→ㅒ, pp→ㅖ`) while preserving physical Shift.
pub(super) fn dubeolsik_mobile(input: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if matches!(ch, 'q' | 'w' | 'e' | 'r' | 't' | 'o' | 'p')
            && i + 1 < chars.len()
            && chars[i + 1] == ch
        {
            out.push(ch.to_ascii_uppercase());
            i += 2;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    compose(&out)
}
