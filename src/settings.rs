//! User-owned declarative preferences. Credentials and clipboard data live outside this format.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const MAX_BYTES: usize = 4 * 1024 * 1024;
fn invalid(msg: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub dark: Option<bool>,
    pub accent: String,
    pub font: String,
    pub font_size: u16,
    pub radius: u16,
    pub opacity: u8,
    pub contrast: bool,
    pub trail: String,
    pub feedback: bool,
    pub animation: u8,
}
impl Theme {
    pub fn dark_for(&self, system_dark: bool) -> bool {
        self.dark.unwrap_or(system_dark)
    }
    pub fn accent_rgb(&self) -> u32 {
        u32::from_str_radix(self.accent.trim_start_matches('#'), 16).unwrap_or(0x5645d4)
    }
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            dark: None,
            accent: "#5645d4".into(),
            font: "Inter".into(),
            font_size: 18,
            radius: 8,
            opacity: 100,
            contrast: false,
            trail: "#5645d4".into(),
            feedback: true,
            animation: 100,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    pub coding: bool,
    pub autocorrect: bool,
    pub correction_model: Option<String>,
    pub functions: Vec<String>,
    pub layout: String,
    pub dictionary: Vec<String>,
    pub voice_model: String,
    pub voice_style: String,
    #[serde(default)]
    pub voice_config: crate::voice::VoiceStyleConfig,
    pub cloud: bool,
    pub cloud_voice: bool,
    pub cloud_prediction: bool,
    pub cloud_correction: bool,
    pub context: ContextScope,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContextScope {
    #[default]
    None,
    Selection,
    Nearby,
    Full,
}

impl Profile {
    pub fn set_functions(&mut self, line: &str) -> io::Result<()> {
        let keys: Vec<_> = line.split(',').map(str::trim).map(str::to_owned).collect();
        if keys.len() > 24
            || keys
                .iter()
                .any(|s| s.is_empty() || s.chars().count() > 24 || s.chars().any(char::is_control))
        {
            return Err(invalid("Use 1–24 comma-separated labels"));
        }
        self.functions = keys;
        Ok(())
    }
    pub fn allows(&self, feature: crate::voice::Feature) -> bool {
        use crate::voice::Feature::*;
        self.cloud
            && match feature {
                Voice => self.cloud_voice,
                Correction => self.cloud_correction,
                Prediction => self.cloud_prediction,
            }
    }
    pub fn policy(&self, app: &str) -> crate::voice::Policy {
        use crate::voice::{Feature, Policy, Provider, Rule, Scope};
        let mut policy = Policy::default();
        for feature in [Feature::Voice, Feature::Correction, Feature::Prediction] {
            let consent = self.allows(feature);
            policy.set(
                feature,
                app,
                Rule {
                    provider: if consent {
                        Provider::Byok
                    } else {
                        Provider::Local
                    },
                    consent,
                    scope: match self.context {
                        ContextScope::None => Scope::None,
                        ContextScope::Selection => Scope::Selection,
                        ContextScope::Nearby => Scope::Nearby,
                        ContextScope::Full => Scope::Full,
                    },
                    allow_full: self.context == ContextScope::Full,
                },
            );
        }
        policy
    }
    pub(crate) fn reset_access(&mut self) {
        self.cloud = false;
        self.cloud_voice = false;
        self.cloud_prediction = false;
        self.cloud_correction = false;
        self.context = ContextScope::None;
    }
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            coding: false,
            autocorrect: true,
            correction_model: None,
            functions: vec![],
            layout: "default".into(),
            dictionary: vec![],
            voice_model: "cohere-transcribe-2.0-nano".into(),
            voice_style: "literal".into(),
            voice_config: crate::voice::VoiceStyleConfig::default(),
            cloud: false,
            cloud_voice: false,
            cloud_prediction: false,
            cloud_correction: false,
            context: ContextScope::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LayoutKey {
    pub tap: String,
    pub hold: String,
    pub flick: String,
    pub layer: String,
    pub width: u16,
    pub height: u16,
    pub gap: u16,
    pub row: u16,
}
impl Default for LayoutKey {
    fn default() -> Self {
        Self {
            tap: String::new(),
            hold: String::new(),
            flick: String::new(),
            layer: "base".into(),
            width: 48,
            height: 48,
            gap: 4,
            row: 0,
        }
    }
}
impl LayoutKey {
    fn valid(&self) -> bool {
        !self.tap.is_empty()
            && !self.layer.is_empty()
            && (1..=1024).contains(&self.width)
            && (1..=1024).contains(&self.height)
            && self.gap <= 256
            && self.row < 128
    }
}
type Layouts = BTreeMap<String, Vec<LayoutKey>>;
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Extension {
    theme: Option<Theme>,
    layouts: Layouts,
    dictionary: Vec<String>,
    gestures: BTreeMap<String, String>,
    profiles: BTreeMap<String, Profile>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub theme: Theme,
    pub clipboard_enabled: bool,
    pub clipboard_ttl_seconds: u64,
    pub voice_enabled: bool,
    pub shortcuts_enabled: bool,
    pub shortcut_consent: bool,
    pub hide_when_attached: bool,
    pub pinned: bool,
    pub show_functions: bool,
    pub show_suggestions: bool,
    pub languages: Vec<String>,
    pub profiles: BTreeMap<String, Profile>,
    pub layouts: Layouts,
    pub dictionary: Vec<String>,
    pub gestures: BTreeMap<String, String>,
    pub snippets: BTreeMap<String, String>,
    pub recent_emoji: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        let code = Profile {
            coding: true,
            autocorrect: false,
            functions: [
                "Esc", "Tab", "Ctrl", "Alt", "←", "↑", "↓", "→", "{", "}", ";",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            ..Profile::default()
        };
        Self {
            theme: Theme::default(),
            clipboard_enabled: false,
            clipboard_ttl_seconds: 3600,
            voice_enabled: true,
            shortcuts_enabled: true,
            shortcut_consent: false,
            hide_when_attached: false,
            pinned: false,
            show_functions: true,
            show_suggestions: true,
            languages: vec!["ko".into(), "en".into()],
            profiles: BTreeMap::from([("terminal".into(), code.clone()), ("coding".into(), code)]),
            layouts: Layouts::default(),
            dictionary: vec![],
            gestures: BTreeMap::default(),
            snippets: BTreeMap::default(),
            recent_emoji: vec![],
        }
    }
}

fn parse<T: serde::de::DeserializeOwned>(data: &str) -> io::Result<T> {
    if data.len() > MAX_BYTES {
        return Err(invalid("settings exceed 4 MiB"));
    }
    serde_json::from_str(data).map_err(invalid)
}

impl Settings {
    pub fn profile(&self, app: &str, category: &str, manual: Option<&str>) -> Profile {
        manual
            .into_iter()
            .chain([app, category, "default"])
            .find_map(|k| self.profiles.get(k))
            .cloned()
            .unwrap_or_default()
    }

    fn check_space(mode: &str) -> io::Result<()> {
        match mode {
            "cursor" | "language" | "disabled" => Ok(()),
            _ => Err(invalid("Unsupported space gesture")),
        }
    }
    pub fn set_space_gesture(&mut self, mode: &str) -> io::Result<()> {
        Self::check_space(mode)?;
        self.gestures.insert("space".into(), mode.into());
        Ok(())
    }
    fn validate(&self) -> io::Result<()> {
        if let Some(mode) = self.gestures.get("space") {
            Self::check_space(mode)?;
        }
        for id in self
            .profiles
            .values()
            .filter_map(|profile| profile.correction_model.as_deref())
        {
            if id.is_empty()
                || id.len() > 64
                || !id.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-')
                })
            {
                return Err(invalid("Invalid correction model ID"));
            }
        }
        let color = |s: &str| {
            s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
        };
        if !color(&self.theme.accent)
            || !color(&self.theme.trail)
            || self.theme.font.trim().is_empty()
            || self.theme.font.chars().any(char::is_control)
            || !(8..=128).contains(&self.theme.font_size)
            || self.theme.radius > 128
            || !(1..=100).contains(&self.theme.opacity)
            || self.theme.animation > 100
        {
            return Err(invalid("invalid theme"));
        }
        if self.languages.is_empty()
            || self.languages.len() > crate::locale::catalogue().len()
            || self
                .languages
                .iter()
                .enumerate()
                .any(|(i, l)| crate::locale::lookup(l).is_none() || self.languages[..i].contains(l))
            || self.clipboard_ttl_seconds == 0
        {
            return Err(invalid("invalid language or history options"));
        }
        if self.layouts.iter().any(|(name, keys)| {
            name.trim().is_empty()
                || keys.is_empty()
                || keys.len() > 1024
                || !keys.iter().all(LayoutKey::valid)
        }) {
            return Err(invalid("invalid layout"));
        }
        Ok(())
    }
    pub fn toggle_language(&mut self, language: &str) -> io::Result<()> {
        if let Some(index) = self.languages.iter().position(|l| l == language) {
            if self.languages.len() == 1 {
                return Err(invalid("Keep one enabled language"));
            }
            self.languages.remove(index);
        } else if crate::locale::lookup(language).is_some() {
            self.languages.push(language.to_owned());
        } else {
            return Err(invalid("Unsupported language"));
        }
        Ok(())
    }
    pub fn primary_language(&mut self, language: &str) -> io::Result<()> {
        let index = self
            .languages
            .iter()
            .position(|l| l == language)
            .ok_or_else(|| invalid("inactive language"))?;
        self.languages[..=index].rotate_right(1);
        Ok(())
    }
    pub fn add_word(&mut self, word: &str) -> io::Result<()> {
        let word = word.trim();
        if word.is_empty()
            || word.chars().count() > 80
            || word.chars().any(char::is_control)
            || self.dictionary.iter().any(|w| w == word)
        {
            return Err(invalid("Expected a new single line word (1–80 characters)"));
        }
        self.dictionary.push(word.to_owned());
        Ok(())
    }
    pub fn backup_path() -> io::Result<PathBuf> {
        Ok(Self::path()?.with_file_name("backup.json"))
    }
    pub fn export_file(&self, path: &Path, include_dictionary: bool) -> io::Result<()> {
        let json = if include_dictionary {
            self.backup()?
        } else {
            self.backup_without_dictionary()?
        };
        Self::restore(&json)?.save_to(path)
    }
    pub fn import_file(&mut self, path: &Path, include_dictionary: bool) -> io::Result<()> {
        if path.symlink_metadata()?.file_type().is_symlink() {
            return Err(invalid("symlinked backup refused"));
        }
        let mut data = String::new();
        fs::File::open(path)?
            .take(MAX_BYTES as u64 + 1)
            .read_to_string(&mut data)?;
        let mut next = if include_dictionary {
            Self::restore(&data)?
        } else {
            let mut s = self.clone();
            s.restore_without_dictionary(&data)?;
            s
        };
        // Imported preferences cannot grant new network, microphone, or clipboard permissions.
        next.clipboard_enabled &= self.clipboard_enabled;
        next.voice_enabled &= self.voice_enabled;
        next.shortcuts_enabled &= self.shortcuts_enabled;
        next.shortcut_consent &= self.shortcut_consent;
        for profile in next.profiles.values_mut() {
            profile.reset_access();
        }
        *self = next;
        Ok(())
    }
    fn path() -> io::Result<PathBuf> {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join(".config"))
            })
            .map(|p| p.join("gauss/settings.json"))
            .ok_or_else(|| invalid("no absolute configuration directory"))
    }
    pub fn load() -> io::Result<Self> {
        Self::load_from(&Self::path()?)
    }
    pub fn load_from(path: &Path) -> io::Result<Self> {
        let file = match fs::File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let mut json = String::new();
        file.take(MAX_BYTES as u64 + 1).read_to_string(&mut json)?;
        Self::restore(&json)
    }
    fn encoded(&self) -> io::Result<String> {
        self.validate()?;
        let data = serde_json::to_string_pretty(self).map_err(invalid)?;
        if data.len() > MAX_BYTES {
            return Err(invalid("settings exceed 4 MiB"));
        }
        Ok(data)
    }
    pub fn save(&self) -> io::Result<()> {
        self.save_to(&Self::path()?)
    }
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        let json = self.encoded()?;
        let parent = path
            .parent()
            .ok_or_else(|| invalid("missing parent directory"))?;
        fs::create_dir_all(parent)?;
        let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        let result = f
            .write_all(json.as_bytes())
            .and_then(|_| f.sync_all())
            .and_then(|_| fs::rename(&tmp, path));
        if result.is_err() {
            fs::remove_file(&tmp)?;
        }
        result
    }
    pub fn remove_key(&mut self, name: &str, index: usize) -> io::Result<()> {
        let keys = self
            .layouts
            .get_mut(name)
            .ok_or_else(|| invalid("unknown layout"))?;
        if index >= keys.len() {
            return Err(invalid("invalid key index"));
        }
        keys.remove(index);
        if keys.is_empty() {
            self.layouts.remove(name);
        }
        Ok(())
    }
    pub fn backup_without_dictionary(&self) -> io::Result<String> {
        let mut out = self.clone();
        out.recent_emoji.clear();
        out.shortcut_consent = false;
        for profile in out.profiles.values_mut() {
            profile.reset_access();
        }
        out.dictionary.clear();
        for profile in out.profiles.values_mut() {
            profile.dictionary.clear();
        }
        out.encoded()
    }
    pub fn restore_without_dictionary(&mut self, data: &str) -> io::Result<()> {
        let mut out = Self::restore(data)?;
        out.dictionary.clone_from(&self.dictionary);
        for (key, profile) in &mut out.profiles {
            profile.dictionary = self
                .profiles
                .get(key)
                .map(|p| p.dictionary.clone())
                .unwrap_or_default();
        }
        for (key, profile) in &self.profiles {
            if !profile.dictionary.is_empty() {
                out.profiles
                    .entry(key.clone())
                    .or_insert_with(|| profile.clone());
            }
        }
        out.encoded()?;
        *self = out;
        Ok(())
    }
    pub fn backup(&self) -> io::Result<String> {
        let mut out = self.clone();
        out.recent_emoji.clear();
        out.shortcut_consent = false;
        for profile in out.profiles.values_mut() {
            profile.reset_access();
        }
        out.encoded()
    }
    pub fn restore(json: &str) -> io::Result<Self> {
        let s: Self = parse(json)?;
        s.validate()?;
        Ok(s)
    }
    pub fn install_extension(&mut self, data: &str) -> io::Result<()> {
        let pack: Extension = parse(data)?;
        if pack.profiles.values().any(|p| {
            p.cloud
                || p.cloud_voice
                || p.cloud_prediction
                || p.cloud_correction
                || p.context != ContextScope::None
        }) {
            return Err(invalid("extension cannot enable cloud access"));
        }
        let mut next = self.clone();
        if let Some(theme) = pack.theme {
            next.theme = theme;
        }
        next.layouts.extend(pack.layouts);
        next.profiles.extend(pack.profiles);
        next.dictionary.extend(pack.dictionary);
        next.gestures.extend(pack.gestures);
        next.encoded()?;
        *self = next;
        Ok(())
    }
    pub fn edit_key(&mut self, name: &str, index: usize, key: LayoutKey) -> io::Result<()> {
        if !key.valid()
            || name.trim().is_empty()
            || index >= 1024
            || index > self.layouts.get(name).map_or(0, Vec::len)
        {
            return Err(invalid("invalid layout edit"));
        }
        let keys = self.layouts.entry(name.into()).or_default();
        if index == keys.len() {
            keys.push(key)
        } else {
            keys[index] = key
        }
        Ok(())
    }
    pub fn move_key(&mut self, name: &str, from: usize, to: usize) -> io::Result<()> {
        let keys = self
            .layouts
            .get_mut(name)
            .ok_or_else(|| invalid("unknown layout"))?;
        if from >= keys.len() || to >= keys.len() {
            return Err(invalid("invalid move"));
        }
        let key = keys.remove(from);
        keys.insert(to, key);
        Ok(())
    }
    pub fn preview_key(&self, name: &str, index: usize, gesture: &str) -> Option<&str> {
        let k = self.layouts.get(name)?.get(index)?;
        match gesture {
            "tap" => Some(k.tap.as_str()),
            "hold" => Some(k.hold.as_str()),
            "flick" => Some(k.flick.as_str()),
            _ => None,
        }
        .filter(|s| !s.is_empty())
    }
    pub fn record_emoji(&mut self, symbol: &str) {
        self.recent_emoji.retain(|e| e != symbol);
        self.recent_emoji.insert(0, symbol.into());
        self.recent_emoji.truncate(24);
    }
    pub fn add_snippet(&mut self, name: &str, value: &str) -> io::Result<()> {
        let name = name.trim();
        if name.is_empty()
            || name.len() > 128
            || name.chars().any(char::is_control)
            || self.snippets.contains_key(name)
            || value.trim().is_empty()
            || value.len() > 4096
            || value.contains(char::from(0))
        {
            return Err(invalid(
                "Provide a unique name and up to 4096 bytes of text",
            ));
        }
        self.snippets.insert(name.into(), value.into());
        Ok(())
    }
    pub fn emoji(&self, query: &str) -> Vec<String> {
        let mut result = Vec::new();
        let matches = find(EMOJI, query);
        for symbol in self.recent_emoji.iter().chain(matches.iter()) {
            if (!query.is_empty() && !matches.contains(symbol)) || result.contains(symbol) {
                continue;
            }
            result.push(symbol.to_owned());
        }
        result
    }
    pub fn symbols(&self, query: &str) -> Vec<String> {
        find(SYMBOLS, query)
    }
    pub fn search_tools(&self, query: &str) -> Vec<String> {
        let q = query.to_lowercase();
        self.emoji(query)
            .into_iter()
            .chain(self.symbols(query))
            .chain(
                self.snippets
                    .iter()
                    .filter(|(n, v)| n.to_lowercase().contains(&q) || v.to_lowercase().contains(&q))
                    .map(|(_, v)| v.clone()),
            )
            .chain(find(&[("thanks 감사", "감사합니다.")], query))
            .take(128)
            .collect()
    }
}
fn find(items: &[(&str, &str)], query: &str) -> Vec<String> {
    let q = query.trim().to_lowercase();
    items
        .iter()
        .filter(|(names, value)| names.contains(&q) || value.contains(&q))
        .map(|(_, v)| v.to_string())
        .collect()
}
const EMOJI: &[(&str, &str)] = &[
    ("smile 웃음", "😀"),
    ("heart 사랑", "❤️"),
    ("thumbs up 좋아요", "👍"),
    ("rocket 로켓", "🚀"),
    ("thanks 기도 감사", "🙏"),
    ("happy 미소", "😊"),
    ("cry 슬픔", "😭"),
    ("laugh 웃음", "😂"),
    ("surprised 놀람", "😮"),
    ("wink 윙크", "😉"),
    ("party 축하", "🎉"),
    ("clap 박수", "👏"),
    ("ok 확인", "👌"),
    ("fire 불", "🔥"),
    ("star 별", "⭐"),
    ("coffee 커피", "☕"),
    ("sun 해", "☀️"),
    ("cloud 구름", "☁️"),
    ("dog 강아지", "🐶"),
    ("cat 고양이", "🐱"),
    ("idea 전구", "💡"),
    ("wave 인사", "👋"),
    ("eyes 눈", "👀"),
    ("thinking 생각", "🤔"),
];
const SYMBOLS: &[(&str, &str)] = &[
    ("check 확인", "✓"),
    ("arrow right 화살표 오른쪽", "→"),
    ("arrow left 화살표 왼쪽", "←"),
    ("arrow up 화살표 위", "↑"),
    ("arrow down 화살표 아래", "↓"),
    ("degree 도", "°"),
    ("copyright 저작권", "©"),
    ("registered 등록", "®"),
    ("trademark 상표", "™"),
    ("won 원", "₩"),
    ("euro 유로", "€"),
    ("pound 파운드", "£"),
    ("yen 엔", "¥"),
    ("plus minus 수학", "±"),
    ("times 곱하기", "×"),
    ("divide 나누기", "÷"),
    ("approximately 약", "≈"),
    ("inequality 같지 않음", "≠"),
    ("less 작거나 같음", "≤"),
    ("greater 크거나 같음", "≥"),
    ("infinity 무한", "∞"),
    ("bullet 점", "•"),
    ("ellipsis 말줄임", "…"),
    ("dash 대시", "—"),
];

#[derive(Default)]
pub struct Clipboard {
    entries: Vec<Clip>,
}
struct Clip {
    text: String,
    created: u64,
    pinned: bool,
}
impl Clipboard {
    pub fn is_pinned(&self, text: &str) -> bool {
        self.entries.iter().any(|e| e.text == text && e.pinned)
    }
    pub fn remove(&mut self, text: &str) -> bool {
        let n = self.entries.len();
        self.entries.retain(|e| e.text != text);
        n != self.entries.len()
    }
    pub fn clear(&mut self) {
        self.entries.clear()
    }
    /// Caller supplies monotonic seconds, never wall-clock timestamps.
    fn expire(&mut self, s: &Settings, now: u64) {
        self.entries.retain(|e| {
            s.clipboard_enabled
                && (e.pinned || now.saturating_sub(e.created) < s.clipboard_ttl_seconds)
        });
    }
    pub fn copy(&mut self, s: &Settings, text: &str, sensitive: bool, now: u64) {
        self.expire(s, now);
        if !s.clipboard_enabled || sensitive || text.is_empty() || text.len() > 65536 {
            return;
        }
        let pinned = self.entries.iter().any(|e| e.text == text && e.pinned);
        self.entries.retain(|e| e.text != text);
        if self.entries.len() >= 100 {
            if let Some(i) = self.entries.iter().rposition(|e| !e.pinned) {
                self.entries.remove(i);
            } else {
                return;
            }
        }
        self.entries.insert(
            0,
            Clip {
                text: text.to_owned(),
                created: now,
                pinned,
            },
        );
    }
    pub fn pin(&mut self, s: &Settings, text: &str, pinned: bool, now: u64) -> bool {
        self.expire(s, now);
        if let Some(e) = self.entries.iter_mut().find(|e| e.text == text) {
            e.pinned = pinned;
            return true;
        }
        false
    }
    pub fn search(&mut self, s: &Settings, query: &str, now: u64) -> Vec<String> {
        self.expire(s, now);
        let q = query.to_lowercase();
        self.entries
            .iter()
            .filter(|e| e.text.to_lowercase().contains(&q))
            .map(|e| e.text.clone())
            .collect()
    }
}

#[cfg(test)]
#[path = "settings/tests.rs"]
mod tests;
