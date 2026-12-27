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
    deferred: std::collections::VecDeque<(String, bool)>,
    #[cfg(feature = "gui")]
    kwin: Option<kwin::Adapter>,
    unidentified: bool,
    non_korean: String,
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
    korean: bool,
    composer: LayoutComposer,
    layout: Layout,
    typing: dispatch::Typing,
    started: std::time::Instant,
    language: LanguageEngine,
    writer: Option<personal::Writer>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new(Settings::default())
    }
}

impl Session {
    pub fn new(settings: Settings) -> Self {
        Self {
            korean: settings.languages.first().is_some_and(|v| v == "ko"),
            monitor: None,
            power: power::Power::default(),
            correction_key: None,
            deferred: Default::default(),
            #[cfg(feature = "gui")]
            kwin: None,
            unidentified: false,
            non_korean: settings
                .languages
                .iter()
                .find(|v| v.as_str() != "ko")
                .cloned()
                .unwrap_or_else(|| "en".into()),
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
            language: LanguageEngine::default(),
            writer: None,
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
                self.korean = false;
            }
        }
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
        self.target = None;
        self.unidentified = false;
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
    pub fn allows_cloud(&self) -> bool {
        !self.restricted() && self.profile.cloud
    }
    pub fn allows_macros(&self) -> bool {
        !self.restricted()
    }
    pub fn allows_clipboard(&self) -> bool {
        !self.restricted() && self.settings.clipboard_enabled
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
        self.korean
    }
    pub fn replace_settings(&mut self, settings: Settings) {
        if self.settings.languages.first() != settings.languages.first() {
            self.korean = settings.languages.first().is_some_and(|v| v == "ko");
            self.non_korean = settings
                .languages
                .iter()
                .find(|v| v.as_str() != "ko")
                .cloned()
                .unwrap_or_else(|| "en".into());
            self.previous_language.clear();
        }
        self.settings = settings;
        self.select_profile(None);
        self.set_attached(self.attached);
        if self.settings.pinned {
            self.show();
        }
    }

    pub fn set_korean(&mut self, value: bool) -> Edit {
        if self.korean == value {
            return Edit::default();
        }
        self.korean = value;
        self.refresh_correction();
        self.commit()
    }

    pub fn push(&mut self, c: char) -> Edit {
        if !self.active() || c.is_control() {
            return Edit::default();
        }
        if self.korean && self.layout.accepts(c) {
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
            commit: std::mem::replace(&mut self.composer, LayoutComposer::new(self.layout)).text(),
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
