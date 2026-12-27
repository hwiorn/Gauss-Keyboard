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
