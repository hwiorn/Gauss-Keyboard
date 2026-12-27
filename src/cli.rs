//! Offline language and user dictionary operations. Never read profile history.
use gauss_keyboard::{
    conversion, dictionary,
    layouts::Layout,
    locale::{self, Mode},
};
use std::{io, path::Path};

fn language(id: &str) -> Result<&'static locale::Locale, String> {
    locale::lookup(id).ok_or_else(|| "Unknown language ID; see --languages".into())
}

pub fn languages() -> String {
    let mut lines = vec!["ID\tDirection\tInput".to_owned()];
    for l in locale::catalogue() {
        let kind = match l.mode {
            Mode::Direct => "direct",
            Mode::Korean => "dubeolsik",
            Mode::Conversion => match l.id {
                "ja" => "romaji/kana",
                "chewing" => "zhuyin",
                _ => "pinyin",
            },
        };
        lines.push(format!(
            "{}\t{}\t{kind}",
            l.id,
            if l.rtl { "RTL" } else { "LTR" }
        ));
    }
    lines.join("\n")
}

fn valid(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= 4096 && !text.chars().any(char::is_control)
}

pub fn compose(id: &str, keys: &str) -> Result<String, String> {
    let l = language(id)?;
    if !valid(keys) {
        return Err("Expected 1 to 4096 bytes of printable keys".into());
    }
    match l.mode {
        Mode::Direct => keys
            .chars()
            .map(|c| {
                if c.is_ascii_alphabetic() {
                    l.key(c, c.is_ascii_uppercase())
                        .ok_or_else(|| "Missing key in language layout".to_owned())
                } else {
                    Ok(c)
                }
            })
            .collect(),
        Mode::Korean => Ok(super::compose(Layout::Dubeolsik, keys)),
        Mode::Conversion => {
            let mut composer = conversion::Composer::new(id).ok_or("Unavailable input method")?;
            let mut out = String::new();
            for key in keys.chars() {
                out.push_str(&composer.push(key));
            }
            out.push_str(&composer.commit());
            Ok(out)
        }
    }
}

fn failure(e: io::Error) -> String {
    if e.kind() == io::ErrorKind::AlreadyExists {
        "Dictionary already installed; use merge or explicitly pass --replace".into()
    } else {
        format!("Dictionary operation failed: {}", e.kind())
    }
}

fn metadata(m: dictionary::Metadata) -> String {
    format!("{}\t{}\t{}", m.locale, m.count, m.sha256)
}

pub fn dictionary(args: &[&str]) -> Result<String, String> {
    match args {
        ["list"] => {
            let mut lines = vec!["ID\tWords\tSHA256".to_owned()];
            lines.extend(
                dictionary::list()
                    .map_err(failure)?
                    .into_iter()
                    .map(metadata),
            );
            Ok(lines.join("\n"))
        }
        ["query", id, prefix] | ["query", id, prefix, "--starter"] if valid(prefix) => {
            language(id)?;
            let words = if args.len() == 4 {
                dictionary::builtin(id)
            } else {
                dictionary::load_active(id)
            }
            .map_err(failure)?;
            Ok(words.suggest(prefix, 20).join("\n"))
        }
        ["import", id, path] | ["import", id, path, "--replace"] | ["merge", id, path] => {
            language(id)?;
            let source = Path::new(path);
            let result = match args[0] {
                "merge" => dictionary::install(id, source, true),
                _ if args.len() == 4 => dictionary::install(id, source, false),
                _ => dictionary::import_new(id, source),
            };
            result.map(metadata).map_err(failure)
        }
        ["delete", id, "--confirm"] => {
            language(id)?;
            dictionary::remove(id).map_err(failure)?;
            Ok(format!("Removed user dictionary: {id}"))
        }
        ["delete", _] => Err("Deletion requires --confirm".into()),
        _ => Err(super::USAGE.into()),
    }
}
