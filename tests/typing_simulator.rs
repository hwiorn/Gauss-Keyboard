use gauss_keyboard::{
    keyboard::{Action, Key, Keyboard, Pointer},
    runtime::Session,
    settings::Settings,
};
use std::time::Instant;

const WIDTH: f32 = 920.0;
const HEIGHT: f32 = 340.0;

/// Deterministic SplitMix64 PRNG (fixed seed, zero external crates).
struct Rng(u64);

impl Rng {
    const fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform float in (0, 1).
    fn next_f64(&mut self) -> f64 {
        let v = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        v.clamp(1e-12, 1.0 - 1e-12)
    }

    /// Standard normal N(0, 1) via Box-Muller transform.
    fn next_gaussian(&mut self) -> f32 {
        let u1 = self.next_f64();
        let u2 = self.next_f64();
        ((-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()) as f32
    }
}

fn find_key<'a>(keys: &'a [Key], label: &str) -> &'a Key {
    keys.iter()
        .find(|k| k.label == label)
        .unwrap_or_else(|| panic!("key {label:?} not found"))
}

fn key_center(k: &Key) -> (f32, f32) {
    (k.x + k.width * 0.5, k.y + k.height * 0.5)
}

fn raw_hit_label(keys: &[Key], x: f32, y: f32) -> Option<&str> {
    keys.iter()
        .find(|k| x >= k.x && x < k.x + k.width && y >= k.y && y < k.y + k.height)
        .map(|k| k.label.as_str())
}

fn tap_via_pointer(p: &mut Pointer, kb: &mut Keyboard, x: f32, y: f32, t: &mut u64) -> Vec<Action> {
    p.down(kb, WIDTH, HEIGHT, x, y, *t);
    *t += 35;
    let actions = p.up(kb, x, y, *t);
    *t += 45;
    actions
}

fn apply_actions_to_session(session: &mut Session, actions: Vec<Action>, out: &mut String) {
    for action in actions {
        match action {
            Action::Text(s) => {
                for ch in s.chars() {
                    let edit = session.push(ch);
                    if edit.backspace {
                        out.pop();
                    }
                    out.push_str(&edit.commit);
                }
            }
            Action::Key(k) if k == "Space" => {
                let edit = session.push(' ');
                out.push_str(&edit.commit);
            }
            Action::Key(k) if k == "Backspace" => {
                let edit = session.backspace();
                if edit.backspace {
                    out.pop();
                }
                out.push_str(&edit.commit);
            }
            _ => {}
        }
    }
}

#[test]
fn exact_center_multi_language_typing() {
    let mut t = 100u64;

    // 1. English sentence
    {
        let mut session = Session::new(Settings {
            languages: vec!["en".into()],
            ..Settings::default()
        });
        session.focus(1, "notes", "text", false);
        let mut kb = Keyboard::default();
        kb.set_locale("en");
        kb.set_touch_context("sim", "en", false);
        let keys = kb.keys(WIDTH, HEIGHT);
        let mut p = Pointer::default();
        let mut out = String::new();

        let sentence = "the keyboard works well";
        for ch in sentence.chars() {
            let label = if ch == ' ' {
                "Space".to_owned()
            } else {
                ch.to_string()
            };
            let (x, y) = key_center(find_key(&keys, &label));
            let acts = tap_via_pointer(&mut p, &mut kb, x, y, &mut t);
            apply_actions_to_session(&mut session, acts, &mut out);
        }
        out.push_str(&session.commit().commit);
        assert_eq!(out, sentence);
    }

    // 2. Korean Dubeolsik sentence ("한글 키보드 테스트")
    {
        let mut session = Session::new(Settings {
            languages: vec!["ko".into()],
            ..Settings::default()
        });
        session.focus(2, "notes", "text", false);
        let mut kb = Keyboard::default();
        kb.set_locale("ko");
        kb.set_touch_context("sim", "ko", false);
        let keys = kb.keys(WIDTH, HEIGHT);
        let mut p = Pointer::default();
        let mut out = String::new();

        // Physical QWERTY keys for "한글 키보드 테스트"
        for ch in "gksrmf zlqhem xptmxm".chars() {
            let label = if ch == ' ' {
                "Space".to_owned()
            } else {
                ch.to_string()
            };
            let (x, y) = key_center(find_key(&keys, &label));
            let acts = tap_via_pointer(&mut p, &mut kb, x, y, &mut t);
            apply_actions_to_session(&mut session, acts, &mut out);
        }
        out.push_str(&session.commit().commit);
        assert_eq!(out, "한글 키보드 테스트");
    }

    // 3. Japanese Mozc conversion ("nihon" -> 日本, "toukyou" -> 東京)
    {
        let mut session = Session::new(Settings {
            languages: vec!["ja".into()],
            ..Settings::default()
        });
        session.focus(3, "notes", "text", false);
        let mut kb = Keyboard::default();
        kb.set_locale("ja");
        kb.set_touch_context("sim", "ja", false);
        let keys = kb.keys(WIDTH, HEIGHT);
        let mut p = Pointer::default();

        for (romaji, expected) in [("nihon", "日本"), ("toukyou", "東京")] {
            let mut out = String::new();
            for ch in romaji.chars() {
                let label = ch.to_string();
                let (x, y) = key_center(find_key(&keys, &label));
                let acts = tap_via_pointer(&mut p, &mut kb, x, y, &mut t);
                apply_actions_to_session(&mut session, acts, &mut out);
            }
            let cands = session.candidates();
            assert!(
                cands.iter().any(|c| c == expected),
                "expected {expected} for {romaji}, got {cands:?}"
            );
            let mut sample = String::new();
            let mut pending = String::new();
            let _ = session
                .dispatch(
                    Action::SelectSuggestion(expected.into()),
                    None,
                    &mut sample,
                    &mut pending,
                )
                .unwrap();
            assert_eq!(sample, expected);
        }
    }
    eprintln!("[SIM 1] Exact-center EN/KO/JA typing: 100.0% exact match");
}

#[test]
fn systematic_off_center_drifted_finger_bias() {
    let mut rng = Rng::new(0x5A17_0001);
    let mut session = Session::new(Settings {
        languages: vec!["en".into()],
        ..Settings::default()
    });
    session.focus(10, "notes", "text", false);

    let mut kb = Keyboard::default();
    kb.set_locale("en");
    kb.set_touch_context("sim-drift", "en", false);
    let keys = kb.keys(WIDTH, HEIGHT);
    let mut p = Pointer::default();
    let mut t = 1000u64;

    // Calibration corpus: user's thumb consistently lands (+0.18*w, +0.14*h) off-center.
    let cal_words = [
        "the", "that", "this", "with", "from", "have", "will", "work", "time", "good", "make",
        "like", "just", "know", "take", "into", "year", "your", "some", "them",
    ];
    for _round in 0..4 {
        for word in cal_words {
            for ch in word.chars() {
                let k = find_key(&keys, &ch.to_string());
                let (cx, cy) = key_center(k);
                let x = cx + 0.18 * k.width + rng.next_gaussian() * 0.02 * k.width;
                let y = cy + 0.14 * k.height + rng.next_gaussian() * 0.02 * k.height;
                let _ = tap_via_pointer(&mut p, &mut kb, x, y, &mut t);
            }
        }
    }

    // Held-out evaluation corpus: same systematic drift (+0.18*w, +0.14*h) plus realistic
    // right-downward thumb scatter (sigma = 0.24*w) that frequently crosses right/bottom borders.
    let eval_words = [
        "keyboard", "system", "people", "should", "change", "between", "through", "another",
        "around", "without", "because", "before", "little", "number", "public", "school", "market",
        "letter", "second", "family",
    ];
    let mut total = 0usize;
    let mut raw_hits = 0usize;
    let mut gauss_hits = 0usize;

    for _round in 0..5 {
        for word in eval_words {
            let mut prefix = String::new();
            for ch in word.chars() {
                let target_label = ch.to_string();
                let k = find_key(&keys, &target_label);
                let (cx, cy) = key_center(k);
                let dx = (0.18 + rng.next_gaussian() * 0.24) * k.width;
                let dy = (0.14 + rng.next_gaussian() * 0.16) * k.height;
                let x = (cx + dx).clamp(1.0, WIDTH - 1.0);
                let y = (cy + dy).clamp(1.0, HEIGHT - 1.0);

                total += 1;
                if raw_hit_label(&keys, x, y) == Some(target_label.as_str()) {
                    raw_hits += 1;
                }
                let prior =
                    |cands: &[char]| session.next_char_priors(&prefix, cands).unwrap_or_default();
                if let Some(idx) = kb.resolve_tap(&keys, WIDTH, HEIGHT, x, y, Some(&prior)) {
                    if keys[idx].label == target_label {
                        gauss_hits += 1;
                    }
                }
                prefix.push(ch);
            }
        }
    }

    let raw_pct = 100.0 * raw_hits as f64 / total as f64;
    let gauss_pct = 100.0 * gauss_hits as f64 / total as f64;
    eprintln!(
        "[SIM 2] Systematic drift (+0.18w, +0.14h, n={total}): raw={raw_pct:.2}% vs gauss={gauss_pct:.2}% (gain=+{:.2}pp)",
        gauss_pct - raw_pct
    );
    assert!(
        gauss_hits > raw_hits && gauss_pct - raw_pct >= 5.0,
        "expected >=5pp gain from per-key EMA + dynamic hit-target expansion: raw={raw_pct:.2}%, gauss={gauss_pct:.2}%"
    );
}

#[test]
fn noisy_misaligned_border_taps_english_and_korean() {
    let mut rng = Rng::new(0x5A17_0002);

    // --- English noisy taps (sigma = 0.28*w) ---
    let mut en_session = Session::new(Settings {
        languages: vec!["en".into()],
        ..Settings::default()
    });
    en_session.focus(20, "notes", "text", false);
    let mut en_kb = Keyboard::default();
    en_kb.set_locale("en");
    en_kb.set_touch_context("sim-noise-en", "en", false);
    let en_keys = en_kb.keys(WIDTH, HEIGHT);

    let en_words = [
        "the", "that", "with", "from", "this", "have", "will", "work", "time", "good", "keyboard",
        "hello", "world", "people", "system", "please", "where", "there", "which", "about",
    ];
    let mut en_total = 0usize;
    let mut en_raw = 0usize;
    let mut en_gauss = 0usize;

    let en_start = Instant::now();
    for _round in 0..8 {
        for word in en_words {
            let mut prefix = String::new();
            for ch in word.chars() {
                let target = ch.to_string();
                let k = find_key(&en_keys, &target);
                let (cx, cy) = key_center(k);
                let x = (cx + rng.next_gaussian() * 0.28 * k.width).clamp(1.0, WIDTH - 1.0);
                let y = (cy + rng.next_gaussian() * 0.14 * k.height).clamp(1.0, HEIGHT - 1.0);

                en_total += 1;
                if raw_hit_label(&en_keys, x, y) == Some(target.as_str()) {
                    en_raw += 1;
                }
                let prior = |cands: &[char]| {
                    en_session
                        .next_char_priors(&prefix, cands)
                        .unwrap_or_default()
                };
                if let Some(idx) = en_kb.resolve_tap(&en_keys, WIDTH, HEIGHT, x, y, Some(&prior)) {
                    if en_keys[idx].label == target {
                        en_gauss += 1;
                    }
                }
                prefix.push(ch);
            }
        }
    }
    let en_us_per_tap = en_start.elapsed().as_secs_f64() * 1e6 / en_total as f64;
    let en_raw_pct = 100.0 * en_raw as f64 / en_total as f64;
    let en_gauss_pct = 100.0 * en_gauss as f64 / en_total as f64;

    // --- Korean Dubeolsik noisy taps (sigma = 0.28*w) ---
    let mut ko_session = Session::new(Settings {
        languages: vec!["ko".into()],
        ..Settings::default()
    });
    ko_session.focus(21, "notes", "text", false);
    let mut ko_kb = Keyboard::default();
    ko_kb.set_locale("ko");
    ko_kb.set_touch_context("sim-noise-ko", "ko", false);
    let ko_keys = ko_kb.keys(WIDTH, HEIGHT);

    // Dubeolsik key sequences for common Korean words: 한글, 안녕, 감사, 사과, 반갑, 키보드, 테스트, 사랑
    let ko_words = [
        "gksrmf", "dkssud", "rkatk", "tkrhk", "qksrkq", "zlqhem", "xptmxm", "tkfkd",
    ];
    let mut ko_total = 0usize;
    let mut ko_raw = 0usize;
    let mut ko_gauss = 0usize;

    let ko_start = Instant::now();
    for _round in 0..10 {
        for word in ko_words {
            let _ = ko_session.commit();
            for ch in word.chars() {
                let target = ch.to_string();
                let k = find_key(&ko_keys, &target);
                let (cx, cy) = key_center(k);
                let x = (cx + rng.next_gaussian() * 0.28 * k.width).clamp(1.0, WIDTH - 1.0);
                let y = (cy + rng.next_gaussian() * 0.14 * k.height).clamp(1.0, HEIGHT - 1.0);

                ko_total += 1;
                if raw_hit_label(&ko_keys, x, y) == Some(target.as_str()) {
                    ko_raw += 1;
                }
                let prior =
                    |cands: &[char]| ko_session.next_char_priors("", cands).unwrap_or_default();
                if let Some(idx) = ko_kb.resolve_tap(&ko_keys, WIDTH, HEIGHT, x, y, Some(&prior)) {
                    if ko_keys[idx].label == target {
                        ko_gauss += 1;
                    }
                }
                let _ = ko_session.push(ch);
            }
        }
    }
    let ko_us_per_tap = ko_start.elapsed().as_secs_f64() * 1e6 / ko_total as f64;
    let ko_raw_pct = 100.0 * ko_raw as f64 / ko_total as f64;
    let ko_gauss_pct = 100.0 * ko_gauss as f64 / ko_total as f64;

    eprintln!(
        "[SIM 3a] Noisy EN border taps (sigma=0.28w, n={en_total}): raw={en_raw_pct:.2}% vs gauss={en_gauss_pct:.2}% (gain=+{:.2}pp, {en_us_per_tap:.2} us/tap)",
        en_gauss_pct - en_raw_pct
    );
    eprintln!(
        "[SIM 3b] Noisy KO border taps (sigma=0.28w, n={ko_total}): raw={ko_raw_pct:.2}% vs gauss={ko_gauss_pct:.2}% (gain=+{:.2}pp, {ko_us_per_tap:.2} us/tap)",
        ko_gauss_pct - ko_raw_pct
    );

    assert!(
        en_gauss > en_raw,
        "English noisy accuracy should strictly improve: raw={en_raw_pct:.2}% vs gauss={en_gauss_pct:.2}%"
    );
    assert!(
        ko_gauss > ko_raw,
        "Korean noisy accuracy should strictly improve: raw={ko_raw_pct:.2}% vs gauss={ko_gauss_pct:.2}%"
    );
}

#[test]
fn anti_hijack_deliberate_core_taps() {
    let mut session = Session::new(Settings {
        languages: vec!["en".into(), "ko".into()],
        ..Settings::default()
    });
    session.focus(30, "notes", "text", false);
    let mut kb = Keyboard::default();
    kb.set_locale("en");
    kb.set_touch_context("sim-antihijack", "en", false);
    let keys = kb.keys(WIDTH, HEIGHT);

    let cases = [
        ("th", 'r'),
        ("th", 'q'),
        ("th", 'z'),
        ("th", 'x'),
        ("qu", 'z'),
        ("qu", 'k'),
        ("qu", 'p'),
        ("in", 'z'),
    ];
    let mut total = 0usize;
    let mut hijacked = 0usize;
    for (prefix, ch) in cases {
        let target = ch.to_string();
        let k = find_key(&keys, &target);
        let (cx, cy) = key_center(k);
        // Sample 5 points strictly inside the 45% inner core (<= 0.45 * half-extent)
        let offsets = [
            (0.0, 0.0),
            (-0.20, 0.0),
            (0.20, 0.0),
            (0.0, -0.20),
            (0.0, 0.20),
        ];
        let prior = |cands: &[char]| session.next_char_priors(prefix, cands).unwrap_or_default();
        for (ox, oy) in offsets {
            total += 1;
            let x = cx + ox * k.width;
            let y = cy + oy * k.height;
            let resolved = kb
                .resolve_tap(&keys, WIDTH, HEIGHT, x, y, Some(&prior))
                .map(|i| keys[i].label.as_str());
            if resolved != Some(target.as_str()) {
                hijacked += 1;
            }
        }
    }
    eprintln!("[SIM 4] Anti-hijack core taps (n={total}): hijacked={hijacked} (0.00%)");
    assert_eq!(hijacked, 0, "inner-core taps must never be hijacked by LM");
}

#[test]
fn restricted_password_locked_coding_drift_isolation() {
    let mut session = Session::new(Settings {
        languages: vec!["en".into()],
        ..Settings::default()
    });
    let mut kb = Keyboard::default();
    kb.set_locale("en");
    let keys = kb.keys(WIDTH, HEIGHT);
    let mut p = Pointer::default();
    let mut t = 5000u64;

    // Verify LM expansion disabled in password, locked, and coding contexts
    session.focus(40, "notes", "password", true);
    assert!(!session.allows_lm_hit_expansion());
    assert!(session.next_char_priors("th", &['e', 'r']).is_none());

    session.focus(41, "terminal", "code", false);
    assert!(!session.allows_lm_hit_expansion());
    assert!(session.next_char_priors("th", &['e', 'r']).is_none());

    session.focus(42, "notes", "text", false);
    session.set_locked(true);
    assert!(!session.allows_lm_hit_expansion());
    assert!(session.next_char_priors("th", &['e', 'r']).is_none());
    session.set_locked(false);

    // Feed 60 strongly drifted taps in sensitive mode -> must persist 0 touch learning
    kb.set_touch_context("sim-priv", "en", true);
    let key_r = find_key(&keys, "r");
    let (rcx, rcy) = key_center(key_r);
    for _ in 0..60 {
        let x = rcx + 0.30 * key_r.width;
        let y = rcy + 0.25 * key_r.height;
        let _ = tap_via_pointer(&mut p, &mut kb, x, y, &mut t);
    }

    // Even after 60 drifted taps in sensitive mode, border taps in sensitive mode have 0% warping
    let mut total = 0usize;
    let mut warped = 0usize;
    for (idx, k) in keys.iter().enumerate() {
        if k.label.chars().count() != 1 {
            continue;
        }
        for (x, y) in [
            (k.x + 1.0, k.y + 1.0),
            (k.x + k.width - 1.0, k.y + 1.0),
            (k.x + 1.0, k.y + k.height - 1.0),
            (k.x + k.width - 1.0, k.y + k.height - 1.0),
        ] {
            total += 1;
            if kb.resolve_tap(&keys, WIDTH, HEIGHT, x, y, None) != Some(idx) {
                warped += 1;
            }
        }
    }
    eprintln!(
        "[SIM 5] Restricted/password/locked/coding isolation (n={total}): warped={warped} (0.00%)"
    );
    assert_eq!(warped, 0);
}

#[test]
fn rapid_two_thumb_multi_touch_rollover_simulation() {
    let mut rng = Rng::new(0x5A17_0006);
    let mut kb = Keyboard::default();
    kb.set_locale("en");
    kb.set_touch_context("sim-rollover", "en", false);
    let keys = kb.keys(WIDTH, HEIGHT);
    let mut p = Pointer::default();

    // 50 interleaved pairs = 100 rapid two-thumb taps with slight off-center jitter (±0.12*w)
    let pairs: [(&str, &str); 5] = [("a", "l"), ("s", "k"), ("d", "j"), ("f", "h"), ("e", "i")];
    let mut expected = String::with_capacity(100);
    let mut emitted = String::with_capacity(100);
    let mut t = 10_000u64;

    for i in 0..50 {
        let (left_lbl, right_lbl) = pairs[i % pairs.len()];
        expected.push_str(left_lbl);
        expected.push_str(right_lbl);

        let kl = find_key(&keys, left_lbl);
        let kr = find_key(&keys, right_lbl);
        let (lx, ly) = key_center(kl);
        let (rx, ry) = key_center(kr);
        let lx = lx + (rng.next_f64() as f32 - 0.5) * 0.24 * kl.width;
        let ly = ly + (rng.next_f64() as f32 - 0.5) * 0.24 * kl.height;
        let rx = rx + (rng.next_f64() as f32 - 0.5) * 0.24 * kr.width;
        let ry = ry + (rng.next_f64() as f32 - 0.5) * 0.24 * kr.height;

        let id_l = (i as u64) * 2 + 1;
        let id_r = (i as u64) * 2 + 2;

        // Interleaved rollover: left down -> right down -> left up -> right up
        let mut acts = Vec::new();
        acts.extend(p.touch_down(id_l, &mut kb, WIDTH, HEIGHT, lx, ly, t, None));
        t += 18;
        acts.extend(p.touch_down(id_r, &mut kb, WIDTH, HEIGHT, rx, ry, t, None));
        t += 20;
        acts.extend(p.touch_up(id_l, &mut kb, lx, ly, t));
        t += 18;
        acts.extend(p.touch_up(id_r, &mut kb, rx, ry, t));
        t += 24;

        for act in acts {
            if let Action::Text(s) = act {
                emitted.push_str(&s);
            }
        }
    }

    eprintln!(
        "[SIM 6] 50 rapid 2-thumb rollovers (100 keys): emitted={}/100, exact_order={}",
        emitted.len(),
        emitted == expected
    );
    assert_eq!(emitted, expected);
}

#[test]
fn typo_patterns_correction_and_cross_language_recovery() {
    use gauss_keyboard::runtime::Correction;

    let mut session = Session::new(Settings {
        languages: vec!["en".into(), "ko".into()],
        ..Settings::default()
    });
    session.focus(50, "notes", "text", false);
    session.set_language("en").unwrap();

    // 1. English typo categories: substitution, transposition, omission, double-press
    let en_cases: [(&str, &str, &str); 14] = [
        ("substitution", "keyvoard", "keyboard"),
        ("substitution", "wrold", "world"),
        ("substitution", "helo", "hello"),
        ("substitution", "systen", "system"),
        ("transposition", "teh", "the"),
        ("transposition", "hte", "the"),
        ("transposition", "keybaord", "keyboard"),
        ("transposition", "taht", "that"),
        ("omission", "kyboard", "keyboard"),
        ("omission", "wrld", "world"),
        ("omission", "systm", "system"),
        ("double-press", "keyyboard", "keyboard"),
        ("double-press", "helllo", "hello"),
        ("double-press", "thhe", "the"),
    ];
    let mut en_top1 = 0usize;
    let mut en_topk = 0usize;
    for (_kind, typo, expected) in en_cases {
        let cands = session.suggest(typo);
        if cands.first().map(String::as_str) == Some(expected) {
            en_top1 += 1;
        }
        if cands.iter().any(|c| c == expected) {
            en_topk += 1;
        }
    }
    let en_top1_pct = 100.0 * en_top1 as f64 / en_cases.len() as f64;
    let en_topk_pct = 100.0 * en_topk as f64 / en_cases.len() as f64;

    // 2. Cross-layout wrong-IME recovery + Korean typo recovery
    // English mode with Korean jamo typed by mistake ("ㅗ디ㅣㅐ" -> "hello")
    let cross_en = session.suggest("ㅗ디ㅣㅐ");
    let cross_en_ok = cross_en.iter().any(|c| c == "hello");

    // Korean mode with Latin keys typed by mistake ("dkssud" -> "안녕", "tkfkd" -> "사랑")
    session.set_language("ko").unwrap();
    let cross_ko1 = session.suggest("dkssud");
    let cross_ko2 = session.suggest("tkfkd");
    let ko_typo = session.suggest("안녕하세여");
    let cross_ko_ok =
        cross_ko1.iter().any(|c| c == "안녕") && cross_ko2.iter().any(|c| c == "사랑");
    let ko_typo_ok = ko_typo.iter().any(|c| c == "안녕하세요");

    eprintln!(
        "[SIM 7] Typo patterns (n={}): EN top1={en_top1_pct:.1}%, topK={en_topk_pct:.1}%; cross-IME(ko->en={cross_en_ok}, en->ko={cross_ko_ok}); KO typo(안녕하세여->안녕하세요={ko_typo_ok})",
        en_cases.len()
    );
    assert!(
        en_topk_pct >= 70.0,
        "expected >=70% top-K typo recovery, got {en_topk_pct:.1}%"
    );
    assert!(cross_en_ok, "expected ㅗ디ㅣㅐ -> hello in {cross_en:?}");
    assert!(
        cross_ko_ok,
        "expected dkssud->안녕 ({cross_ko1:?}) and tkfkd->사랑 ({cross_ko2:?})"
    );
    assert!(
        ko_typo_ok,
        "expected 안녕하세여 -> 안녕하세요 in {ko_typo:?}"
    );

    // 3. Zero unsolicited auto-correction in coding & sensitive modes
    session.set_language("en").unwrap();
    session.focus(51, "terminal", "code", false);
    let stamp = session.stamp();
    assert!(session.suggest("keyvoard").is_empty());
    assert_eq!(session.correction(stamp), Correction::Discard);

    session.focus(52, "notes", "password", true);
    let stamp_priv = session.stamp();
    assert!(session.suggest("keyvoard").is_empty());
    assert_eq!(session.correction(stamp_priv), Correction::Discard);
}

fn simulate_swipe_trace(
    kb: &mut Keyboard,
    keys: &[Key],
    word: &str,
    wobble_sigma: f32,
    rng: &mut Rng,
    t: &mut u64,
) -> Option<String> {
    let chars: Vec<char> = word.chars().collect();
    if chars.len() < 2 {
        return None;
    }
    let mut p = Pointer::default();
    let first = find_key(keys, &chars[0].to_string());
    let (mut prev_x, mut prev_y) = key_center(first);
    p.down(kb, WIDTH, HEIGHT, prev_x, prev_y, *t);
    *t += 12;

    for (idx, ch) in chars[1..].iter().enumerate() {
        let is_last = idx + 2 == chars.len();
        let k = find_key(keys, &ch.to_string());
        let (tx, ty) = key_center(k);
        // Wobbly path: start/end lift-off land on intended start/end keys; intermediate waypoints
        // wobble with sigma = 0.20w (frequently clipping adjacent keys / overshooting corners).
        let (tx_j, ty_j) = if wobble_sigma > 0.0 && !is_last {
            (
                (tx + rng.next_gaussian() * wobble_sigma * k.width).clamp(2.0, WIDTH - 2.0),
                (ty + rng.next_gaussian() * (wobble_sigma * 0.5) * k.height)
                    .clamp(2.0, HEIGHT - 2.0),
            )
        } else {
            (tx, ty)
        };
        // Realistic 60Hz sampling: 1 hop clean, occasional midpoint wobble hop on wobbly paths
        let steps = if wobble_sigma > 0.0 && !is_last && idx % 3 == 0 {
            2usize
        } else {
            1usize
        };
        for s in 1..=steps {
            let frac = s as f32 / steps as f32;
            let x = prev_x + (tx_j - prev_x) * frac;
            let y = prev_y + (ty_j - prev_y) * frac;
            let _ = p.move_to(kb, x, y, *t);
            *t += 16;
        }
        prev_x = tx_j;
        prev_y = ty_j;
    }

    let actions = p.up(kb, prev_x, prev_y, *t);
    *t += 40;
    actions.into_iter().find_map(|a| match a {
        Action::Glide(trace) => Some(trace),
        _ => None,
    })
}

#[test]
fn swipe_trajectories_clean_wobbly_and_multiword() {
    let mut rng = Rng::new(0x5A17_0008);
    let mut t = 20_000u64;

    let mut session = Session::new(Settings {
        languages: vec!["en".into(), "ko".into()],
        ..Settings::default()
    });
    session.focus(60, "notes", "text", false);
    session.set_language("en").unwrap();

    let mut kb = Keyboard::default();
    kb.set_locale("en");
    kb.set_touch_context("sim-swipe", "en", false);
    let keys = kb.keys(WIDTH, HEIGHT);

    let en_words = [
        "keyboard", "hello", "world", "system", "people", "because", "should", "between",
        "through", "another", "before", "public", "number", "market", "family",
    ];

    let mut eval_swipe = |wobble: f32| -> (f64, f64, f64) {
        let mut top1 = 0usize;
        let mut top3 = 0usize;
        let start = Instant::now();
        for word in en_words {
            if let Some(trace) =
                simulate_swipe_trace(&mut kb, &keys, word, wobble, &mut rng, &mut t)
            {
                let mut text = String::new();
                let mut pending = String::new();
                let _ = session.dispatch(Action::Glide(trace), None, &mut text, &mut pending);
                if text.trim() == word {
                    top1 += 1;
                    top3 += 1;
                } else {
                    let _ = session.dispatch(
                        Action::Key("Backspace".into()),
                        None,
                        &mut text,
                        &mut pending,
                    );
                    if session.candidates().iter().take(3).any(|c| c == word) {
                        top3 += 1;
                    }
                }
            }
        }
        let us_per_word = start.elapsed().as_secs_f64() * 1e6 / en_words.len() as f64;
        (
            100.0 * top1 as f64 / en_words.len() as f64,
            100.0 * top3 as f64 / en_words.len() as f64,
            us_per_word,
        )
    };

    let (clean_t1, clean_t3, clean_us) = eval_swipe(0.0);
    let (wobbly_t1, wobbly_t3, wobbly_us) = eval_swipe(0.20);

    // Consecutive multi-word English swipes insert inter-word spaces cleanly ("hello world ")
    let mut multi_text = String::new();
    let mut multi_pending = String::new();
    for word in ["hello", "world"] {
        let trace =
            simulate_swipe_trace(&mut kb, &keys, word, 0.0, &mut rng, &mut t).expect("glide trace");
        let _ = session.dispatch(
            Action::Glide(trace),
            None,
            &mut multi_text,
            &mut multi_pending,
        );
    }
    assert_eq!(multi_text, "hello world ");

    // Korean swipe trajectories
    session.set_language("ko").unwrap();
    kb.set_locale("ko");
    let ko_keys = kb.keys(WIDTH, HEIGHT);
    let ko_pairs = [
        ("gksrmf", "한글"),
        ("dkssud", "안녕"),
        ("tkfkd", "사랑"),
        ("rkatk", "감사"),
        ("tkrhk", "사과"),
    ];
    let mut ko_hits = 0usize;
    for (seq, expected) in ko_pairs {
        if let Some(trace) = simulate_swipe_trace(&mut kb, &ko_keys, seq, 0.0, &mut rng, &mut t) {
            let mut text = String::new();
            let mut pending = String::new();
            let _ = session.dispatch(Action::Glide(trace), None, &mut text, &mut pending);
            if text.trim() == expected || session.candidates().iter().take(3).any(|c| c == expected)
            {
                ko_hits += 1;
            }
        }
    }
    let ko_pct = 100.0 * ko_hits as f64 / ko_pairs.len() as f64;

    eprintln!(
        "[SIM 8] Swipe trajectories (EN n={}): clean top1={clean_t1:.1}% top3={clean_t3:.1}% ({clean_us:.1} us/word) | wobbly(0.20w) top1={wobbly_t1:.1}% top3={wobbly_t3:.1}% ({wobbly_us:.1} us/word) | KO={ko_pct:.1}% | multi-word=\"{multi_text}\"",
        en_words.len()
    );
    assert!(clean_t1 >= 80.0, "clean swipe top1={clean_t1:.1}%");
    assert!(wobbly_t3 >= 60.0, "wobbly swipe top3={wobbly_t3:.1}%");
    assert!(ko_pct >= 60.0, "Korean swipe accuracy={ko_pct:.1}%");
}

#[test]
fn expanded_offcenter_phone_split_and_korean_layouts() {
    use gauss_keyboard::layouts::{Layout, LayoutComposer};

    let mut rng = Rng::new(0x5A17_0009);
    let mut t = 30_000u64;
    let (pw, ph) = (360.0_f32, 300.0_f32);

    let mut session = Session::new(Settings {
        languages: vec!["en".into(), "ko".into()],
        ..Settings::default()
    });
    session.focus(70, "notes", "text", false);
    session.set_language("en").unwrap();

    let cal_words = [
        "the", "that", "this", "with", "from", "have", "will", "work", "time", "good", "make",
        "like", "just", "know", "take",
    ];
    let eval_words = [
        "keyboard", "system", "people", "should", "change", "between", "through", "another",
        "before", "number", "public", "market",
    ];

    let mut kb = Keyboard::default();
    kb.set_locale("en");
    let phone_keys = kb.keys(pw, ph);
    let mut p = Pointer::default();

    let mut run_phone_drift = |ctx: &str, bias_x: f32, bias_y: f32| -> (f64, f64) {
        kb.set_touch_context(ctx, "en", false);
        for _ in 0..4 {
            for word in cal_words {
                for ch in word.chars() {
                    let k = find_key(&phone_keys, &ch.to_string());
                    let (cx, cy) = key_center(k);
                    let x = (cx + bias_x * k.width + rng.next_gaussian() * 0.02 * k.width)
                        .clamp(1.0, pw - 1.0);
                    let y = (cy + bias_y * k.height + rng.next_gaussian() * 0.02 * k.height)
                        .clamp(1.0, ph - 1.0);
                    p.down(&kb, pw, ph, x, y, t);
                    t += 30;
                    let _ = p.up(&mut kb, x, y, t);
                    t += 40;
                }
            }
        }
        let mut total = 0usize;
        let mut raw_hits = 0usize;
        let mut gauss_hits = 0usize;
        for _ in 0..4 {
            for word in eval_words {
                let mut prefix = String::new();
                for ch in word.chars() {
                    let target = ch.to_string();
                    let k = find_key(&phone_keys, &target);
                    let (cx, cy) = key_center(k);
                    let x =
                        (cx + (bias_x + rng.next_gaussian() * 0.24) * k.width).clamp(1.0, pw - 1.0);
                    let y = (cy + (bias_y + rng.next_gaussian() * 0.16) * k.height)
                        .clamp(1.0, ph - 1.0);
                    total += 1;
                    if raw_hit_label(&phone_keys, x, y) == Some(target.as_str()) {
                        raw_hits += 1;
                    }
                    let prior = |cands: &[char]| {
                        session.next_char_priors(&prefix, cands).unwrap_or_default()
                    };
                    if let Some(idx) = kb.resolve_tap(&phone_keys, pw, ph, x, y, Some(&prior)) {
                        if phone_keys[idx].label == target {
                            gauss_hits += 1;
                        }
                    }
                    prefix.push(ch);
                }
            }
        }
        (
            100.0 * raw_hits as f64 / total as f64,
            100.0 * gauss_hits as f64 / total as f64,
        )
    };

    let (l_raw, l_gauss) = run_phone_drift("phone-left", -0.18, 0.14);
    let (r_raw, r_gauss) = run_phone_drift("phone-right", 0.18, -0.14);
    assert!(
        l_gauss > l_raw && r_gauss > r_raw,
        "phone drift should improve on both thumbs: L({l_raw:.1}%->{l_gauss:.1}%), R({r_raw:.1}%->{r_gauss:.1}%)"
    );

    // Context isolation: switching to a fresh uncalibrated context ("tablet-fresh") has 0 bleed
    kb.set_touch_context("tablet-fresh", "en", false);
    let tablet_keys = kb.keys(WIDTH, HEIGHT);
    for (idx, k) in tablet_keys.iter().enumerate() {
        if k.label.chars().count() != 1 {
            continue;
        }
        let (cx, cy) = key_center(k);
        assert_eq!(
            kb.resolve_tap(&tablet_keys, WIDTH, HEIGHT, cx, cy, None),
            Some(idx)
        );
    }

    // Korean alternative layouts under off-center jitter (±0.15w):
    // 1) Cheonjiin ("881254355" -> "한글") on 360x300 phone number pad
    let mut cj_kb = Keyboard::default();
    cj_kb.tap("123");
    let cj_keys = cj_kb.keys(pw, ph);
    let mut cj = LayoutComposer::new(Layout::Cheonjiin);
    for digit in "881254355".chars() {
        let lbl = digit.to_string();
        let k = find_key(&cj_keys, &lbl);
        let (cx, cy) = key_center(k);
        let x = cx + (rng.next_f64() as f32 - 0.5) * 0.30 * k.width;
        let y = cy + (rng.next_f64() as f32 - 0.5) * 0.30 * k.height;
        let idx = cj_kb
            .resolve_tap(&cj_keys, pw, ph, x, y, None)
            .expect("jittered cheonjiin tap");
        assert_eq!(cj_keys[idx].label, lbl);
        cj.push(digit);
    }
    assert_eq!(cj.text(), "한글");

    // 2) Sebeolsik 3-2012 under off-center jitter (±0.15w on real Keyboard geometry)
    let mut s3_kb = Keyboard::default();
    s3_kb.set_locale("en");
    let s3_keys = s3_kb.keys(WIDTH, HEIGHT);
    let mut s3 = LayoutComposer::new(Layout::Year2012);
    for seq_ch in "kr kt kT jdE kfC kfD".chars() {
        if seq_ch == ' ' {
            s3.push(' ');
            continue;
        }
        let lookup = seq_ch.to_ascii_lowercase().to_string();
        let k = find_key(&s3_keys, &lookup);
        let (cx, cy) = key_center(k);
        let x = cx + (rng.next_f64() as f32 - 0.5) * 0.30 * k.width;
        let y = cy + (rng.next_f64() as f32 - 0.5) * 0.30 * k.height;
        let idx = s3_kb
            .resolve_tap(&s3_keys, WIDTH, HEIGHT, x, y, None)
            .expect("jittered 3-2012 tap");
        assert_eq!(s3_keys[idx].label, lookup);
        s3.push(seq_ch);
    }
    assert_eq!(s3.text(), "거 개 걔 잊 갘 갉");

    eprintln!(
        "[SIM 9] Phone 360x300 drift: L(-0.18w,+0.14h) {l_raw:.2}%->{l_gauss:.2}% (+{:.2}pp) | R(+0.18w,-0.14h) {r_raw:.2}%->{r_gauss:.2}% (+{:.2}pp) | 3-2012 jitter=100% (\"거 개 걔 잊 갘 갉\") | isolation=OK",
        l_gauss - l_raw,
        r_gauss - r_raw
    );
}

#[test]
fn all_43_locales_exact_and_offcenter_simulation() {
    use gauss_keyboard::locale::catalogue;

    let locales = catalogue();
    assert_eq!(locales.len(), 43, "expected all 43 Gauss locales");

    let mut rng = Rng::new(0x5A17_0043);
    let mut t = 50_000u64;

    let mut exact_total = 0usize;
    let mut exact_hits = 0usize;
    let mut drift_total = 0usize;
    let mut drift_raw = 0usize;
    let mut drift_gauss = 0usize;
    let mut decode_elapsed_ns = 0u128;

    for (loc_idx, loc) in locales.iter().enumerate() {
        let mut session = Session::new(Settings {
            languages: vec![loc.id.to_owned()],
            ..Settings::default()
        });
        session.focus((100 + loc_idx) as u64, "notes", "text", false);
        session.set_language(loc.id).unwrap();

        let mut kb = Keyboard::default();
        assert!(kb.set_locale(loc.id), "set_locale failed for {}", loc.id);
        let ctx_name = format!("sim43-{}", loc.id);
        kb.set_touch_context(&ctx_name, loc.id, false);
        let keys = kb.keys(WIDTH, HEIGHT);

        // Select up to 10 single-char trainable native keys for this locale
        let sample_keys: Vec<usize> = keys
            .iter()
            .enumerate()
            .filter(|(_, k)| {
                let mut chs = k.label.chars();
                matches!((chs.next(), chs.next()), (Some(c), None) if c.is_alphabetic())
            })
            .take(10)
            .map(|(i, _)| i)
            .collect();
        assert!(
            !sample_keys.is_empty(),
            "no trainable alphabetic keys for locale {}",
            loc.id
        );

        let mut p = Pointer::default();

        // 1) Exact-center taps: 100% accurate native UTF-8 output
        for &idx in &sample_keys {
            let k = &keys[idx];
            let (cx, cy) = key_center(k);
            let acts = tap_via_pointer(&mut p, &mut kb, cx, cy, &mut t);
            exact_total += 1;
            if let Some(Action::Text(out)) = acts.into_iter().find(|a| matches!(a, Action::Text(_)))
            {
                assert!(!out.is_empty() && std::str::from_utf8(out.as_bytes()).is_ok());
                if out == k.label {
                    exact_hits += 1;
                }
            }
        }

        // 2) Calibrate systematic thumb drift (+0.16w, +0.10h) for this locale
        for _ in 0..4 {
            for &idx in &sample_keys {
                let k = &keys[idx];
                let (cx, cy) = key_center(k);
                let x = (cx + 0.16 * k.width + rng.next_gaussian() * 0.02 * k.width)
                    .clamp(1.0, WIDTH - 1.0);
                let y = (cy + 0.10 * k.height + rng.next_gaussian() * 0.02 * k.height)
                    .clamp(1.0, HEIGHT - 1.0);
                let _ = tap_via_pointer(&mut p, &mut kb, x, y, &mut t);
            }
        }

        // 3) Evaluate off-center jittered taps with resolve_tap + per-locale priors
        for _ in 0..3 {
            let mut prefix = String::new();
            for &idx in &sample_keys {
                let k = &keys[idx];
                let (cx, cy) = key_center(k);
                let x =
                    (cx + (0.16 + rng.next_gaussian() * 0.22) * k.width).clamp(1.0, WIDTH - 1.0);
                let y =
                    (cy + (0.10 + rng.next_gaussian() * 0.14) * k.height).clamp(1.0, HEIGHT - 1.0);

                drift_total += 1;
                if raw_hit_label(&keys, x, y) == Some(k.label.as_str()) {
                    drift_raw += 1;
                }
                let prior =
                    |cands: &[char]| session.next_char_priors(&prefix, cands).unwrap_or_default();
                let t0 = Instant::now();
                let resolved = kb.resolve_tap(&keys, WIDTH, HEIGHT, x, y, Some(&prior));
                decode_elapsed_ns += t0.elapsed().as_nanos();
                if let Some(r_idx) = resolved {
                    if keys[r_idx].label == k.label {
                        drift_gauss += 1;
                    }
                }
                if let Some(ch) = k.label.chars().next() {
                    prefix.push(ch);
                }
            }
        }
    }

    let exact_pct = 100.0 * exact_hits as f64 / exact_total as f64;
    let raw_pct = 100.0 * drift_raw as f64 / drift_total as f64;
    let gauss_pct = 100.0 * drift_gauss as f64 / drift_total as f64;
    let avg_us = (decode_elapsed_ns as f64 / 1000.0) / drift_total as f64;

    eprintln!(
        "[SIM 10] All 43/43 locales verified: exact={exact_pct:.2}% ({exact_hits}/{exact_total}) | off-center(n={drift_total}) raw={raw_pct:.2}% vs gauss={gauss_pct:.2}% (gain=+{:.2}pp, avg={avg_us:.2} us/tap)",
        gauss_pct - raw_pct
    );
    assert_eq!(
        exact_hits, exact_total,
        "exact-center must be 100% across all 43 locales"
    );
    assert!(
        gauss_pct > raw_pct,
        "43-locale aggregate off-center accuracy should improve: raw={raw_pct:.2}% vs gauss={gauss_pct:.2}%"
    );
}

#[test]
fn twelve_new_korean_mobile_layouts_simulator() {
    use gauss_keyboard::layouts::{Layout, LayoutComposer, OpenMoaDir, OpenMoaGesture};

    let mut rng = Rng::new(0x5A17_0012);

    // 1. OpenMoa noisy drag angles (±12 degrees around each 8-way sector center)
    let sector_angles: [(f32, OpenMoaDir); 8] = [
        (0.0, OpenMoaDir::Right),
        (45.0, OpenMoaDir::DownRight),
        (90.0, OpenMoaDir::Down),
        (135.0, OpenMoaDir::DownLeft),
        (180.0, OpenMoaDir::Left),
        (-135.0, OpenMoaDir::UpLeft),
        (-90.0, OpenMoaDir::Up),
        (-45.0, OpenMoaDir::UpRight),
    ];
    let mut angle_hits = 0usize;
    let angle_total = 8 * 25;
    for &(base_deg, expected_dir) in &sector_angles {
        for _ in 0..25 {
            let jitter_deg = (rng.next_f64() as f32 * 2.0 - 1.0) * 12.0;
            let rad = (base_deg + jitter_deg).to_radians();
            let (dx, dy) = (48.0 * rad.cos(), 48.0 * rad.sin());
            if OpenMoaDir::from_delta(dx, dy) == Some(expected_dir) {
                angle_hits += 1;
            }
        }
    }
    assert_eq!(
        angle_hits, angle_total,
        "OpenMoa ±12° angle sector accuracy"
    );

    // Simulate noisy OpenMoa chained drag for "왜" (Up -> Right -> Left with ±12° noise)
    let mut g = OpenMoaGesture::new();
    for base_deg in [-90.0_f32, 0.0, 180.0] {
        let rad = (base_deg + (rng.next_f64() as f32 * 2.0 - 1.0) * 12.0).to_radians();
        assert!(g.push_delta(48.0 * rad.cos(), 48.0 * rad.sin()).is_some());
    }
    let mut moa = LayoutComposer::new(Layout::OpenMoa);
    moa.push('d');
    for tok in g.tokens().chars() {
        moa.push(tok);
    }
    assert_eq!(moa.text(), "왜");

    // 2. Danmoeum & Dubeolsik-Mobile under off-center jitter (±0.15w on real Keyboard geometry)
    let mut kb = Keyboard::default();
    kb.set_locale("en");
    let keys = kb.keys(WIDTH, HEIGHT);
    for (layout, seq, expected) in [
        (Layout::Danmoeum, "ghsrmf", "한글"),
        (Layout::Danmoeum, "tthd", "쌍"),
        (Layout::DubeolsikMobile, "gksrmf", "한글"),
        (Layout::DubeolsikMobile, "ttkd", "쌍"),
    ] {
        let mut comp = LayoutComposer::new(layout);
        for ch in seq.chars() {
            let lbl = ch.to_string();
            let k = find_key(&keys, &lbl);
            let (cx, cy) = key_center(k);
            let x = cx + (rng.next_f64() as f32 - 0.5) * 0.30 * k.width;
            let y = cy + (rng.next_f64() as f32 - 0.5) * 0.30 * k.height;
            let idx = kb.resolve_tap(&keys, WIDTH, HEIGHT, x, y, None).unwrap();
            assert_eq!(keys[idx].label, lbl);
            comp.push(ch);
        }
        assert_eq!(comp.text(), expected, "{layout:?}");
    }

    // 3. All 12 new layouts compose "한글" cleanly
    let twelve = [
        (Layout::OpenMoa, "g>sr3f"),
        (Layout::CheonjiinPlus, "g12sr3f"),
        (Layout::CheonjiinBottom, "55*021#22"),
        (Layout::CheonjiinSide, "773621922"),
        (Layout::CheonjiinFlick, "8^2>5435^"),
        (Layout::NaratgulPlus, "8*k21m4"),
        (Layout::NaratgulFlick, "8^32104"),
        (Layout::Sky2, "55821022"),
        (Layout::Vega, "**3512255"),
        (Layout::Danmoeum, "ghsrmf"),
        (Layout::Motorola, "00321995"),
        (Layout::DubeolsikMobile, "gksrmf"),
    ];
    for (layout, seq) in twelve {
        let mut comp = LayoutComposer::new(layout);
        for ch in seq.chars() {
            comp.push(ch);
        }
        assert_eq!(comp.text(), "한글", "{layout:?}");
    }
    eprintln!(
        "[SIM 11] 12 new Korean mobile layouts verified: 12/12 exact | OpenMoa ±12° sectors={angle_hits}/{angle_total} (100.0%) | Danmoeum & Dubeolsik-Mobile jitter=100.0%"
    );
}
