//! Audio and inference are supplied by the host. All deadlines use monotonic milliseconds.
use std::collections::HashMap;
const TTL: u64 = 60_000;
const MAX_AUDIO: usize = 16_000 * 30;
pub const DEFAULT_MODEL: &str = "CohereLabs/cohere-transcribe-2.0-nano";
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Streaming,
    Batch,
    Simulated,
}
pub struct Model {
    pub id: String,
    pub languages: Vec<String>,
    pub quantized: bool,
    pub mode: Mode,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NeedsModel,
    Unsupported,
    Blocked,
    Busy,
    Invalid,
    Overflow,
    Provider,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Off,
    Idle,
    NeedsModel,
    LoadingRecording,
    Listening,
    Finishing,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Tap,
    Hold,
    Shortcut,
    Toggle,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Session(u64);
/// The host increments generation when an ID is reused for a different field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub id: u64,
    pub generation: u64,
    pub sensitive: bool,
}
pub enum Event<'a> {
    Partial(&'a str),
    Final(&'a str),
    VadSegment(&'a str),
}
#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    Preedit(Target, String),
    Preview(String),
    Commit(Commit),
}
#[derive(Debug, PartialEq, Eq)]
pub struct Commit {
    target: Target,
    text: String,
    session: Session,
}
impl Commit {
    pub fn target(&self) -> Target {
        self.target
    }
    pub fn text_for(&self, target: Target) -> Option<&str> {
        (!target.sensitive && self.target == target).then_some(self.text.as_str())
    }
}
struct Active {
    final_sent: bool,
    target: Target,
    session: Session,
    mode: Mode,
}
pub struct Voice {
    enabled: bool,
    shortcuts: bool,
    model: Option<Model>,
    loaded: bool,
    idle_since: Option<u64>,
    generation: u64,
    active: Option<Active>,
    finish_since: Option<u64>,
    audio: Vec<i16>,
    pending: Option<(Commit, u64)>,
}
impl Default for Voice {
    fn default() -> Self {
        Self {
            enabled: true,
            shortcuts: true,
            model: None,
            loaded: false,
            idle_since: None,
            generation: 0,
            active: None,
            finish_since: None,
            audio: vec![],
            pending: None,
        }
    }
}
impl Voice {
    pub fn configure(&mut self, enabled: bool, shortcuts: bool) {
        self.enabled = enabled;
        self.shortcuts = shortcuts;
        if !enabled {
            self.lock();
        }
    }
    pub fn state(&self) -> State {
        if !self.enabled {
            State::Off
        } else if self.model.is_none() {
            State::NeedsModel
        } else if self.active.is_none() {
            State::Idle
        } else if self.finish_since.is_some() {
            State::Finishing
        } else if self.loaded {
            State::Listening
        } else {
            State::LoadingRecording
        }
    }
    pub fn loaded(&self) -> bool {
        self.loaded
    }
    pub fn select(&mut self, model: Model) -> Result<(), Error> {
        if self.active.is_some() {
            return Err(Error::Busy);
        }
        if !model.quantized
            || model.id.trim().is_empty()
            || model.languages.is_empty()
            || model.languages.iter().any(|v| v.trim().is_empty())
        {
            return Err(Error::Unsupported);
        }
        self.cancel();
        self.model = Some(model);
        Ok(())
    }
    /// Target must identify the individual field, not merely the app.
    pub fn begin(
        &mut self,
        trigger: Trigger,
        target: Target,
        lang: &str,
    ) -> Result<Session, Error> {
        if !self.enabled
            || target.sensitive
            || (!self.shortcuts && matches!(trigger, Trigger::Shortcut | Trigger::Toggle))
        {
            return Err(Error::Blocked);
        }
        if self.active.is_some() {
            return Err(Error::Busy);
        }
        let model = self.model.as_ref().ok_or(Error::NeedsModel)?;
        if !model.languages.iter().any(|v| v == lang) {
            return Err(Error::Unsupported);
        }
        self.generation = self.generation.checked_add(1).ok_or(Error::Overflow)?;
        let session = Session(self.generation);
        self.active = Some(Active {
            final_sent: false,
            target,
            session,
            mode: model.mode,
        });
        self.idle_since = None;
        Ok(session)
    }
    fn current(&self, s: Session) -> Result<&Active, Error> {
        self.active
            .as_ref()
            .filter(|a| a.session == s)
            .ok_or(Error::Invalid)
    }
    /// Buffer only cold-start mono 16 kHz PCM. Once ready, send live samples directly to ASR.
    pub fn buffer(&mut self, s: Session, pcm: &[i16]) -> Result<(), Error> {
        self.current(s)?;
        if self.state() != State::LoadingRecording {
            return Err(Error::Invalid);
        }
        if pcm.len() > MAX_AUDIO - self.audio.len() {
            self.cancel();
            return Err(Error::Overflow);
        }
        self.audio.extend_from_slice(pcm);
        Ok(())
    }
    pub fn ready(&mut self, s: Session) -> Result<Vec<i16>, Error> {
        self.current(s)?;
        if self.loaded {
            return Err(Error::Invalid);
        }
        self.loaded = true;
        Ok(std::mem::take(&mut self.audio))
    }
    pub fn focus(&mut self, target: Option<Target>, now: u64) {
        if self
            .active
            .as_ref()
            .is_some_and(|a| Some(a.target) != target)
        {
            self.finish_since.get_or_insert(now);
        }
    }
    /// Final denotes a committed delta, never a cumulative hypothesis.
    pub fn event(&mut self, s: Session, e: Event<'_>) -> Result<Effect, Error> {
        let a = self
            .active
            .as_mut()
            .filter(|a| a.session == s)
            .ok_or(Error::Invalid)?;
        if !self.loaded || a.final_sent {
            return Err(Error::Invalid);
        }
        let text = match e {
            Event::Partial(v) | Event::Final(v) | Event::VadSegment(v) => v,
        };
        if text.is_empty() || text.chars().any(char::is_control) {
            return Err(Error::Invalid);
        }
        match (a.mode, e) {
            (_, Event::Partial(_)) if self.finish_since.is_some() => Err(Error::Invalid),
            (Mode::Streaming, Event::Partial(_)) => Ok(Effect::Preedit(a.target, text.into())),
            (Mode::Simulated, Event::Partial(_)) => Ok(Effect::Preview(text.into())),
            (Mode::Batch, Event::VadSegment(_))
            | (Mode::Streaming | Mode::Simulated, Event::Final(_)) => {
                a.final_sent = self.finish_since.is_some();
                Ok(Effect::Commit(Commit {
                    target: a.target,
                    text: text.into(),
                    session: s,
                }))
            }
            _ => Err(Error::Invalid),
        }
    }
    pub fn failed(&mut self, c: Commit, now: u64) -> Result<(), Error> {
        self.current(c.session)?;
        self.pending = Some((c, now));
        Ok(())
    }
    pub fn recover(&mut self, target: Target, now: u64) -> Option<String> {
        self.tick(now);
        if target.sensitive || self.pending.as_ref()?.0.target != target {
            return None;
        }
        self.pending.take().map(|(c, _)| c.text)
    }
    pub fn end(&mut self, s: Session, now: u64) -> Result<(), Error> {
        self.current(s)?;
        self.active = None;
        self.finish_since = None;
        self.audio.fill(0);
        self.audio.clear();
        self.idle_since = self.loaded.then_some(now);
        Ok(())
    }
    pub fn tick(&mut self, now: u64) {
        let expired = |start: u64| now.saturating_sub(start) >= TTL;
        if self
            .pending
            .as_ref()
            .is_some_and(|(_, since)| expired(*since))
        {
            self.pending = None;
        }
        if self.idle_since.is_some_and(expired) || self.finish_since.is_some_and(expired) {
            self.cancel();
        }
    }
    pub fn cancel(&mut self) {
        self.active = None;
        self.finish_since = None;
        self.audio.fill(0);
        self.audio.clear();
        self.loaded = false;
        self.idle_since = None;
    }
    pub fn lock(&mut self) {
        self.cancel();
        self.pending = None;
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Feature {
    Voice,
    Correction,
    Prediction,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Provider {
    #[default]
    Local,
    Byok,
}
#[derive(Clone, Copy, Default)]
pub enum Scope {
    #[default]
    None,
    Selection,
    Nearby,
    Full,
}
#[derive(Clone, Copy, Default)]
pub struct Rule {
    pub provider: Provider,
    pub consent: bool,
    pub scope: Scope,
    pub allow_full: bool,
}
#[derive(Default)]
pub struct Context<'a> {
    pub selection: Option<&'a str>,
    pub nearby: Option<&'a str>,
    pub full: Option<&'a str>,
}
#[derive(Default)]
pub struct Policy(HashMap<(Feature, String), Rule>);
impl Policy {
    pub fn set(&mut self, feature: Feature, app: &str, rule: Rule) {
        self.0.insert((feature, app.into()), rule);
    }
    pub fn plan<'a>(
        &self,
        feature: Feature,
        app: &str,
        sensitive: bool,
        fields: &Context<'a>,
    ) -> Result<(Provider, Option<&'a str>), Error> {
        if app.trim().is_empty() || sensitive {
            return Err(Error::Blocked);
        }
        let rule = self
            .0
            .get(&(feature, app.into()))
            .copied()
            .unwrap_or_default();
        if rule.provider == Provider::Byok && !rule.consent {
            return Err(Error::Blocked);
        }
        let text = match rule.scope {
            Scope::None => None,
            Scope::Selection => fields.selection,
            Scope::Nearby => fields.nearby,
            Scope::Full if rule.allow_full => fields.full,
            Scope::Full => return Err(Error::Blocked),
        };
        Ok((rule.provider, text))
    }
    pub fn request<T>(
        &self,
        feature: Feature,
        app: &str,
        sensitive: bool,
        fields: &Context<'_>,
        send: impl FnOnce(Provider, Option<&str>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let (p, text) = self.plan(feature, app, sensitive, fields)?;
        send(p, text)
    }
}
type Key = (String, String, String);
#[derive(Default)]
pub struct Corrections {
    entries: HashMap<Key, String>,
    previous: Option<(Key, Option<String>)>,
}
impl Corrections {
    pub fn learn(
        &mut self,
        app: &str,
        context: &str,
        from: &str,
        to: &str,
        sensitive: bool,
    ) -> bool {
        if sensitive
            || from == to
            || [app, context, from, to]
                .iter()
                .any(|v| v.trim().is_empty() || v.chars().any(char::is_control))
        {
            return false;
        }
        let key = (app.into(), context.into(), from.into());
        let old = self.entries.insert(key.clone(), to.into());
        self.previous = Some((key, old));
        true
    }
    pub fn apply<'a>(&'a self, app: &str, context: &str, input: &'a str) -> &'a str {
        self.entries
            .get(&(app.into(), context.into(), input.into()))
            .map_or(input, String::as_str)
    }
    pub fn delete(&mut self, app: &str, context: &str, input: &str) -> bool {
        self.previous = None;
        self.entries
            .remove(&(app.into(), context.into(), input.into()))
            .is_some()
    }
    pub fn undo(&mut self) -> bool {
        let Some((key, old)) = self.previous.take() else {
            return false;
        };
        if let Some(old) = old {
            self.entries.insert(key, old);
        } else {
            self.entries.remove(&key);
        }
        true
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Style {
    #[default]
    Literal,
    Segment,
    Whole,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum VoiceRegister {
    #[default]
    Raw,
    Casual,
    Polite,
    Formal,
    Brief,
}

impl VoiceRegister {
    /// 1-tap cycle: 원문 -> 해요 -> 합쇼 -> 보고 -> 반말 -> 원문
    pub fn next(self) -> Self {
        match self {
            Self::Raw => Self::Polite,
            Self::Polite => Self::Formal,
            Self::Formal => Self::Brief,
            Self::Brief => Self::Casual,
            Self::Casual => Self::Raw,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Raw => "원문",
            Self::Casual => "반말",
            Self::Polite => "해요",
            Self::Formal => "합쇼",
            Self::Brief => "보고",
        }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum VoiceFormat {
    #[default]
    Inline,
    Paragraph,
    Bullets,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VoiceStyleConfig {
    pub scope: Style,
    pub register: VoiceRegister,
    pub format: VoiceFormat,
    pub filler_cleanup: bool,
}

impl Default for VoiceStyleConfig {
    fn default() -> Self {
        Self {
            scope: Style::Literal,
            register: VoiceRegister::Raw,
            format: VoiceFormat::Inline,
            filler_cleanup: false,
        }
    }
}

impl VoiceStyleConfig {
    /// Segment mode clamps multiline formats (Paragraph/Bullets) to Inline so
    /// incremental chunks remain coherent.
    pub fn effective(self) -> Self {
        if matches!(self.scope, Style::Segment) {
            Self {
                format: VoiceFormat::Inline,
                ..self
            }
        } else {
            self
        }
    }

    pub fn allows_multiline(self, sensitive: bool) -> bool {
        !sensitive && self.effective().format != VoiceFormat::Inline
    }

    /// Zero-tap smart defaults per app category when smart styling is enabled.
    /// Defaults to Raw/Literal (`REQ-VOICE-11`) unless explicitly enabled.
    pub fn for_category(category: &str, coding: bool, smart_enabled: bool) -> Self {
        if !smart_enabled || coding {
            return Self::default();
        }
        match category {
            "terminal" | "shell" | "code" | "coding" => Self::default(),
            "chat" | "messenger" => Self {
                scope: Style::Whole,
                register: VoiceRegister::Polite,
                format: VoiceFormat::Inline,
                filler_cleanup: true,
            },
            "mail" | "email" => Self {
                scope: Style::Whole,
                register: VoiceRegister::Formal,
                format: VoiceFormat::Paragraph,
                filler_cleanup: true,
            },
            "notes" | "docs" => Self {
                scope: Style::Whole,
                register: VoiceRegister::Brief,
                format: VoiceFormat::Bullets,
                filler_cleanup: true,
            },
            _ => Self::default(),
        }
    }

    /// Immediate Korean feedback string for status bar / pill taps.
    pub fn feedback(self, has_llm_grant: bool) -> &'static str {
        let eff = self.effective();
        match eff.register {
            VoiceRegister::Raw if eff.filler_cleanup && !matches!(eff.scope, Style::Literal) => {
                "오프라인 추임새 정리"
            }
            VoiceRegister::Raw => "원문 그대로 입력",
            _ if !has_llm_grant => "오프라인 정리 (격식 변환은 모델 필요)",
            VoiceRegister::Polite => "해요체 적용 예정",
            VoiceRegister::Formal => "합쇼체 적용 예정",
            VoiceRegister::Brief => "개조식 보고 적용 예정",
            VoiceRegister::Casual => "반말 적용 예정",
        }
    }
}

fn is_standalone_filler(token: &str) -> bool {
    let trimmed = token.trim_end_matches([',', '.', '…']);
    let lower = trimmed.to_ascii_lowercase();
    matches!(lower.as_str(), "uh" | "um" | "er")
        || matches!(
            token,
            "어" | "어..."
                | "어…"
                | "어,"
                | "음"
                | "음..."
                | "음…"
                | "음,"
                | "그..."
                | "그…"
                | "저기..."
                | "저기…"
        )
        || matches!(trimmed, "어" | "음") && token != trimmed
}

/// Tier 1: Deterministic offline cleanup (< 1 ms, zero API cost).
/// Strips standalone hesitation fillers at token boundaries without mutating
/// content words (e.g. "어머니", "음악") or Korean verb endings, collapses
/// immediate hesitation stutters, and normalizes spacing before punctuation.
pub fn cleanup_deterministic(text: &str, config: VoiceStyleConfig) -> String {
    let effective = config.effective();
    if matches!(effective.scope, Style::Literal) || !effective.filler_cleanup {
        return text.to_owned();
    }
    let mut kept: Vec<&str> = Vec::new();
    for token in text.split_whitespace() {
        if is_standalone_filler(token) {
            continue;
        }
        if let Some(&prev) = kept.last() {
            if prev.to_lowercase() == token.to_lowercase() {
                continue;
            }
        }
        kept.push(token);
    }
    if kept.is_empty() {
        return text.trim().to_owned();
    }
    let mut out = String::with_capacity(text.len());
    for token in kept {
        let closing_punct = token.len() == 1
            && matches!(token.as_bytes()[0], b'.' | b',' | b'!' | b'?' | b';' | b':');
        if !out.is_empty() && !closing_punct {
            out.push(' ');
        }
        out.push_str(token);
    }
    out
}

/// Tier 2: Compile a deterministic, minimal system prompt from non-default
/// `VoiceStyleConfig` fields for local LLM / BYOK providers.
pub fn compile_voice_prompt(config: VoiceStyleConfig) -> String {
    let effective = config.effective();
    let mut parts = vec!["Clean the transcript without adding information."];
    match effective.register {
        VoiceRegister::Raw => {}
        VoiceRegister::Casual => parts.push("Use casual conversational tone (반말/casual)."),
        VoiceRegister::Polite => parts.push("Use polite Korean 해요체 (polite)."),
        VoiceRegister::Formal => parts.push("Use formal Korean 합쇼체 (formal)."),
        VoiceRegister::Brief => parts.push("Use concise Korean report/brief style (개조식)."),
    }
    match effective.format {
        VoiceFormat::Inline => {}
        VoiceFormat::Paragraph => parts.push("Format as clean paragraphs separated by newlines."),
        VoiceFormat::Bullets => {
            parts.push("Format as concise bullet points separated by newlines.")
        }
    }
    if effective.filler_cleanup {
        parts.push("Remove speech fillers and stutters.");
    }
    parts.join(" ")
}

/// Sanitize LLM/cleanup output: allow `\n` ONLY for Paragraph/Bullets on
/// non-sensitive targets; strictly reject all other control chars (`\x00`, `\r`, `\x1b`, etc.).
pub fn sanitize_voice_output(
    text: &str,
    config: VoiceStyleConfig,
    sensitive: bool,
) -> Option<String> {
    if text.trim().is_empty() || text.len() > 16384 {
        return None;
    }
    let allow_newline = config.allows_multiline(sensitive);
    if text
        .chars()
        .any(|c| c.is_control() && !(allow_newline && c == '\n'))
    {
        return None;
    }
    Some(text.to_owned())
}

#[derive(Default)]
pub struct Styler {
    style: Style,
    pending: String,
}
impl Styler {
    pub fn new(style: Style) -> Self {
        Self {
            style,
            ..Self::default()
        }
    }
    pub fn push(
        &mut self,
        text: &str,
        last: bool,
        process: impl FnOnce(&str) -> Result<String, Error>,
    ) -> Option<String> {
        let config = VoiceStyleConfig {
            scope: self.style,
            ..VoiceStyleConfig::default()
        };
        self.push_with_config(text, last, config, false, process)
    }

    pub fn push_with_config(
        &mut self,
        text: &str,
        last: bool,
        config: VoiceStyleConfig,
        sensitive: bool,
        process: impl FnOnce(&str) -> Result<String, Error>,
    ) -> Option<String> {
        let effective = config.effective();
        if sensitive || matches!(effective.scope, Style::Literal) {
            return Some(text.into());
        }
        self.pending.push_str(text);
        if matches!(effective.scope, Style::Whole) && !last {
            return None;
        }
        let raw = std::mem::take(&mut self.pending);
        Some(
            process(&raw)
                .ok()
                .and_then(|s| sanitize_voice_output(&s, effective, sensitive))
                .unwrap_or_else(|| cleanup_deterministic(&raw, effective)),
        )
    }
}
#[cfg(test)]
#[path = "voice/tests.rs"]
mod tests;

mod local;
pub mod stream;
pub use local::cli;

mod worker;
pub use worker::{selected_model_ready, Update, Worker};

mod provider;
pub use provider::{remove_provider, set_provider, TextJob};
