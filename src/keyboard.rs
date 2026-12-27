//! UI-independent keyboard geometry and gesture interpretation.
#[path = "keyboard/pointer.rs"]
mod pointer;
#[path = "keyboard/touch.rs"]
mod touch;
use crate::settings::LayoutKey;
pub use pointer::Pointer;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub enum LayoutMode {
    #[default]
    Docked,
    Split,
    Floating,
    LeftHand,
    RightHand,
}

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub enum SpaceGesture {
    #[default]
    Cursor,
    Language,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Text(String),
    Glide(String),
    Key(String),
    Chord(Vec<String>),
    SelectSuggestion(String),
    ShowLayouts,
    ShowLanguages,
    PreviewDelete(usize),
    DeleteWords(usize),
    SwitchLanguage,
    Undo,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub label: String,
    custom: Option<usize>,
    pub suggestion: bool,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

const MODS: [&str; 4] = ["Ctrl", "Shift", "Alt", "Super"];
const LETTERS: &str = "qwertyuiopasdfghjklzxcvbnm";
const SYMBOLS: &str = "1234567890@#$%&-+()!?/;:,.";
const CODE: &str = r##"[]{}<>=_~^*|\`'"’‘“”«»€£¥…"##;
fn symbol(key: &str) -> Option<char> {
    mapped_symbol(key, SYMBOLS)
}
fn mapped_symbol(key: &str, plane: &str) -> Option<char> {
    if key.len() != 1 {
        return None;
    }
    LETTERS
        .find(&key.to_ascii_lowercase())
        .and_then(|index| plane.chars().nth(index))
}

fn is_named(key: &str) -> bool {
    matches!(
        key,
        "Enter"
            | "Return"
            | "Tab"
            | "Esc"
            | "Backspace"
            | "Delete"
            | "Left"
            | "Right"
            | "Up"
            | "Down"
            | "Home"
            | "End"
            | "PageUp"
            | "PageDown"
            | "Space"
    ) || key
        .strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n))
}

fn printable(key: &str) -> bool {
    key.chars().count() == 1 && !key.contains(char::is_control)
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum MacroError {
    InvalidAction,
    SubmitForbidden,
}

/// Validate the entire sequence before dispatch, so rejection cannot leave half a command.
pub fn replay(
    steps: &[Action],
    allow_enter: bool,
    from_voice: bool,
) -> Result<Vec<Action>, MacroError> {
    for step in steps {
        let key = match step {
            Action::Text(text) if !text.contains(char::is_control) => continue,
            Action::Key(key) => key,
            Action::Chord(parts) => {
                let Some((last, mods)) = parts.split_last() else {
                    return Err(MacroError::InvalidAction);
                };
                if mods.is_empty() || !mods.iter().all(|m| MODS.contains(&m.as_str())) {
                    return Err(MacroError::InvalidAction);
                }
                last
            }
            _ => return Err(MacroError::InvalidAction),
        };
        if !is_named(key) && !printable(key) {
            return Err(MacroError::InvalidAction);
        }
        if matches!(key.as_str(), "Enter" | "Return") && (!allow_enter || from_voice) {
            return Err(MacroError::SubmitForbidden);
        }
    }
    Ok(steps.to_vec())
}

// Normalized rectangles keep the keyboard on screen across display size changes.
#[derive(Debug, Copy, Clone)]
struct Panel {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl Panel {
    const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
}

#[derive(Debug, Clone)]
pub struct Keyboard {
    pub mode: LayoutMode,
    pub show_functions: bool,
    pub show_suggestions: bool,
    pub function_keys: Vec<String>,
    pub suggestions: Vec<String>,
    pub flick_enabled: bool,
    pub glide_pad: bool,
    pub space_gesture: SpaceGesture,
    pub selecting: bool,
    pub trackpad: bool,
    panels: [Panel; 2],
    custom: Vec<LayoutKey>,
    locale: Option<&'static crate::locale::Locale>,
    extra_page: usize,
    calibration: touch::Calibration,
    flick_map: BTreeMap<String, String>,
    held: BTreeSet<String>,
    once: BTreeSet<String>,
    locked: BTreeSet<String>,
    symbols: bool,
    code: bool,
    preview: usize,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            mode: LayoutMode::Docked,
            show_functions: true,
            show_suggestions: true,
            function_keys: [
                "Esc", "Tab", "Ctrl", "Alt", "Super", "Left", "Up", "Down", "Right",
            ]
            .map(str::to_owned)
            .into(),
            suggestions: Vec::new(),
            flick_enabled: true,
            glide_pad: false,
            space_gesture: SpaceGesture::Cursor,
            selecting: false,
            trackpad: false,
            panels: [
                Panel::new(0., 0.28, 0.43, 0.72),
                Panel::new(0.57, 0.28, 0.43, 0.72),
            ],
            custom: vec![],
            locale: None,
            extra_page: 0,
            calibration: Default::default(),
            flick_map: Default::default(),
            held: BTreeSet::new(),
            once: BTreeSet::new(),
            locked: BTreeSet::new(),
            symbols: false,
            code: false,
            preview: 0,
        }
    }
}

impl Keyboard {
    pub fn set_locale(&mut self, id: &str) -> bool {
        let Some(next) = crate::locale::lookup(id) else {
            return false;
        };
        if self.locale.map(|l| l.id) != Some(id) {
            self.reset_input();
            self.extra_page = 0;
            self.locale = Some(next);
        }
        true
    }
    fn extra_letters(&self) -> &'static str {
        match self.locale {
            Some(l) if l.id=="chewing"=>"ㄅㄉˇˋㄓˊ˙ㄚㄞㄢㄦㄝㄡㄤㄥ",
            Some(l) if l.id=="ja"=>"あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをんぁぃぅぇぉっゃゅょーがぎぐげござじずぜぞだぢづでどばびぶべぼぱぴぷぺぽ",
            Some(l)=>l.extras(),
            None=>""
        }
    }
    fn native_key(&self, key: char) -> char {
        let Some(l) = self.locale else { return key };
        if l.id == "chewing" {
            return LETTERS
                .find(key)
                .and_then(|i| {
                    "ㄆㄊㄍㄐㄔㄗㄧㄛㄟㄣㄇㄋㄎㄑㄕㄘㄨㄜㄠㄈㄌㄏㄒㄖㄙㄩ"
                        .chars()
                        .nth(i)
                })
                .unwrap_or(key);
        }
        l.key(key, self.active("Shift")).unwrap_or(key)
    }

    pub fn configure_gestures(&mut self, settings: &BTreeMap<String, String>) {
        self.space_gesture = match settings.get("space").map(String::as_str) {
            Some("language") => SpaceGesture::Language,
            Some("disabled") => SpaceGesture::Disabled,
            _ => SpaceGesture::Cursor,
        };
        self.flick_enabled = !matches!(
            settings.get("flick").map(String::as_str),
            Some("off" | "disabled")
        );
        self.flick_map = settings
            .iter()
            .filter_map(|(k, v)| {
                let key = k.strip_prefix("flick.")?;
                (printable(key) && !v.is_empty() && !v.contains(char::is_control))
                    .then(|| (key.to_owned(), v.clone()))
            })
            .collect();
    }
    pub fn panel(&self, right: bool) -> (f32, f32, f32, f32) {
        let p = self.panels[right as usize];
        (p.x, p.y, p.w, p.h)
    }

    pub fn set_custom_layout(&mut self, layout: &[LayoutKey]) {
        if self.custom != layout {
            self.reset_input();
            self.custom = layout.to_vec();
        }
    }

    fn custom_output(&self, key: &Key, hold: bool) -> Option<Action> {
        let item = self.custom.get(key.custom?)?;
        let text = if hold { &item.hold } else { &item.flick };
        if text.is_empty() || text.contains(char::is_control) {
            None
        } else {
            Some(Action::Text(text.clone()))
        }
    }

    pub fn set_panel(&mut self, right: bool, x: f32, y: f32, width: f32, height: f32) {
        if ![x, y, width, height].iter().all(|n| n.is_finite()) {
            return;
        }
        let w = width.clamp(0.1, 0.5);
        let h = height.clamp(0.1, 1.);
        let min = if right { 0.5 } else { 0. };
        self.panels[right as usize] =
            Panel::new(x.clamp(min, min + 0.5 - w), y.clamp(0., 1. - h), w, h);
    }

    pub fn move_split(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        let [a, b] = self.panels;
        let mx = dx.clamp(
            (-a.x).max(0.5 - b.x).min(0.),
            (0.5 - a.x - a.w).min(1. - b.x - b.w).max(0.),
        );
        let my = dy.clamp(-a.y.min(b.y), (1. - a.y - a.h).min(1. - b.y - b.h).max(0.));
        for panel in &mut self.panels {
            panel.x += mx;
            panel.y += my;
        }
    }

    pub fn keys(&self, width: f32, height: f32) -> Vec<Key> {
        if !width.is_finite() || !height.is_finite() || width <= 0. || height <= 0. {
            return vec![];
        }
        let mut rows = Vec::new();
        if self.show_functions && !self.function_keys.is_empty() {
            rows.push(self.function_keys.clone());
        }
        // Preserve touch targets as predictions appear or disappear.
        let suggestion_row = self.show_suggestions.then_some(rows.len());
        if suggestion_row.is_some() {
            rows.push(self.suggestions.clone());
        }
        let layer = if self.symbols { "symbols" } else { "base" };
        let groups = self
            .custom
            .iter()
            .enumerate()
            .filter(|(_, k)| k.layer == layer && k.width > 0 && k.height > 0)
            .collect::<Vec<_>>();
        let custom_at = rows.len();
        let mut custom_rows: Vec<Vec<(usize, &LayoutKey)>> = Vec::new();
        if !groups.is_empty() {
            let mut by_row = std::collections::BTreeMap::new();
            for (idx, item) in groups {
                by_row
                    .entry(item.row)
                    .or_insert_with(Vec::new)
                    .push((idx, item));
            }
            custom_rows = by_row.into_values().collect();
            for row in &custom_rows {
                rows.push(row.iter().map(|(_, item)| item.tap.clone()).collect());
            }
        } else {
            if self.symbols {
                let local = match self.locale.map(|l| l.id) {
                    Some("ar") => "١٢٣٤٥٦٧٨٩٠",
                    Some("fa") => "۱۲۳۴۵۶۷۸۹۰",
                    Some("th") if self.code => "ฯ๎฿",
                    Some("th") => "๑๒๓๔๕๖๗๘๙๐",
                    _ => "",
                };
                if !local.is_empty() {
                    rows.push(local.chars().map(|c| c.to_string()).collect());
                }
            } else {
                let extra = self.extra_letters();
                if !extra.is_empty() {
                    let mut keys: Vec<_> = extra
                        .chars()
                        .skip(self.extra_page * 9)
                        .take(9)
                        .map(|c| c.to_string())
                        .collect();
                    if extra.chars().count() > 9 {
                        keys.push("…".into());
                    }
                    rows.push(keys);
                }
            }
            for (index, row) in ["qwertyuiop", "asdfghjkl", "zxcvbnm"].iter().enumerate() {
                let mut keys: Vec<_> = row
                    .chars()
                    .map(|c| {
                        let s = c.to_string();
                        if self.symbols {
                            mapped_symbol(&s, if self.code { CODE } else { SYMBOLS })
                                .unwrap_or(c)
                                .to_string()
                        } else {
                            self.native_key(c).to_string()
                        }
                    })
                    .collect();
                if index == 2 {
                    keys.insert(
                        0,
                        if self.code {
                            "123"
                        } else if self.symbols {
                            "#+="
                        } else {
                            "Shift"
                        }
                        .into(),
                    );
                    keys.push("Backspace".into());
                }
                rows.push(keys);
            }
        }
        rows.push(
            [
                if self.symbols { "ABC" } else { "123" },
                "Lang",
                "Space",
                "Mode",
                "Enter",
            ]
            .map(str::to_owned)
            .into(),
        );
        let split = self.mode == LayoutMode::Split && !self.glide_pad;
        let panel = match self.mode {
            LayoutMode::Split if self.glide_pad => Panel::new(0.2, 0.35, 0.6, 0.65),
            LayoutMode::Floating => Panel::new(0.15, 0.2, 0.7, 0.8),
            LayoutMode::LeftHand => Panel::new(0., 0., 0.7, 1.),
            LayoutMode::RightHand => Panel::new(0.3, 0., 0.7, 1.),
            _ => Panel::new(0., 0., 1., 1.),
        };
        let mut out = Vec::new();
        let custom_at_row = |i: usize| i.checked_sub(custom_at).and_then(|i| custom_rows.get(i));
        let heights: Vec<_> = (0..rows.len())
            .map(|i| {
                custom_at_row(i)
                    .and_then(|row| {
                        row.iter()
                            .map(|(_, k)| f32::from(k.height) + f32::from(k.gap))
                            .reduce(f32::max)
                    })
                    .unwrap_or(48.)
            })
            .collect();
        let total_height = heights.iter().sum::<f32>();
        let mut top = 0.;
        for (i, row) in rows.iter().enumerate() {
            let mut place = |indices: std::ops::Range<usize>, p: Panel| {
                let dimensions = |j: usize| {
                    if let Some(&(idx, k)) = custom_at_row(i).and_then(|r| r.get(j)) {
                        (
                            Some(idx),
                            f32::from(k.width),
                            f32::from(k.height),
                            f32::from(k.gap),
                        )
                    } else {
                        (None, if row[j] == "Space" { 144. } else { 48. }, 48., 0.)
                    }
                };
                if indices.is_empty() {
                    return;
                }
                let sx = width * p.w
                    / indices
                        .clone()
                        .map(|j| {
                            let (_, w, _, g) = dimensions(j);
                            w + g
                        })
                        .sum::<f32>();
                let sy = height * p.h / total_height;
                let mut x = p.x * width;
                for j in indices {
                    let (custom, w, h, g) = dimensions(j);
                    out.push(Key {
                        label: row[j].clone(),
                        custom,
                        suggestion: suggestion_row == Some(i),
                        x: x + sx * g / 2.,
                        y: p.y * height + sy * (top + g / 2.),
                        width: sx * w,
                        height: sy * h,
                    });
                    x += sx * (w + g);
                }
            };
            if split {
                let mid = row.len().div_ceil(2);
                let footer = i + 1 == rows.len();
                place(0..mid + usize::from(footer), self.panels[0]);
                place(mid - usize::from(footer)..row.len(), self.panels[1]);
            } else {
                place(0..row.len(), panel);
            }
            top += heights[i];
        }
        out
    }

    pub fn hit_test(&self, width: f32, height: f32, x: f32, y: f32) -> Option<String> {
        let keys = self.keys(width, height);
        self.locate(&keys, width, height, x, y)
            .map(|i| keys[i].label.clone())
    }

    pub fn reset_input(&mut self) {
        self.held.clear();
        self.once.clear();
        self.locked.clear();
        self.selecting = false;
        self.trackpad = false;
        self.preview = 0;
        self.symbols = false;
        self.code = false;
        self.glide_pad = false;
    }

    pub fn active(&self, label: &str) -> bool {
        self.held.contains(label) || self.once.contains(label) || self.locked.contains(label)
    }

    pub fn hold(&mut self, label: &str, down: bool) {
        if MODS.contains(&label) {
            if down {
                self.held.insert(label.into());
            } else {
                self.held.remove(label);
            }
        }
        if label == "Space" {
            self.trackpad = down;
        }
    }

    /// Prefer this over tap when showing suggestion keys, which may have reserved labels.
    pub fn activate(&mut self, key: &Key) -> Vec<Action> {
        if !key.suggestion {
            if key.custom.is_some()
                && !printable(&key.label)
                && !is_named(&key.label)
                && !MODS.contains(&key.label.as_str())
            {
                if key.label.contains(char::is_control) || key.label.is_empty() {
                    return vec![];
                }
                self.once.clear();
                return vec![Action::Text(key.label.clone())];
            }
            return self.tap(&key.label);
        }
        if self.show_suggestions
            && self.suggestions.contains(&key.label)
            && !key.label.contains(char::is_control)
        {
            self.once.clear();
            return vec![Action::SelectSuggestion(key.label.clone())];
        }
        vec![]
    }
    pub fn tap(&mut self, label: &str) -> Vec<Action> {
        if MODS.contains(&label) {
            if self.once.remove(label) {
                self.locked.insert(label.into());
            } else if !self.locked.remove(label) {
                self.once.insert(label.into());
            }
            return vec![];
        }
        let special = match label {
            "…" if !self.symbols && self.extra_letters().chars().count() > 9 => {
                self.extra_page =
                    (self.extra_page + 1) % self.extra_letters().chars().count().div_ceil(9);
                return vec![];
            }
            "Mode" => Some(Action::ShowLayouts),
            "Lang" => Some(Action::SwitchLanguage),
            "Undo" => Some(Action::Undo),
            "Select" => {
                self.selecting = !self.selecting;
                return vec![];
            }
            "123" | "ABC" | "#+=" => {
                self.code = label == "#+=";
                self.symbols = label != "ABC";
                return vec![];
            }
            "Copy" | "Cut" | "Paste" => Some(Action::Chord(vec![
                "Ctrl".into(),
                match label {
                    "Copy" => "c",
                    "Cut" => "x",
                    _ => "v",
                }
                .into(),
            ])),

            _ => None,
        };
        if let Some(action) = special {
            self.once.clear();
            return vec![action];
        }
        if !printable(label) && !is_named(label) {
            return vec![];
        }
        let mut mods: Vec<_> = MODS
            .iter()
            .copied()
            .filter(|m| self.active(m))
            .map(str::to_owned)
            .collect();
        self.once.clear();
        if mods.len() == 1 && mods[0] == "Shift" && printable(label) {
            return vec![Action::Text(label.to_uppercase())];
        }
        if !mods.is_empty() {
            mods.push(label.into());
            return vec![Action::Chord(mods)];
        }
        if label == "Space" {
            return vec![Action::Text(" ".into())];
        }
        if printable(label) {
            vec![Action::Text(label.into())]
        } else {
            vec![Action::Key(label.into())]
        }
    }

    pub fn drag_to(&mut self, from: &str, to: &str) -> Vec<Action> {
        if from == "123" {
            return self.long_press(to);
        }
        if !MODS.contains(&from) || !printable(to) {
            return vec![];
        }
        let already_held = self.held.contains(from);
        self.hold(from, true);
        let out = self.tap(to);
        self.hold(from, already_held);
        out
    }

    pub fn long_press(&mut self, key: &str) -> Vec<Action> {
        match key {
            "Mode" => vec![Action::ShowLayouts],
            "Lang" => vec![Action::ShowLanguages],
            "Backspace" => vec![Action::Undo],
            "Space" => {
                self.trackpad = true;
                vec![]
            }
            _ => symbol(key)
                .map(|s| vec![Action::Text(s.to_string())])
                .unwrap_or_default(),
        }
    }

    pub fn flick_up(&mut self, key: &str) -> Vec<Action> {
        if !self.flick_enabled {
            return vec![];
        }
        if let Some(text) = self.flick_map.get(key) {
            return vec![Action::Text(text.clone())];
        }
        if symbol(key).is_some() {
            self.long_press(key)
        } else {
            vec![]
        }
    }

    /// dx/dy are incremental cursor steps; cap the number of events per frame.
    pub fn space_drag(&self, dx: i32, dy: i32, second: bool) -> Vec<Action> {
        match self.space_gesture {
            SpaceGesture::Disabled => return vec![],
            SpaceGesture::Language => {
                return if dx != 0 {
                    vec![Action::SwitchLanguage]
                } else {
                    vec![]
                }
            }
            SpaceGesture::Cursor => {}
        }
        let mut out = vec![];
        for (count, key) in [
            (dy, if dy < 0 { "Up" } else { "Down" }),
            (dx, if dx < 0 { "Left" } else { "Right" }),
        ] {
            for _ in 0..count.unsigned_abs().min(64) {
                out.push(if self.selecting || second {
                    Action::Chord(vec!["Shift".into(), key.into()])
                } else {
                    Action::Key(key.into())
                });
            }
        }
        out
    }

    pub fn delete_drag(&mut self, words: usize) -> Vec<Action> {
        self.preview = words;
        vec![Action::PreviewDelete(words)]
    }

    pub fn finish_delete(&mut self, cancel: bool) -> Vec<Action> {
        let count = std::mem::take(&mut self.preview);
        if count == 0 {
            vec![]
        } else if cancel {
            vec![Action::PreviewDelete(0)]
        } else {
            vec![Action::DeleteWords(count)]
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    #[test]
    fn independent_top_rows_and_suggestion() {
        let mut k = Keyboard::default();
        k.suggestions.push("안녕".into());
        for (f, s) in [(false, false), (false, true), (true, false), (true, true)] {
            k.show_functions = f;
            k.show_suggestions = s;
            let labels: Vec<_> = k.keys(800., 400.).into_iter().map(|p| p.label).collect();
            assert_eq!(labels.iter().any(|l| l == "Ctrl"), f);
            assert_eq!(labels.iter().any(|l| l == "안녕"), s);
            if s {
                let key = k
                    .keys(800., 400.)
                    .into_iter()
                    .find(|key| key.suggestion)
                    .unwrap();
                assert_eq!(k.activate(&key), [SelectSuggestion("안녕".into())]);
            }
        }
    }

    #[test]
    fn macros_do_not_submit_without_permission() {
        let items = vec![Text("git status".into()), Key("Enter".into())];
        assert!(replay(&items, false, false).is_err());
        assert!(replay(&items, true, true).is_err());
        assert!(replay(&[Text("text\r".into())], true, false).is_err());
        assert!(replay(&[Chord(vec!["Ctrl".into(), "Return".into()])], false, false).is_err());
        assert!(replay(&[Key("not a key".into())], true, false).is_err());
        assert_eq!(replay(&items, true, false).unwrap(), items);
    }

    #[test]
    fn modifiers_and_drag_have_bounded_lifetimes() {
        let mut k = Keyboard::default();
        k.tap("Ctrl");
        k.tap("Shift");
        assert_eq!(
            k.tap("p"),
            [Chord(vec!["Ctrl".into(), "Shift".into(), "p".into()])]
        );
        assert_eq!(k.tap("p"), [Text("p".into())]);
        k.tap("Alt");
        k.tap("Alt");
        k.tap("x");
        assert!(k.active("Alt"));
        k.tap("Alt");
        assert!(!k.active("Alt"));
        k.hold("Super", true);
        k.tap("a");
        assert!(k.active("Super"));
        k.hold("Super", false);
        assert_eq!(k.drag_to("Shift", "a"), [Text("A".into())]);
        assert_eq!(k.drag_to("123", "q"), [Text("1".into())]);
        assert!(!k.active("Shift"));
        k.hold("Ctrl", true);
        k.reset_input();
        assert!(!k.active("Ctrl"));
    }

    #[test]
    fn flick_and_long_press_are_independent() {
        let mut k = Keyboard::default();
        assert_eq!(k.flick_up("q"), [Text("1".into())]);
        k.flick_enabled = false;
        assert!(k.flick_up("q").is_empty());
        assert_eq!(k.long_press("q"), [Text("1".into())]);
        assert_eq!(k.long_press("Mode"), [ShowLayouts]);
    }

    #[test]
    fn space_select_erase_and_undo() {
        let mut k = Keyboard::default();
        assert_eq!(k.space_drag(-1, 0, false), [Key("Left".into())]);
        assert_eq!(
            k.space_drag(0, 1, true),
            [Chord(vec!["Shift".into(), "Down".into()])]
        );
        k.tap("Select");
        assert_eq!(
            k.space_drag(1, 0, false),
            [Chord(vec!["Shift".into(), "Right".into()])]
        );
        assert_eq!(k.tap("Copy"), [Chord(vec!["Ctrl".into(), "c".into()])]);
        k.space_gesture = SpaceGesture::Language;
        assert_eq!(k.space_drag(3, 0, false), [SwitchLanguage]);
        assert_eq!(k.delete_drag(3), [PreviewDelete(3)]);
        assert_eq!(k.delete_drag(1), [PreviewDelete(1)]);
        assert_eq!(k.finish_delete(false), [DeleteWords(1)]);
        assert!(k.finish_delete(false).is_empty());
        k.delete_drag(2);
        assert_eq!(k.finish_delete(true), [PreviewDelete(0)]);
        assert_eq!(k.tap("Undo"), [Undo]);
    }

    #[test]
    fn split_panels_move_resize_and_return() {
        let mut k = Keyboard {
            mode: LayoutMode::Split,
            ..Default::default()
        };
        k.set_panel(false, 0., 0., 0.3, 0.6);
        k.set_panel(true, 0.6, 0.2, 0.4, 0.5);
        let keys = k.keys(1000., 500.);
        assert_eq!(keys.iter().find(|p| p.label == "q").unwrap().y, 100.);
        assert!(keys.iter().any(|p| p.x >= 600. && p.y >= 100.));
        k.move_split(0., 0.1);
        let moved = k.keys(1000., 500.);
        for (a, b) in keys.iter().zip(moved.iter()) {
            assert!((b.y - a.y - 50.).abs() < 0.01);
        }
        k.glide_pad = true;
        assert!(k.keys(1000., 500.).iter().any(|p| p.x > 300. && p.x < 600.));
        k.glide_pad = false;
        assert_eq!(k.keys(1000., 500.), moved);
    }

    #[test]
    fn all_modes_fit_and_no_keys_alias() {
        let mut k = Keyboard::default();
        assert!(k.keys(f32::NAN, 200.).is_empty());
        k.set_panel(true, -5., 4., 1.2, 0.);
        for mode in [
            LayoutMode::Docked,
            LayoutMode::Split,
            LayoutMode::LeftHand,
            LayoutMode::RightHand,
            LayoutMode::Floating,
        ] {
            k.mode = mode;
            let keys = k.keys(1280., 720.);
            for p in &keys {
                assert!(p.width > 0. && p.height > 0. && p.x >= 0. && p.y >= 0.);
                assert!(p.x + p.width <= 1280.01 && p.y + p.height <= 720.01);
                assert_eq!(
                    k.hit_test(1280., 720., p.x + p.width / 2., p.y + p.height / 2.),
                    Some(p.label.clone())
                );
            }
        }
    }
}

#[test]
fn suggestion_cannot_trigger_key_or_shadow_letter() {
    let mut kb = Keyboard::default();
    kb.suggestions.extend(["Enter".to_owned(), "a".to_owned()]);
    let keys = kb.keys(800., 400.);
    for key in keys.iter().filter(|k| k.label == "Enter" || k.label == "a") {
        let result = kb.activate(key);
        if key.suggestion {
            assert_eq!(result, [Action::SelectSuggestion(key.label.clone())]);
        } else if key.label == "Enter" {
            assert_eq!(result, [Action::Key("Enter".into())]);
        } else {
            assert_eq!(result, [Action::Text("a".into())]);
        }
    }
}
#[test]
fn suggestions_keep_typing_geometry() {
    let mut k = Keyboard::default();
    for mode in [
        LayoutMode::Docked,
        LayoutMode::Split,
        LayoutMode::Floating,
        LayoutMode::LeftHand,
        LayoutMode::RightHand,
    ] {
        k.mode = mode;
        k.suggestions.clear();
        let before = k.keys(904., 272.);
        assert!(before.iter().all(|p| !p.suggestion && !p.label.is_empty()));
        let r = before.iter().find(|p| p.label == "r").unwrap();
        k.suggestions.push("하늘".into());
        let after = k.keys(904., 272.);
        assert_eq!(
            k.hit_test(904., 272., r.x + r.width / 2., r.y + r.height / 2.)
                .as_deref(),
            Some("r")
        );
        assert_eq!(
            after
                .into_iter()
                .filter(|p| !p.suggestion)
                .collect::<Vec<_>>(),
            before
        );
    }
}

#[test]
fn calibrated_taps_keep_layout_fixed_and_ignore_private_contexts() {
    let mut k = Keyboard::default();
    let keys = k.keys(1000., 500.);
    let q = keys.iter().find(|p| p.label == "q").unwrap();
    let y = q.y + q.height * 0.5;
    let tap = |k: &mut Keyboard, x: f32| {
        let mut p = Pointer::default();
        p.down(k, 1000., 500., x, y, 10);
        p.up(k, x, y, 90)
    };
    k.set_touch_context("panel", "ko", false);
    for _ in 0..10 {
        assert_eq!(tap(&mut k, 62.), [Action::Text("q".into())]);
    }
    assert_eq!(tap(&mut k, 104.), [Action::Text("q".into())]);
    assert_eq!(k.keys(1000., 500.), keys);
    k.set_touch_context("panel", "ko", true);
    for _ in 0..20 {
        assert_eq!(tap(&mut k, 104.), [Action::Text("w".into())]);
    }
    k.set_touch_context("panel", "en", false);
    assert_eq!(tap(&mut k, 104.), [Action::Text("w".into())]);
    k.set_touch_context("other", "ko", false);
    assert_eq!(tap(&mut k, 104.), [Action::Text("w".into())]);
    k.set_touch_context("panel", "ko", false);
    assert_eq!(tap(&mut k, 104.), [Action::Text("q".into())]);
    k.reset_calibration();
    assert_eq!(tap(&mut k, 104.), [Action::Text("w".into())]);
}

#[test]
fn mapped_gestures_languages_and_undo() {
    let mut k = Keyboard::default();
    k.configure_gestures(
        &[
            ("space".into(), "language".into()),
            ("flick.q".into(), "~".into()),
        ]
        .into(),
    );
    assert_eq!(k.flick_up("q"), [Action::Text("~".into())]);
    assert_eq!(k.space_drag(2, 0, false), [Action::SwitchLanguage]);
    k.configure_gestures(&[("flick".into(), "off".into())].into());
    assert!(k.flick_up("q").is_empty());
    assert_eq!(k.tap("Lang"), [Action::SwitchLanguage]);
    assert_eq!(k.long_press("Lang"), [Action::ShowLanguages]);
    assert_eq!(k.long_press("Backspace"), [Action::Undo]);
}
