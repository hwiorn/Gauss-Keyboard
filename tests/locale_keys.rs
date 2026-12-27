use gauss_keyboard::keyboard::{Action, Key, Keyboard, Pointer};
use gauss_keyboard::locale::{catalogue, Mode};
fn hit(k: &mut Keyboard, key: &Key) {
    let (x, y) = (key.x + key.width / 2., key.y + key.height / 2.);
    let mut pointer = Pointer::default();
    pointer.down(k, 1000., 500., x, y, 0);
    assert_eq!(pointer.up(k, x, y, 90), [Action::Text(key.label.clone())]);
}
#[test]
fn native_taps_match_labels_for_every_direct_locale() {
    for locale in catalogue().iter().filter(|l| l.mode == Mode::Direct) {
        let mut k = Keyboard::default();
        assert!(k.set_locale(locale.id));
        for shift in [false, true] {
            k.hold("Shift", shift);
            let keys = k.keys(1000., 500.);
            for letter in "qwertyuiopasdfghjklzxcvbnm".chars() {
                let expected = locale.key(letter, shift).unwrap().to_string();
                hit(&mut k, keys.iter().find(|p| p.label == expected).unwrap());
            }
        }
        k.hold("Shift", false);
        for (i, extra) in locale.extras().chars().enumerate() {
            if i > 0 && i % 9 == 0 {
                k.tap("…");
            }
            let keys = k.keys(1000., 500.);
            hit(
                &mut k,
                keys.iter().find(|k| k.label == extra.to_string()).unwrap(),
            );
        }
    }
}
#[test]
fn conversion_planes_and_unknown_ids() {
    let mut k = Keyboard::default();
    for (id, letter) in [
        ("chewing", "ㄅ"),
        ("chewing", "ㄧ"),
        ("pinyin", "q"),
        ("ja", "a"),
        ("ja", "あ"),
        ("ar", "ض"),
        ("he", "ש"),
    ] {
        assert!(k.set_locale(id));
        let keys = k.keys(1000., 500.);
        hit(&mut k, keys.iter().find(|key| key.label == letter).unwrap());
    }
    assert!(!k.set_locale("invalid"));
}

fn click(k: &mut Keyboard, label: &str) -> Vec<Action> {
    let key = k
        .keys(360., 260.)
        .into_iter()
        .find(|key| key.label == label)
        .unwrap_or_else(|| panic!("missing {label}"));
    let (x, y) = (key.x + key.width / 2., key.y + key.height / 2.);
    assert_eq!(k.hit_test(360., 260., x, y).as_deref(), Some(label));
    let mut p = Pointer::default();
    p.down(k, 360., 260., x, y, 0);
    p.up(k, x, y, 75)
}

#[test]
fn reachable_mobile_text() {
    for (id, text) in [
        ("fa", "خانهٔ أةًٌٍّ ۰۱۲۳۴۵۶۷۸۹،؛؟"),
        ("ar", "هٰذا ٠١٢٣٤٥٦٧٨٩،؛؟"),
        ("th", "ฆ ฤดู กรุงเทพฯ ฦฺๅํ๎ ๐๑๒๓๔๕๖๗๘๙"),
        ("fi", "ŠšŽž"),
        ("nb", "àéòóô"),
        ("sv", "àé"),
        ("pt", "ò"),
        ("uk", "пʼять"),
        ("nl", "i\u{301}j\u{301}"),
        ("fr", "l’été…"),
        ("he", "ךםןףץ"),
        ("en", "if (x == 'y') { a[0] = 1; } \"\\|~^_*<>"),
    ] {
        let mut k = Keyboard::default();
        assert!(k.set_locale(id));
        for c in text.chars() {
            let mut found = false;
            for nav in ["", "…", "…", "…", "…", "123", "#+="] {
                let has =
                    |k: &Keyboard, l: &str| k.keys(360., 260.).iter().any(|key| key.label == l);
                if !nav.is_empty() {
                    if !has(&k, nav) {
                        continue;
                    }
                    assert!(click(&mut k, nav).is_empty());
                }
                let mut label = c.to_string();
                if c == ' ' {
                    label = "Space".into();
                }
                if c.is_uppercase() && has(&k, &c.to_lowercase().to_string()) {
                    click(&mut k, "Shift");
                    if !has(&k, &label) {
                        label = c.to_lowercase().to_string();
                    }
                }
                if has(&k, &label) && (c != '…' || has(&k, "ABC")) {
                    assert_eq!(
                        click(&mut k, &label),
                        [Action::Text(c.to_string())],
                        "{id} {c}"
                    );
                    found = true;
                    if has(&k, "ABC") {
                        click(&mut k, "ABC");
                    }
                    break;
                }
            }
            assert!(found, "{id} missing {c:?}");
        }
    }
}
