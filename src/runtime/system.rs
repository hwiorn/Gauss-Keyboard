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

fn probe() -> Option<bool> {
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
    let seat = active_seat(std::str::from_utf8(&result.stdout).ok()?)?;
    // Unknown hardware should not disable the only available keyboard.
    Some(attached(seat).unwrap_or(false))
}

#[derive(Clone, Copy)]
struct State {
    sampled: Instant,
    keyboard: Option<bool>,
}
pub(super) struct Monitor(Arc<Mutex<State>>);

impl Monitor {
    fn start() -> Result<Self, String> {
        let current = Arc::new(Mutex::new(State {
            sampled: Instant::now(),
            keyboard: None,
        }));
        let weak = Arc::downgrade(&current);
        std::thread::Builder::new()
            .name("gauss-seat".into())
            .spawn(move || {
                while let Some(state) = weak.upgrade() {
                    let sampled = Instant::now();
                    let keyboard = probe();
                    let Ok(mut slot) = state.lock() else { break };
                    *slot = State { sampled, keyboard };
                    drop(slot);
                    std::thread::sleep(Duration::from_millis(600));
                }
            })
            .map_err(|e| format!("Session monitoring: {e}"))?;
        Ok(Self(current))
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
        self.flush_deferred();
        self.refresh_correction();
        changed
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
        if self.korean {
            "ko"
        } else {
            self.non_korean.as_str()
        }
    }
    pub fn set_language(&mut self, code: &str) -> Result<Edit, String> {
        if !self.settings.languages.iter().any(|v| v == code) {
            return Err("Language is not enabled".into());
        }
        if self.language() == code {
            return Ok(Edit::default());
        }
        self.previous_language = self.language().into();
        let edit = self.commit();
        self.typing = Default::default();
        self.korean = code == "ko";
        if !self.korean {
            self.non_korean = code.into();
        }
        self.refresh_correction();
        Ok(edit)
    }
    pub(super) fn switch_language(&mut self) -> Edit {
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
            return Edit::default();
        };
        self.set_language(&next)
            .expect("selected from enabled languages")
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
    pub(super) fn set_test_sensor(&mut self, keyboard: Option<bool>) {
        self.monitor = Some(Monitor(Arc::new(Mutex::new(State {
            sampled: Instant::now(),
            keyboard,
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
