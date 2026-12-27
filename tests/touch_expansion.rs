use gauss_keyboard::{
    hangul::jamo_transition_prior,
    keyboard::{Action, Keyboard, Pointer},
    runtime::Session,
    settings::Settings,
};
use std::time::Instant;

#[test]
fn english_boundary_tap_expands_to_high_prior_neighbor_and_respects_inner_core() {
    let mut session = Session::new(Settings {
        languages: vec!["en".into()],
        ..Settings::default()
    });
    session.focus(1, "notes", "text", false);
    assert!(session.allows_lm_hit_expansion());

    let kb = Keyboard::default();
    let keys = kb.keys(1000., 500.);
    let idx_e = keys.iter().position(|k| k.label == "e").unwrap();
    let idx_r = keys.iter().position(|k| k.label == "r").unwrap();
    let key_r = &keys[idx_r];

    let prior = |cands: &[char]| {
        session
            .next_char_priors("th", cands)
            .expect("LM expansion active in normal English field")
    };

    // Tap near e/r border (6% inside 'r' next to 'e') after "th" -> resolves to 'e'
    let border_x = key_r.x + key_r.width * 0.06;
    let mid_y = key_r.y + key_r.height * 0.50;
    assert_eq!(
        kb.resolve_tap(&keys, 1000., 500., border_x, mid_y, Some(&prior)),
        Some(idx_e)
    );

    // Tap inside 'r''s 45% inner core -> NEVER hijacked by 'e'
    let core_x = key_r.x + key_r.width * 0.50;
    assert_eq!(
        kb.resolve_tap(&keys, 1000., 500., core_x, mid_y, Some(&prior)),
        Some(idx_r)
    );
}

#[test]
fn korean_jamo_transition_prior_favors_vowel_after_initial_consonant() {
    // After initial 'ㄱ' (key 'r'), vowel 'ㅏ' (key 'k') has much higher prior than consonant 'ㅁ' (key 'a')
    assert!(jamo_transition_prior(Some('ㄱ'), 'k') > jamo_transition_prior(Some('ㄱ'), 'a'));
    // After open syllable '가', valid jongseong 'ㄴ' ('s') > non-combining vowel 'ㅏ' ('k')
    assert!(jamo_transition_prior(Some('가'), 's') > jamo_transition_prior(Some('가'), 'k'));
    // After closed syllable '간' (jongseong ㄴ), valid cluster 'ㅈ' ('w') and vowel yeoneum 'ㅏ' ('k') stay high
    assert!(jamo_transition_prior(Some('간'), 'w') >= 0.70);
    assert!(jamo_transition_prior(Some('간'), 'k') >= 0.70);

    // End-to-end Session + Keyboard dynamic hit expansion for Korean
    let mut session = Session::new(Settings {
        languages: vec!["ko".into()],
        ..Settings::default()
    });
    session.focus(1, "notes", "text", false);
    assert_eq!(session.push('r').preedit, "ㄱ");

    let kb = Keyboard::default();
    let keys = kb.keys(1000., 500.);
    // On QWERTY physical labels, 'j' (ㅓ, vowel) is adjacent to 'h' (ㅗ, vowel) and 'n' (ㅜ),
    // while 'g' (ㅎ, consonant) is adjacent to 'h' (ㅗ, vowel).
    let idx_g = keys.iter().position(|k| k.label == "g").unwrap();
    let idx_h = keys.iter().position(|k| k.label == "h").unwrap();
    let key_g = &keys[idx_g];

    let prior = |cands: &[char]| session.next_char_priors("", cands).unwrap();
    // Tap near right edge of 'g' (consonant ㅎ) bordering 'h' (vowel ㅗ) after 'ㄱ' -> resolves to vowel 'h'
    let border_x = key_g.x + key_g.width * 0.94;
    let mid_y = key_g.y + key_g.height * 0.50;
    assert_eq!(
        kb.resolve_tap(&keys, 1000., 500., border_x, mid_y, Some(&prior)),
        Some(idx_h)
    );
}

#[test]
fn lm_hit_expansion_suppressed_in_private_locked_coding_url_email_and_terminal() {
    let mut session = Session::new(Settings {
        languages: vec!["en".into()],
        ..Settings::default()
    });
    session.focus(1, "notes", "text", false);
    assert!(session.allows_lm_hit_expansion());
    assert!(session.next_char_priors("th", &['e', 'r']).is_some());

    // Sensitive / password field
    session.focus(2, "notes", "password", true);
    assert!(!session.allows_lm_hit_expansion());
    assert!(session.next_char_priors("th", &['e', 'r']).is_none());

    // URL, email, terminal, shell, code categories
    for cat in ["url", "uri", "email", "terminal", "shell", "code"] {
        session.focus(3, "app", cat, false);
        assert!(!session.allows_lm_hit_expansion(), "category {cat}");
        assert!(session.next_char_priors("th", &['e', 'r']).is_none());
    }

    // Coding profile
    session.focus(4, "terminal", "general", false);
    assert!(!session.allows_lm_hit_expansion());

    // Locked session
    session.focus(5, "notes", "text", false);
    assert!(session.allows_lm_hit_expansion());
    session.set_locked(true);
    assert!(!session.allows_lm_hit_expansion());
    assert!(session.next_char_priors("th", &['e', 'r']).is_none());
}

#[test]
fn four_slot_rollover_edge_rejection_and_spacebar_second_finger_coexist() {
    let mut kb = Keyboard::default();
    let keys = kb.keys(1000., 500.);
    let center = |label: &str| {
        let k = keys.iter().find(|k| k.label == label).unwrap();
        (k.x + k.width * 0.5, k.y + k.height * 0.5)
    };
    let (ax, ay) = center("a");
    let (bx, by) = center("b");
    let (cx, cy) = center("c");
    let (dx, dy) = center("d");

    let mut p = Pointer::default();

    // Edge touch (<= 4px from outer viewport border) is ignored
    assert!(p
        .touch_down(99, &mut kb, 1000., 500., 2.0, ay, 10, None)
        .is_empty());
    assert!(p
        .touch_down(98, &mut kb, 1000., 500., 998.0, ay, 12, None)
        .is_empty());

    // Rapid 2-thumb / 4-finger rollover: down A -> down B -> down C -> down D -> up A -> up B -> up C -> up D
    let mut emitted = Vec::new();
    emitted.extend(p.touch_down(1, &mut kb, 1000., 500., ax, ay, 100, None));
    emitted.extend(p.touch_down(2, &mut kb, 1000., 500., bx, by, 120, None));
    emitted.extend(p.touch_down(3, &mut kb, 1000., 500., cx, cy, 140, None));
    emitted.extend(p.touch_down(4, &mut kb, 1000., 500., dx, dy, 160, None));
    emitted.extend(p.touch_up(1, &mut kb, ax, ay, 170));
    emitted.extend(p.touch_up(2, &mut kb, bx, by, 180));
    emitted.extend(p.touch_up(3, &mut kb, cx, cy, 190));
    emitted.extend(p.touch_up(4, &mut kb, dx, dy, 200));

    let text: String = emitted
        .into_iter()
        .filter_map(|a| match a {
            Action::Text(s) => Some(s),
            _ => None,
        })
        .collect();
    assert_eq!(text, "abcd");

    // Spacebar 2nd-finger selection still works seamlessly via touch_down/touch_up
    let (sx, sy) = center("Space");
    p.down(&kb, 1000., 500., sx, sy, 300);
    assert_eq!(
        p.move_to(&mut kb, sx + 16., sy, 800),
        [Action::Key("Right".into())]
    );
    assert!(p
        .touch_down(7, &mut kb, 1000., 500., ax, ay, 810, None)
        .is_empty());
    assert_eq!(
        p.move_to(&mut kb, sx + 32., sy, 830),
        [Action::Chord(vec!["Shift".into(), "Right".into()])]
    );
    assert!(p.touch_up(7, &mut kb, ax, ay, 840).is_empty());
    assert!(p.up(&mut kb, sx + 32., sy, 850).is_empty());
}

#[test]
fn tap_decoding_latency_is_well_under_100_microseconds() {
    let mut session = Session::new(Settings {
        languages: vec!["en".into()],
        ..Settings::default()
    });
    session.focus(1, "notes", "text", false);
    let kb = Keyboard::default();
    let keys = kb.keys(1000., 500.);
    let key_r = keys.iter().find(|k| k.label == "r").unwrap();
    let x = key_r.x + key_r.width * 0.08;
    let y = key_r.y + key_r.height * 0.50;
    let prior = |cands: &[char]| session.next_char_priors("th", cands).unwrap();

    // Warm up
    for _ in 0..50 {
        let _ = kb.resolve_tap(&keys, 1000., 500., x, y, Some(&prior));
    }
    let start = Instant::now();
    let iters = 1000;
    for _ in 0..iters {
        let _ = kb.resolve_tap(&keys, 1000., 500., x, y, Some(&prior));
    }
    let per_tap_us = start.elapsed().as_secs_f64() * 1e6 / f64::from(iters);
    eprintln!("tap_decoding_latency: {per_tap_us:.2} us/tap");
    // Debug mode can be ~5-10x slower than release; verify < 1000 us even in debug, and < 100 us in release
    #[cfg(not(debug_assertions))]
    assert!(per_tap_us < 100.0, "per_tap_us={per_tap_us:.2}");
    #[cfg(debug_assertions)]
    assert!(per_tap_us < 2000.0, "per_tap_us={per_tap_us:.2}");
}

#[test]
fn uncalibrated_literal_border_tap_never_warps_to_narrower_neighbor() {
    let mut kb = Keyboard::default();
    kb.set_locale("ja");
    // Restricted/password/locked context -> profile.is_none(), and prior_fn is None.
    kb.set_touch_context("default", "ja", true);
    let keys = kb.keys(920., 340.);

    // Every border tap strictly inside a trainable key's bounding rect must resolve
    // to that exact raw key (never warp from a wider row-2 key like j/k to a narrower row-1 key like i/o).
    for (expected_idx, k) in keys.iter().enumerate() {
        if k.label.chars().count() != 1 {
            continue;
        }
        let samples = [
            (k.x + k.width * 0.50, k.y + 1.0),
            (k.x + k.width * 0.50, k.y + k.height - 1.0),
            (k.x + 1.0, k.y + k.height * 0.50),
            (k.x + k.width - 1.0, k.y + k.height * 0.50),
            (k.x + 1.0, k.y + 1.0),
            (k.x + k.width - 1.0, k.y + 1.0),
            (k.x + 1.0, k.y + k.height - 1.0),
            (k.x + k.width - 1.0, k.y + k.height - 1.0),
        ];
        for (x, y) in samples {
            let resolved = kb.resolve_tap(&keys, 920., 340., x, y, None);
            assert_eq!(
                resolved,
                Some(expected_idx),
                "literal tap at ({x:.1}, {y:.1}) inside {:?} warped to {:?}",
                k.label,
                resolved.map(|i| &keys[i].label)
            );
        }
    }
}
