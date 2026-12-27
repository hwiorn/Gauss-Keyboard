//! Dynamic 43-locale, 28-layout, and keycap-row catalog for mobile FFI hosts (Android & iOS).
use gauss_keyboard::{
    layouts::Layout,
    locale::{catalogue, lookup, Mode},
};
use serde::Serialize;

#[derive(Serialize)]
struct LocaleInfo {
    id: &'static str,
    name: &'static str,
    rtl: bool,
    mode: &'static str,
}

#[derive(Serialize)]
struct LayoutInfo {
    id: &'static str,
    name: &'static str,
    category: &'static str,
}

#[derive(Serialize)]
struct KeyCap {
    token: String,
    label: String,
}

fn cap(token: &str, label: &str) -> KeyCap {
    KeyCap {
        token: token.to_owned(),
        label: label.to_owned(),
    }
}

pub fn list_locales_json() -> String {
    let lang_names = gauss_keyboard::language::catalogue();
    let items: Vec<LocaleInfo> = catalogue()
        .iter()
        .map(|l| {
            let name = lang_names
                .iter()
                .find(|entry| entry.id == l.id)
                .map(|entry| entry.language)
                .unwrap_or(l.id);
            LocaleInfo {
                id: l.id,
                name,
                rtl: l.rtl,
                mode: match l.mode {
                    Mode::Direct => "direct",
                    Mode::Korean => "korean",
                    Mode::Conversion => "conversion",
                },
            }
        })
        .collect();
    serde_json::to_string(&items).unwrap_or_else(|_| "[]".into())
}

pub fn list_layouts_json() -> String {
    const ALL_LAYOUTS: [(&str, &str, &str); 28] = [
        ("dubeolsik", "두벌식 (표준)", "korean"),
        ("dubeolsik-mobile", "두벌식 모바일 (더블탭)", "korean"),
        ("openmoa", "OpenMoa (8방향 모아치기)", "korean"),
        ("cheonjiin", "천지인 (표준)", "korean"),
        ("cheonjiin-plus", "천지인 플러스 (14자음)", "korean"),
        ("cheonjiin-bottom", "천지인 하단모음", "korean"),
        ("cheonjiin-side", "천지인 우측모음", "korean"),
        ("cheonjiin-flick", "천지인 플릭", "korean"),
        ("naratgul", "나랏글 (표준)", "korean"),
        ("naratgul-plus", "나랏글 플러스", "korean"),
        ("naratgul-flick", "나랏글 플릭", "korean"),
        ("sky2", "SKY-II (스카이2)", "korean"),
        ("vega", "VEGA (베가)", "korean"),
        ("danmoeum", "단모음 (20키)", "korean"),
        ("motorola", "모토로라 3×4", "korean"),
        ("3-90", "세벌식 390", "korean"),
        ("3-91", "세벌식 최종 (391)", "korean"),
        ("3-2011", "세벌식 3-2011", "korean"),
        ("3-2012", "세벌식 3-2012", "korean"),
        ("3-sun1990", "세벌식 순아래 1990", "korean"),
        ("3-91_noshift", "세벌식 최종 노시프트", "korean"),
        ("3m-anmatae", "안마태 소리글판", "korean"),
        ("3-p3", "세벌식 3-P3", "korean"),
        ("sin3-p2", "신세벌식 P2", "korean"),
        ("qwerty", "QWERTY", "latin"),
        ("dvorak", "Dvorak", "latin"),
        ("colemak", "Colemak", "latin"),
        ("workman", "Workman", "latin"),
    ];
    let items: Vec<LayoutInfo> = ALL_LAYOUTS
        .iter()
        .map(|&(id, name, category)| LayoutInfo { id, name, category })
        .collect();
    serde_json::to_string(&items).unwrap_or_else(|_| "[]".into())
}

fn korean_rows(layout_id: &str, shifted: bool) -> Vec<Vec<KeyCap>> {
    match layout_id {
        "cheonjiin" => vec![
            vec![cap("1", "ㅣ"), cap("2", "ㆍ"), cap("3", "ㅡ")],
            vec![cap("4", "ㄱㅋ"), cap("5", "ㄴㄹ"), cap("6", "ㄷㅌ")],
            vec![cap("7", "ㅂㅍ"), cap("8", "ㅅㅎ"), cap("9", "ㅈㅊ")],
            vec![cap("0", "ㅇㅁ")],
        ],
        "cheonjiin-flick" => vec![
            vec![
                cap("2>", "ㅏ"),
                cap("2<", "ㅓ"),
                cap("2^", "ㅗ"),
                cap("2_", "ㅜ"),
                cap("^", "2nd"),
                cap("_", "쌍"),
            ],
            vec![cap("1", "ㅣ"), cap("2", "ㆍ"), cap("3", "ㅡ")],
            vec![cap("4", "ㄱㅋ"), cap("5", "ㄴㄹ"), cap("6", "ㄷㅌ")],
            vec![cap("7", "ㅂㅍ"), cap("8", "ㅅㅎ"), cap("9", "ㅈㅊ")],
            vec![cap("0", "ㅇㅁ")],
        ],
        "cheonjiin-bottom" => vec![
            vec![cap("1", "ㄱㅋ"), cap("2", "ㄴㄹ"), cap("3", "ㄷㅌ")],
            vec![cap("4", "ㅂㅍ"), cap("5", "ㅅㅎ"), cap("6", "ㅈㅊ")],
            vec![cap("7", "ㅇㅁ")],
            vec![cap("*", "ㅣ"), cap("0", "ㆍ"), cap("#", "ㅡ")],
        ],
        "cheonjiin-side" => vec![
            vec![cap("1", "ㄱㅋ"), cap("2", "ㄴㄹ"), cap("3", "ㅣ")],
            vec![cap("4", "ㄷㅌ"), cap("5", "ㅂㅍ"), cap("6", "ㆍ")],
            vec![cap("7", "ㅅㅎ"), cap("8", "ㅈㅊ"), cap("9", "ㅡ")],
            vec![cap("0", "ㅇㅁ")],
        ],
        "cheonjiin-plus" => vec![
            vec![
                cap("q", "ㅂ"),
                cap("w", "ㅈ"),
                cap("e", "ㄷ"),
                cap("r", "ㄱ"),
                cap("t", "ㅅ"),
                cap("1", "ㅣ"),
                cap("2", "ㆍ"),
                cap("3", "ㅡ"),
            ],
            vec![
                cap("a", "ㅁ"),
                cap("s", "ㄴ"),
                cap("d", "ㅇ"),
                cap("f", "ㄹ"),
                cap("g", "ㅎ"),
            ],
            vec![
                cap("z", "ㅋ"),
                cap("x", "ㅌ"),
                cap("c", "ㅊ"),
                cap("v", "ㅍ"),
            ],
        ],
        "naratgul" | "naratgul-flick" => vec![
            vec![cap("1", "ㄱ"), cap("2", "ㄴ"), cap("3", "ㅏㅓ")],
            vec![cap("4", "ㄹ"), cap("5", "ㅁ"), cap("6", "ㅗㅜ")],
            vec![cap("7", "ㅅ"), cap("8", "ㅇ"), cap("9", "ㅣ")],
            vec![cap("*", "획"), cap("0", "ㅡ"), cap("#", "쌍")],
        ],
        "naratgul-plus" => vec![
            vec![
                cap("1", "ㄱ"),
                cap("2", "ㄴ"),
                cap("4", "ㄹ"),
                cap("5", "ㅁ"),
                cap("7", "ㅅ"),
                cap("8", "ㅇ"),
            ],
            vec![
                cap("k", "ㅏ"),
                cap("j", "ㅓ"),
                cap("h", "ㅗ"),
                cap("n", "ㅜ"),
                cap("l", "ㅣ"),
                cap("m", "ㅡ"),
            ],
            vec![cap("*", "획"), cap("#", "쌍")],
        ],
        "openmoa" => vec![
            vec![
                cap(">", "ㅏ >"),
                cap("<", "ㅓ <"),
                cap("^", "ㅗ ^"),
                cap("_", "ㅜ _"),
                cap("3", "ㅡ 3"),
                cap("1", "ㅣ 1"),
            ],
            vec![
                cap(
                    if shifted { "Q" } else { "q" },
                    if shifted { "ㅃ" } else { "ㅂ" },
                ),
                cap(
                    if shifted { "W" } else { "w" },
                    if shifted { "ㅉ" } else { "ㅈ" },
                ),
                cap(
                    if shifted { "E" } else { "e" },
                    if shifted { "ㄸ" } else { "ㄷ" },
                ),
                cap(
                    if shifted { "R" } else { "r" },
                    if shifted { "ㄲ" } else { "ㄱ" },
                ),
                cap(
                    if shifted { "T" } else { "t" },
                    if shifted { "ㅆ" } else { "ㅅ" },
                ),
            ],
            vec![
                cap("a", "ㅁ"),
                cap("s", "ㄴ"),
                cap("d", "ㅇ"),
                cap("f", "ㄹ"),
                cap("g", "ㅎ"),
            ],
            vec![
                cap("z", "ㅋ"),
                cap("x", "ㅌ"),
                cap("c", "ㅊ"),
                cap("v", "ㅍ"),
            ],
        ],
        "sky2" => vec![
            vec![cap("1", "ㄱㅋ"), cap("2", "ㄴㄹ"), cap("3", "ㄷㅌ")],
            vec![cap("4", "ㅂㅍ"), cap("5", "ㅅㅎ"), cap("6", "ㅈㅊ")],
            vec![cap("7", "ㅇㅁ"), cap("8", "ㅏㅓ"), cap("9", "ㅗㅜ")],
            vec![cap("*", "획"), cap("0", "ㅡㅣ"), cap("#", "쌍")],
        ],
        "vega" => vec![
            vec![cap("1", "ㄱㅋ"), cap("2", "ㅣㅡ"), cap("3", "ㅏㅑ")],
            vec![cap("4", "ㄷㅌ"), cap("5", "ㄴㄹ"), cap("6", "ㅓㅕ")],
            vec![cap("7", "ㅁㅅ"), cap("8", "ㅂㅍ"), cap("9", "ㅗㅛ")],
            vec![cap("*", "ㅇㅎ"), cap("0", "ㅜㅠ"), cap("#", "ㅈㅊ")],
        ],
        "danmoeum" => vec![
            vec![
                cap("q", "ㅂ"),
                cap("w", "ㅈ"),
                cap("e", "ㄷ"),
                cap("r", "ㄱ"),
                cap("t", "ㅅ"),
                cap("y", "ㅗ"),
                cap("u", "ㅓ"),
            ],
            vec![
                cap("a", "ㅁ"),
                cap("s", "ㄴ"),
                cap("d", "ㅇ"),
                cap("f", "ㄹ"),
                cap("g", "ㅎ"),
                cap("h", "ㅏ"),
                cap("j", "ㅣ"),
            ],
            vec![
                cap("z", "ㅋ"),
                cap("x", "ㅌ"),
                cap("c", "ㅊ"),
                cap("v", "ㅍ"),
                cap("n", "ㅜ"),
                cap("m", "ㅡ"),
            ],
        ],
        "motorola" => vec![
            vec![cap("1", "ㄱㅋ"), cap("2", "ㄴㅁ"), cap("3", "ㅏㅓ")],
            vec![cap("4", "ㄷㅌ"), cap("5", "ㄹ"), cap("6", "ㅗㅜ")],
            vec![cap("7", "ㅂㅍ"), cap("8", "ㅅ"), cap("9", "ㅣㅡ")],
            vec![cap("*", "ㅈㅊ"), cap("0", "ㅇㅎ"), cap("#", "한")],
        ],
        other => {
            let layout = Layout::from_id(other).unwrap_or(Layout::Dubeolsik);
            ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
                .iter()
                .map(|row| {
                    row.chars()
                        .map(|ch| {
                            let send = if shifted { ch.to_ascii_uppercase() } else { ch };
                            let label = layout.key_label(send).unwrap_or(send).to_string();
                            cap(&send.to_string(), &label)
                        })
                        .collect()
                })
                .collect()
        }
    }
}

pub fn key_rows_json(locale_id: &str, layout_id: &str, shifted: bool) -> String {
    let rows: Vec<Vec<KeyCap>> = if locale_id == "ko" {
        korean_rows(layout_id, shifted)
    } else if let Some(loc) = lookup(locale_id) {
        match loc.mode {
            Mode::Direct => ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
                .iter()
                .map(|row| {
                    row.chars()
                        .map(|ch| {
                            let mapped = loc.key(ch, shifted).unwrap_or(if shifted {
                                ch.to_ascii_uppercase()
                            } else {
                                ch
                            });
                            let s = mapped.to_string();
                            cap(&s, &s)
                        })
                        .collect()
                })
                .collect(),
            Mode::Korean => korean_rows(layout_id, shifted),
            Mode::Conversion if locale_id == "chewing" => {
                const BOPOMOFO: [(&str, &str); 3] = [
                    ("qwertyuiop", "ㄆㄊㄍㄐㄔㄗㄧㄛㄟㄣ"),
                    ("asdfghjkl", "ㄇㄋㄎㄑㄕㄘㄨㄜㄠ"),
                    ("zxcvbnm", "ㄈㄌㄏㄒㄖㄙㄩ"),
                ];
                BOPOMOFO
                    .iter()
                    .map(|(keys, labels)| {
                        keys.chars()
                            .zip(labels.chars())
                            .map(|(k, l)| cap(&k.to_string(), &l.to_string()))
                            .collect()
                    })
                    .collect()
            }
            Mode::Conversion => ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
                .iter()
                .map(|row| {
                    row.chars()
                        .map(|ch| {
                            let s = if shifted {
                                ch.to_ascii_uppercase().to_string()
                            } else {
                                ch.to_string()
                            };
                            cap(&s, &s)
                        })
                        .collect()
                })
                .collect(),
        }
    } else {
        ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
            .iter()
            .map(|row| {
                row.chars()
                    .map(|ch| {
                        let s = if shifted {
                            ch.to_ascii_uppercase().to_string()
                        } else {
                            ch.to_string()
                        };
                        cap(&s, &s)
                    })
                    .collect()
            })
            .collect()
    };
    serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into())
}
