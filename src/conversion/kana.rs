fn syllable(prefix: &str, vowel: char) -> Option<String> {
    let index = "aiueo".find(vowel)?;
    let first = match prefix {
        "" => "あいうえお",
        "k" => "かきくけこ",
        "g" => "がぎぐげご",
        "s" => "さしすせそ",
        "z" => "ざじずぜぞ",
        "t" => "たちつてと",
        "d" => "だぢづでど",
        "n" => "なにぬねの",
        "h" => "はひふへほ",
        "b" => "ばびぶべぼ",
        "p" => "ぱぴぷぺぽ",
        "m" => "まみむめも",
        "y" => "やいゆえよ",
        "r" => "らりるれろ",
        "w" => "わいうえを",
        "l" | "x" => "ぁぃぅぇぉ",
        "xts" | "lts" | "xt" | "lt" if vowel == 'u' => return Some("っ".into()),
        "xy" | "ly" => "ゃぃゅぇょ",
        "ts" if vowel == 'u' => return Some("つ".into()),
        "f" if vowel == 'u' => return Some("ふ".into()),
        "v" if vowel == 'u' => return Some("ゔ".into()),
        _ => {
            let root = match prefix {
                "ky" => "き",
                "gy" => "ぎ",
                "sh" | "sy" => "し",
                "j" | "jy" | "zy" => "じ",
                "ch" | "ty" | "cy" => "ち",
                "dy" => "ぢ",
                "ny" => "に",
                "hy" => "ひ",
                "by" => "び",
                "py" => "ぴ",
                "my" => "み",
                "ry" => "り",
                "fy" => "ふ",
                "vy" => "ゔ",
                "ts" => "つ",
                "f" => "ふ",
                "v" => "ゔ",
                "th" => "て",
                "dh" => "で",
                "kw" => "く",
                "gw" => "ぐ",
                "wh" => "う",
                _ => return None,
            };
            let simple = matches!(prefix, "ts" | "f" | "v" | "th" | "dh" | "kw" | "gw" | "wh");
            if vowel == 'i' && !simple {
                return Some(root.into());
            }
            let suffix = if simple {
                "ぁぃぅぇぉ"
            } else {
                "ゃぃゅぇょ"
            };
            return Some(format!("{}{}", root, suffix.chars().nth(index)?));
        }
    };
    first.chars().nth(index).map(|c| c.to_string())
}
pub(super) fn hiragana(input: &str) -> String {
    let chars: Vec<char> = input
        .chars()
        .map(|c| match c {
            'ァ'..='ヶ' => char::from_u32(c as u32 - 96).unwrap_or(c),
            _ => c.to_ascii_lowercase(),
        })
        .collect();
    let mut rem = chars.as_slice();
    let mut result = String::new();
    while let [c, rest @ ..] = rem {
        let next = rest.first().copied();
        if *c == 'n' && next.is_none_or(|n| !"aiueoy".contains(n)) {
            result.push('ん');
            rem = if next == Some('\'')
                || (next == Some('n') && !rest.get(1).is_some_and(|c| "aiueoy".contains(*c)))
            {
                &rest[1..]
            } else {
                rest
            };
            continue;
        }
        if (next == Some(*c) && c.is_ascii_alphabetic() && !"aiueon".contains(*c))
            || rem.starts_with(&['t', 'c', 'h'])
        {
            result.push('っ');
            rem = rest;
            continue;
        }
        if let Some(i) = rem.iter().take(4).position(|k| "aiueo".contains(*k)) {
            if let Some(kana) = syllable(&rem[..i].iter().collect::<String>(), rem[i]) {
                result.push_str(&kana);
                rem = &rem[i + 1..];
                continue;
            }
        }
        result.push(*c);
        rem = rest;
    }
    result
}
pub(super) fn katakana(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ぁ'..='ゖ' => char::from_u32(c as u32 + 96).unwrap_or(c),
            _ => c,
        })
        .collect()
}
