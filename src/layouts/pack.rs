//! Declarative, bounded layout packs. No dynamic code, commands or file references.
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PackFile {
    #[serde(default)]
    fillers: bool,
    id: String,
    #[serde(default)]
    sequences: Vec<Sequence>,
    #[serde(default)]
    chords: Vec<Chord>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sequence {
    keys: String,
    output: String,
    after_initial: Option<String>,
    after_vowel: Option<String>,
    after_final: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Chord {
    keys: String,
    output: String,
}

pub struct LayoutPack {
    fillers: bool,
    id: String,
    sequences: BTreeMap<String, Sequence>,
    chords: BTreeMap<String, String>,
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

fn valid_keys(s: &str) -> bool {
    (1..=16).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic())
}

fn valid_output(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control)
}

fn chord_id(keys: &str) -> Option<String> {
    if !valid_keys(keys) {
        return None;
    }
    let sorted = keys.chars().collect::<BTreeSet<_>>();
    (sorted.len() == keys.len()).then(|| sorted.into_iter().collect())
}

impl LayoutPack {
    pub fn from_json(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() > 256 * 1024 {
            return Err(invalid("layout exceeds 256 KiB"));
        }
        let raw: PackFile = serde_json::from_slice(bytes)?;
        if raw.id.is_empty()
            || raw.id.len() > 64
            || !raw
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || !(1..=2048).contains(&(raw.sequences.len() + raw.chords.len()))
        {
            return Err(invalid("invalid layout identifier or number of rules"));
        }
        let mut sequences = BTreeMap::new();
        for rule in raw.sequences {
            if !valid_keys(&rule.keys)
                || !valid_output(&rule.output)
                || [&rule.after_initial, &rule.after_vowel, &rule.after_final]
                    .into_iter()
                    .flatten()
                    .any(|s| !valid_output(s))
            {
                return Err(invalid("invalid sequence"));
            }
            if sequences.insert(rule.keys.clone(), rule).is_some() {
                return Err(invalid("duplicate sequence"));
            }
        }
        let mut chords = BTreeMap::new();
        for chord in raw.chords {
            let key = chord_id(&chord.keys).ok_or_else(|| invalid("invalid chord"))?;
            if !valid_output(&chord.output) || chords.insert(key, chord.output).is_some() {
                return Err(invalid("invalid or duplicate chord"));
            }
        }
        Ok(Self {
            id: raw.id,
            fillers: raw.fillers,
            sequences,
            chords,
        })
    }
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Apply longest matches to raw keys, not to text emitted by another rule.
    pub fn compose(&self, input: &str) -> String {
        let mut output = String::new();
        self.apply(input, &mut output, |_, _| {});
        render(&output, self.fillers)
    }
    pub fn composer(&self) -> PackComposer<'_> {
        PackComposer {
            pack: self,
            keys: String::new(),
            output: String::new(),
            starts: Vec::new(),
        }
    }
    fn apply(&self, mut input: &str, output: &mut String, mut mark: impl FnMut(usize, usize)) {
        let total = input.len();
        while let Some(first) = input.chars().next() {
            mark(total - input.len(), output.len());
            let matched = (1..=input.len().min(16))
                .rev()
                .find_map(|len| self.sequences.get(input.get(..len)?));
            if let Some(rule) = matched {
                let context = match output.chars().next_back().map(role) {
                    Some(Role::Initial) => rule.after_initial.as_ref(),
                    Some(Role::Vowel) => rule.after_vowel.as_ref(),
                    Some(Role::Final) => rule.after_final.as_ref(),
                    _ => None,
                };
                output.push_str(context.unwrap_or(&rule.output));
                input = &input[rule.keys.len()..];
            } else {
                output.push(first);
                input = &input[first.len_utf8()..];
            }
        }
    }

    pub fn compose_chord(&self, keys: &str) -> Option<String> {
        self.chords
            .get(&chord_id(keys)?)
            .map(|s| render(s, self.fillers))
    }
}

/// Each checkpoint stores raw and mapped byte offsets at a rule boundary.
pub struct PackComposer<'a> {
    pack: &'a LayoutPack,
    keys: String,
    output: String,
    starts: Vec<(usize, usize)>,
}
impl PackComposer<'_> {
    pub fn push(&mut self, key: char) {
        self.keys.push(key);
        let earliest = self.keys.len().saturating_sub(16);
        let mut start = self.keys.len() - key.len_utf8();
        while self.starts.last().is_some_and(|&(pos, _)| pos >= earliest) {
            let (at, mapped) = self.starts.pop().expect("checked last rule");
            self.output.truncate(mapped);
            start = at;
        }
        self.replay(start);
    }
    pub fn backspace(&mut self) {
        if let Some((start, mapped)) = self.starts.pop() {
            self.keys.pop();
            self.output.truncate(mapped);
            self.replay(start);
        }
    }
    fn replay(&mut self, start: usize) {
        self.pack
            .apply(&self.keys[start..], &mut self.output, |at, n| {
                self.starts.push((start + at, n))
            });
    }
    pub fn text(&self) -> String {
        render(&self.output, self.pack.fillers)
    }
}

#[derive(Default)]
pub struct ChordState {
    down: BTreeSet<char>,
    stroke: BTreeSet<char>,
}
impl ChordState {
    pub fn press(&mut self, key: char) {
        self.down.insert(key);
        self.stroke.insert(key);
    }
    pub fn cancel(&mut self) {
        self.down.clear();
        self.stroke.clear();
    }
    pub fn release(&mut self, key: char, pack: &LayoutPack) -> Option<String> {
        if !self.down.remove(&key) || !self.down.is_empty() {
            return None;
        }
        let stroke = std::mem::take(&mut self.stroke);
        pack.compose_chord(&stroke.into_iter().collect::<String>())
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Other,
    Initial,
    Vowel,
    Final,
}

fn role(c: char) -> Role {
    match c as u32 {
        0x1100..=0x115f | 0xa960..=0xa97c => Role::Initial,
        0x1160..=0x11a7 | 0xd7b0..=0xd7c6 => Role::Vowel,
        0x11a8..=0x11ff | 0xd7cb..=0xd7fb => Role::Final,
        _ => Role::Other,
    }
}

// Only modern L-V-[T] sequences have a precomposed equivalent. Preserve
// an entire archaic syllable, including a modern prefix, as conjoining jamo.
fn flush(cell: &str, output: &mut String, fillers: bool) {
    if fillers && !cell.is_empty() {
        let mut chars = cell.chars().peekable();
        if !chars.peek().is_some_and(|&c| role(c) == Role::Initial) {
            output.push('ᅟ');
        }
        let leading = cell
            .chars()
            .take_while(|&c| role(c) == Role::Initial)
            .count();
        if !cell
            .chars()
            .nth(leading)
            .is_some_and(|c| role(c) == Role::Vowel)
        {
            output.extend(cell.chars().take(leading));
            output.push('ᅠ');
            output.extend(cell.chars().skip(leading));
            return;
        }
    }
    let mut iter = cell.chars().map(u32::from);
    let initial = iter.next().unwrap_or(0);
    let vowel = iter.next().unwrap_or(0);
    let trailing = iter.next();
    let tail = trailing.unwrap_or(0x11a7);
    if (0x1100..=0x1112).contains(&initial)
        && (0x1161..=0x1175).contains(&vowel)
        && trailing.is_none_or(|c| (0x11a8..=0x11c2).contains(&c))
        && iter.next().is_none()
    {
        let code = 0xac00 + ((initial - 0x1100) * 21 + (vowel - 0x1161)) * 28 + (tail - 0x11a7);
        output.push(char::from_u32(code).expect("modern syllable range"));
    } else {
        output.push_str(cell);
    }
}
fn render(jamo: &str, fillers: bool) -> String {
    let mut output = String::new();
    let mut start = 0;
    let mut previous = Role::Other;
    for (index, c) in jamo.char_indices() {
        let next = role(c);
        if next == Role::Other || previous > next {
            flush(&jamo[start..index], &mut output, fillers);
            start = index;
            if next == Role::Other {
                output.push(c);
                start += c.len_utf8();
            }
        }
        previous = next;
    }
    flush(&jamo[start..], &mut output, fillers);
    output
}
