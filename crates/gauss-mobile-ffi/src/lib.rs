//! Pure-Rust panic-safe C-ABI & Android JNI mobile core for iOS (UIInputViewController) and
//! Android (InputMethodService). Zero GPUI, zero Wayland, zero X11, zero C++.
pub mod catalog;
pub mod jni;
use gauss_keyboard::{
    keyboard::{Action, Keyboard},
    layouts::{Layout, LayoutComposer, OpenMoaDir, OpenMoaGesture},
    runtime::{Edit, Session},
    settings::Settings,
    voice::{
        cleanup_deterministic, compile_voice_prompt, sanitize_voice_output, Style, VoiceFormat,
        VoiceRegister, VoiceStyleConfig,
    },
};
pub use jni::*;
use serde::Serialize;
use std::{
    ffi::{c_char, CStr, CString},
    panic::{catch_unwind, AssertUnwindSafe},
    ptr,
};

#[derive(Serialize)]
struct MobileEvent {
    commit: String,
    preedit: String,
    backspace: bool,
    delete_count: usize,
    suggestions: Vec<String>,
}

#[derive(Serialize)]
struct VoiceCleanupResult {
    allowed: bool,
    text: String,
    prompt: String,
    feedback: &'static str,
}

pub struct GaussMobileEngine {
    session: Session,
    keyboard: Keyboard,
    locale: String,
    layout: String,
    category: String,
    sensitive: bool,
    focus_id: u64,
    latin_prefix: String,
    last_candidates: Vec<String>,
}

impl GaussMobileEngine {
    fn new() -> Self {
        let mut languages = vec!["en".to_owned(), "ko".to_owned()];
        for loc in gauss_keyboard::language::catalogue() {
            if !languages.iter().any(|id| id == loc.id) {
                languages.push(loc.id.to_owned());
            }
        }
        let settings = Settings {
            languages,
            ..Settings::default()
        };
        let mut session = Session::new(settings);
        session.focus(1, "mobile", "text", false);
        let mut keyboard = Keyboard::default();
        keyboard.set_locale("en");
        keyboard.set_touch_context("mobile", "en", false);
        Self {
            session,
            keyboard,
            locale: "en".into(),
            layout: "dubeolsik".into(),
            category: "text".into(),
            sensitive: false,
            focus_id: 1,
            latin_prefix: String::new(),
            last_candidates: Vec::new(),
        }
    }

    fn refocus(&mut self) {
        self.focus_id = self.focus_id.wrapping_add(1).max(1);
        self.latin_prefix.clear();
        self.last_candidates.clear();
        self.session
            .focus(self.focus_id, "mobile", &self.category, self.sensitive);
        let _ = self.session.set_language(&self.locale);
        let _ = self.session.set_layout(&self.layout);
        self.keyboard
            .set_touch_context("mobile", &self.locale, self.sensitive);
    }

    fn set_locale(&mut self, locale: &str) -> bool {
        if self.session.set_language(locale).is_err() {
            return false;
        }
        self.locale = locale.to_owned();
        self.latin_prefix.clear();
        self.keyboard.set_locale(locale);
        self.keyboard
            .set_touch_context("mobile", &self.locale, self.sensitive);
        true
    }

    fn set_layout(&mut self, layout: &str) -> bool {
        if self.session.set_layout(layout).is_err() {
            return false;
        }
        self.layout = layout.to_owned();
        true
    }

    fn set_data_dir(&mut self, dir: &str) -> bool {
        let path = std::path::Path::new(dir);
        if dir.is_empty() || !path.is_absolute() {
            return false;
        }
        self.session
            .enable_personal_at(path.join("personal.json"))
            .is_ok()
    }

    fn reset_calibration(&mut self) {
        self.keyboard.reset_calibration();
    }

    fn voice_cleanup(
        &self,
        text: &str,
        register: &str,
        format: &str,
        filler_cleanup: bool,
    ) -> String {
        if self.sensitive || self.session.restricted() {
            return serde_json::to_string(&VoiceCleanupResult {
                allowed: false,
                text: String::new(),
                prompt: String::new(),
                feedback: "민감한 입력란에서는 음성 정리가 차단됩니다",
            })
            .unwrap_or_else(|_| {
                "{\"allowed\":false,\"text\":\"\",\"prompt\":\"\",\"feedback\":\"\"}".into()
            });
        }
        let reg = match register.to_ascii_lowercase().as_str() {
            "casual" => VoiceRegister::Casual,
            "polite" => VoiceRegister::Polite,
            "formal" => VoiceRegister::Formal,
            "brief" => VoiceRegister::Brief,
            _ => VoiceRegister::Raw,
        };
        let fmt = match format.to_ascii_lowercase().as_str() {
            "paragraph" => VoiceFormat::Paragraph,
            "bullets" => VoiceFormat::Bullets,
            _ => VoiceFormat::Inline,
        };
        let scope = if matches!(reg, VoiceRegister::Raw) && !filler_cleanup {
            Style::Literal
        } else {
            Style::Whole
        };
        let cfg = VoiceStyleConfig {
            scope,
            register: reg,
            format: fmt,
            filler_cleanup,
        }
        .effective();
        let cleaned = cleanup_deterministic(text, cfg);
        let sanitized = sanitize_voice_output(&cleaned, cfg, false).unwrap_or_default();
        let prompt = compile_voice_prompt(cfg);
        let feedback = cfg.feedback(false);
        serde_json::to_string(&VoiceCleanupResult {
            allowed: true,
            text: sanitized,
            prompt,
            feedback,
        })
        .unwrap_or_else(|_| {
            "{\"allowed\":true,\"text\":\"\",\"prompt\":\"\",\"feedback\":\"\"}".into()
        })
    }

    fn key_rows(&self, shifted: bool) -> String {
        catalog::key_rows_json(&self.locale, &self.layout, shifted)
    }

    fn set_sensitive(&mut self, sensitive: bool) {
        if self.sensitive != sensitive {
            self.sensitive = sensitive;
            self.refocus();
        }
    }

    fn set_category(&mut self, category: &str) {
        if self.category != category {
            self.category = category.to_owned();
            self.refocus();
        }
    }

    fn event_json(&mut self, edit: Edit, delete_count: usize) -> String {
        let suggestions = if self.sensitive {
            Vec::new()
        } else if self.session.allows_static_conversion() {
            self.session.candidates()
        } else if !self.latin_prefix.is_empty() {
            self.session.suggest(&self.latin_prefix)
        } else if !self.session.candidates().is_empty() {
            self.session.candidates()
        } else {
            Vec::new()
        };
        self.last_candidates = suggestions.clone();
        serde_json::to_string(&MobileEvent {
            commit: edit.commit,
            preedit: edit.preedit,
            backspace: edit.backspace,
            delete_count,
            suggestions,
        })
        .unwrap_or_else(|_| {
            "{\"commit\":\"\",\"preedit\":\"\",\"backspace\":false,\"delete_count\":0,\"suggestions\":[]}".into()
        })
    }

    fn swipe(&mut self, path: &str) -> String {
        if self.sensitive || !self.session.allows_lm_hit_expansion() || path.is_empty() {
            return self.event_json(Edit::default(), 0);
        }
        self.latin_prefix.clear();

        // Deduplicate consecutive identical characters and lowercase ASCII
        let mut deduped = String::with_capacity(path.len());
        let mut prev: Option<char> = None;
        for ch in path.chars() {
            let norm = if ch.is_ascii_alphabetic() {
                ch.to_ascii_lowercase()
            } else {
                ch
            };
            if prev != Some(norm) {
                deduped.push(norm);
                prev = Some(norm);
            }
        }
        if deduped.is_empty() {
            return self.event_json(Edit::default(), 0);
        }

        let mut committed = String::new();
        let mut preedit = String::new();
        let _ = self.session.dispatch(
            Action::Glide(deduped.clone()),
            None,
            &mut committed,
            &mut preedit,
        );

        let needs_space = !matches!(self.locale.as_str(), "ja" | "pinyin" | "chewing" | "th");
        if committed.is_empty() {
            // Fallback 1: direct suggestion match on deduped path (covers wrong-IME / Korean / short words)
            let sugg = self.session.suggest(&deduped);
            if let Some(top) = sugg.first() {
                committed = if needs_space {
                    format!("{top} ")
                } else {
                    top.clone()
                };
            } else if self.session.is_korean() && deduped.chars().count() <= 3 {
                // Fallback 2: only allow short (<=3 key) Korean swipes that form a single complete
                // Hangul syllable (e.g. "gk" -> "하", "ghk" -> "화"). Never dump raw brushed jamo.
                let layout = Layout::from_id(&self.layout).unwrap_or(Layout::Dubeolsik);
                let mut comp = LayoutComposer::new(layout);
                for ch in deduped.chars() {
                    comp.push(ch);
                }
                let text = comp.text();
                let mut chs = text.chars();
                if let (Some(ch), None) = (chs.next(), chs.next()) {
                    if ('가'..='힣').contains(&ch) {
                        committed = format!("{text} ");
                    }
                }
            }
        }
        self.event_json(
            Edit {
                commit: committed,
                preedit,
                backspace: false,
            },
            0,
        )
    }

    fn pick_candidate(&mut self, index: usize) -> String {
        if self.sensitive {
            return self.event_json(Edit::default(), 0);
        }
        let Some(cand) = self
            .last_candidates
            .get(index)
            .cloned()
            .or_else(|| self.session.candidates().get(index).cloned())
        else {
            return self.event_json(Edit::default(), 0);
        };
        let delete_count = if self.session.allows_static_conversion() || self.session.is_korean() {
            0
        } else {
            self.latin_prefix.chars().count()
        };
        self.latin_prefix.clear();
        let mut committed = String::new();
        let mut preedit = String::new();
        let _ = self.session.dispatch(
            Action::SelectSuggestion(cand.clone()),
            None,
            &mut committed,
            &mut preedit,
        );
        if committed.is_empty() && !cand.is_empty() {
            let needs_space = !matches!(self.locale.as_str(), "ja" | "pinyin" | "chewing" | "th")
                && self.session.allows_lm_hit_expansion();
            committed = if needs_space {
                format!("{cand} ")
            } else {
                cand
            };
        }
        self.event_json(
            Edit {
                commit: committed,
                preedit,
                backspace: false,
            },
            delete_count,
        )
    }

    fn openmoa_drag(&mut self, consonant: &str, dirs: &str) -> String {
        if self.locale != "ko" {
            let _ = self.set_locale("ko");
        }
        if self.layout != "openmoa" {
            let _ = self.set_layout("openmoa");
        }
        let mut gesture = OpenMoaGesture::new();
        for tok in dirs
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
        {
            let dir = match tok.to_ascii_uppercase().as_str() {
                "R" => Some(OpenMoaDir::Right),
                "L" => Some(OpenMoaDir::Left),
                "U" => Some(OpenMoaDir::Up),
                "D" => Some(OpenMoaDir::Down),
                "UR" => Some(OpenMoaDir::UpRight),
                "UL" => Some(OpenMoaDir::UpLeft),
                "DR" => Some(OpenMoaDir::DownRight),
                "DL" => Some(OpenMoaDir::DownLeft),
                _ => None,
            };
            if let Some(d) = dir {
                gesture.push_dir(d);
            }
        }
        let mut seq = String::with_capacity(consonant.len() + gesture.tokens().len());
        seq.push_str(consonant);
        seq.push_str(gesture.tokens());
        self.push_str(&seq)
    }

    fn push_str(&mut self, text: &str) -> String {
        let mut combined = Edit::default();
        for ch in text.chars() {
            let edit = self.session.push(ch);
            combined.commit.push_str(&edit.commit);
            combined.preedit = edit.preedit;
            combined.backspace |= edit.backspace;
            if !self.sensitive
                && !self.session.is_korean()
                && !self.session.allows_static_conversion()
                && ch.is_alphabetic()
            {
                self.latin_prefix.push(ch);
            } else {
                self.latin_prefix.clear();
            }
        }
        self.event_json(combined, 0)
    }

    fn tap(&mut self, x: f32, y: f32, width: f32, height: f32) -> String {
        if !x.is_finite() || !y.is_finite() || width <= 0.0 || height <= 0.0 {
            return self.event_json(Edit::default(), 0);
        }
        let keys = self.keyboard.keys(width, height);
        let prefix = self.latin_prefix.clone();
        let allow_lm = self.session.allows_lm_hit_expansion();
        let prior = |cands: &[char]| {
            self.session
                .next_char_priors(&prefix, cands)
                .unwrap_or_default()
        };
        let idx = self.keyboard.resolve_tap(
            &keys,
            width,
            height,
            x,
            y,
            if allow_lm { Some(&prior) } else { None },
        );
        let Some(idx) = idx else {
            return self.event_json(Edit::default(), 0);
        };
        let label = keys[idx].label.clone();
        match label.as_str() {
            "Backspace" => self.backspace(),
            "Space" => self.push_str(" "),
            "Enter" => self.push_str("\n"),
            s if s.chars().count() == 1 => self.push_str(s),
            _ => self.event_json(Edit::default(), 0),
        }
    }

    fn backspace(&mut self) -> String {
        self.latin_prefix.pop();
        let edit = self.session.backspace();
        self.event_json(edit, 0)
    }

    fn commit(&mut self) -> String {
        self.latin_prefix.clear();
        let edit = self.session.commit();
        self.event_json(edit, 0)
    }

    fn reset(&mut self) {
        self.latin_prefix.clear();
        self.refocus();
    }
}

fn into_c_string(s: String) -> *mut c_char {
    CString::new(s)
        .map(CString::into_raw)
        .unwrap_or(ptr::null_mut())
}

unsafe fn str_arg<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    CStr::from_ptr(ptr).to_str().ok()
}

#[no_mangle]
pub extern "C" fn gauss_mobile_new() -> *mut GaussMobileEngine {
    catch_unwind(|| Box::into_raw(Box::new(GaussMobileEngine::new()))).unwrap_or(ptr::null_mut())
}

/// # Safety
/// `ptr` must be null or a pointer previously returned by `gauss_mobile_new` and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_free(ptr: *mut GaussMobileEngine) {
    if !ptr.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(Box::from_raw(ptr));
        }));
    }
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`; `locale_utf8` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_set_locale(
    ptr: *mut GaussMobileEngine,
    locale_utf8: *const c_char,
) -> bool {
    let Some(engine) = ptr.as_mut() else {
        return false;
    };
    let Some(locale) = str_arg(locale_utf8) else {
        return false;
    };
    catch_unwind(AssertUnwindSafe(|| engine.set_locale(locale))).unwrap_or(false)
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`; `layout_utf8` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_set_layout(
    ptr: *mut GaussMobileEngine,
    layout_utf8: *const c_char,
) -> bool {
    let Some(engine) = ptr.as_mut() else {
        return false;
    };
    let Some(layout) = str_arg(layout_utf8) else {
        return false;
    };
    catch_unwind(AssertUnwindSafe(|| engine.set_layout(layout))).unwrap_or(false)
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_set_sensitive(
    ptr: *mut GaussMobileEngine,
    is_sensitive: bool,
) {
    if let Some(engine) = ptr.as_mut() {
        let _ = catch_unwind(AssertUnwindSafe(|| engine.set_sensitive(is_sensitive)));
    }
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`; `category_utf8` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_set_category(
    ptr: *mut GaussMobileEngine,
    category_utf8: *const c_char,
) {
    let Some(engine) = ptr.as_mut() else {
        return;
    };
    let Some(cat) = str_arg(category_utf8) else {
        return;
    };
    let _ = catch_unwind(AssertUnwindSafe(|| engine.set_category(cat)));
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_tap(
    ptr: *mut GaussMobileEngine,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) -> *mut c_char {
    let Some(engine) = ptr.as_mut() else {
        return ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| {
        into_c_string(engine.tap(x, y, width, height))
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`; `key_utf8` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_key(
    ptr: *mut GaussMobileEngine,
    key_utf8: *const c_char,
) -> *mut c_char {
    let Some(engine) = ptr.as_mut() else {
        return ptr::null_mut();
    };
    let Some(key) = str_arg(key_utf8) else {
        return ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| into_c_string(engine.push_str(key))))
        .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_backspace(ptr: *mut GaussMobileEngine) -> *mut c_char {
    let Some(engine) = ptr.as_mut() else {
        return ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| into_c_string(engine.backspace()))).unwrap_or(ptr::null_mut())
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_commit(ptr: *mut GaussMobileEngine) -> *mut c_char {
    let Some(engine) = ptr.as_mut() else {
        return ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| into_c_string(engine.commit()))).unwrap_or(ptr::null_mut())
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_reset(ptr: *mut GaussMobileEngine) {
    if let Some(engine) = ptr.as_mut() {
        let _ = catch_unwind(AssertUnwindSafe(|| engine.reset()));
    }
}

/// # Safety
/// `str_ptr` must be null or a pointer previously returned by a `gauss_mobile_*` function.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_string_free(str_ptr: *mut c_char) {
    if !str_ptr.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(CString::from_raw(str_ptr));
        }));
    }
}

#[no_mangle]
pub extern "C" fn gauss_mobile_list_locales() -> *mut c_char {
    catch_unwind(|| into_c_string(catalog::list_locales_json())).unwrap_or(ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn gauss_mobile_list_layouts() -> *mut c_char {
    catch_unwind(|| into_c_string(catalog::list_layouts_json())).unwrap_or(ptr::null_mut())
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_key_rows(
    ptr: *mut GaussMobileEngine,
    shifted: bool,
) -> *mut c_char {
    let Some(engine) = ptr.as_ref() else {
        return ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| into_c_string(engine.key_rows(shifted))))
        .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`; `path_utf8` must be a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_swipe(
    ptr: *mut GaussMobileEngine,
    path_utf8: *const c_char,
) -> *mut c_char {
    let Some(engine) = ptr.as_mut() else {
        return ptr::null_mut();
    };
    let Some(path) = str_arg(path_utf8) else {
        return ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| into_c_string(engine.swipe(path)))).unwrap_or(ptr::null_mut())
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_pick_candidate(
    ptr: *mut GaussMobileEngine,
    index: usize,
) -> *mut c_char {
    let Some(engine) = ptr.as_mut() else {
        return ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| {
        into_c_string(engine.pick_candidate(index))
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`; `consonant_utf8` and `dirs_utf8` must be valid NUL-terminated C strings.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_openmoa_drag(
    ptr: *mut GaussMobileEngine,
    consonant_utf8: *const c_char,
    dirs_utf8: *const c_char,
) -> *mut c_char {
    let Some(engine) = ptr.as_mut() else {
        return ptr::null_mut();
    };
    let Some(consonant) = str_arg(consonant_utf8) else {
        return ptr::null_mut();
    };
    let Some(dirs) = str_arg(dirs_utf8) else {
        return ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| {
        into_c_string(engine.openmoa_drag(consonant, dirs))
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`; `dir_utf8` must be a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_set_data_dir(
    ptr: *mut GaussMobileEngine,
    dir_utf8: *const c_char,
) -> bool {
    let Some(engine) = ptr.as_mut() else {
        return false;
    };
    let Some(dir) = str_arg(dir_utf8) else {
        return false;
    };
    catch_unwind(AssertUnwindSafe(|| engine.set_data_dir(dir))).unwrap_or(false)
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_reset_calibration(ptr: *mut GaussMobileEngine) {
    if let Some(engine) = ptr.as_mut() {
        let _ = catch_unwind(AssertUnwindSafe(|| engine.reset_calibration()));
    }
}

/// # Safety
/// `ptr` must be null or a valid pointer from `gauss_mobile_new`; string args must be valid NUL-terminated C strings.
#[no_mangle]
pub unsafe extern "C" fn gauss_mobile_voice_cleanup(
    ptr: *mut GaussMobileEngine,
    text_utf8: *const c_char,
    register_utf8: *const c_char,
    format_utf8: *const c_char,
    filler_cleanup: bool,
) -> *mut c_char {
    let Some(engine) = ptr.as_ref() else {
        return ptr::null_mut();
    };
    let Some(text) = str_arg(text_utf8) else {
        return ptr::null_mut();
    };
    let register = str_arg(register_utf8).unwrap_or("raw");
    let format = str_arg(format_utf8).unwrap_or("inline");
    catch_unwind(AssertUnwindSafe(|| {
        into_c_string(engine.voice_cleanup(text, register, format, filler_cleanup))
    }))
    .unwrap_or(ptr::null_mut())
}
