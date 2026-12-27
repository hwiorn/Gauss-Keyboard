//! Minimal, zero-dependency, pure-Rust Android JNI bridge matching
//! `com.gausskeyboard.GaussNative` in `GaussInputMethodService.kt`.
//! Zero external JNI crates, zero C++ runtime, panic-safe via `catch_unwind`.
#![allow(non_snake_case)]

use crate::{
    gauss_mobile_backspace, gauss_mobile_commit, gauss_mobile_free, gauss_mobile_key,
    gauss_mobile_key_rows, gauss_mobile_list_layouts, gauss_mobile_list_locales, gauss_mobile_new,
    gauss_mobile_openmoa_drag, gauss_mobile_pick_candidate, gauss_mobile_reset,
    gauss_mobile_reset_calibration, gauss_mobile_set_category, gauss_mobile_set_data_dir,
    gauss_mobile_set_layout, gauss_mobile_set_locale, gauss_mobile_set_sensitive,
    gauss_mobile_string_free, gauss_mobile_swipe, gauss_mobile_tap, gauss_mobile_voice_cleanup,
    GaussMobileEngine,
};
use std::{
    ffi::{c_char, c_void, CStr, CString},
    panic::{catch_unwind, AssertUnwindSafe},
    ptr,
};

pub type JBoolean = u8;
pub type JFloat = f32;
pub type JLong = i64;
pub type JObject = *mut c_void;
pub type JClass = JObject;
pub type JString = JObject;
pub type JNIEnv = *const JNINativeInterface;

pub const JNI_FALSE: JBoolean = 0;
pub const JNI_TRUE: JBoolean = 1;

/// Subset of the standard JNI `JNINativeInterface` function table (JNI 1.1+ / Android NDK).
/// Exact slot indices per JNI spec:
/// - 167: `NewStringUTF`
/// - 168: `GetStringUTFLength`
/// - 169: `GetStringUTFChars`
/// - 170: `ReleaseStringUTFChars`
#[repr(C)]
pub struct JNINativeInterface {
    pub _reserved: [*const c_void; 167],
    pub new_string_utf: Option<unsafe extern "system" fn(*mut JNIEnv, *const c_char) -> JString>,
    pub get_string_utf_length: Option<unsafe extern "system" fn(*mut JNIEnv, JString) -> i32>,
    pub get_string_utf_chars:
        Option<unsafe extern "system" fn(*mut JNIEnv, JString, *mut JBoolean) -> *const c_char>,
    pub release_string_utf_chars:
        Option<unsafe extern "system" fn(*mut JNIEnv, JString, *const c_char)>,
}

/// Converts Rust UTF-8 to NUL-terminated Modified UTF-8 (CESU-8 surrogate pairs for > U+FFFF)
/// as required by JNI `NewStringUTF` (including Android ART CheckJNI).
pub fn to_modified_utf8(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() + 1);
    for ch in s.chars() {
        let cp = ch as u32;
        if cp == 0 {
            out.push(0xC0);
            out.push(0x80);
        } else if cp <= 0xFFFF {
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        } else {
            let mut units = [0u16; 2];
            for u in ch.encode_utf16(&mut units) {
                let u = *u as u32;
                out.push(0xE0 | ((u >> 12) as u8 & 0x0F));
                out.push(0x80 | ((u >> 6) as u8 & 0x3F));
                out.push(0x80 | (u as u8 & 0x3F));
            }
        }
    }
    out.push(0);
    out
}

unsafe fn jstring_to_cstring(env: *mut JNIEnv, jstr: JString) -> Option<CString> {
    if env.is_null() || jstr.is_null() {
        return None;
    }
    let vtable = (*env).as_ref()?;
    let get = vtable.get_string_utf_chars?;
    let release = vtable.release_string_utf_chars?;
    let raw = get(env, jstr, ptr::null_mut());
    if raw.is_null() {
        return None;
    }
    let copied = CStr::from_ptr(raw).to_owned();
    release(env, jstr, raw);
    Some(copied)
}

unsafe fn cstring_to_jstring(env: *mut JNIEnv, raw: *mut c_char) -> JString {
    if raw.is_null() {
        return ptr::null_mut();
    }
    let text = CStr::from_ptr(raw).to_string_lossy().into_owned();
    gauss_mobile_string_free(raw);
    if env.is_null() {
        return ptr::null_mut();
    }
    let Some(vtable) = (*env).as_ref() else {
        return ptr::null_mut();
    };
    let Some(new_utf) = vtable.new_string_utf else {
        return ptr::null_mut();
    };
    let mutf8 = to_modified_utf8(&text);
    new_utf(env, mutf8.as_ptr().cast())
}

fn handle_to_ptr(handle: JLong) -> *mut GaussMobileEngine {
    if handle == 0 {
        ptr::null_mut()
    } else {
        handle as usize as *mut GaussMobileEngine
    }
}

#[no_mangle]
pub extern "system" fn Java_com_gausskeyboard_GaussNative_create(
    _env: *mut JNIEnv,
    _class: JClass,
) -> JLong {
    catch_unwind(|| gauss_mobile_new() as usize as JLong).unwrap_or(0)
}

/// # Safety
/// `handle` must be 0 or a handle previously returned by `Java_com_gausskeyboard_GaussNative_create`.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_destroy(
    _env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        gauss_mobile_free(handle_to_ptr(handle));
    }));
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_setLocale(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
    locale: JString,
) -> JBoolean {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(c_locale) = jstring_to_cstring(env, locale) else {
            return JNI_FALSE;
        };
        if gauss_mobile_set_locale(handle_to_ptr(handle), c_locale.as_ptr()) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    }))
    .unwrap_or(JNI_FALSE)
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_setLayout(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
    layout: JString,
) -> JBoolean {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(c_layout) = jstring_to_cstring(env, layout) else {
            return JNI_FALSE;
        };
        if gauss_mobile_set_layout(handle_to_ptr(handle), c_layout.as_ptr()) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    }))
    .unwrap_or(JNI_FALSE)
}

/// # Safety
/// `handle` must be 0 or a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_setSensitive(
    _env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
    sensitive: JBoolean,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        gauss_mobile_set_sensitive(handle_to_ptr(handle), sensitive != JNI_FALSE);
    }));
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_setCategory(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
    category: JString,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(c_cat) = jstring_to_cstring(env, category) {
            gauss_mobile_set_category(handle_to_ptr(handle), c_cat.as_ptr());
        }
    }));
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_tap(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
    x: JFloat,
    y: JFloat,
    width: JFloat,
    height: JFloat,
) -> JString {
    catch_unwind(AssertUnwindSafe(|| {
        let raw = gauss_mobile_tap(handle_to_ptr(handle), x, y, width, height);
        cstring_to_jstring(env, raw)
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_key(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
    key: JString,
) -> JString {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(c_key) = jstring_to_cstring(env, key) else {
            return ptr::null_mut();
        };
        let raw = gauss_mobile_key(handle_to_ptr(handle), c_key.as_ptr());
        cstring_to_jstring(env, raw)
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_backspace(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
) -> JString {
    catch_unwind(AssertUnwindSafe(|| {
        let raw = gauss_mobile_backspace(handle_to_ptr(handle));
        cstring_to_jstring(env, raw)
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_commit(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
) -> JString {
    catch_unwind(AssertUnwindSafe(|| {
        let raw = gauss_mobile_commit(handle_to_ptr(handle));
        cstring_to_jstring(env, raw)
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `handle` must be 0 or a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_reset(
    _env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        gauss_mobile_reset(handle_to_ptr(handle));
    }));
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null).
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_listLocales(
    env: *mut JNIEnv,
    _class: JClass,
) -> JString {
    catch_unwind(AssertUnwindSafe(|| {
        cstring_to_jstring(env, gauss_mobile_list_locales())
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null).
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_listLayouts(
    env: *mut JNIEnv,
    _class: JClass,
) -> JString {
    catch_unwind(AssertUnwindSafe(|| {
        cstring_to_jstring(env, gauss_mobile_list_layouts())
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_keyRows(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
    shifted: JBoolean,
) -> JString {
    catch_unwind(AssertUnwindSafe(|| {
        let raw = gauss_mobile_key_rows(handle_to_ptr(handle), shifted != JNI_FALSE);
        cstring_to_jstring(env, raw)
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_swipe(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
    path: JString,
) -> JString {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(c_path) = jstring_to_cstring(env, path) else {
            return ptr::null_mut();
        };
        let raw = gauss_mobile_swipe(handle_to_ptr(handle), c_path.as_ptr());
        cstring_to_jstring(env, raw)
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_pickCandidate(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
    index: i32,
) -> JString {
    catch_unwind(AssertUnwindSafe(|| {
        if index < 0 {
            return ptr::null_mut();
        }
        let raw = gauss_mobile_pick_candidate(handle_to_ptr(handle), index as usize);
        cstring_to_jstring(env, raw)
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_openmoaDrag(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
    consonant: JString,
    dirs: JString,
) -> JString {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(c_cons) = jstring_to_cstring(env, consonant) else {
            return ptr::null_mut();
        };
        let Some(c_dirs) = jstring_to_cstring(env, dirs) else {
            return ptr::null_mut();
        };
        let raw =
            gauss_mobile_openmoa_drag(handle_to_ptr(handle), c_cons.as_ptr(), c_dirs.as_ptr());
        cstring_to_jstring(env, raw)
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_setDataDir(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
    dir: JString,
) -> JBoolean {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(c_dir) = jstring_to_cstring(env, dir) else {
            return JNI_FALSE;
        };
        if gauss_mobile_set_data_dir(handle_to_ptr(handle), c_dir.as_ptr()) {
            JNI_TRUE
        } else {
            JNI_FALSE
        }
    }))
    .unwrap_or(JNI_FALSE)
}

/// # Safety
/// `handle` must be 0 or a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_resetCalibration(
    _env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        gauss_mobile_reset_calibration(handle_to_ptr(handle));
    }));
}

/// # Safety
/// `env` must be a valid `JNIEnv*` (or null) and `handle` a valid engine handle.
#[no_mangle]
pub unsafe extern "system" fn Java_com_gausskeyboard_GaussNative_voiceCleanup(
    env: *mut JNIEnv,
    _class: JClass,
    handle: JLong,
    text: JString,
    register: JString,
    format: JString,
    filler_cleanup: JBoolean,
) -> JString {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(c_text) = jstring_to_cstring(env, text) else {
            return ptr::null_mut();
        };
        let c_reg =
            jstring_to_cstring(env, register).unwrap_or_else(|| CString::new("raw").unwrap());
        let c_fmt =
            jstring_to_cstring(env, format).unwrap_or_else(|| CString::new("inline").unwrap());
        let raw = gauss_mobile_voice_cleanup(
            handle_to_ptr(handle),
            c_text.as_ptr(),
            c_reg.as_ptr(),
            c_fmt.as_ptr(),
            filler_cleanup != JNI_FALSE,
        );
        cstring_to_jstring(env, raw)
    }))
    .unwrap_or(ptr::null_mut())
}
