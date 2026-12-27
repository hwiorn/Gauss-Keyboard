//! Capability-limited desktop metadata. Never read event nodes or enumerate windows.
use super::{Edit, Session};
use crate::backend::Backend;
use std::{
    fs,
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub(super) fn active_seat(properties: &str) -> Option<&str> {
    let field = |name: &str| properties.lines().find_map(|l| l.strip_prefix(name));
    if field("Active=")? != "yes" || field("LockedHint=")? != "no" || field("Class=")? != "user" {
        return None;
    }
    field("Seat=").filter(|s| !s.is_empty())
}

pub(super) fn is_keyboard(properties: &str, seat: &str) -> bool {
    let field = |name: &str| properties.lines().find_map(|l| l.strip_prefix(name));
    field("E:ID_INPUT_KEYBOARD=") == Some("1")
        && field("E:ID_SEAT=").unwrap_or("seat0") == seat
        && matches!(
            field("E:ID_BUS="),
            Some("usb" | "bluetooth" | "i8042" | "i2c" | "serio")
        )
}

fn attached(seat: &str) -> Option<bool> {
    for entry in fs::read_dir(Path::new("/run/udev/data")).ok()? {
        let entry = entry.ok()?;
        if !entry.file_name().to_string_lossy().starts_with("c13:") {
            continue;
        }
        if !entry.file_type().ok()?.is_file() {
            continue;
        }
        let properties = fs::read_to_string(entry.path()).ok()?;
        if is_keyboard(&properties, seat) {
            return Some(true);
        }
    }
    Some(false)
}

fn probe(session_seen: &mut bool) -> Option<bool> {
    let result = Command::new("/usr/bin/loginctl")
        .args([
            "show-session",
            "self",
            "--no-pager",
            "-p",
            "Active",
            "-p",
            "Class",
            "-p",
            "LockedHint",
            "-p",
            "Seat",
        ])
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    *session_seen = true;
    let seat = active_seat(std::str::from_utf8(&result.stdout).ok()?)?;
    // Unknown hardware should not disable the only available keyboard.
    Some(attached(seat).unwrap_or(false))
}

#[derive(Clone, Copy)]
struct State {
    sampled: Instant,
    keyboard: Option<bool>,
    headless: bool,
}
pub(super) struct Monitor(Arc<Mutex<State>>);

impl Monitor {
    fn start() -> Result<Self, String> {
        let current = Arc::new(Mutex::new(State {
            sampled: Instant::now(),
            keyboard: None,
            headless: false,
        }));
        let weak = Arc::downgrade(&current);
        std::thread::Builder::new()
            .name("gauss-seat".into())
            .spawn(move || {
                let mut session_seen = false;
                while let Some(state) = weak.upgrade() {
                    let sampled = Instant::now();
                    let keyboard = probe(&mut session_seen);
                    let Ok(mut slot) = state.lock() else { break };
                    *slot = State {
                        sampled,
                        keyboard,
                        headless: !session_seen,
                    };
                    drop(slot);
                    std::thread::sleep(Duration::from_millis(600));
                }
            })
            .map_err(|e| format!("Session monitoring: {e}"))?;
        Ok(Self(current))
    }
    pub(super) fn headless(&self) -> bool {
        self.0
            .lock()
            .is_ok_and(|state| state.headless && state.sampled.elapsed() <= Duration::from_secs(2))
    }
    fn poll(&self) -> Option<bool> {
        let state = *self.0.lock().ok()?;
        if state.sampled.elapsed() > Duration::from_secs(2) {
            return None;
        }
        state.keyboard
    }
}

fn category(app: &str) -> &'static str {
    match app.to_ascii_lowercase().as_str() {
        "org.kde.konsole"
        | "org.gnome.terminal"
        | "kitty"
        | "alacritty"
        | "com.mitchellh.ghostty" => "terminal",
        "code" | "com.visualstudio.code" | "dev.zed.zed" | "org.kde.kate" => "coding",
        "firefox" | "org.mozilla.firefox" | "chromium" | "google-chrome" => "browser",
        "thunderbird" | "org.mozilla.thunderbird" => "mail",
        "discord" | "slack" | "org.telegram.desktop" => "chat",
        _ => "",
    }
}

impl Session {
    pub fn monitor_desktop(&mut self) -> Result<(), String> {
        self.set_locked(true);
        self.monitor = Some(Monitor::start()?);
        #[cfg(feature = "gui")]
        if let Err(error) = self.power.watch() {
            eprintln!("Power monitor unavailable: {error}");
        }
        #[cfg(feature = "gui")]
        if std::env::var_os("GAUSS_KWIN_PROFILE").as_deref() == Some(std::ffi::OsStr::new("1")) {
            match super::kwin::Adapter::open() {
                Ok(adapter) => self.kwin = Some(adapter),
                Err(e) => eprintln!("Gauss KWin profile unavailable; select manually: {e}"),
            }
        }
        Ok(())
    }
    pub fn locked(&self) -> bool {
        self.locked
            || self
                .monitor
                .as_ref()
                .is_some_and(|monitor| monitor.poll().is_none())
    }

    pub fn sync_desktop(&mut self, backend: &Backend) -> bool {
        let keyboard = self.monitor.as_ref().and_then(Monitor::poll);
        #[cfg(feature = "gui")]
        let app = self.kwin.as_ref().and_then(|adapter| {
            adapter.observe(
                (keyboard.is_some() && backend.active() && !backend.sensitive())
                    .then(|| backend.generation()),
            )
        });
        #[cfg(not(feature = "gui"))]
        let app: Option<String> = None;
        let changed = self.update_desktop(
            keyboard.is_none(),
            keyboard.unwrap_or(false),
            backend.active().then(|| backend.generation()),
            backend.sensitive(),
            app.as_deref(),
            backend.terminal(),
        );
        let headless = self.monitor.as_ref().is_some_and(Monitor::headless);
        let isolation_changed = self.headless != headless;
        if isolation_changed {
            if let Some(ime) = &mut self.conversion {
                ime.reset();
            }
            self.stamp.focus += 1;
            self.headless = headless;
        }
        self.xim = self.active() && backend.is_xim();
        self.flush_deferred();
        // Failed optional files are retried on profile/locale changes, not at display cadence.
        if !self.correction_failed || self.correction_choice().is_none() {
            self.refresh_correction();
        }
        changed || isolation_changed
    }

    pub(super) fn update_desktop(
        &mut self,
        locked: bool,
        attached: bool,
        target: Option<u64>,
        sensitive: bool,
        app: Option<&str>,
        terminal: bool,
    ) -> bool {
        let app = app.unwrap_or("").trim();
        let app = if sensitive || locked { "" } else { app };
        let category = if terminal && !locked && !sensitive {
            "terminal"
        } else {
            category(app)
        };
        let device_changed = self.attached != attached;
        if device_changed {
            self.set_attached(attached);
        }
        if self.locked == locked
            && self.target == target
            && (target.is_none()
                || (self.sensitive == sensitive && self.app == app && self.category == category))
        {
            return device_changed;
        }
        self.set_locked(locked);
        if let Some(id) = target {
            self.focus(id, app, category, sensitive);
            self.unidentified = true;
            self.profile.dictionary.clear();
            self.profile.reset_access();
            self.hide();
            self.touch();
        } else {
            self.blur();
        }
        true
    }

    pub fn language(&self) -> &str {
        &self.locale
    }
    pub fn is_rtl(&self) -> bool {
        crate::locale::lookup(&self.locale).is_some_and(|l| l.rtl)
    }
    pub fn reload_dictionary(&mut self) -> Result<(), String> {
        let id = self.locale.clone();
        let engine = crate::language::LanguageEngine::for_locale(&id).map_err(|e| e.to_string())?;
        self.install_dictionary(&id, engine)
    }
    pub fn install_dictionary(
        &mut self,
        code: &str,
        engine: crate::language::LanguageEngine,
    ) -> Result<(), String> {
        self.install_dictionary_at(code, self.dictionary_epoch, engine)
    }
    pub fn dictionary_epoch(&self) -> u64 {
        self.dictionary_epoch
    }
    pub fn install_dictionary_at(
        &mut self,
        code: &str,
        epoch: u64,
        mut engine: crate::language::LanguageEngine,
    ) -> Result<(), String> {
        if code != self.locale || epoch != self.dictionary_epoch {
            return Err("Dictionary no longer active".into());
        }
        self.dictionary_epoch += 1;
        engine.take_personal_from(&mut self.language);
        self.language = engine;
        self.correction_key = None;
        self.typing = Default::default();
        self.stamp.focus += 1;
        self.refresh_correction();
        Ok(())
    }
    pub fn set_language(&mut self, code: &str) -> Result<Edit, String> {
        if !self.settings.languages.iter().any(|v| v == code)
            || crate::locale::lookup(code).is_none()
        {
            return Err("Language is not enabled".into());
        }
        self.change_language(code)
    }
    pub(super) fn change_language(&mut self, code: &str) -> Result<Edit, String> {
        if self.language() == code {
            return Ok(Edit::default());
        }
        let engine =
            crate::language::LanguageEngine::for_locale(code).map_err(|e| e.to_string())?;
        let edit = self.commit();
        self.activate(code, engine);
        Ok(edit)
    }
    pub(super) fn activate(&mut self, code: &str, engine: crate::language::LanguageEngine) {
        self.dictionary_epoch += 1;
        self.writer.take();
        if self.personal_path.is_none() {
            let mut overlay = crate::language::LanguageEngine::empty();
            overlay.take_personal_from(&mut self.language);
            self.learned.insert(self.locale.clone(), overlay);
        }
        self.previous_language = std::mem::replace(&mut self.locale, code.into());
        self.deferred.clear();
        self.conversion = crate::conversion::Composer::new(code);
        self.composer = crate::layouts::LayoutComposer::new(self.layout);
        self.language = engine;
        if let Some(path) = self.personal_path.clone() {
            if let Err(e) = self.enable_personal_at(path) {
                eprintln!("Personal storage unavailable: {e}");
            }
        } else if let Some(mut overlay) = self.learned.remove(code) {
            self.language.take_personal_from(&mut overlay);
        }
        self.correction_key = None;
        self.typing = Default::default();
        self.stamp.focus += 1;
        self.refresh_correction();
    }
    pub(super) fn switch_language(&mut self) -> Result<Edit, String> {
        let Some(next) = self
            .settings
            .languages
            .iter()
            .find(|v| **v == self.previous_language && v.as_str() != self.language())
            .or_else(|| {
                self.settings
                    .languages
                    .iter()
                    .find(|v| v.as_str() != self.language())
            })
            .cloned()
        else {
            return Ok(Edit::default());
        };
        self.set_language(&next)
    }
}

impl Session {
    /// Explicit local dictation only. No cloud access, profile inference or learning implied.
    pub fn allows_local_voice(&self) -> bool {
        self.settings.voice_enabled
            && self.active()
            && !self.sensitive
            && !self.locked
            && self.monitor.as_ref().and_then(Monitor::poll).is_some()
    }

    #[cfg(test)]
    pub(super) fn mark_headless(&mut self) {
        self.headless = true;
        self.monitor.as_ref().unwrap().0.lock().unwrap().headless = true;
    }
    #[cfg(test)]
    pub(super) fn set_test_sensor(&mut self, keyboard: Option<bool>) {
        self.monitor = Some(Monitor(Arc::new(Mutex::new(State {
            sampled: Instant::now(),
            keyboard,
            headless: false,
        }))));
    }
}
impl Session {
    pub fn provider_target(&self) -> Option<(String, super::Profile)> {
        (!self.restricted()
            && !self.app.is_empty()
            && self.monitor.as_ref().and_then(Monitor::poll).is_some())
        .then(|| (self.app.clone(), self.profile.clone()))
    }
    pub fn allows_tools(&self) -> bool {
        self.active()
            && !self.sensitive
            && !self.locked()
            && self.monitor.as_ref().and_then(Monitor::poll).is_some()
    }
}
