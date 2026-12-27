use gauss_keyboard::keyboard::Keyboard;
use gauss_mobile_ffi::*;
use serde_json::Value;
use std::{
    ffi::{c_char, CStr, CString},
    ptr,
};

unsafe fn take_json(raw: *mut c_char) -> Value {
    assert!(!raw.is_null(), "expected non-null JSON string");
    let text = CStr::from_ptr(raw).to_str().unwrap().to_owned();
    gauss_mobile_string_free(raw);
    serde_json::from_str(&text).unwrap()
}

#[test]
fn null_pointer_safety() {
    unsafe {
        gauss_mobile_free(ptr::null_mut());
        gauss_mobile_string_free(ptr::null_mut());
        assert!(!gauss_mobile_set_locale(ptr::null_mut(), ptr::null()));
        gauss_mobile_set_sensitive(ptr::null_mut(), true);
        gauss_mobile_set_category(ptr::null_mut(), ptr::null());
        assert!(gauss_mobile_tap(ptr::null_mut(), 10.0, 10.0, 400.0, 200.0).is_null());
        assert!(gauss_mobile_key(ptr::null_mut(), ptr::null()).is_null());
        assert!(gauss_mobile_backspace(ptr::null_mut()).is_null());
        assert!(gauss_mobile_commit(ptr::null_mut()).is_null());
        gauss_mobile_reset(ptr::null_mut());

        let eng = gauss_mobile_new();
        assert!(!eng.is_null());
        assert!(!gauss_mobile_set_locale(eng, ptr::null()));
        assert!(gauss_mobile_key(eng, ptr::null()).is_null());
        gauss_mobile_free(eng);
    }
}

#[test]
fn korean_hangul_composition_and_commit_over_ffi() {
    unsafe {
        let eng = gauss_mobile_new();
        let ko = CString::new("ko").unwrap();
        assert!(gauss_mobile_set_locale(eng, ko.as_ptr()));

        let keys = CString::new("gksrmf").unwrap();
        let ev = take_json(gauss_mobile_key(eng, keys.as_ptr()));
        assert_eq!(ev["preedit"], "한글");

        let committed = take_json(gauss_mobile_commit(eng));
        assert_eq!(committed["commit"], "한글");
        assert_eq!(committed["preedit"], "");

        gauss_mobile_free(eng);
    }
}

#[test]
fn english_dynamic_hit_expansion_and_sensitive_suppression_over_ffi() {
    unsafe {
        let eng = gauss_mobile_new();
        let en = CString::new("en").unwrap();
        assert!(gauss_mobile_set_locale(eng, en.as_ptr()));

        let kb = Keyboard::default();
        let keys = kb.keys(1000.0, 500.0);
        let key_r = keys.iter().find(|k| k.label == "r").unwrap();
        let border_x = key_r.x + key_r.width * 0.06;
        let core_x = key_r.x + key_r.width * 0.50;
        let mid_y = key_r.y + key_r.height * 0.50;

        // Prefix "th" + tap near e/r border -> expands to 'e'
        let th = CString::new("th").unwrap();
        let _ = take_json(gauss_mobile_key(eng, th.as_ptr()));
        let ev = take_json(gauss_mobile_tap(eng, border_x, mid_y, 1000.0, 500.0));
        assert_eq!(ev["commit"], "e");
        assert!(!ev["suggestions"].as_array().unwrap().is_empty());

        // Inner core of 'r' still commits 'r'
        gauss_mobile_reset(eng);
        let _ = take_json(gauss_mobile_key(eng, th.as_ptr()));
        let ev_core = take_json(gauss_mobile_tap(eng, core_x, mid_y, 1000.0, 500.0));
        assert_eq!(ev_core["commit"], "r");

        // Sensitive field disables LM expansion & suggestions
        gauss_mobile_set_sensitive(eng, true);
        let _ = take_json(gauss_mobile_key(eng, th.as_ptr()));
        let ev_priv = take_json(gauss_mobile_tap(eng, border_x, mid_y, 1000.0, 500.0));
        assert_eq!(ev_priv["commit"], "r");
        assert!(ev_priv["suggestions"].as_array().unwrap().is_empty());

        gauss_mobile_free(eng);
    }
}

#[test]
fn japanese_mozc_conversion_over_ffi() {
    unsafe {
        let eng = gauss_mobile_new();
        let ja = CString::new("ja").unwrap();
        assert!(gauss_mobile_set_locale(eng, ja.as_ptr()));

        let nihon = CString::new("nihon").unwrap();
        let ev = take_json(gauss_mobile_key(eng, nihon.as_ptr()));
        let suggestions: Vec<String> = ev["suggestions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        assert!(suggestions.iter().any(|s| s == "日本"), "{suggestions:?}");

        gauss_mobile_reset(eng);
        let pasokon = CString::new("pasokon").unwrap();
        let ev2 = take_json(gauss_mobile_key(eng, pasokon.as_ptr()));
        let suggestions2: Vec<String> = ev2["suggestions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        assert!(
            suggestions2.iter().any(|s| s == "パソコン"),
            "{suggestions2:?}"
        );

        gauss_mobile_free(eng);
    }
}

unsafe extern "system" fn mock_new_string_utf(
    _env: *mut jni::JNIEnv,
    bytes: *const c_char,
) -> jni::JString {
    if bytes.is_null() {
        return ptr::null_mut();
    }
    let s = CStr::from_ptr(bytes).to_owned();
    Box::into_raw(Box::new(s)).cast()
}

unsafe extern "system" fn mock_get_string_utf_chars(
    _env: *mut jni::JNIEnv,
    jstr: jni::JString,
    _is_copy: *mut jni::JBoolean,
) -> *const c_char {
    if jstr.is_null() {
        return ptr::null();
    }
    let s = &*(jstr as *const CString);
    s.as_ptr()
}

unsafe extern "system" fn mock_release_string_utf_chars(
    _env: *mut jni::JNIEnv,
    _jstr: jni::JString,
    _utf: *const c_char,
) {
}

unsafe fn take_jstring_json(jstr: jni::JString) -> Value {
    assert!(!jstr.is_null());
    let boxed = Box::from_raw(jstr as *mut CString);
    let text = boxed.to_str().unwrap();
    serde_json::from_str(text).unwrap()
}

#[test]
fn android_jni_bridge_exports_and_modified_utf8_work_end_to_end() {
    // Verify Modified UTF-8 encodes supplementary emoji as 6-byte surrogate pair + NUL
    let mutf8 = jni::to_modified_utf8("한😀");
    assert_eq!(mutf8.last(), Some(&0));
    assert_eq!(mutf8.len(), 3 + 6 + 1);

    let vtable = jni::JNINativeInterface {
        _reserved: [ptr::null(); 167],
        new_string_utf: Some(mock_new_string_utf),
        get_string_utf_length: None,
        get_string_utf_chars: Some(mock_get_string_utf_chars),
        release_string_utf_chars: Some(mock_release_string_utf_chars),
    };
    let mut env: jni::JNIEnv = &vtable;
    let env_ptr: *mut jni::JNIEnv = &mut env;

    unsafe {
        // Null/zero handle safety
        assert_eq!(
            jni::Java_com_gausskeyboard_GaussNative_setLocale(
                env_ptr,
                ptr::null_mut(),
                0,
                ptr::null_mut()
            ),
            jni::JNI_FALSE
        );
        jni::Java_com_gausskeyboard_GaussNative_destroy(env_ptr, ptr::null_mut(), 0);

        // Full lifecycle: create -> setLocale("ko") -> key("gksrmf") -> commit -> backspace -> reset -> destroy
        let handle = jni::Java_com_gausskeyboard_GaussNative_create(env_ptr, ptr::null_mut());
        assert_ne!(handle, 0);

        let ko = Box::into_raw(Box::new(CString::new("ko").unwrap()));
        assert_eq!(
            jni::Java_com_gausskeyboard_GaussNative_setLocale(
                env_ptr,
                ptr::null_mut(),
                handle,
                ko.cast()
            ),
            jni::JNI_TRUE
        );
        drop(Box::from_raw(ko));

        let text_cat = Box::into_raw(Box::new(CString::new("text").unwrap()));
        jni::Java_com_gausskeyboard_GaussNative_setCategory(
            env_ptr,
            ptr::null_mut(),
            handle,
            text_cat.cast(),
        );
        drop(Box::from_raw(text_cat));

        jni::Java_com_gausskeyboard_GaussNative_setSensitive(
            env_ptr,
            ptr::null_mut(),
            handle,
            jni::JNI_FALSE,
        );

        let keys = Box::into_raw(Box::new(CString::new("gksrmf").unwrap()));
        let ev = take_jstring_json(jni::Java_com_gausskeyboard_GaussNative_key(
            env_ptr,
            ptr::null_mut(),
            handle,
            keys.cast(),
        ));
        drop(Box::from_raw(keys));
        assert_eq!(ev["preedit"], "한글");

        let committed = take_jstring_json(jni::Java_com_gausskeyboard_GaussNative_commit(
            env_ptr,
            ptr::null_mut(),
            handle,
        ));
        assert_eq!(committed["commit"], "한글");

        let bs = take_jstring_json(jni::Java_com_gausskeyboard_GaussNative_backspace(
            env_ptr,
            ptr::null_mut(),
            handle,
        ));
        assert_eq!(bs["backspace"], true);

        let tap_ev = take_jstring_json(jni::Java_com_gausskeyboard_GaussNative_tap(
            env_ptr,
            ptr::null_mut(),
            handle,
            100.0,
            100.0,
            400.0,
            200.0,
        ));
        assert!(tap_ev.is_object());

        jni::Java_com_gausskeyboard_GaussNative_reset(env_ptr, ptr::null_mut(), handle);
        jni::Java_com_gausskeyboard_GaussNative_destroy(env_ptr, ptr::null_mut(), handle);
    }
}

#[test]
fn korean_and_all_locales_work_without_home_or_xdg_data_home() {
    let prev_home = std::env::var_os("HOME");
    let prev_xdg = std::env::var_os("XDG_DATA_HOME");
    std::env::remove_var("HOME");
    std::env::remove_var("XDG_DATA_HOME");

    unsafe {
        let eng = gauss_mobile_new();
        assert!(!eng.is_null());

        let ko = CString::new("ko").unwrap();
        assert!(
            gauss_mobile_set_locale(eng, ko.as_ptr()),
            "Korean locale must succeed when HOME and XDG_DATA_HOME are unset"
        );
        let keys = CString::new("gksrmf").unwrap();
        let ev = take_json(gauss_mobile_key(eng, keys.as_ptr()));
        assert_eq!(ev["preedit"], "한글");

        let committed = take_json(gauss_mobile_commit(eng));
        assert_eq!(committed["commit"], "한글");

        // Verify Arabic, Russian, and Japanese also load cleanly without HOME/XDG_DATA_HOME
        for loc in ["ar", "ru", "ja", "en"] {
            let c_loc = CString::new(loc).unwrap();
            assert!(gauss_mobile_set_locale(eng, c_loc.as_ptr()), "locale {loc}");
        }

        gauss_mobile_free(eng);
    }

    if let Some(v) = prev_home {
        std::env::set_var("HOME", v);
    }
    if let Some(v) = prev_xdg {
        std::env::set_var("XDG_DATA_HOME", v);
    }
}

#[test]
fn list_locales_43_layouts_28_and_dynamic_key_rows_over_ffi() {
    unsafe {
        let locales = take_json(gauss_mobile_list_locales());
        let loc_arr = locales.as_array().unwrap();
        assert_eq!(loc_arr.len(), 43);
        assert!(loc_arr.iter().any(|l| l["id"] == "ar" && l["rtl"] == true));
        assert!(loc_arr
            .iter()
            .any(|l| l["id"] == "ko" && l["mode"] == "korean"));

        let layouts = take_json(gauss_mobile_list_layouts());
        let lay_arr = layouts.as_array().unwrap();
        assert_eq!(lay_arr.len(), 28);
        for item in lay_arr {
            let id = item["id"].as_str().unwrap();
            assert!(
                gauss_keyboard::layouts::Layout::from_id(id).is_some(),
                "unknown layout id {id}"
            );
        }

        let eng = gauss_mobile_new();
        for (loc, lay, expected_label, expected_sub) in [
            ("ko", "dubeolsik", "ㅂ", "1"),
            ("ko", "cheonjiin", "ㅣ", "1"),
            ("ko", "openmoa", "ㅂ", "ㅃ"),
            ("ar", "dubeolsik", "ض", "1"),
            ("ru", "dubeolsik", "й", "1"),
            ("ja", "dubeolsik", "q", "1"),
            ("en", "dubeolsik", "q", "1"),
        ] {
            let c_loc = CString::new(loc).unwrap();
            let c_lay = CString::new(lay).unwrap();
            assert!(gauss_mobile_set_locale(eng, c_loc.as_ptr()));
            assert!(gauss_mobile_set_layout(eng, c_lay.as_ptr()));
            let rows = take_json(gauss_mobile_key_rows(eng, false));
            assert_eq!(
                rows[0][0]["label"].as_str(),
                Some(expected_label),
                "{loc}/{lay}"
            );
            assert_eq!(
                rows[0][0]["sub"].as_str(),
                Some(expected_sub),
                "{loc}/{lay} sub"
            );
        }
        gauss_mobile_free(eng);
    }
}

#[test]
fn swipe_pick_candidate_and_openmoa_drag_over_ffi() {
    unsafe {
        let eng = gauss_mobile_new();
        let en = CString::new("en").unwrap();
        assert!(gauss_mobile_set_locale(eng, en.as_ptr()));

        // Swipe decoding with auto-space
        let trace = CString::new("keuyboaard").unwrap();
        let sw = take_json(gauss_mobile_swipe(eng, trace.as_ptr()));
        assert_eq!(sw["commit"], "keyboard ");

        // Prefix + pick_candidate(0) commits suggestion with delete_count
        let prefix = CString::new("keyb").unwrap();
        let ev = take_json(gauss_mobile_key(eng, prefix.as_ptr()));
        assert!(ev["suggestions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "keyboard"));
        let picked = take_json(gauss_mobile_pick_candidate(eng, 0));
        assert!(!picked["commit"].as_str().unwrap().is_empty());
        assert_eq!(picked["delete_count"], 4);

        // OpenMoa 8-way directional drag: "r" + "R" -> "가", "d" + "U,R,L" -> "왜"
        let ko = CString::new("ko").unwrap();
        let moa = CString::new("openmoa").unwrap();
        assert!(gauss_mobile_set_locale(eng, ko.as_ptr()));
        assert!(gauss_mobile_set_layout(eng, moa.as_ptr()));

        let cons_r = CString::new("r").unwrap();
        let dir_r = CString::new("R").unwrap();
        let moa_ev = take_json(gauss_mobile_openmoa_drag(
            eng,
            cons_r.as_ptr(),
            dir_r.as_ptr(),
        ));
        assert_eq!(moa_ev["preedit"], "가");
        let _ = take_json(gauss_mobile_commit(eng));

        let cons_d = CString::new("d").unwrap();
        let dir_wae = CString::new("U,R,L").unwrap();
        let wae_ev = take_json(gauss_mobile_openmoa_drag(
            eng,
            cons_d.as_ptr(),
            dir_wae.as_ptr(),
        ));
        assert_eq!(wae_ev["preedit"], "왜");

        gauss_mobile_free(eng);
    }
}

#[test]
fn english_swipe_handles_noisy_diagonal_paths() {
    unsafe {
        let eng = gauss_mobile_new();
        let en = CString::new("en").unwrap();
        assert!(gauss_mobile_set_locale(eng, en.as_ptr()));

        for (noisy, expected) in [
            ("tthhee", "the "),
            ("hheeelllo", "hello "),
            ("keuyboaard", "keyboard "),
            ("wwoorrldd", "world "),
        ] {
            let c_path = CString::new(noisy).unwrap();
            let ev = take_json(gauss_mobile_swipe(eng, c_path.as_ptr()));
            assert_eq!(
                ev["commit"].as_str(),
                Some(expected),
                "swipe({noisy}) -> {ev}"
            );
        }
        gauss_mobile_free(eng);
    }
}

#[test]
fn korean_dubeolsik_swipe_decodes_real_korean_words() {
    unsafe {
        let eng = gauss_mobile_new();
        let ko = CString::new("ko").unwrap();
        let dub = CString::new("dubeolsik").unwrap();
        assert!(gauss_mobile_set_locale(eng, ko.as_ptr()));
        assert!(gauss_mobile_set_layout(eng, dub.as_ptr()));

        for (trace, expected) in [
            ("dkssudd", "안녕 "),
            ("tkfkdd", "사랑 "),
            ("rkatkk", "감사 "),
            ("tkrhkk", "사과 "),
        ] {
            let c_path = CString::new(trace).unwrap();
            let ev = take_json(gauss_mobile_swipe(eng, c_path.as_ptr()));
            assert_eq!(
                ev["commit"].as_str(),
                Some(expected),
                "korean swipe({trace}) -> {ev}"
            );
        }
        // OOV/approximate Korean swipe trace still decodes to a valid Hangul word
        let c_oov = CString::new("gksrmmf").unwrap();
        let oov_ev = take_json(gauss_mobile_swipe(eng, c_oov.as_ptr()));
        let oov_commit = oov_ev["commit"].as_str().unwrap().trim();
        assert!(
            !oov_commit.is_empty() && oov_commit.chars().all(|c| ('가'..='힣').contains(&c)),
            "expected Hangul word for gksrmmf, got {oov_ev}"
        );
        gauss_mobile_free(eng);
    }
}

#[test]
fn korean_unmatched_noisy_swipe_never_dumps_garbage_jamo() {
    unsafe {
        let eng = gauss_mobile_new();
        let ko = CString::new("ko").unwrap();
        let dub = CString::new("dubeolsik").unwrap();
        assert!(gauss_mobile_set_locale(eng, ko.as_ptr()));
        assert!(gauss_mobile_set_layout(eng, dub.as_ptr()));

        // Noisy interior brushed keys ("ㄷㄱ쇼ㅗㅓㅏ") must NOT dump stray jamo
        let garbage = CString::new("drtyhjk").unwrap();
        let ev = take_json(gauss_mobile_swipe(eng, garbage.as_ptr()));
        assert_eq!(ev["commit"].as_str(), Some(""), "got {ev}");

        // Short 2-key swipe ("gk") commits a single complete Hangul syllable (no stray jamo)
        let short_ok = CString::new("gk").unwrap();
        let ev2 = take_json(gauss_mobile_swipe(eng, short_ok.as_ptr()));
        let trimmed = ev2["commit"].as_str().unwrap().trim();
        assert!(
            trimmed.chars().count() == 1 && trimmed.chars().all(|c| ('가'..='힣').contains(&c)),
            "got {ev2}"
        );

        gauss_mobile_free(eng);
    }
}

#[test]
fn data_dir_persistence_calibration_reset_and_sensitive_suppression() {
    let unique = std::env::temp_dir().join(format!("gauss-mobile-ffi-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&unique);
    std::fs::create_dir_all(&unique).unwrap();

    unsafe {
        // Null/relative path rejected
        assert!(!gauss_mobile_set_data_dir(ptr::null_mut(), ptr::null()));
        gauss_mobile_reset_calibration(ptr::null_mut());

        let eng = gauss_mobile_new();
        let rel = CString::new("relative/dir").unwrap();
        assert!(!gauss_mobile_set_data_dir(eng, rel.as_ptr()));

        let dir_c = CString::new(unique.to_str().unwrap()).unwrap();
        assert!(gauss_mobile_set_data_dir(eng, dir_c.as_ptr()));

        // Reset calibration succeeds safely
        gauss_mobile_reset_calibration(eng);

        // Typing in sensitive mode must not persist secrets or expose suggestions
        gauss_mobile_set_sensitive(eng, true);
        let secret = CString::new("supersecretpass ").unwrap();
        let ev = take_json(gauss_mobile_key(eng, secret.as_ptr()));
        assert!(ev["suggestions"].as_array().unwrap().is_empty());

        gauss_mobile_free(eng);
    }

    let personal_file = unique.join("personal.json");
    if let Ok(contents) = std::fs::read_to_string(&personal_file) {
        assert!(!contents.contains("supersecretpass"));
    }
    let _ = std::fs::remove_dir_all(&unique);
}

#[test]
fn voice_cleanup_register_prompt_and_sensitive_suppression() {
    unsafe {
        let eng = gauss_mobile_new();
        let text = CString::new("음… 어제 어머니랑 회의했습니다").unwrap();
        let polite = CString::new("polite").unwrap();
        let formal = CString::new("formal").unwrap();
        let inline = CString::new("inline").unwrap();

        let res = take_json(gauss_mobile_voice_cleanup(
            eng,
            text.as_ptr(),
            polite.as_ptr(),
            inline.as_ptr(),
            true,
        ));
        assert_eq!(res["allowed"], true);
        assert_eq!(res["text"], "어제 어머니랑 회의했습니다");
        assert!(res["prompt"].as_str().unwrap().contains("해요체"));
        assert!(!res["feedback"].as_str().unwrap().is_empty());

        let res_formal = take_json(gauss_mobile_voice_cleanup(
            eng,
            text.as_ptr(),
            formal.as_ptr(),
            inline.as_ptr(),
            true,
        ));
        assert_eq!(res_formal["allowed"], true);
        assert!(res_formal["prompt"].as_str().unwrap().contains("합쇼체"));

        // Sensitive field blocks voice cleanup completely
        gauss_mobile_set_sensitive(eng, true);
        let blocked = take_json(gauss_mobile_voice_cleanup(
            eng,
            text.as_ptr(),
            polite.as_ptr(),
            inline.as_ptr(),
            true,
        ));
        assert_eq!(blocked["allowed"], false);
        assert_eq!(blocked["text"], "");
        assert_eq!(blocked["prompt"], "");
        assert_eq!(
            blocked["feedback"],
            "민감한 입력란에서는 음성 정리가 차단됩니다"
        );

        gauss_mobile_free(eng);
    }
}
