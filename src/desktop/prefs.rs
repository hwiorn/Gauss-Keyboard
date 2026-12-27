use super::*;
use crate::settings::{ContextScope, LayoutKey, Profile};
use std::io;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

fn flush_language(old: &Settings, next: &Settings, active: &str) -> bool {
    next.languages.first().is_some_and(|primary| {
        primary != active
            && (old.languages.first() != Some(primary)
                || !next.languages.iter().any(|l| l == active))
    })
}
fn locale_label(id: &str) -> &str {
    match id {
        "ar" => "العربية",
        "az" => "Azərbaycan",
        "be" => "Беларуская",
        "bg" => "Български",
        "bs" => "Bosanski",
        "ca" => "Català",
        "chewing" => "中文 · 注音",
        "cs" => "Čeština",
        "da" => "Dansk",
        "de" => "Deutsch",
        "el" => "Ελληνικά",
        "en" => "English",
        "en@dv" => "English · Dvorak",
        "eo" => "Esperanto",
        "es" => "Español",
        "fa" => "فارسی",
        "fi" => "Suomi",
        "fr" => "Français",
        "fr-ch" => "Français · Suisse",
        "gd" => "Gàidhlig",
        "he" => "עברית",
        "hr" => "Hrvatski",
        "hu" => "Magyar",
        "is" => "Íslenska",
        "it" => "Italiano",
        "ja" => "日本語",
        "ko" => "한국어",
        "lt" => "Lietuvių",
        "lv" => "Latviešu",
        "mk" => "Македонски",
        "nb" => "Norsk bokmål",
        "nl" => "Nederlands",
        "pinyin" => "中文 · 拼音",
        "pl" => "Polski",
        "pt" => "Português",
        "ro" => "Română",
        "ru" => "Русский",
        "sl" => "Slovenščina",
        "sr" => "Српски",
        "sv" => "Svenska",
        "th" => "ไทย",
        "tr" => "Türkçe",
        "uk" => "Українська",
        _ => id,
    }
}
const TABS: [&str; 9] = [
    "Quick",
    "Input",
    "Layout",
    "Dictionary",
    "Theme",
    "Privacy",
    "Backup",
    "Voice",
    "Profiles",
];
fn tab_neighbors(index: usize) -> (usize, usize) {
    (
        (index + TABS.len() - 1) % TABS.len(),
        (index + 1) % TABS.len(),
    )
}

#[derive(Default)]
pub(super) struct Prefs {
    tab: usize,
    profile: String,
    undo: Option<(String, Option<Profile>)>,
    installing: Option<Arc<AtomicBool>>,
    index: usize,
    layout: String,
    include_dictionary: bool,
    dict_busy: bool,
    pending_dict: Option<DictRequest>,
    dict_status: String,
    confirm: Option<std::mem::Discriminant<Command>>,
    sample: String,
}

#[derive(Clone, Copy)]
enum Change {
    Append,
    Remove,
    MoveLeft,
    MoveRight,
    Tap,
    Hold,
    Flick,
    Width,
    Height,
    Gap,
    Row,
    Layer,
}
fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg)
}
fn helper_args(action: &str) -> io::Result<&'static [&'static str]> {
    match action {
        "status" => Ok(&["status"]),
        "activate" => Ok(&["activate", "--confirm"]),
        "restore" => Ok(&["restore", "--confirm"]),
        _ => Err(invalid("Unsupported integration action")),
    }
}
fn provider_parts(data: &str) -> io::Result<(&str, &str)> {
    let mut fields = data.split_whitespace();
    match (fields.next(), fields.next(), fields.next()) {
        (Some(url), Some(model), None) if !url.contains(['?', '#', '@']) => Ok((url, model)),
        _ => Err(invalid("Copy endpoint and model only; no credentials")),
    }
}
impl Prefs {
    pub(super) fn sync_voice(&mut self, enabled: bool) {
        if !enabled {
            if let Some(token) = &self.installing {
                token.store(true, Ordering::Release);
            }
        }
    }
    pub(super) fn open_profiles(&mut self) {
        self.tab = 8;
        self.confirm = None;
    }
    pub(super) fn open_voice(&mut self) {
        self.tab = 7;
        self.confirm = None;
    }
    fn profile_id(&self) -> &str {
        if self.profile.is_empty() {
            "default"
        } else {
            &self.profile
        }
    }
    fn remember(&mut self, s: &Settings) {
        let name = self.profile_id().to_owned();
        self.undo = Some((name.clone(), s.profiles.get(&name).cloned()));
    }
    fn undo_profile(&mut self, s: &mut Settings) -> io::Result<()> {
        let (name, prev) = self.undo.take().ok_or_else(|| invalid("No profile edit"))?;
        if let Some(prev) = prev {
            s.profiles.insert(name, prev);
        } else {
            s.profiles.remove(&name);
        }
        Ok(())
    }
    fn name(&self) -> &str {
        if self.layout.is_empty() {
            "custom"
        } else {
            &self.layout
        }
    }
    fn edit_key(
        &mut self,
        s: &mut Settings,
        change: Change,
        input: Option<&str>,
    ) -> io::Result<()> {
        let name = self.name().to_owned();
        let value = || {
            input
                .filter(|t| {
                    !t.is_empty() && t.chars().count() <= 32 && !t.chars().any(char::is_control)
                })
                .map(str::to_owned)
                .ok_or_else(|| invalid("Copy 1–32 printable characters first"))
        };
        let n = s.layouts.get(&name).map_or(0, Vec::len);
        if matches!(change, Change::Append) {
            s.edit_key(
                &name,
                n,
                LayoutKey {
                    tap: value()?,
                    ..LayoutKey::default()
                },
            )?;
            self.index = n;
            return Ok(());
        }
        let i = self.index;
        let mut key = s
            .layouts
            .get(&name)
            .and_then(|keys| keys.get(i))
            .cloned()
            .ok_or_else(|| invalid("Select a key first"))?;
        match change {
            Change::Append => unreachable!(),
            Change::Remove => {
                s.remove_key(&name, i)?;
                self.index = i.min(n.saturating_sub(2));
                return Ok(());
            }
            Change::MoveLeft | Change::MoveRight => {
                let to = if matches!(change, Change::MoveLeft) {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(n - 1)
                };
                s.move_key(&name, i, to)?;
                self.index = to;
                return Ok(());
            }
            Change::Tap => key.tap = value()?,
            Change::Flick => key.flick = value()?,
            Change::Hold => key.hold = value()?,
            Change::Width => key.width = if key.width >= 128 { 32 } else { key.width + 8 },
            Change::Height => key.height = if key.height >= 88 { 32 } else { key.height + 8 },
            Change::Gap => key.gap = (key.gap + 2) % 18,
            Change::Row => key.row = (key.row + 1) % 6,
            Change::Layer => {
                key.layer = if key.layer == "base" {
                    "symbols"
                } else {
                    "base"
                }
                .into()
            }
        }
        s.edit_key(&name, i, key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum DictOp {
    Create,
    Merge,
    Replace,
    Delete,
}
struct DictRequest {
    locale: String,
    op: DictOp,
    expected: Option<String>,
    source: Option<std::path::PathBuf>,
}
impl DictRequest {
    fn new(
        locale: &str,
        op: DictOp,
        expected: Option<&str>,
        source: Option<std::path::PathBuf>,
    ) -> io::Result<Self> {
        if crate::locale::lookup(locale).is_none()
            || (op == DictOp::Delete) != source.is_none()
            || source.as_ref().is_some_and(|p| !p.is_absolute())
        {
            return Err(invalid("Invalid dictionary target"));
        }
        if (op == DictOp::Create) != expected.is_none() {
            return Err(invalid(if expected.is_some() {
                "Already installed. Choose merge or replace."
            } else {
                "No local dictionary. Choose create."
            }));
        }
        Ok(Self {
            locale: locale.into(),
            op,
            expected: expected.map(str::to_owned),
            source,
        })
    }
    fn commit(&self) -> io::Result<String> {
        let id = &self.locale;
        match (&self.source, self.op) {
            (None, DictOp::Delete) => {
                crate::dictionary::remove_checked(
                    id,
                    self.expected
                        .as_deref()
                        .ok_or_else(|| invalid("Missing dictionary revision"))?,
                )?;
                Ok(format!("{id}: removed local dictionary"))
            }
            (Some(path), op) if op != DictOp::Delete => {
                let meta = crate::dictionary::install_checked(
                    id,
                    path,
                    op == DictOp::Merge,
                    self.expected.as_deref(),
                )?;
                Ok(format!("{id}: {} entries installed", meta.count))
            }
            _ => Err(invalid("Invalid dictionary operation")),
        }
    }
}
#[derive(Clone)]
enum Command {
    PrepareDict(DictOp),
    CommitDict,
    CancelDict,
    ListDict,
    Tab(usize),
    Toggle(usize),
    Language(String),
    ToggleLanguage(String),
    EditProfile(String),
    NewProfile,
    Functions,
    KdeStatus,
    KdeActivate,
    KdeRestore,
    Provider(crate::voice::Feature, Option<crate::voice::Provider>),
    Grant(usize),
    SetScope(ContextScope),
    UndoProfile,
    Download,
    ModelFolder,
    SelectModel,
    StopInstall,
    Manual(String),
    Theme(Option<bool>),
    Accent(&'static str),
    Space(&'static str),
    Family(&'static str),
    Trail(&'static str),
    Feedback,
    Animation,
    Opacity,
    Font,
    Radius,
    AddWord,
    DropWord(usize),
    Choose(String),
    UseLayout(String),
    Pick(usize),
    Edit(Change),
    Example(&'static str),
    Clear,
    Include,
    Export,
    Import,
    Install,
}
impl Desktop {
    fn dictionary_action(
        &mut self,
        action: &Command,
        cx: &mut Context<Self>,
    ) -> io::Result<String> {
        if self.preview || self.prefs.dict_busy {
            return Err(invalid("Unavailable in preview or during an operation"));
        }
        let id = self
            .config
            .languages
            .first()
            .cloned()
            .ok_or_else(|| invalid("Select a language"))?;
        self.prefs.dict_status.clear();
        let pending = self.prefs.pending_dict.take();
        match action {
            Command::CancelDict => return Ok("Cancelled".into()),
            Command::CommitDict => {
                let request = pending
                    .filter(|r| r.locale == id)
                    .ok_or_else(|| invalid("Language changed. Select again."))?;
                cx.spawn(async move |this, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            let status = request.commit()?;
                            let engine =
                                crate::language::LanguageEngine::for_locale(&request.locale);
                            Ok::<_, io::Error>((status, engine))
                        })
                        .await;
                    let _ = this.update(cx, |s, cx| {
                        let message = match result {
                            Err(e) => format!("Dictionary error: {e}"),
                            Ok((status, engine)) if s.session.language() == id => {
                                match engine
                                    .map_err(|e| e.to_string())
                                    .and_then(|e| s.session.install_dictionary(&id, e))
                                {
                                    Ok(()) => status,
                                    Err(e) => format!("{status}. Reload failed: {e}"),
                                }
                            }
                            Ok((status, _)) => status,
                        };
                        s.prefs.dict_busy = false;
                        s.prefs.dict_status = message.clone();
                        s.status = message;
                        cx.notify();
                    });
                })
                .detach();
            }
            Command::PrepareDict(_) | Command::ListDict => {
                let op = if let Command::PrepareDict(op) = action {
                    Some(*op)
                } else {
                    None
                };
                let picker = op.filter(|op| *op != DictOp::Delete).map(|_| {
                    cx.prompt_for_paths(gpui::PathPromptOptions {
                        files: true,
                        directories: false,
                        multiple: false,
                        prompt: Some("Choose a local dictionary".into()),
                    })
                });
                cx.spawn(async move |this, cx| {
                    let result = async {
                        let source = if let Some(picker) = picker {
                            match picker
                                .await
                                .map_err(|_| invalid("Picker closed"))?
                                .map_err(|e| io::Error::other(e.to_string()))?
                            {
                                Some(mut files) if files.len() == 1 => files.pop(),
                                None => return Ok((None, "Cancelled".into())),
                                _ => return Err(invalid("Choose one local file")),
                            }
                        } else {
                            None
                        };
                        let entries = cx
                            .background_executor()
                            .spawn(async { crate::dictionary::list() })
                            .await?;
                        let existing = entries.iter().find(|e| e.locale == id);
                        let status = existing
                            .map(|e| format!("{id}: {} local entries", e.count))
                            .unwrap_or_else(|| format!("{id}: no local dictionary"));
                        let request = op
                            .map(|op| {
                                DictRequest::new(
                                    &id,
                                    op,
                                    existing.map(|e| e.sha256.as_str()),
                                    source,
                                )
                            })
                            .transpose()?;
                        Ok::<_, io::Error>((request, status))
                    }
                    .await;
                    let _ = this.update(cx, |s, cx| {
                        let (request, message) =
                            result.unwrap_or_else(|e| (None, format!("Dictionary: {e}")));
                        s.prefs.dict_busy = false;
                        s.prefs.pending_dict = request;
                        s.prefs.dict_status = message.clone();
                        s.status = message;
                        cx.notify();
                    });
                })
                .detach();
            }
            _ => return Err(invalid("Unknown dictionary request")),
        }
        self.prefs.dict_busy = true;
        Ok("Working locally…".into())
    }
    fn preference_action(
        &mut self,
        action: &Command,
        cx: &mut Context<Self>,
    ) -> io::Result<String> {
        let confirmed = std::mem::take(&mut self.prefs.confirm);
        let mut next = self.config.clone();
        let mut language = None;
        let paste = || {
            cx.read_from_clipboard()
                .and_then(|c| c.text())
                .ok_or_else(|| invalid("Copy text first"))
        };
        let mut index = self.prefs.index;
        match action {
            Command::PrepareDict(_)
            | Command::CommitDict
            | Command::CancelDict
            | Command::ListDict => {
                return self.dictionary_action(action, cx);
            }
            Command::Tab(tab) => {
                self.prefs.tab = *tab;
                return Ok(String::new());
            }
            Command::Toggle(n) => {
                let flag = match n {
                    0 => &mut next.show_functions,
                    1 => &mut next.show_suggestions,
                    2 => &mut next.hide_when_attached,
                    3 => &mut next.pinned,
                    4 => &mut next.voice_enabled,
                    5 => &mut next.shortcuts_enabled,
                    6 => &mut next.clipboard_enabled,
                    8 => &mut next.shortcut_consent,
                    _ => &mut next.theme.contrast,
                };
                *flag = !*flag;
            }
            Command::Language(id) => {
                next.primary_language(id)?;
                language = Some(id.clone());
            }
            Command::ToggleLanguage(id) => {
                next.toggle_language(id)?;
                language = next.languages.first().cloned();
            }
            Command::EditProfile(name) => {
                self.prefs.profile = name.clone();
                return Ok(format!("Editing {name}"));
            }
            Command::NewProfile => {
                let name = paste()?.trim().to_owned();
                if name.is_empty()
                    || name.len() > 120
                    || !name
                        .chars()
                        .all(|ch| ch.is_alphanumeric() || "_-.".contains(ch))
                {
                    return Err(invalid("Copy an app ID, e.g. org.kde.kate"));
                }
                self.prefs.profile = name.clone();
                self.prefs.remember(&self.config);
                next.profiles.entry(name).or_default();
            }
            Command::KdeStatus | Command::KdeActivate | Command::KdeRestore => {
                if self.preview {
                    return Err(invalid("Unavailable in preview"));
                }
                let identity = std::mem::discriminant(action);
                let action = match action {
                    Command::KdeActivate => "activate",
                    Command::KdeRestore => "restore",
                    _ => "status",
                };
                let args = helper_args(action)?;
                if action != "status" && confirmed != Some(identity) {
                    self.prefs.confirm = Some(identity);
                    return Ok(format!("Repeat to confirm KDE {action}"));
                }
                let exe = std::env::current_exe()?;
                let helper = exe.with_file_name("gauss-kde");
                let metadata = std::fs::symlink_metadata(&helper)?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if !metadata.is_file()
                        || metadata.mode() & 0o022 != 0
                        || metadata.uid() != exe.metadata()?.uid()
                    {
                        return Err(invalid("Untrusted KDE helper"));
                    }
                }
                let output = std::process::Command::new(helper).args(args).output()?;
                if !output.status.success() {
                    return Err(invalid("KDE action failed; check the session"));
                }
                return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
            }
            Command::Provider(feature, provider) => {
                if self.preview {
                    return Err(invalid("Unavailable in preview"));
                }
                let app = self.prefs.profile_id();
                if let Some(provider) = provider {
                    if *provider == crate::voice::Provider::Byok
                        && !next.profile("", "", Some(app)).allows(*feature)
                    {
                        return Err(invalid("Enable cloud master and this feature first"));
                    }
                    let text = paste()?;
                    let (url, model) = provider_parts(&text)?;
                    crate::voice::set_provider(app, *feature, *provider, url, model)
                        .map_err(io::Error::other)?;
                } else {
                    crate::voice::remove_provider(app, *feature).map_err(io::Error::other)?;
                }
                return Ok(format!("Updated {app} · {feature:?}"));
            }
            Command::Functions => {
                self.prefs.remember(&self.config);
                next.profiles
                    .entry(self.prefs.profile_id().into())
                    .or_default()
                    .set_functions(&paste()?)?;
            }
            Command::Grant(index) => {
                self.prefs.remember(&self.config);
                let profile = next
                    .profiles
                    .entry(self.prefs.profile_id().to_owned())
                    .or_default();
                let flag = match index {
                    0 => &mut profile.cloud,
                    1 => &mut profile.cloud_voice,
                    2 => &mut profile.cloud_correction,
                    _ => &mut profile.cloud_prediction,
                };
                *flag = !*flag;
            }
            Command::SetScope(scope) => {
                self.prefs.remember(&self.config);
                next.profiles
                    .entry(self.prefs.profile_id().to_owned())
                    .or_default()
                    .context = *scope;
            }
            Command::UndoProfile => self.prefs.undo_profile(&mut next)?,
            Command::StopInstall => {
                if let Some(cancel) = &self.prefs.installing {
                    cancel.store(true, Ordering::Release);
                }
                return Ok("Cancelling model operation".into());
            }
            Command::Download | Command::ModelFolder | Command::SelectModel => {
                if !next.voice_enabled {
                    return Err(invalid("Enable voice in Privacy first"));
                }
                if self.preview || self.prefs.installing.is_some() {
                    return Err(invalid("Not available in preview or during installation"));
                }
                let select = matches!(action, Command::SelectModel);
                if !select && confirmed != Some(std::mem::discriminant(action)) {
                    self.prefs.confirm = Some(std::mem::discriminant(action));
                    return Ok("Repeat this action to confirm verified installation".into());
                }
                let source = if matches!(action, Command::ModelFolder) {
                    let path = std::path::PathBuf::from(paste()?.trim());
                    if !path.is_absolute() {
                        return Err(invalid("Copy the absolute path of the model directory"));
                    }
                    Some(path)
                } else {
                    None
                };
                let model_language = next
                    .languages
                    .first()
                    .cloned()
                    .ok_or_else(|| invalid("Select a language"))?;
                let cancel = Arc::new(AtomicBool::new(false));
                self.prefs.installing = Some(cancel.clone());
                let progress = Arc::new(std::sync::atomic::AtomicU8::new(0));
                let meter = progress.clone();
                let token = cancel.clone();
                if !select {
                    cx.spawn(async move |this, cx| loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(200))
                            .await;
                        if this
                            .update(cx, |s, cx| {
                                if token.load(Ordering::Acquire)
                                    || !s
                                        .prefs
                                        .installing
                                        .as_ref()
                                        .is_some_and(|t| Arc::ptr_eq(t, &token))
                                {
                                    return false;
                                }
                                s.status = format!(
                                    "Installing model · {}%",
                                    meter.load(Ordering::Relaxed)
                                );
                                cx.notify();
                                true
                            })
                            .ok()
                            != Some(true)
                        {
                            break;
                        }
                    })
                    .detach();
                }

                cx.spawn(async move |this, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            if cancel.load(Ordering::Acquire) {
                                Err("Model operation cancelled".into())
                            } else if select {
                                crate::voice::cli(&[
                                    "select".into(),
                                    crate::model::ID.into(),
                                    model_language,
                                ])
                            } else {
                                crate::model::install_with_progress(
                                    source.as_deref(),
                                    &cancel,
                                    |v| progress.store(v, Ordering::Relaxed),
                                )
                                .map(|_| "Verified. Select the model to use it.".to_owned())
                            }
                        })
                        .await;
                    let _ = this.update(cx, |s, cx| {
                        s.prefs.installing = None;
                        s.status = result.unwrap_or_else(|err| format!("Model: {err}"));
                        cx.notify();
                    });
                })
                .detach();
                return Ok("Verifying model…".into());
            }
            Command::Manual(name) => {
                if !self.session.allows_manual_profile() {
                    return Err(invalid("Select a non-sensitive text field first"));
                }
                self.session
                    .select_profile((!name.is_empty()).then_some(name.as_str()));
                self.keyboard.function_keys = self.session.profile().functions.clone();
                self.sync_layout();
                self.settings = false;
                return Ok(format!(
                    "Profile: {}",
                    if name.is_empty() { "Automatic" } else { name }
                ));
            }
            Command::Theme(value) => next.theme.dark = *value,
            Command::Accent(value) => next.theme.accent = (*value).into(),
            Command::Space(value) => next.set_space_gesture(value)?,
            Command::Family(value) => next.theme.font = (*value).into(),
            Command::Trail(value) => next.theme.trail = (*value).into(),
            Command::Feedback => next.theme.feedback = !next.theme.feedback,
            Command::Animation => {
                next.theme.animation = if next.theme.animation >= 100 {
                    0
                } else {
                    (next.theme.animation + 25).min(100)
                }
            }
            Command::Opacity => {
                next.theme.opacity = if next.theme.opacity <= 60 {
                    100
                } else {
                    (next.theme.opacity - 10).max(60)
                }
            }
            Command::Font => {
                next.theme.font_size = if next.theme.font_size >= 28 {
                    14
                } else {
                    next.theme.font_size + 2
                }
            }
            Command::Radius => {
                next.theme.radius = if next.theme.radius >= 20 {
                    0
                } else {
                    next.theme.radius + 4
                }
            }
            Command::AddWord => next.add_word(&paste()?)?,
            Command::DropWord(i) => {
                if *i >= next.dictionary.len() {
                    return Err(invalid("Word unavailable"));
                }
                next.dictionary.remove(*i);
            }
            Command::Choose(name) => {
                self.prefs.layout = name.clone();
                self.prefs.index = 0;
                self.prefs.sample.clear();
                return Ok(String::new());
            }
            Command::UseLayout(name) => {
                if name != "default"
                    && crate::layouts::Layout::parse(name).is_none()
                    && !next.layouts.contains_key(name)
                {
                    return Err(invalid("Add a key before activating this layout"));
                }
                self.prefs.remember(&self.config);
                next.profiles
                    .entry(self.prefs.profile_id().to_owned())
                    .or_default()
                    .layout = name.clone();
            }
            Command::Pick(i) => {
                self.prefs.index = *i;
                return Ok(String::new());
            }
            Command::Edit(change) => {
                let text = match change {
                    Change::Append | Change::Tap | Change::Hold | Change::Flick => Some(paste()?),
                    _ => None,
                };
                self.prefs.edit_key(&mut next, *change, text.as_deref())?;
                std::mem::swap(&mut self.prefs.index, &mut index);
            }
            Command::Example(action) => {
                let value = next
                    .preview_key(self.prefs.name(), self.prefs.index, action)
                    .ok_or_else(|| invalid("No output assigned"))?;
                if self.prefs.sample.len() + value.len() > 160 {
                    self.prefs.sample.clear();
                }
                self.prefs.sample.push_str(value);
                return Ok(String::new());
            }
            Command::Clear => {
                self.prefs.sample.clear();
                return Ok(String::new());
            }
            Command::Include => {
                self.prefs.include_dictionary = !self.prefs.include_dictionary;
                return Ok(String::new());
            }
            Command::Export | Command::Import | Command::Install => {
                if self.preview {
                    return Err(invalid("File operations disabled in preview"));
                }
                let path = Settings::backup_path()?;
                if confirmed != Some(std::mem::discriminant(action)) {
                    self.prefs.confirm = Some(std::mem::discriminant(action));
                    return Ok("Select the same file action again to confirm".into());
                }
                if matches!(action, Command::Export) {
                    self.config
                        .export_file(&path, self.prefs.include_dictionary)?;
                    return Ok("Backup saved".into());
                }
                if matches!(action, Command::Import) {
                    next.import_file(&path, self.prefs.include_dictionary)?;
                } else {
                    next.install_extension(&paste()?)?;
                }
                index = 0;
            }
        }
        if !self.preview {
            next.save()?;
        }
        if self.session.allows_manual_profile()
            && flush_language(&self.config, &next, self.session.language())
        {
            let edit = self.session.commit();
            self.edit(edit).map_err(io::Error::other)?;
        }
        self.config = next;
        self.prefs.index = index;
        self.apply();
        if let Some(code) = language.filter(|_| self.session.allows_manual_profile()) {
            let e = self.session.set_language(&code).map_err(io::Error::other)?;
            self.edit(e).map_err(io::Error::other)?;
        }
        Ok(if self.preview {
            "Preview only"
        } else {
            "Saved"
        }
        .into())
    }

    pub(super) fn preferences(
        &mut self,
        dark: bool,
        accent: u32,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = &self.config;
        let p = &self.prefs;
        let mut count = 4000;
        let mut button = |label: String, selected: bool, command: Command| {
            count += 1;
            keycap(count, label, selected, dark, accent)
                .h(px(44.))
                .px_3()
                .flex_shrink_0()
                .overflow_hidden()
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.status = s
                        .preference_action(&command, cx)
                        .unwrap_or_else(|e| e.to_string());
                    cx.notify();
                }))
        };
        let row = || {
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .flex_shrink_0()
                .items_center()
        };
        let mut tabs = row();
        if width < 880. {
            let (prev, next) = tab_neighbors(p.tab);
            tabs = tabs
                .justify_between()
                .child(button("‹".into(), false, Command::Tab(prev)).w(px(44.)))
                .child(format!("{} / {} · {}", p.tab + 1, TABS.len(), TABS[p.tab]))
                .child(button("›".into(), false, Command::Tab(next)).w(px(44.)));
        } else {
            for (i, label) in TABS.iter().enumerate() {
                tabs = tabs.child(button((*label).into(), p.tab == i, Command::Tab(i)));
            }
        }
        let mut panel = div()
            .id(("pref-page", p.tab))
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .pt_2();
        match p.tab {
            0 | 5 => {
                let mut toggles = row();
                for (i, (label, on)) in [
                    ("Function row", c.show_functions),
                    ("Suggestions", c.show_suggestions),
                    (
                        if width < 500. {
                            "Hide with hardware keys"
                        } else {
                            "Hide when physical keyboard attached"
                        },
                        c.hide_when_attached,
                    ),
                    ("Pin keyboard", c.pinned),
                    ("Voice", c.voice_enabled),
                    ("Voice shortcuts", c.shortcuts_enabled),
                    ("Clipboard history", c.clipboard_enabled),
                ]
                .into_iter()
                .enumerate()
                {
                    if (p.tab == 0) == (i < 4) {
                        toggles = toggles.child(button(
                            format!("{}   {label}", if on { "✓ ON" } else { "○ OFF" }),
                            on,
                            Command::Toggle(i),
                        ));
                    }
                }
                if p.tab == 5 {
                    toggles = toggles.child(button(
                        format!(
                            "{}   Voice shortcut consent",
                            if c.shortcut_consent {
                                "✓ ON"
                            } else {
                                "○ OFF"
                            }
                        ),
                        c.shortcut_consent,
                        Command::Toggle(8),
                    ));
                }
                panel = panel.child(toggles);
                if p.tab == 0 && !self.preview {
                    panel = panel.child(
                        row()
                            .child(button("KDE status".into(), false, Command::KdeStatus))
                            .child(button(
                                "Activate in KDE".into(),
                                false,
                                Command::KdeActivate,
                            ))
                            .child(button("Restore KDE".into(), false, Command::KdeRestore)),
                    );
                }
                if p.tab == 0 {
                    if self.session.allows_manual_profile() {
                        let mut profiles = row().child(button(
                            "Automatic".into(),
                            false,
                            Command::Manual(String::new()),
                        ));
                        for name in c.profiles.keys() {
                            profiles = profiles.child(button(
                                name.clone(),
                                false,
                                Command::Manual(name.clone()),
                            ));
                        }
                        panel = panel.child("Switch current profile").child(profiles);
                    } else {
                        panel = panel
                            .child("Profile switching requires an active, non-sensitive field.");
                    }
                } else {
                    panel = panel.child(format!(
                        "History expiry: {} seconds. Voice requires a configured model.",
                        c.clipboard_ttl_seconds
                    ));
                }
            }
            1 => {
                let mut active = row();
                for locale in crate::locale::catalogue() {
                    let name = locale.id;
                    let enabled = c.languages.iter().any(|l| l == name);
                    let label = locale_label(name);
                    active = active.child(button(
                        format!(
                            "{} {label} · {name}{}",
                            if enabled { "✓" } else { "+" },
                            if locale.rtl { " RTL" } else { "" }
                        ),
                        enabled,
                        Command::ToggleLanguage(name.into()),
                    ));
                }
                let current = c
                    .gestures
                    .get("space")
                    .map(String::as_str)
                    .unwrap_or("cursor");
                let mut gestures = row();
                for (name, mode) in [
                    ("Cursor", "cursor"),
                    ("Language", "language"),
                    ("Off", "disabled"),
                ] {
                    gestures =
                        gestures.child(button(name.into(), current == mode, Command::Space(mode)));
                }
                panel = panel.child("Spacebar swipe").child(gestures);
                let mut choices = row();
                for id in &c.languages {
                    if crate::locale::lookup(id).is_some() {
                        choices = choices.child(button(
                            id.to_uppercase(),
                            c.languages.first() == Some(id),
                            Command::Language(id.clone()),
                        ));
                    }
                }
                let selected = &c.profile("", "", Some(p.profile_id())).layout;
                let mut layouts = row().child(button(
                    "Standard".into(),
                    selected == "default",
                    Command::UseLayout("default".into()),
                ));
                for name in [
                    "dubeolsik",
                    "dubeolsik-mobile",
                    "openmoa",
                    "cheonjiin",
                    "cheonjiin-plus",
                    "cheonjiin-bottom",
                    "cheonjiin-side",
                    "cheonjiin-flick",
                    "naratgul",
                    "naratgul-plus",
                    "naratgul-flick",
                    "sky2",
                    "vega",
                    "danmoeum",
                    "motorola",
                    "3-90",
                    "3-91",
                    "3-2011",
                    "3-2012",
                    "qwerty",
                    "dvorak",
                    "colemak",
                    "workman",
                ] {
                    layouts = layouts.child(button(
                        name.into(),
                        selected == name,
                        Command::UseLayout(name.into()),
                    ));
                }
                for name in c.layouts.keys().filter(|n| n.as_str() != "default") {
                    layouts = layouts.child(button(
                        name.clone(),
                        selected == name,
                        Command::UseLayout(name.clone()),
                    ));
                }
                panel = panel
                    .child(format!(
                        "Pair: {} · Tap to move first",
                        c.languages
                            .iter()
                            .take(2)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(" ↔ ")
                    ))
                    .child(choices)
                    .child(format!("Layout for {}", p.profile_id()))
                    .child(layouts)
                    .child("Enable languages")
                    .child(active);
            }
            2 => {
                let mut choose = row();
                for name in std::iter::once("custom").chain(
                    c.layouts
                        .keys()
                        .map(String::as_str)
                        .filter(|n| *n != "custom"),
                ) {
                    choose = choose.child(button(
                        name.into(),
                        p.name() == name,
                        Command::Choose(name.into()),
                    ));
                }
                panel = panel
                    .child(choose)
                    .child("Copy text, then add a key. Choose the layout under Input to use it.");
                let mut grid = row();
                if let Some(keys) = c.layouts.get(p.name()) {
                    for (i, k) in keys.iter().enumerate() {
                        grid = grid.child(
                            button(k.tap.clone(), i == p.index, Command::Pick(i))
                                .w(px(f32::from(k.width).max(44.)))
                                .h(px(f32::from(k.height).max(44.)))
                                .mr(px(f32::from(k.gap))),
                        );
                    }
                }
                panel = panel.child(grid);
                let mut controls = row().child(button(
                    "+ Paste key".into(),
                    false,
                    Command::Edit(Change::Append),
                ));
                if let Some(k) = c.layouts.get(p.name()).and_then(|keys| keys.get(p.index)) {
                    for (label, change) in [
                        ("←", Change::MoveLeft),
                        ("→", Change::MoveRight),
                        ("Remove", Change::Remove),
                        ("Paste tap", Change::Tap),
                        ("Paste hold", Change::Hold),
                        ("Paste flick", Change::Flick),
                    ] {
                        controls =
                            controls.child(button(label.into(), false, Command::Edit(change)));
                    }
                    for (label, change) in [
                        (format!("Width {}", k.width), Change::Width),
                        (format!("Height {}", k.height), Change::Height),
                        (format!("Gap {}", k.gap), Change::Gap),
                        (format!("Row {}", k.row + 1), Change::Row),
                        (format!("Layer {}", k.layer), Change::Layer),
                    ] {
                        controls = controls.child(button(label, false, Command::Edit(change)));
                    }
                }
                panel = panel
                    .child(controls)
                    .child(
                        row()
                            .child(button("Try tap".into(), false, Command::Example("tap")))
                            .child(button("Try hold".into(), false, Command::Example("hold")))
                            .child(button("Try flick".into(), false, Command::Example("flick")))
                            .child(button("Clear".into(), false, Command::Clear)),
                    )
                    .child(format!("Preview: {}", p.sample));
            }
            3 => {
                if !self.preview {
                    panel = panel.child(format!(
                        "Local dictionary · {} · TXT / TSV / DIC",
                        c.languages.first().map_or("—", String::as_str)
                    ));
                    if p.dict_busy {
                        panel = panel.child("Working locally…");
                    } else if let Some(request) = &p.pending_dict {
                        panel = panel
                            .child(format!(
                                "{:?} · {} · {}",
                                request.op,
                                request.locale,
                                request
                                    .source
                                    .as_ref()
                                    .map(|path| path.display().to_string())
                                    .unwrap_or_else(|| "Remove local entries".into())
                            ))
                            .child(
                                row()
                                    .child(button("Cancel".into(), false, Command::CancelDict))
                                    .child(button(
                                        format!("Confirm {:?}", request.op),
                                        false,
                                        Command::CommitDict,
                                    )),
                            );
                    } else {
                        let mut actions =
                            row().child(button("Status".into(), false, Command::ListDict));
                        for op in [
                            DictOp::Create,
                            DictOp::Merge,
                            DictOp::Replace,
                            DictOp::Delete,
                        ] {
                            actions = actions.child(button(
                                format!("{op:?}"),
                                false,
                                Command::PrepareDict(op),
                            ));
                        }
                        panel = panel.child(actions);
                    }
                    if !p.dict_status.is_empty() {
                        panel = panel.child(p.dict_status.clone());
                    }
                }
                panel = panel.child(
                    row()
                        .child(button("Add copied word".into(), false, Command::AddWord))
                        .child(format!("{} personal words", c.dictionary.len())),
                );
                let mut words = row();
                for (i, word) in c.dictionary.iter().enumerate().rev().take(100) {
                    words = words.child(button(format!("{word}  ×"), false, Command::DropWord(i)));
                }
                panel = panel.child(words);
            }
            4 => {
                let mut modes = row();
                for (name, mode) in [
                    ("System", None),
                    ("Light", Some(false)),
                    ("Dark", Some(true)),
                ] {
                    modes = modes.child(button(
                        name.into(),
                        c.theme.dark == mode,
                        Command::Theme(mode),
                    ));
                }
                let mut fonts = row();
                for family in ["Inter", "Noto Sans", "DejaVu Sans Mono"] {
                    fonts = fonts.child(button(
                        family.into(),
                        c.theme.font == family,
                        Command::Family(family),
                    ));
                }
                let mut trails = row();
                let mut colors = row();
                for (label, value) in [
                    ("Violet", "#5645d4"),
                    ("Blue", "#0075de"),
                    ("Berry", "#a02e6d"),
                    ("Teal", "#196d65"),
                ] {
                    trails = trails.child(button(
                        label.into(),
                        c.theme.trail == value,
                        Command::Trail(value),
                    ));
                    colors = colors.child(button(
                        label.into(),
                        c.theme.accent == value,
                        Command::Accent(value),
                    ));
                }
                panel = panel
                    .child("Appearance")
                    .child(modes)
                    .child("Accent")
                    .child(colors)
                    .child("Swipe trail")
                    .child(trails)
                    .child("Font")
                    .child(fonts)
                    .child(
                        row()
                            .child(button(
                                format!("Opacity {}%", c.theme.opacity),
                                false,
                                Command::Opacity,
                            ))
                            .child(button(
                                format!("Motion {}%", c.theme.animation),
                                false,
                                Command::Animation,
                            ))
                            .child(button(
                                format!(
                                    "Visual feedback: {}",
                                    if c.theme.feedback { "On" } else { "Off" }
                                ),
                                c.theme.feedback,
                                Command::Feedback,
                            )),
                    )
                    .child(
                        row()
                            .child(button(
                                format!("Text {} px", c.theme.font_size),
                                false,
                                Command::Font,
                            ))
                            .child(button(
                                format!("Radius {} px", c.theme.radius),
                                false,
                                Command::Radius,
                            ))
                            .child(button(
                                format!("High contrast: {}", c.theme.contrast),
                                c.theme.contrast,
                                Command::Toggle(7),
                            )),
                    );
            }
            7 => {
                panel =
                    panel.child("Cohere Transcribe 2 Nano · installation never starts recording");
                if !c.voice_enabled {
                    panel = panel
                        .child("Voice is off. Enable it in Privacy before setting up a model.")
                        .child(button("Open Privacy".into(), false, Command::Tab(5)));
                } else if p.installing.is_some() {
                    panel =
                        panel.child(button("Cancel install".into(), false, Command::StopInstall));
                } else {
                    panel = panel
                        .child("To import, copy the absolute path to the offline model folder.")
                        .child(
                            row()
                                .child(button(
                                    "Download and verify".into(),
                                    false,
                                    Command::Download,
                                ))
                                .child(button("Import folder".into(), false, Command::ModelFolder))
                                .child(button(
                                    "Select verified Nano".into(),
                                    false,
                                    Command::SelectModel,
                                )),
                        );
                }
            }
            8 => {
                let mut ids = row().child(button(
                    "Add copied app ID".into(),
                    false,
                    Command::NewProfile,
                ));
                for name in std::iter::once("default").chain(
                    c.profiles
                        .keys()
                        .map(String::as_str)
                        .filter(|n| *n != "default"),
                ) {
                    ids = ids.child(button(
                        name.into(),
                        p.profile_id() == name,
                        Command::EditProfile(name.into()),
                    ));
                }
                let profile = c.profile("", "", Some(p.profile_id()));
                let mut grants = row();
                for (idx, (label, on)) in [
                    ("Cloud master", profile.cloud),
                    ("Voice", profile.cloud_voice),
                    ("Correction", profile.cloud_correction),
                    ("Prediction", profile.cloud_prediction),
                ]
                .into_iter()
                .enumerate()
                {
                    grants = grants.child(button(
                        format!("{label}: {}", if on { "ON" } else { "OFF" }),
                        on,
                        Command::Grant(idx),
                    ));
                }
                let mut scopes = row();
                for scope in [
                    ContextScope::None,
                    ContextScope::Selection,
                    ContextScope::Nearby,
                    ContextScope::Full,
                ] {
                    scopes = scopes.child(button(
                        format!("{scope:?}"),
                        profile.context == scope,
                        Command::SetScope(scope),
                    ));
                }
                panel = panel
                    .child(ids)
                    .child(format!("Function row: {}", profile.functions.join(", ")))
                    .child(button(
                        "Paste keys: Ctrl, Alt, Tab".into(),
                        false,
                        Command::Functions,
                    ))
                    .child("External processing permissions · master and feature must both be ON")
                    .child(grants)
                    .child("Context limit · Full includes all available field text")
                    .child(scopes);
                if p.profile_id() != "default" && !self.preview {
                    use crate::voice::{Feature, Provider};
                    panel = panel
                        .child("Copy endpoint and model, separated by a space. Never paste a key.");
                    for f in [Feature::Voice, Feature::Prediction, Feature::Correction] {
                        panel = panel.child(
                            row()
                                .child(format!("{f:?}"))
                                .child(button(
                                    "Set local".into(),
                                    false,
                                    Command::Provider(f, Some(Provider::Local)),
                                ))
                                .child(button(
                                    "Set BYOK".into(),
                                    false,
                                    Command::Provider(f, Some(Provider::Byok)),
                                ))
                                .child(button("Remove".into(), false, Command::Provider(f, None))),
                        );
                    }
                }
                if p.undo.is_some() {
                    panel = panel.child(button(
                        "Undo last profile edit".into(),
                        false,
                        Command::UndoProfile,
                    ));
                }
            }
            _ => {
                panel = panel
                    .child("No API keys, recent emoji or external permissions are exported.")
                    .child("Export replaces the backup. Restore replaces current settings.")
                    .child(
                        Settings::backup_path()
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|e| e.to_string()),
                    )
                    .child(
                        row()
                            .child(button(
                                format!(
                                    "Personal dictionary: {}",
                                    if p.include_dictionary { "ON" } else { "OFF" }
                                ),
                                p.include_dictionary,
                                Command::Include,
                            ))
                            .child(button("Export".into(), false, Command::Export))
                            .child(button("Restore".into(), false, Command::Import)),
                    )
                    .child(row().child(button(
                        "Install copied JSON extension".into(),
                        false,
                        Command::Install,
                    )));
            }
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(tabs)
            .child(panel)
    }
}
#[cfg(test)]
mod tests {
    use super::{Change, Prefs, Settings};
    #[test]
    fn voice_off_cancels_install() {
        let token = super::Arc::new(super::AtomicBool::new(false));
        let mut p = Prefs {
            installing: Some(token.clone()),
            ..Default::default()
        };
        p.sync_voice(true);
        assert!(!token.load(super::Ordering::Acquire));
        p.sync_voice(false);
        assert!(token.load(super::Ordering::Acquire));
    }
    #[test]
    fn locale_labels_are_readable() {
        for l in crate::locale::catalogue() {
            assert_ne!(super::locale_label(l.id), l.id);
        }
    }
    #[test]
    fn preserve_pending_when_primary_changes() {
        let mut s = Settings::default();
        let old = s.clone();
        s.primary_language("en").unwrap();
        assert!(super::flush_language(&old, &s, "ko"));
        assert!(!super::flush_language(&old, &old, "en"));
        assert!(!super::flush_language(&old, &s, "en"));
    }
    #[test]
    fn dictionary_request_scope() {
        use super::{DictOp, DictRequest};
        let path = Some(std::path::PathBuf::from("/tmp/mock.txt"));
        assert!(DictRequest::new("ar", DictOp::Create, None, path.clone()).is_ok());
        assert!(DictRequest::new("ar", DictOp::Create, Some("stored"), path.clone()).is_err());
        assert!(DictRequest::new("ar", DictOp::Replace, None, path.clone()).is_err());
        assert!(DictRequest::new("ar", DictOp::Merge, Some("stored"), None).is_err());
        assert!(DictRequest::new("ar", DictOp::Delete, None, None).is_err());
        assert!(DictRequest::new("ar", DictOp::Delete, Some("stored"), None).is_ok());
        assert!(DictRequest::new("??", DictOp::Create, None, path).is_err());
    }
    #[test]
    fn compact_tabs_wrap() {
        assert_eq!(super::tab_neighbors(0), (8, 1));
        assert_eq!(super::tab_neighbors(8), (7, 0));
    }
    #[test]
    fn editor_enforces_selection() {
        let mut c = Settings::default();
        let mut prefs = Prefs::default();
        assert!(prefs.edit_key(&mut c, Change::MoveRight, None).is_err());
        prefs.edit_key(&mut c, Change::Append, Some("a")).unwrap();
        prefs.edit_key(&mut c, Change::Append, Some("z")).unwrap();
        prefs.edit_key(&mut c, Change::MoveLeft, None).unwrap();
        assert_eq!(c.preview_key("custom", 0, "tap"), Some("z"));
        prefs.edit_key(&mut c, Change::Remove, None).unwrap();
        assert_eq!(c.preview_key("custom", 0, "tap"), Some("a"));
    }
    #[test]
    fn profile_restore_and_voice_navigation() {
        let mut prefs = Prefs::default();
        let mut s = Settings::default();
        prefs.open_voice();
        assert_eq!(prefs.tab, 7);
        prefs.profile = "terminal".into();
        prefs.remember(&s);
        s.profiles.remove("terminal");
        prefs.undo_profile(&mut s).unwrap();
        assert!(s.profiles["terminal"].coding);
    }
    #[test]
    fn explicit_helper_and_provider_only() {
        assert_eq!(
            super::helper_args("activate").unwrap(),
            ["activate", "--confirm"]
        );
        assert!(super::helper_args("remove").is_err());
        assert!(super::provider_parts("endpoint secret model").is_err());
        assert_eq!(
            super::provider_parts("http://localhost/v1/chat/completions coder")
                .unwrap()
                .1,
            "coder"
        );
    }
}
