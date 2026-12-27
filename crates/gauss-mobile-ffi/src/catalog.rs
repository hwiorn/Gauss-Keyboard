//! Dynamic 43-locale, 28-layout, and rich keycap-row catalog for mobile Canvas hosts (Android & iOS).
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
    sub: String,
    weight: f32,
    role: &'static str,
}

fn cap(token: &str, label: &str, sub: &str) -> KeyCap {
    KeyCap {
        token: token.to_owned(),
        label: label.to_owned(),
        sub: sub.to_owned(),
        weight: 1.0,
        role: "char",
    }
}

const ROW_SUBS: [&[&str]; 3] = [
    &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
    &["@", "#", "$", "%", "&", "-", "+", "(", ")"],
    &["!", "?", ":", ";", "'", "\"", "/"],
];

fn row_sub(row_idx: usize, col_idx: usize) -> &'static str {
    ROW_SUBS
        .get(row_idx)
        .and_then(|r| r.get(col_idx))
        .copied()
        .unwrap_or("")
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
            vec![
                cap("1", "ㅣ", "1"),
                cap("2", "ㆍ", "2"),
                cap("3", "ㅡ", "3"),
            ],
            vec![
                cap("4", "ㄱㅋ", "4"),
                cap("5", "ㄴㄹ", "5"),
                cap("6", "ㄷㅌ", "6"),
            ],
            vec![
                cap("7", "ㅂㅍ", "7"),
                cap("8", "ㅅㅎ", "8"),
                cap("9", "ㅈㅊ", "9"),
            ],
            vec![cap("0", "ㅇㅁ", "0")],
        ],
        "cheonjiin-flick" => vec![
            vec![
                cap("1", "ㅣ", "1"),
                cap("2", "ㆍ", "ㅏㅓㅗㅜ"),
                cap("3", "ㅡ", "3"),
            ],
            vec![
                cap("4", "ㄱ", "ㅋㄲ"),
                cap("5", "ㄴ", "ㄹ"),
                cap("6", "ㄷ", "ㅌㄸ"),
            ],
            vec![
                cap("7", "ㅂ", "ㅍㅃ"),
                cap("8", "ㅅ", "ㅎㅆ"),
                cap("9", "ㅈ", "ㅊㅉ"),
            ],
            vec![cap("0", "ㅇ", "ㅁ")],
        ],
        "cheonjiin-bottom" => vec![
            vec![
                cap("1", "ㄱㅋ", "1"),
                cap("2", "ㄴㄹ", "2"),
                cap("3", "ㄷㅌ", "3"),
            ],
            vec![
                cap("4", "ㅂㅍ", "4"),
                cap("5", "ㅅㅎ", "5"),
                cap("6", "ㅈㅊ", "6"),
            ],
            vec![cap("7", "ㅇㅁ", "7")],
            vec![
                cap("*", "ㅣ", "*"),
                cap("0", "ㆍ", "0"),
                cap("#", "ㅡ", "#"),
            ],
        ],
        "cheonjiin-side" => vec![
            vec![
                cap("1", "ㄱㅋ", "1"),
                cap("2", "ㄴㄹ", "2"),
                cap("3", "ㅣ", "3"),
            ],
            vec![
                cap("4", "ㄷㅌ", "4"),
                cap("5", "ㅂㅍ", "5"),
                cap("6", "ㆍ", "6"),
            ],
            vec![
                cap("7", "ㅅㅎ", "7"),
                cap("8", "ㅈㅊ", "8"),
                cap("9", "ㅡ", "9"),
            ],
            vec![cap("0", "ㅇㅁ", "0")],
        ],
        "cheonjiin-plus" => vec![
            vec![
                cap("q", "ㅂ", "ㅃ"),
                cap("w", "ㅈ", "ㅉ"),
                cap("e", "ㄷ", "ㄸ"),
                cap("r", "ㄱ", "ㄲ"),
                cap("t", "ㅅ", "ㅆ"),
                cap("1", "ㅣ", "1"),
                cap("2", "ㆍ", "2"),
                cap("3", "ㅡ", "3"),
            ],
            vec![
                cap("a", "ㅁ", "@"),
                cap("s", "ㄴ", "#"),
                cap("d", "ㅇ", "$"),
                cap("f", "ㄹ", "%"),
                cap("g", "ㅎ", "&"),
            ],
            vec![
                cap("z", "ㅋ", "!"),
                cap("x", "ㅌ", "?"),
                cap("c", "ㅊ", ":"),
                cap("v", "ㅍ", ";"),
            ],
        ],
        "naratgul" => vec![
            vec![
                cap("1", "ㄱ", "1"),
                cap("2", "ㄴ", "2"),
                cap("3", "ㅏㅓ", "3"),
            ],
            vec![
                cap("4", "ㄹ", "4"),
                cap("5", "ㅁ", "5"),
                cap("6", "ㅗㅜ", "6"),
            ],
            vec![
                cap("7", "ㅅ", "7"),
                cap("8", "ㅇ", "8"),
                cap("9", "ㅣ", "9"),
            ],
            vec![
                cap("*", "획", "*"),
                cap("0", "ㅡ", "0"),
                cap("#", "쌍", "#"),
            ],
        ],
        "naratgul-flick" => vec![
            vec![
                cap("1", "ㄱ", "ㅋㄲ"),
                cap("2", "ㄴ", "ㄷㅌ"),
                cap("3", "ㅏ", "ㅑㅓ"),
            ],
            vec![
                cap("4", "ㄹ", "4"),
                cap("5", "ㅁ", "ㅂㅍ"),
                cap("6", "ㅗ", "ㅛㅜ"),
            ],
            vec![
                cap("7", "ㅅ", "ㅈㅊ"),
                cap("8", "ㅇ", "ㅎ"),
                cap("9", "ㅣ", "9"),
            ],
            vec![
                cap("*", "획", "*"),
                cap("0", "ㅡ", "0"),
                cap("#", "쌍", "#"),
            ],
        ],
        "naratgul-plus" => vec![
            vec![
                cap("1", "ㄱ", "1"),
                cap("2", "ㄴ", "2"),
                cap("4", "ㄹ", "4"),
                cap("5", "ㅁ", "5"),
                cap("7", "ㅅ", "7"),
                cap("8", "ㅇ", "8"),
            ],
            vec![
                cap("k", "ㅏ", "ㅑ"),
                cap("j", "ㅓ", "ㅕ"),
                cap("h", "ㅗ", "ㅛ"),
                cap("n", "ㅜ", "ㅠ"),
                cap("l", "ㅣ", "ㅐ"),
                cap("m", "ㅡ", "ㅢ"),
            ],
            vec![cap("*", "획", "*"), cap("#", "쌍", "#")],
        ],
        "openmoa" => vec![
            vec![
                cap(
                    if shifted { "Q" } else { "q" },
                    if shifted { "ㅃ" } else { "ㅂ" },
                    "ㅃ",
                ),
                cap(
                    if shifted { "W" } else { "w" },
                    if shifted { "ㅉ" } else { "ㅈ" },
                    "ㅉ",
                ),
                cap(
                    if shifted { "E" } else { "e" },
                    if shifted { "ㄸ" } else { "ㄷ" },
                    "ㄸ",
                ),
                cap(
                    if shifted { "R" } else { "r" },
                    if shifted { "ㄲ" } else { "ㄱ" },
                    "ㄲ",
                ),
                cap(
                    if shifted { "T" } else { "t" },
                    if shifted { "ㅆ" } else { "ㅅ" },
                    "ㅆ",
                ),
            ],
            vec![
                cap("a", "ㅁ", "1"),
                cap("s", "ㄴ", "2"),
                cap("d", "ㅇ", "3"),
                cap("f", "ㄹ", "4"),
                cap("g", "ㅎ", "5"),
            ],
            vec![
                cap("z", "ㅋ", "!"),
                cap("x", "ㅌ", "?"),
                cap("c", "ㅊ", "."),
                cap("v", "ㅍ", ","),
            ],
        ],
        "sky2" => vec![
            vec![
                cap("1", "ㄱㅋ", "1"),
                cap("2", "ㄴㄹ", "2"),
                cap("3", "ㄷㅌ", "3"),
            ],
            vec![
                cap("4", "ㅂㅍ", "4"),
                cap("5", "ㅅㅎ", "5"),
                cap("6", "ㅈㅊ", "6"),
            ],
            vec![
                cap("7", "ㅇㅁ", "7"),
                cap("8", "ㅏㅓ", "8"),
                cap("9", "ㅗㅜ", "9"),
            ],
            vec![
                cap("*", "획", "*"),
                cap("0", "ㅡㅣ", "0"),
                cap("#", "쌍", "#"),
            ],
        ],
        "vega" => vec![
            vec![
                cap("1", "ㄱㅋ", "1"),
                cap("2", "ㅣㅡ", "2"),
                cap("3", "ㅏㅑ", "3"),
            ],
            vec![
                cap("4", "ㄷㅌ", "4"),
                cap("5", "ㄴㄹ", "5"),
                cap("6", "ㅓㅕ", "6"),
            ],
            vec![
                cap("7", "ㅁㅅ", "7"),
                cap("8", "ㅂㅍ", "8"),
                cap("9", "ㅗㅛ", "9"),
            ],
            vec![
                cap("*", "ㅇㅎ", "*"),
                cap("0", "ㅜㅠ", "0"),
                cap("#", "ㅈㅊ", "#"),
            ],
        ],
        "danmoeum" => vec![
            vec![
                cap("q", "ㅂ", "ㅃ"),
                cap("w", "ㅈ", "ㅉ"),
                cap("e", "ㄷ", "ㄸ"),
                cap("r", "ㄱ", "ㄲ"),
                cap("t", "ㅅ", "ㅆ"),
                cap("y", "ㅗ", "ㅛ"),
                cap("u", "ㅓ", "ㅕ"),
            ],
            vec![
                cap("a", "ㅁ", "@"),
                cap("s", "ㄴ", "#"),
                cap("d", "ㅇ", "$"),
                cap("f", "ㄹ", "%"),
                cap("g", "ㅎ", "&"),
                cap("h", "ㅏ", "ㅑ"),
                cap("j", "ㅣ", "ㅐ"),
            ],
            vec![
                cap("z", "ㅋ", "!"),
                cap("x", "ㅌ", "?"),
                cap("c", "ㅊ", ":"),
                cap("v", "ㅍ", ";"),
                cap("n", "ㅜ", "ㅠ"),
                cap("m", "ㅡ", "ㅢ"),
            ],
        ],
        "motorola" => vec![
            vec![
                cap("1", "ㄱㅋ", "1"),
                cap("2", "ㄴㅁ", "2"),
                cap("3", "ㅏㅓ", "3"),
            ],
            vec![
                cap("4", "ㄷㅌ", "4"),
                cap("5", "ㄹ", "5"),
                cap("6", "ㅗㅜ", "6"),
            ],
            vec![
                cap("7", "ㅂㅍ", "7"),
                cap("8", "ㅅ", "8"),
                cap("9", "ㅣㅡ", "9"),
            ],
            vec![
                cap("*", "ㅈㅊ", "*"),
                cap("0", "ㅇㅎ", "0"),
                cap("#", "한", "#"),
            ],
        ],
        other => {
            let layout = Layout::from_id(other).unwrap_or(Layout::Dubeolsik);
            ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
                .iter()
                .enumerate()
                .map(|(row_idx, row)| {
                    row.chars()
                        .enumerate()
                        .map(|(col_idx, ch)| {
                            let send = if shifted { ch.to_ascii_uppercase() } else { ch };
                            let label = layout.key_label(send).unwrap_or(send).to_string();
                            cap(&send.to_string(), &label, row_sub(row_idx, col_idx))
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
                .enumerate()
                .map(|(row_idx, row)| {
                    row.chars()
                        .enumerate()
                        .map(|(col_idx, ch)| {
                            let mapped = loc.key(ch, shifted).unwrap_or(if shifted {
                                ch.to_ascii_uppercase()
                            } else {
                                ch
                            });
                            let s = mapped.to_string();
                            cap(&s, &s, row_sub(row_idx, col_idx))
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
                    .enumerate()
                    .map(|(row_idx, (keys, labels))| {
                        keys.chars()
                            .zip(labels.chars())
                            .enumerate()
                            .map(|(col_idx, (k, l))| {
                                cap(&k.to_string(), &l.to_string(), row_sub(row_idx, col_idx))
                            })
                            .collect()
                    })
                    .collect()
            }
            Mode::Conversion => ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
                .iter()
                .enumerate()
                .map(|(row_idx, row)| {
                    row.chars()
                        .enumerate()
                        .map(|(col_idx, ch)| {
                            let s = if shifted {
                                ch.to_ascii_uppercase().to_string()
                            } else {
                                ch.to_string()
                            };
                            cap(&s, &s, row_sub(row_idx, col_idx))
                        })
                        .collect()
                })
                .collect(),
        }
    } else {
        ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
            .iter()
            .enumerate()
            .map(|(row_idx, row)| {
                row.chars()
                    .enumerate()
                    .map(|(col_idx, ch)| {
                        let s = if shifted {
                            ch.to_ascii_uppercase().to_string()
                        } else {
                            ch.to_string()
                        };
                        cap(&s, &s, row_sub(row_idx, col_idx))
                    })
                    .collect()
            })
            .collect()
    };
    serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into())
}
