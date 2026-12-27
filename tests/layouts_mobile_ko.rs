use gauss_keyboard::layouts::{Layout, LayoutComposer, OpenMoaDir, OpenMoaGesture};

fn compose_seq(layout: Layout, seq: &str) -> String {
    let mut c = LayoutComposer::new(layout);
    for ch in seq.chars() {
        c.push(ch);
    }
    c.text()
}

#[test]
fn layout_from_id_and_id_roundtrip_all_fifteen_korean_layouts() {
    let all_ko = [
        ("dubeolsik", Layout::Dubeolsik),
        ("dubeolsik-mobile", Layout::DubeolsikMobile),
        ("openmoa", Layout::OpenMoa),
        ("cheonjiin", Layout::Cheonjiin),
        ("cheonjiin-plus", Layout::CheonjiinPlus),
        ("cheonjiin-bottom", Layout::CheonjiinBottom),
        ("cheonjiin-side", Layout::CheonjiinSide),
        ("cheonjiin-flick", Layout::CheonjiinFlick),
        ("naratgul", Layout::Naratgul),
        ("naratgul-plus", Layout::NaratgulPlus),
        ("naratgul-flick", Layout::NaratgulFlick),
        ("sky2", Layout::Sky2),
        ("vega", Layout::Vega),
        ("danmoeum", Layout::Danmoeum),
        ("motorola", Layout::Motorola),
    ];
    for (id, expected) in all_ko {
        assert_eq!(Layout::from_id(id), Some(expected), "from_id({id})");
        assert_eq!(expected.id(), id, "id({expected:?})");
    }
}

#[test]
fn openmoa_eight_way_sectors_chained_transitions_and_words() {
    // 8-way sector classification + deadzone
    assert_eq!(OpenMoaDir::from_delta(3.0, 4.0), None);
    assert_eq!(OpenMoaDir::from_delta(40.0, 0.0), Some(OpenMoaDir::Right));
    assert_eq!(OpenMoaDir::from_delta(-40.0, 0.0), Some(OpenMoaDir::Left));
    assert_eq!(OpenMoaDir::from_delta(0.0, -40.0), Some(OpenMoaDir::Up));
    assert_eq!(OpenMoaDir::from_delta(0.0, 40.0), Some(OpenMoaDir::Down));
    assert_eq!(
        OpenMoaDir::from_delta(30.0, 30.0),
        Some(OpenMoaDir::DownRight)
    );
    assert_eq!(
        OpenMoaDir::from_delta(-30.0, 30.0),
        Some(OpenMoaDir::DownLeft)
    );
    assert_eq!(
        OpenMoaDir::from_delta(30.0, -30.0),
        Some(OpenMoaDir::UpRight)
    );
    assert_eq!(
        OpenMoaDir::from_delta(-30.0, -30.0),
        Some(OpenMoaDir::UpLeft)
    );

    // Chained drag transitions
    let mut g = OpenMoaGesture::new();
    g.push_dir(OpenMoaDir::Right); // ㅏ
    assert_eq!(g.vowel_keys(), Some("k"));
    g.push_dir(OpenMoaDir::Left); // ㅐ
    assert_eq!(g.vowel_keys(), Some("o"));
    g.push_dir(OpenMoaDir::Right); // ㅑ
    assert_eq!(g.vowel_keys(), Some("i"));
    g.push_dir(OpenMoaDir::Left); // ㅒ
    assert_eq!(g.vowel_keys(), Some("O"));

    let mut g2 = OpenMoaGesture::new();
    g2.push_dir(OpenMoaDir::Up); // ㅗ
    g2.push_dir(OpenMoaDir::Right); // ㅘ
    g2.push_dir(OpenMoaDir::Left); // ㅙ
    assert_eq!(g2.vowel_keys(), Some("ho"));
    assert_eq!(g2.tokens(), "^><");

    let mut g3 = OpenMoaGesture::new();
    g3.push_dir(OpenMoaDir::Up); // ㅗ
    g3.push_dir(OpenMoaDir::Down); // ㅚ
    g3.push_dir(OpenMoaDir::Up); // ㅛ
    assert_eq!(g3.vowel_keys(), Some("y"));

    let mut g4 = OpenMoaGesture::new();
    g4.push_dir(OpenMoaDir::Down); // ㅜ
    g4.push_dir(OpenMoaDir::Left); // ㅝ
    g4.push_dir(OpenMoaDir::Right); // ㅞ
    assert_eq!(g4.vowel_keys(), Some("np"));

    // Full word suite + fallback Cheonjiin vowel keys (`1=ㅣ, 2=ㆍ, 3=ㅡ`)
    assert_eq!(compose_seq(Layout::OpenMoa, "g>sr3f"), "한글");
    assert_eq!(compose_seq(Layout::OpenMoa, "r>d_t3"), "가우스");
    assert_eq!(compose_seq(Layout::OpenMoa, "z1q^e3"), "키보드");
    assert_eq!(compose_seq(Layout::OpenMoa, "r>qt"), "값");
    assert_eq!(compose_seq(Layout::OpenMoa, "d^><"), "왜");
    assert_eq!(compose_seq(Layout::OpenMoa, "d31"), "의");
    assert_eq!(compose_seq(Layout::OpenMoa, "T>d"), "쌍");
    assert_eq!(compose_seq(Layout::OpenMoa, "g12sr3f"), "한글"); // Cheonjiin vowel fallback
}

#[test]
fn cheonjiin_five_variants_compose_real_words_and_backspace() {
    // Existing Cheonjiin
    assert_eq!(compose_seq(Layout::Cheonjiin, "881254355"), "한글");
    assert_eq!(compose_seq(Layout::Cheonjiin, "888120"), "쌍");

    // Cheonjiin-Plus (split 14 consonants + double-tap tense + 1/2/3 vowels)
    for (seq, expected) in [
        ("g12sr3f", "한글"),
        ("r12d32t3", "가우스"),
        ("z1q23e3", "키보드"),
        ("r12qt", "값"),
        ("d23121", "왜"),
        ("d31", "의"),
        ("tt12d", "쌍"),
    ] {
        assert_eq!(
            compose_seq(Layout::CheonjiinPlus, seq),
            expected,
            "cheonjiin-plus {seq}"
        );
    }

    // Cheonjiin-Bottom (*=ㅣ, 0=ㆍ, #=ㅡ, 1..7 consonants)
    for (seq, expected) in [
        ("55*021#22", "한글"),
        ("1*07#05#", "가우스"),
        ("11*40#3#", "키보드"),
        ("1*045", "값"),
        ("70#*0*", "왜"),
        ("7#*", "의"),
        ("555*07", "쌍"),
    ] {
        assert_eq!(
            compose_seq(Layout::CheonjiinBottom, seq),
            expected,
            "cheonjiin-bottom {seq}"
        );
    }

    // Cheonjiin-Side (3=ㅣ, 6=ㆍ, 9=ㅡ, 1,2,4,5,7,8,0 consonants)
    for (seq, expected) in [
        ("773621922", "한글"),
        ("13609679", "가우스"),
        ("11356949", "키보드"),
        ("13657", "값"),
        ("069363", "왜"),
        ("093", "의"),
        ("777360", "쌍"),
    ] {
        assert_eq!(
            compose_seq(Layout::CheonjiinSide, seq),
            expected,
            "cheonjiin-side {seq}"
        );
    }

    // Cheonjiin-Flick (1-stroke directional flicks)
    for (seq, expected) in [
        ("8^2>5435^", "한글"),
        ("42>02_83", "가우스"),
        ("4^172^63", "키보드"),
        ("42>78", "값"),
        ("02^2>1", "왜"),
        ("031", "의"),
        ("8_2>0", "쌍"),
    ] {
        assert_eq!(
            compose_seq(Layout::CheonjiinFlick, seq),
            expected,
            "cheonjiin-flick {seq}"
        );
    }
}

#[test]
fn naratgul_three_variants_compose_real_words() {
    // Existing Naratgul
    assert_eq!(compose_seq(Layout::Naratgul, "8*32104"), "한글");

    // Naratgul-Plus (direct split vowels k/j/h/n/l/m + * stroke + # tense)
    for (seq, expected) in [
        ("8*k21m4", "한글"),
        ("1k8n7m", "가우스"),
        ("1*l5*h2*m", "키보드"),
        ("1k5*7", "값"),
        ("8hkl", "왜"),
        ("8ml", "의"),
        ("7#k8", "쌍"),
    ] {
        assert_eq!(
            compose_seq(Layout::NaratgulPlus, seq),
            expected,
            "naratgul-plus {seq}"
        );
    }

    // Naratgul-Flick (^=획추가, _=쌍자음 or 2nd vowel)
    for (seq, expected) in [
        ("8^32104", "한글"),
        ("1386_70", "가우스"),
        ("1^95^62^0", "키보드"),
        ("135^7", "값"),
        ("8639", "왜"),
        ("809", "의"),
        ("7_38", "쌍"),
    ] {
        assert_eq!(
            compose_seq(Layout::NaratgulFlick, seq),
            expected,
            "naratgul-flick {seq}"
        );
    }
}

#[test]
fn sky2_vega_danmoeum_motorola_and_dubeolsik_mobile_compose_real_words() {
    // SKY-II
    for (seq, expected) in [
        ("55821022", "한글"),
        ("1879950", "가우스"),
        ("11004930", "키보드"),
        ("1845", "값"),
        ("79800", "왜"),
        ("70#00", "의"),
        ("5#87", "쌍"),
    ] {
        assert_eq!(compose_seq(Layout::Sky2, seq), expected, "sky2 {seq}");
    }

    // VEGA
    for (seq, expected) in [
        ("**3512255", "한글"),
        ("13*07722", "가우스"),
        ("11289422", "키보드"),
        ("13877", "값"),
        ("*932", "왜"),
        ("*22|2", "의"),
        ("7773*", "쌍"),
    ] {
        assert_eq!(compose_seq(Layout::Vega, seq), expected, "vega {seq}");
    }

    // Danmoeum (20-key)
    for (seq, expected) in [
        ("ghsrmf", "한글"),
        ("rhdntm", "가우스"),
        ("zjqyem", "키보드"),
        ("rhqt", "값"),
        ("dyhj", "왜"),
        ("dmj", "의"),
        ("tthd", "쌍"),
        ("dhh", "야"),
        ("duu", "여"),
        ("dyy", "요"),
        ("dnn", "유"),
    ] {
        assert_eq!(
            compose_seq(Layout::Danmoeum, seq),
            expected,
            "danmoeum {seq}"
        );
    }

    // Motorola Korea 3x4
    for (seq, expected) in [
        ("00321995", "한글"),
        ("13066899", "가우스"),
        ("11976499", "키보드"),
        ("1378", "값"),
        ("0639", "왜"),
        ("099|9", "의"),
        ("8#30", "쌍"),
    ] {
        assert_eq!(
            compose_seq(Layout::Motorola, seq),
            expected,
            "motorola {seq}"
        );
    }

    // Dubeolsik-Mobile (double-tap Shift + physical Shift)
    for (seq, expected) in [
        ("gksrmf", "한글"),
        ("rkdntm", "가우스"),
        ("zlqhem", "키보드"),
        ("rkqt", "값"),
        ("dhk|l", "와ㅣ"),
        ("dho", "왜"),
        ("dml", "의"),
        ("ttkd", "쌍"),
        ("Tkd", "쌍"), // physical Shift still works
        ("dooo", "얘ㅐ"),
        ("doo", "얘"),
        ("dpp", "예"),
    ] {
        assert_eq!(
            compose_seq(Layout::DubeolsikMobile, seq),
            expected,
            "dubeolsik-mobile {seq}"
        );
    }
}

#[test]
fn backspace_reverses_last_key_cleanly_across_all_twelve_new_layouts() {
    let cases = [
        (Layout::OpenMoa, "g>sr3f", "한그"),
        (Layout::CheonjiinPlus, "g12sr3f", "한그"),
        (Layout::CheonjiinBottom, "55*021#22", "한근"),
        (Layout::CheonjiinSide, "773621922", "한근"),
        (Layout::CheonjiinFlick, "8^2>5435^", "한근"),
        (Layout::NaratgulPlus, "8*k21m4", "한그"),
        (Layout::NaratgulFlick, "8^32104", "한그"),
        (Layout::Sky2, "55821022", "한근"),
        (Layout::Vega, "**3512255", "한근"),
        (Layout::Danmoeum, "ghsrmf", "한그"),
        (Layout::Motorola, "00321995", "한그"),
        (Layout::DubeolsikMobile, "gksrmf", "한그"),
    ];
    for (layout, seq, after_bs) in cases {
        let mut c = LayoutComposer::new(layout);
        for ch in seq.chars() {
            c.push(ch);
        }
        assert_eq!(c.text(), "한글", "{layout:?} before backspace");
        c.backspace();
        assert_eq!(c.text(), after_bs, "{layout:?} after backspace");
    }
}
