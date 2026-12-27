use super::{Edit, Session};
use crate::{backend::Backend, keyboard::Action};
use unicode_normalization::UnicodeNormalization;

#[derive(Default)]
pub(super) struct Typing {
    latin: String,
    glide: Vec<String>,
    undo: Option<(String, String)>,
    auto_spaced: bool,
}

struct Field<'a> {
    backend: Option<&'a mut Backend>,
    sample: &'a mut String,
    pending: &'a mut String,
}

impl Field<'_> {
    fn apply(&mut self, edit: Edit) -> Result<(), String> {
        if let Some(b) = &mut self.backend {
            if !edit.commit.is_empty() {
                b.commit(&edit.commit)?;
            }
            if edit.backspace {
                b.key(14)?;
            }
            if !edit.preedit.is_empty() || (!self.pending.is_empty() && edit.commit.is_empty()) {
                b.preedit(&edit.preedit)?;
            }
        } else {
            if edit.backspace {
                self.sample.pop();
            }
            self.sample.push_str(&edit.commit);
        }
        *self.pending = edit.preedit;
        Ok(())
    }

    fn replace(&mut self, before: &str, after: String) -> Result<(), String> {
        if !before.is_empty() {
            if let Some(b) = &mut self.backend {
                b.replace_before(before, &after)?;
                self.pending.clear();
                return Ok(());
            } else if self.sample.ends_with(before) {
                self.sample.truncate(self.sample.len() - before.len());
            } else {
                return Err("Text changed before replacement".into());
            }
        }
        self.apply(Edit {
            commit: after,
            ..Edit::default()
        })
    }

    fn words(&self, count: usize) -> Option<&str> {
        if let Some(b) = &self.backend {
            return b.word_before(count);
        }
        let mut rest = self.sample.as_str();
        for _ in 0..count {
            let trimmed = rest.trim_end();
            if trimmed.is_empty() {
                return None;
            }
            rest = trimmed.trim_end_matches(|c: char| !c.is_whitespace());
        }
        self.sample.get(rest.len()..)
    }
}

impl Session {
    pub fn candidates(&self) -> Vec<String> {
        if self.allows_static_conversion() {
            if let Some(ime) = &self.conversion {
                let mut choices = ime.candidates();
                if self.xim || self.headless {
                    let pending = ime.preedit();
                    choices.retain(|word| {
                        word != ime.raw()
                            && word != &pending
                            && !word.chars().any(|c| c.is_ascii_alphanumeric())
                    });
                }
                return choices;
            }
        }
        if self.restricted() || !self.settings.show_suggestions || self.profile.coding {
            return vec![];
        }
        if !self.typing.glide.is_empty() {
            return self.typing.glide.clone();
        }
        let preedit = self.composer.text();
        let input = if preedit.is_empty() {
            &self.typing.latin
        } else {
            &preedit
        };
        if input.is_empty() {
            return vec![];
        }
        let mut words = Vec::new();
        for word in self
            .profile
            .dictionary
            .iter()
            .chain(&self.settings.dictionary)
            .filter(|w| w.starts_with(input))
            .cloned()
            .chain(self.suggest(input))
        {
            if !words.contains(&word) {
                words.push(word);
            }
            if words.len() == 5 {
                break;
            }
        }
        words
    }

    pub fn dispatch(
        &mut self,
        action: Action,
        mut backend: Option<&mut Backend>,
        sample: &mut String,
        pending: &mut String,
    ) -> Result<String, String> {
        if self.locked() != self.locked {
            self.blur();
            pending.clear();
            return Err("Session security state changed".into());
        }
        if !self.active() {
            return Err("Waiting for a focused text field".into());
        }
        if let Some(b) = backend.as_mut() {
            b.poll()?;
            if !b.active() || Some(b.generation()) != self.target || b.sensitive() != self.sensitive
            {
                self.blur();
                pending.clear();
                return Err("Input target changed".into());
            }
        }
        let mut field = Field {
            backend,
            sample,
            pending,
        };
        self.route(action, &mut field)
    }

    pub(super) fn allows_auto_space(&self) -> bool {
        !self.restricted()
            && !self.profile.coding
            && !self.allows_static_conversion()
            && !matches!(self.locale.as_str(), "ja" | "pinyin" | "chewing" | "th")
            && !matches!(
                self.category.as_str(),
                "url" | "email" | "terminal" | "coding"
            )
    }

    fn route(&mut self, action: Action, field: &mut Field<'_>) -> Result<String, String> {
        use Action::*;
        let ordinary = !self.restricted() && !self.profile.coding;
        match action {
            ShowLayouts => return Err("Layout picker is a desktop action".into()),
            Text(text) => {
                let mut chars = text.nfc().peekable();
                if self.typing.auto_spaced
                    && chars
                        .peek()
                        .is_some_and(|c| matches!(c, '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']'))
                {
                    field.apply(Edit {
                        backspace: true,
                        ..Edit::default()
                    })?;
                }
                self.typing.auto_spaced = false;
                for c in chars {
                    self.typing.glide.clear();
                    self.typing.undo = None;
                    if ordinary && c.is_whitespace() && !self.typing.latin.is_empty() {
                        let raw = std::mem::take(&mut self.typing.latin);
                        if self.profile.autocorrect {
                            if let Some(word) = self.language.correct(&raw) {
                                let after = format!("{word}{c}");
                                if field.backend.as_ref().is_none_or(|b| {
                                    b.can_replace()
                                        && !c.is_control()
                                        && b.word_before(1) == Some(&raw)
                                }) {
                                    field.replace(&raw, after.clone())?;
                                    self.typing.undo = Some((after, format!("{raw}{c}")));
                                    self.stamp.revision += 1;
                                    continue;
                                }
                            }
                        }
                        self.record(&raw, false);
                    }
                    let edit = self.push(c);
                    field.apply(edit)?;
                    if ordinary
                        && !self.is_korean()
                        && self.conversion.is_none()
                        && c.is_alphabetic()
                    {
                        self.typing.latin.push(c);
                    } else {
                        self.typing.latin.clear();
                    }
                }
            }
            SwitchLanguage => {
                self.typing = Typing::default();
                field.apply(self.switch_language()?)?;
            }
            Key(k) if k == "Backspace" => {
                self.typing.auto_spaced = false;
                if !self.typing.glide.is_empty() {
                    if let Some((before, _)) = self.typing.undo.take() {
                        field.replace(&before, String::new())?;
                        self.stamp.revision += 1;
                        return Ok(String::new());
                    }
                    self.typing.glide.clear();
                    return Ok(String::new());
                }
                self.typing.undo = None;
                self.typing.latin.pop();
                field.apply(self.backspace())?;
            }
            Key(k) if k == "Space" => {
                self.typing.auto_spaced = false;
                field.apply(self.push(' '))?;
            }
            Glide(keys) if ordinary && self.conversion.is_none() => {
                let choices = self.language.swipe(&keys);
                let best = choices.first().ok_or("No glide candidates")?.clone();
                let auto_spaced = self.allows_auto_space();
                let committed = if auto_spaced {
                    format!("{best} ")
                } else {
                    best
                };
                field.apply(self.commit())?;
                field.replace("", committed.clone())?;
                self.typing = Typing {
                    glide: choices,
                    undo: Some((committed, String::new())),
                    auto_spaced,
                    ..Typing::default()
                };
            }
            SelectSuggestion(word) if self.allows_static_conversion() => {
                if !self.candidates().contains(&word) {
                    return Err("Stale conversion".into());
                }
                let ime = self.conversion.as_mut().ok_or("No active composition")?;
                let i = ime
                    .candidates()
                    .iter()
                    .position(|w| w == &word)
                    .ok_or("Stale conversion")?;
                let commit = ime.select(i).ok_or("Stale conversion")?;
                self.stamp.revision += 1;
                field.apply(Edit {
                    commit,
                    ..Default::default()
                })?;
            }
            SelectSuggestion(word) if ordinary => {
                if !self.candidates().contains(&word) {
                    return Err("Stale suggestion".into());
                }
                let old = if self.typing.glide.is_empty() {
                    self.typing.latin.clone()
                } else {
                    self.typing
                        .undo
                        .as_ref()
                        .map(|u| u.0.clone())
                        .unwrap_or_default()
                };
                let prior = self.composer.text();
                let auto_spaced = self.allows_auto_space();
                let committed = if auto_spaced {
                    format!("{word} ")
                } else {
                    word.clone()
                };
                field.replace(&old, committed.clone())?;
                self.commit();
                self.record(&word, false);
                self.typing = Typing {
                    undo: Some((committed, old + &prior)),
                    auto_spaced,
                    ..Typing::default()
                };
            }
            PreviewDelete(n) | DeleteWords(n) if !self.restricted() => {
                if n == 0 {
                    return Ok(String::new());
                }
                if !field.pending.is_empty() {
                    return Err("Finish composing first".into());
                }
                let before = field.words(n).ok_or("No surrounding word")?.to_owned();
                if matches!(action, PreviewDelete(_)) {
                    return Ok(before);
                }
                field.replace(&before, String::new())?;
                self.typing = Typing {
                    undo: Some((String::new(), before)),
                    ..Typing::default()
                };
                self.stamp.revision += 1;
            }
            Undo if !self.restricted() && self.typing.undo.is_some() => {
                let (before, after) = self.typing.undo.take().ok_or("No undo record")?;
                field.replace(&before, after.clone())?;
                if after.ends_with(char::is_whitespace) && !before.is_empty() {
                    self.record(after.trim_end(), true);
                }
                self.typing = Typing::default();
                self.stamp.revision += 1;
            }
            other => {
                let keys = match other {
                    Key(k) => vec![k],
                    Chord(keys)
                        if self.allows_macros()
                            || (self.allows_manual_profile()
                                && matches!(keys.as_slice(),[modifier,key] if
                           (modifier.eq_ignore_ascii_case("ctrl") && key.eq_ignore_ascii_case("a"))
                          || (modifier=="Shift" && matches!(key.as_str(),"Left"|"Right"|"Up"|"Down"|"Home"|"End")))) =>
                    {
                        keys
                    }
                    Undo if !self.restricted() => vec!["Ctrl".into(), "z".into()],
                    _ => return Err("Action unavailable for this input field".into()),
                };
                self.typing = Typing::default();
                field.apply(self.commit())?;
                if let Some(b) = &mut field.backend {
                    b.chord(&keys)?;
                } else if keys == ["Enter"] {
                    field.sample.push('\n');
                } else {
                    return Ok(keys.join(" + "));
                }
            }
        }
        Ok(String::new())
    }
}
