use super::{Desktop, Duration, Instant};
use crate::voice::{self, Target, Update, VoiceStyleConfig, Worker};
#[derive(Default)]
pub(super) struct Dictation {
    worker: Worker,
    capture: Option<Target>,
    stage: Option<&'static str>,
    deferred: Option<(Target, Instant)>,
    style_override: Option<VoiceStyleConfig>,
    in_flight_style: Option<VoiceStyleConfig>,
    last_commit: Option<(String, String)>,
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
pub(super) enum RevertOp<'a> {
    Replace(&'a str, &'a str),
    Delete(&'a str),
    Commit(&'a str),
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
        self.style_override = None;
        self.in_flight_style = None;
        self.last_commit = None;
    }
    pub(super) fn clear_raw_revert(&mut self) {
        self.last_commit = None;
    }
    pub(super) fn effective_style(
        &self,
        base: VoiceStyleConfig,
        sensitive: bool,
    ) -> VoiceStyleConfig {
        if sensitive {
            return VoiceStyleConfig::default();
        }
        if let Some(snap) = self.in_flight_style {
            return snap;
        }
        self.style_override.unwrap_or(base).effective()
    }
    pub(super) fn register_label(&self, base: VoiceStyleConfig, sensitive: bool) -> &'static str {
        self.effective_style(base, sensitive).register.label()
    }
    pub(super) fn has_raw_revert(&self) -> bool {
        self.last_commit.is_some()
    }
    pub(super) fn cycle_register(
        &mut self,
        base: VoiceStyleConfig,
        sensitive: bool,
        has_llm_grant: bool,
    ) -> &'static str {
        if sensitive {
            self.style_override = None;
            return "보안 입력란에서는 원문만 허용됩니다";
        }
        let current = self.style_override.unwrap_or(base);
        let next_reg = current.register.next();
        let next = VoiceStyleConfig {
            scope: if matches!(next_reg, voice::VoiceRegister::Raw) {
                voice::Style::Literal
            } else if matches!(current.scope, voice::Style::Literal) {
                voice::Style::Whole
            } else {
                current.scope
            },
            register: next_reg,
            format: current.format,
            filler_cleanup: !matches!(next_reg, voice::VoiceRegister::Raw),
        }
        .effective();
        self.style_override = Some(next);
        next.feedback(has_llm_grant)
    }
    pub(super) fn record_voice_commit(&mut self, styled: String, raw: String, sensitive: bool) {
        self.last_commit = (!sensitive && !raw.is_empty()).then_some((styled, raw));
    }
    pub(super) fn revert_to_raw_in_place(
        &mut self,
        sensitive: bool,
        mut apply: impl FnMut(RevertOp<'_>) -> Result<(), String>,
    ) -> Option<&'static str> {
        if sensitive {
            self.last_commit = None;
            return None;
        }
        let (styled, raw) = self.last_commit.take()?;
        if !styled.is_empty() && apply(RevertOp::Replace(&styled, &raw)).is_ok() {
            return Some("원문으로 교체됨");
        }
        if !styled.is_empty()
            && apply(RevertOp::Delete(&styled)).is_ok()
            && apply(RevertOp::Commit(&raw)).is_ok()
        {
            return Some("원문으로 교체됨");
        }
        if apply(RevertOp::Commit(&raw)).is_ok() {
            return Some("원문 추가 입력됨 (제자리 교체 미지원)");
        }
        Some("원문 복원 실패")
    }
    pub(super) fn snapshot_on_stop(&mut self, base: VoiceStyleConfig, sensitive: bool) {
        self.in_flight_style = Some(self.effective_style(base, sensitive));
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
                    let base = self.session.profile().voice_config;
                    let sensitive = self.session.restricted();
                    self.voice.snapshot_on_stop(base, sensitive);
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
            Command::Stop => {
                let base = self.session.profile().voice_config;
                let sensitive = self.session.restricted();
                self.voice.snapshot_on_stop(base, sensitive);
                self.voice.stop();
            }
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
    pub(super) fn revert_voice_to_raw(&mut self) {
        let sensitive = self.session.restricted();
        let feedback = if let Some(b) = self.backend.as_mut() {
            self.voice.revert_to_raw_in_place(sensitive, |op| match op {
                RevertOp::Replace(expected, raw) => b.replace_before(expected, raw),
                RevertOp::Delete(expected) => b.delete_before(expected),
                RevertOp::Commit(raw) => b.commit(raw),
            })
        } else {
            let sample = &mut self.sample;
            self.voice.revert_to_raw_in_place(sensitive, |op| match op {
                RevertOp::Replace(expected, raw) => {
                    if let Some(prefix) = sample.strip_suffix(expected) {
                        *sample = format!("{prefix}{raw}");
                        Ok(())
                    } else {
                        Err("No matching suffix".into())
                    }
                }
                RevertOp::Delete(_) => Err("No backend".into()),
                RevertOp::Commit(raw) => {
                    sample.push_str(raw);
                    Ok(())
                }
            })
        };
        if let Some(fb) = feedback {
            self.status = fb.to_owned();
        }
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
        let base_style = self.session.profile().voice_config;
        let is_sensitive = self.session.restricted();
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
                v.snapshot_on_stop(base_style, is_sensitive);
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
                    v.in_flight_style = None;
                    v.style_override = None;
                    break;
                }
                Update::Commit(target, raw) => {
                    let effective = v.effective_style(base_style, is_sensitive);
                    let styled = if !is_sensitive
                        && effective.filler_cleanup
                        && !matches!(effective.scope, voice::Style::Literal)
                    {
                        voice::cleanup_deterministic(&raw, effective)
                    } else {
                        raw.clone()
                    };
                    v.record_voice_commit(styled.clone(), raw, is_sensitive);
                    let delivered = v.deliver(target, styled, |delta| {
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
    #[test]
    fn mid_recording_override_snapshots_on_stop_cycles_and_reverts_to_raw() {
        let mut d = Dictation::default();
        let base = VoiceStyleConfig::default();
        assert_eq!(d.register_label(base, false), "원문");

        // 1-tap cycle without LLM grant -> clear offline feedback
        let fb = d.cycle_register(base, false, false);
        assert_eq!(d.register_label(base, false), "해요");
        assert_eq!(fb, "오프라인 정리 (격식 변환은 모델 필요)");

        // With LLM grant -> register feedback
        let fb2 = d.cycle_register(base, false, true);
        assert_eq!(d.register_label(base, false), "합쇼");
        assert_eq!(fb2, "합쇼체 적용 예정");

        // Snapshot on Stop locks in_flight_style; post-stop edits do not mutate it
        d.snapshot_on_stop(base, false);
        let _ = d.cycle_register(base, false, true);
        assert_eq!(
            d.effective_style(base, false).register,
            voice::VoiceRegister::Formal
        );

        // 1-tap revert_to_raw_in_place replaces styled text with raw text when supported
        d.record_voice_commit("회의 시작할게요".into(), "어 회의 시작할게요".into(), false);
        assert!(d.has_raw_revert());
        let mut replaced = None;
        let fb = d.revert_to_raw_in_place(false, |op| match op {
            RevertOp::Replace(styled, raw) => {
                replaced = Some((styled.to_owned(), raw.to_owned()));
                Ok(())
            }
            RevertOp::Delete(_) => panic!("delete should not run when replace succeeds"),
            RevertOp::Commit(_) => panic!("commit should not run when replace succeeds"),
        });
        assert_eq!(fb, Some("원문으로 교체됨"));
        assert_eq!(
            replaced,
            Some(("회의 시작할게요".into(), "어 회의 시작할게요".into()))
        );
        assert!(!d.has_raw_revert());

        // Sensitive clears/suppresses override and raw transcript
        d.record_voice_commit("secret".into(), "secret".into(), false);
        assert_eq!(d.revert_to_raw_in_place(true, |_| Ok(())), None);
        assert!(!d.has_raw_revert());
        assert_eq!(d.register_label(base, true), "원문");

        // Clear resets snapshot and override
        d.clear();
        assert_eq!(d.register_label(base, false), "원문");
    }

    #[test]
    fn in_place_voice_revert_falls_back_through_delete_commit_and_non_destructive_commit() {
        let mut d = Dictation::default();

        // 1) V1-style delete_before + commit fallback when atomic replace_before is unavailable
        d.record_voice_commit("정리된 문장".into(), "어 정리된 문장".into(), false);
        let mut ops = Vec::new();
        let fb = d.revert_to_raw_in_place(false, |op| match op {
            RevertOp::Replace(_, _) => Err("Atomic replacement unavailable".into()),
            RevertOp::Delete(expected) => {
                ops.push(format!("del:{expected}"));
                Ok(())
            }
            RevertOp::Commit(raw) => {
                ops.push(format!("commit:{raw}"));
                Ok(())
            }
        });
        assert_eq!(fb, Some("원문으로 교체됨"));
        assert_eq!(ops, vec!["del:정리된 문장", "commit:어 정리된 문장"]);

        // 2) Safe non-destructive commit fallback when neither replace nor delete is supported
        d.record_voice_commit("정리된 문장".into(), "음 정리된 문장".into(), false);
        let mut committed = None;
        let fb2 = d.revert_to_raw_in_place(false, |op| match op {
            RevertOp::Replace(_, _) | RevertOp::Delete(_) => Err("unavailable".into()),
            RevertOp::Commit(raw) => {
                committed = Some(raw.to_owned());
                Ok(())
            }
        });
        assert_eq!(fb2, Some("원문 추가 입력됨 (제자리 교체 미지원)"));
        assert_eq!(committed.as_deref(), Some("음 정리된 문장"));

        // 3) Blur / focus-change clears pending revert state
        d.record_voice_commit("a".into(), "b".into(), false);
        assert!(d.has_raw_revert());
        d.clear_raw_revert();
        assert!(!d.has_raw_revert());
    }
}
