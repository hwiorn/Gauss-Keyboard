//! Target-scoped input policy. An Edit is valid only for the focused field.
use crate::{
    language::LanguageEngine,
    layouts::{Layout, LayoutComposer},
    settings::{Profile, Settings},
};

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Edit {
    pub preedit: String,
    pub commit: String,
    pub backspace: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    focus: u64,
    revision: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Correction {
    Apply,
    Suggest,
    Discard,
}

pub struct Session {
    settings: Settings,
    monitor: Option<system::Monitor>,
    power: power::Power,
    correction_key: Option<(String, String)>,
    correction_failed: bool,
    deferred: std::collections::VecDeque<(String, bool)>,
    #[cfg(feature = "gui")]
    kwin: Option<kwin::Adapter>,
    unidentified: bool,
    xim: bool,
    headless: bool,
    locale: String,
    conversion: Option<crate::conversion::Composer>,
    previous_language: String,
    profile: Profile,
    stamp: Stamp,
    target: Option<u64>,
    app: String,
    category: String,
    sensitive: bool,
    locked: bool,
    visible: bool,
    attached: bool,

    composer: LayoutComposer,
    layout: Layout,
    typing: dispatch::Typing,
    started: std::time::Instant,
    language: LanguageEngine,
    dictionary_epoch: u64,
    learned: std::collections::HashMap<String, LanguageEngine>,
    personal_path: Option<std::path::PathBuf>,
    writer: Option<personal::Writer>,
    shortcut_gate: shortcut::Gate,
}

impl Default for Session {
    fn default() -> Self {
        Self::new(Settings::default())
    }
}

impl Session {
    pub fn new(settings: Settings) -> Self {
        let code = settings
            .languages
            .first()
            .map(String::as_str)
            .filter(|id| crate::locale::lookup(id).is_some())
            .unwrap_or("en");
        let language = LanguageEngine::for_locale(code).unwrap_or_else(|e| {
            eprintln!("Cannot load {code} dictionary: {e}");
            LanguageEngine::empty()
        });
        Self {
            locale: code.into(),
            conversion: crate::conversion::Composer::new(code),
            monitor: None,
            power: power::Power::default(),
            correction_key: None,
            correction_failed: false,
            deferred: Default::default(),
            #[cfg(feature = "gui")]
            kwin: None,
            unidentified: false,
            xim: false,
            headless: false,
            previous_language: String::new(),
            settings,
            profile: Profile::default(),
            stamp: Stamp {
                focus: 0,
                revision: 0,
            },
            target: None,
            app: String::new(),
            category: String::new(),
            sensitive: false,
            locked: false,
            visible: false,
            attached: false,
            composer: LayoutComposer::new(Layout::Dubeolsik),
            layout: Layout::Dubeolsik,
            typing: dispatch::Typing::default(),
            started: std::time::Instant::now(),
            language,
            dictionary_epoch: 0,
            learned: Default::default(),
            personal_path: None,
            writer: None,
            shortcut_gate: shortcut::Gate::default(),
        }
    }

    /// Call once per activation, even when the application reuses a field id.
    pub fn focus(&mut self, target: u64, app: &str, category: &str, sensitive: bool) {
        self.blur();
        self.target = Some(target);
        self.sensitive = sensitive;
        if !self.restricted() {
            self.app = app.into();
            self.category = category.into();
            self.select_profile(None);
            if self.profile.coding {
                self.set_korean(false);
            }
        }
    }

    pub fn allows_static_conversion(&self) -> bool {
        self.conversion.is_some()
            && self.active()
            && (!self.locked()
                || (self.headless && self.monitor.as_ref().is_some_and(system::Monitor::headless)))
            && (!self.sensitive || self.xim)
    }

    pub fn allows_manual_profile(&self) -> bool {
        self.active() && !self.sensitive && !self.locked()
    }

    pub fn select_profile(&mut self, manual: Option<&str>) {
        if self.allows_manual_profile() {
            self.deferred.clear();
            self.profile = self.settings.profile(&self.app, &self.category, manual);
            if self.unidentified {
                self.profile.dictionary.clear();
                self.profile.reset_access();
            }
            let layout = Layout::parse(&self.profile.layout).unwrap_or(Layout::Dubeolsik);
            if self.layout != layout {
                self.layout = layout;
                self.composer = LayoutComposer::new(layout);
            }
            self.typing = dispatch::Typing::default();
            self.stamp.focus += 1;
            self.refresh_correction();
        }
    }

    pub fn blur(&mut self) {
        self.deferred.clear();
        if let Some(ime) = &mut self.conversion {
            ime.reset();
        }
        self.target = None;
        self.unidentified = false;
        self.xim = false;
        self.headless = false;
        self.sensitive = false;
        self.layout = Layout::Dubeolsik;
        self.composer = LayoutComposer::new(self.layout);
        self.typing = dispatch::Typing::default();
        self.stamp.focus += 1;
        self.stamp.revision = 0;
        self.app.clear();
        self.category.clear();
        self.profile = Profile::default();
        self.refresh_correction();
    }

    pub fn set_locked(&mut self, value: bool) {
        if self.locked != value {
            self.blur();
            self.visible = false;
            self.locked = value;
        }
    }

    pub fn active(&self) -> bool {
        self.target.is_some()
    }
    pub fn restricted(&self) -> bool {
        !self.active() || self.locked() || self.sensitive || self.unidentified
    }
    pub fn profile(&self) -> &Profile {
        &self.profile
    }
    pub fn allows_voice(&self) -> bool {
        !self.restricted() && self.settings.voice_enabled
    }
    pub fn shortcut_access(&self, field: Option<(u64, u64)>) -> shortcut::Access {
        shortcut::Access {
            consent: self.settings.shortcut_consent,
            voice: self.settings.voice_enabled,
            hotkeys: self.settings.shortcuts_enabled,
            locked: self.locked(),
            private: self.restricted(),
            field,
        }
    }
    pub fn handle_shortcut(
        &mut self,
        id: &str,
        down: bool,
        t: u64,
        field: Option<(u64, u64)>,
    ) -> Option<shortcut::Action> {
        let access = self.shortcut_access(field);
        self.shortcut_gate.event(access, id, down, t)
    }
    pub fn check_shortcut(&mut self, field: Option<(u64, u64)>) -> Option<shortcut::Action> {
        let access = self.shortcut_access(field);
        self.shortcut_gate.check(access)
    }
    pub fn grant_shortcut_consent(&mut self) {
        self.settings.shortcut_consent = true;
    }
    pub fn revoke_shortcut_consent(&mut self) {
        self.settings.shortcut_consent = false;
    }
    pub fn set_shortcuts_enabled(&mut self, enabled: bool) {
        self.settings.shortcuts_enabled = enabled;
    }
    pub fn set_voice_enabled(&mut self, enabled: bool) {
        self.settings.voice_enabled = enabled;
    }
    pub fn allows_cloud(&self) -> bool {
        !self.restricted() && self.profile.cloud
    }
    pub fn allows_macros(&self) -> bool {
        !self.restricted()
    }
    pub fn allows_clipboard(&self) -> bool {
        !self.restricted() && self.settings.clipboard_enabled
    }
    pub fn allows_lm_hit_expansion(&self) -> bool {
        !self.restricted()
            && !self.profile.coding
            && self.profile.autocorrect
            && !matches!(
                self.category.as_str(),
                "url" | "uri" | "email" | "terminal" | "shell" | "code"
            )
    }
    /// Return smoothed next-character priors P(c | prefix) for dynamic invisible
    /// hit-target expansion, or None when LM warping is suppressed by policy.
    pub fn next_char_priors(&self, prefix: &str, candidates: &[char]) -> Option<Vec<(char, f32)>> {
        if !self.allows_lm_hit_expansion() || candidates.is_empty() {
            return None;
        }
        if self.is_korean() {
            let preedit = self.composer.text().chars().last();
            let raw: Vec<(char, f32)> = candidates
                .iter()
                .map(|&c| (c, crate::hangul::jamo_transition_prior(preedit, c)))
                .collect();
            let sum: f32 = raw.iter().map(|&(_, p)| p).sum::<f32>().max(1e-6);
            return Some(raw.into_iter().map(|(c, p)| (c, p / sum)).collect());
        }
        Some(self.language.next_char_probs(prefix, candidates))
    }
    pub fn visible(&self) -> bool {
        self.active() && self.visible
    }
    pub fn show(&mut self) {
        self.visible = true;
    }
    pub fn hide(&mut self) {
        self.visible = false;
    }
    pub fn pin(&mut self, pinned: bool) {
        self.settings.pinned = pinned;
        if pinned {
            self.show();
        }
    }
    pub fn set_attached(&mut self, value: bool) {
        self.attached = value;
        if value && self.settings.hide_when_attached && !self.settings.pinned {
            self.hide();
        }
    }
    pub fn touch(&mut self) {
        if self.settings.pinned || !self.attached || !self.settings.hide_when_attached {
            self.show();
        }
    }
    pub fn physical_key(&mut self) {
        self.stamp.revision += 1;
        self.composer = LayoutComposer::new(self.layout);
        self.typing = dispatch::Typing::default();
        if let Some(ime) = &mut self.conversion {
            ime.reset();
        }
        if !self.settings.pinned {
            self.hide();
        }
    }

    pub fn stamp(&self) -> Stamp {
        self.stamp
    }
    pub fn correction(&self, request: Stamp) -> Correction {
        if self.restricted()
            || request.focus != self.stamp.focus
            || self.profile.coding
            || !self.profile.autocorrect
        {
            Correction::Discard
        } else if request.revision != self.stamp.revision {
            Correction::Suggest
        } else {
            Correction::Apply
        }
    }

    pub fn suggest(&self, context: &str) -> Vec<String> {
        if self.restricted() || self.profile.coding || !self.settings.show_suggestions {
            Vec::new()
        } else {
            self.language.suggest(context)
        }
    }

    pub fn is_korean(&self) -> bool {
        self.locale == "ko"
    }
    pub fn set_layout(&mut self, name: &str) -> Result<(), String> {
        let layout = Layout::from_id(name).ok_or_else(|| "Unsupported layout".to_owned())?;
        if self.layout != layout {
            self.layout = layout;
            self.composer = LayoutComposer::new(layout);
            self.typing = dispatch::Typing::default();
            self.stamp.revision += 1;
        }
        Ok(())
    }
    pub fn replace_settings(&mut self, settings: Settings) {
        if let Err(e) = self.try_replace_settings(settings) {
            eprintln!("Rejected settings: {e}");
        }
    }
    pub fn try_replace_settings(&mut self, settings: Settings) -> Result<(), String> {
        if settings.languages.is_empty()
            || settings
                .languages
                .iter()
                .any(|v| crate::locale::lookup(v).is_none())
        {
            return Err("Unknown input language".into());
        }
        let primary = &settings.languages[0];
        if self.settings.languages.first() != Some(primary)
            || !settings.languages.contains(&self.locale)
        {
            if primary != &self.locale {
                if !self.composer.text().is_empty()
                    || self
                        .conversion
                        .as_ref()
                        .is_some_and(|ime| !ime.raw().is_empty())
                {
                    return Err("Commit the active composition before switching languages".into());
                }
                let engine = LanguageEngine::for_locale(primary).map_err(|e| e.to_string())?;
                self.activate(primary, engine);
            }
            self.previous_language.clear();
        }
        self.settings = settings;
        self.select_profile(None);
        self.set_attached(self.attached);
        if self.settings.pinned {
            self.show();
        }
        Ok(())
    }
    pub fn set_korean(&mut self, value: bool) -> Edit {
        if self.is_korean() == value {
            return Edit::default();
        }
        self.change_language(if value { "ko" } else { "en" })
            .unwrap_or_else(|e| {
                eprintln!("Language switch failed: {e}");
                Edit::default()
            })
    }

    pub fn push(&mut self, c: char) -> Edit {
        if !self.active() || c.is_control() {
            return Edit::default();
        }
        if self.allows_static_conversion() {
            if let Some(ime) = &mut self.conversion {
                self.stamp.revision += 1;
                return Edit {
                    commit: ime.push(c),
                    preedit: ime.preedit(),
                    backspace: false,
                };
            }
        }
        if self.is_korean() && self.layout.accepts(c) {
            self.stamp.revision += 1;
            self.composer
                .push_at(c, self.started.elapsed().as_millis() as u64);
            Edit {
                preedit: self.composer.text(),
                ..Edit::default()
            }
        } else {
            let mut edit = self.commit();
            edit.commit.push(c);
            edit
        }
    }

    pub fn backspace(&mut self) -> Edit {
        if !self.active() {
            return Edit::default();
        }
        self.stamp.revision += 1;
        if let Some(ime) = &mut self.conversion {
            if ime.backspace() {
                return Edit {
                    preedit: ime.preedit(),
                    ..Edit::default()
                };
            }
        }
        if self.composer.text().is_empty() {
            return Edit {
                backspace: true,
                ..Edit::default()
            };
        }
        self.composer.backspace();
        Edit {
            preedit: self.composer.text(),
            ..Edit::default()
        }
    }

    pub fn commit(&mut self) -> Edit {
        if !self.active() {
            return Edit::default();
        }
        self.stamp.revision += 1;
        Edit {
            commit: if let Some(ime) = &mut self.conversion {
                ime.commit()
            } else {
                std::mem::replace(&mut self.composer, LayoutComposer::new(self.layout)).text()
            },
            ..Edit::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_and_physical_visibility_do_not_disable_manual_open() {
        let mut s = Session::new(Settings {
            hide_when_attached: true,
            ..Settings::default()
        });
        s.focus(1, "writer", "editor", false);
        s.touch();
        assert!(s.visible());
        s.physical_key();
        assert!(!s.visible());
        s.set_attached(true);
        s.touch();
        assert!(!s.visible());
        s.show();
        assert!(s.visible());
        s.pin(true);
        s.physical_key();
        assert!(s.visible());
        s.blur();
        assert!(!s.active());
        assert_eq!(s.push('q'), Edit::default());
    }

    #[test]
    fn preedit_does_not_follow_focus() {
        let mut s = Session::default();
        s.focus(1, "chat", "chat", false);
        s.set_korean(true);
        assert_eq!(s.push('r').preedit, "ㄱ");
        assert_eq!(s.push('k').preedit, "가");
        assert_eq!(s.backspace().preedit, "ㄱ");
        s.push('k');
        assert_eq!(s.push(' ').commit, "가 ");
        assert!(s.backspace().backspace);
        s.push('s');
        s.focus(2, "chat", "chat", false);
        assert!(s.commit().commit.is_empty());
    }

    #[test]
    fn stale_corrections_never_modify_the_next_word_or_another_field() {
        let mut s = Session::default();
        s.focus(1, "writer", "chat", false);
        let request = s.stamp();
        assert_eq!(s.correction(request), Correction::Apply);
        s.push('a');
        assert_eq!(s.correction(request), Correction::Suggest);
        s.focus(2, "writer", "chat", false);
        assert_eq!(s.correction(request), Correction::Discard);
        s.focus(1, "writer", "chat", false);
        assert_eq!(s.correction(request), Correction::Discard);
    }

    #[test]
    fn code_and_private_fields_do_not_rewrite_literals() {
        let mut s = Session::default();
        s.focus(1, "konsole", "terminal", false);
        assert!(s.profile().coding);
        assert_eq!(s.push('Q').commit, "Q");
        assert_eq!(s.correction(s.stamp()), Correction::Discard);
        s.focus(2, "mail", "mail", true);
        assert!(s.restricted());
        assert!(!s.allows_cloud() && !s.allows_voice());
        assert!(s.suggest("hidden").is_empty());
        s.set_locked(true);
        s.focus(3, "login", "login", false);
        assert!(s.restricted());
        assert!(!s.allows_macros() && !s.allows_clipboard());
        assert_eq!(s.push('7').commit, "7");
        s.set_locked(false);
        assert!(!s.active());
    }
    #[test]
    fn settings_refresh_does_not_change_language_or_lose_preedit() {
        let mut s = Session::default();
        s.focus(1, "app", "chat", false);
        s.set_korean(true);
        s.push('r');
        let stamp = s.stamp();
        s.replace_settings(Settings::default());
        assert!(s.is_korean());
        assert_eq!(s.correction(stamp), Correction::Discard);
        assert_eq!(s.push('k').preedit, "가");
        assert_eq!(s.set_korean(false).commit, "가");
    }
}

#[cfg(test)]
mod flow;

mod dispatch;
mod personal;

#[cfg(test)]
mod system_tests;

mod system;

#[cfg(any(feature = "gui", test))]
mod hint;
#[cfg(feature = "gui")]
mod kwin;

mod power;
pub mod shortcut;
