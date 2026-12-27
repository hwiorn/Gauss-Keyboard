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
