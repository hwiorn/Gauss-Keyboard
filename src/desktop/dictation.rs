use super::{Desktop, Duration, Instant};
use crate::voice::{self, Target, Update, Worker};
#[derive(Default)]
pub(super) struct Dictation {
    worker: Worker,
    capture: Option<Target>,
    stage: Option<&'static str>,
    deferred: Option<(Target, Instant)>,
}

#[derive(PartialEq, Debug)]
enum Command {
    Start,
    Stop,
    Settings,
    Preview,
    Denied,
}

fn operation(preview: bool, ready: bool, busy: bool, allowed: bool, enabled: bool) -> Command {
    if !enabled {
        Command::Denied
    } else if preview {
        Command::Preview
    } else if busy {
        Command::Stop
    } else if !ready {
        Command::Settings
    } else if !allowed {
        Command::Denied
    } else {
        Command::Start
    }
}
fn matches_target(before: u64, now: u64, active: bool, restricted: bool) -> bool {
    before == now && active && !restricted
}
fn show_interim(before: u64, now: u64, active: bool, allowed: bool) -> bool {
    matches_target(before, now, active, !allowed)
}
impl Dictation {
    fn deliver(&mut self, target: Target, text: String, send: impl FnOnce(&str) -> bool) -> bool {
        if self.capture != Some(target) || target.sensitive {
            return false;
        }
        if !self.has_recovery() && send(&text) {
            return true;
        }
        self.worker.defer(target, text);
        self.deferred.get_or_insert((target, Instant::now()));
        false
    }
    pub(super) fn busy(&self) -> bool {
        self.capture.is_some()
    }
    pub(super) fn has_recovery(&self) -> bool {
        self.deferred.is_some()
    }
    pub(super) fn stage(&self) -> Option<&'static str> {
        self.stage
    }
    pub(super) fn clear(&mut self) {
        self.worker.cancel();
        self.capture = None;
        self.stage = None;
        self.deferred = None;
    }
    fn stop(&mut self) {
        self.worker.stop();
        self.stage = Some("Finishing");
    }
}
impl Drop for Dictation {
    fn drop(&mut self) {
        self.clear();
    }
}
impl Desktop {
    pub(super) fn shortcut_field(&self) -> Option<(u64, u64)> {
        self.session
            .active()
            .then_some((self.generation, self.generation))
    }
    pub(super) fn apply_shortcut(
        &mut self,
        action: Option<crate::runtime::shortcut::Action>,
    ) -> Result<Option<crate::runtime::shortcut::Action>, String> {
        match action {
            Some(crate::runtime::shortcut::Action::Start(..)) => self.microphone()?,
            Some(crate::runtime::shortcut::Action::Stop) => {
                if self.voice.busy() {
                    self.voice.stop();
                }
            }
            Some(crate::runtime::shortcut::Action::Cancel) => {
                self.voice.clear();
            }
            None => {}
        }
        Ok(action)
    }
    pub(super) fn interim(&self) -> Option<&str> {
        let target = self.voice.capture?;
        if self.preview
            || !self.config.voice_enabled
            || !show_interim(
                target.generation,
                self.generation,
                self.session.active(),
                self.session.allows_local_voice(),
            )
        {
            return None;
        }
        self.voice.worker.preview(target)
    }
    pub(super) fn microphone(&mut self) -> Result<(), String> {
        self.poll()?;
        let v = &mut self.voice;
        let busy = v.busy() || v.worker.pending();
        let ready =
            self.config.voice_enabled && !self.preview && !busy && voice::selected_model_ready();
        match operation(
            self.preview,
            ready,
            busy,
            self.session.active() && self.session.allows_local_voice(),
            self.config.voice_enabled,
        ) {
            Command::Preview => {
                self.status = "Preview · No microphone".into();
            }
            Command::Denied => return Err("Choose an unrestricted text field".into()),
            Command::Stop => v.stop(),
            Command::Settings => {
                self.settings = true;
                self.prefs.open_voice();
                self.status = "Set up a voice model".into();
            }
            Command::Start => {
                if v.has_recovery() {
                    return Err("Recover or discard pending speech first".into());
                }
                let target = Target {
                    id: self.generation,
                    generation: self.generation,
                    sensitive: false,
                };
                let edit = self.session.commit();
                self.edit(edit)?;
                self.voice.worker.start(target)?;
                self.voice.capture = Some(target);
                self.voice.stage = Some("Mic on · Loading");
                self.status.clear();
            }
        }
        Ok(())
    }
    pub(super) fn recover_voice(&mut self) -> Result<(), String> {
        if self.voice.busy() {
            return Err("Wait for speech to finish".into());
        }
        self.poll()?;
        if !self.session.active() || !self.session.allows_local_voice() {
            return Err("Choose an unrestricted text field".into());
        }
        let Some((target, start)) = self.voice.deferred else {
            return Ok(());
        };
        if !matches_target(
            target.generation,
            self.generation,
            self.session.active(),
            !self.session.allows_local_voice(),
        ) {
            return Err("Original target unavailable".into());
        }
        self.voice.deferred = None;
        if start.elapsed() >= Duration::from_secs(60) {
            self.voice.clear();
            return Err("Speech expired".into());
        }
        let b = self.backend.as_mut().ok_or("Input method unavailable")?;
        let text = self.voice.worker.recover(target).ok_or("Speech expired")?;
        if let Err(e) = b.commit_for(target.generation, &text) {
            self.voice.worker.defer(target, text);
            self.voice.deferred = Some((target, start));
            return Err(e);
        }
        self.status = "Speech restored".into();
        Ok(())
    }
    pub(super) fn update_voice(&mut self) -> bool {
        let v = &mut self.voice;
        if !v.busy() && !v.has_recovery() {
            if self.session.power_saver() {
                v.worker.release_idle();
            }
            let _ = v.worker.poll();
            return false;
        }
        if !self.config.voice_enabled
            || self.session.locked()
            || v.deferred
                .is_some_and(|(_, t)| t.elapsed() >= Duration::from_secs(60))
        {
            v.clear();
            return true;
        }
        let before = v
            .capture
            .and_then(|target| v.worker.preview(target))
            .map(str::to_owned);
        let mut changed = false;
        if let Some(target) = v.capture {
            if !matches_target(
                target.generation,
                self.generation,
                self.session.active(),
                !self.session.allows_local_voice(),
            ) && v.stage != Some("Finishing")
            {
                v.stop();
                changed = true;
            }
        }
        while let Some(event) = v.worker.poll() {
            changed = true;
            match event {
                Update::Loading => {
                    if !matches!(
                        v.stage,
                        Some("Mic on · Speak" | "Recognizing" | "Finishing")
                    ) {
                        v.stage = Some("Mic on · Loading")
                    }
                }
                Update::Recording => {
                    if !matches!(v.stage, Some("Finishing" | "Recognizing")) {
                        v.stage = Some("Mic on · Speak")
                    }
                }
                Update::Recognizing => {
                    if v.stage != Some("Finishing") {
                        v.stage = Some("Recognizing")
                    }
                }
                Update::Failed(reason) => {
                    v.capture = None;
                    v.stage = None;
                    self.status = reason;
                    break;
                }
                Update::Done => {
                    v.capture = None;
                    v.stage = None;
                    break;
                }
                Update::Commit(target, text) => {
                    let delivered = v.deliver(target, text, |delta| {
                        matches_target(
                            target.generation,
                            self.generation,
                            self.session.active(),
                            !self.session.allows_local_voice(),
                        ) && self
                            .backend
                            .as_mut()
                            .is_some_and(|b| b.commit_for(target.generation, delta).is_ok())
                    });
                    if !delivered && v.has_recovery() {
                        self.status = "Speech held · 60s".into();
                    }
                }
            }
        }
        changed || before.as_deref() != v.capture.and_then(|target| v.worker.preview(target))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delivery_failure_keeps_order_and_target() {
        let field = Target {
            id: 5,
            generation: 5,
            sensitive: false,
        };
        let mut voice = Dictation::default();
        voice.capture = Some(field);
        let mut attempts = 0;
        for delta in ["한", "글", " 인식"] {
            assert!(!voice.deliver(field, delta.to_string(), |_| {
                attempts += 1;
                attempts > 1
            }));
        }
        assert_eq!(attempts, 1);
        assert_eq!(voice.worker.recover(field).as_deref(), Some("한글 인식"));
        assert!(!voice.deliver(
            Target {
                id: 6,
                generation: 6,
                sensitive: false
            },
            "other".into(),
            |_| panic!()
        ));
    }
    #[test]
    fn setup_and_preview_never_record() {
        assert_eq!(operation(false, true, false, true, false), Command::Denied);
        assert_eq!(
            operation(false, false, false, true, true),
            Command::Settings
        );
        assert_eq!(operation(true, true, false, true, true), Command::Preview);
        assert_eq!(operation(false, true, false, false, true), Command::Denied);
        assert_eq!(operation(false, true, true, true, true), Command::Stop);
        assert_eq!(operation(false, true, false, true, true), Command::Start);
    }
    #[test]
    fn interim_is_not_shown_after_focus_change() {
        assert!(!show_interim(17, 18, true, true));
        assert!(!show_interim(17, 17, false, true));
        assert!(!show_interim(17, 17, true, false));
        assert!(show_interim(17, 17, true, true));
    }
    #[test]
    fn stale_and_locked_targets_do_not_receive_voice() {
        assert!(!matches_target(7, 8, true, false));
        assert!(!matches_target(7, 7, true, true));
        assert!(!matches_target(7, 7, false, false));
        assert!(matches_target(7, 7, true, false));
    }
    #[test]
    fn stage_transitions_never_regress() {
        let mut stage: Option<&'static str> = Some("Recognizing");
        // Late Loading or Recording must not regress Recognizing/Finishing
        let apply = |stage: &mut Option<&'static str>, u: Update| match u {
            Update::Loading => {
                if !matches!(*stage, Some("Mic on · Speak" | "Recognizing" | "Finishing")) {
                    *stage = Some("Mic on · Loading");
                }
            }
            Update::Recording => {
                if !matches!(*stage, Some("Finishing" | "Recognizing")) {
                    *stage = Some("Mic on · Speak");
                }
            }
            Update::Recognizing if *stage != Some("Finishing") => {
                *stage = Some("Recognizing");
            }
            _ => {}
        };
        apply(&mut stage, Update::Recording);
        assert_eq!(stage, Some("Recognizing"));
        apply(&mut stage, Update::Loading);
        assert_eq!(stage, Some("Recognizing"));
        stage = Some("Mic on · Speak");
        apply(&mut stage, Update::Loading);
        assert_eq!(stage, Some("Mic on · Speak"));
    }
}
