//! Gauss original mobile Unicode letter planes (MIT, 2026-12-27).
//! Compact 10+9+7 geometry, not copies of XKB symbol files or full PC layouts.
//! Left-to-right physical positions are independent of text direction.
//! Accents and letters outside this geometry are direct extra keys.
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Direct,
    Korean,
    Conversion,
}

#[derive(Clone, Copy, Debug)]
pub struct Locale {
    pub id: &'static str,
    pub rtl: bool,
    pub mode: Mode,
    plain: &'static str,
    shifted: Option<&'static str>,
    extra: &'static str,
}

const BASE: &str = "qwertyuiopasdfghjklzxcvbnm";
const Z: &str = "qwertzuiopasdfghjklyxcvbnm";

impl Locale {
    pub fn key(&self, qwerty: char, shift: bool) -> Option<char> {
        let index = BASE.find(qwerty.to_ascii_lowercase())?;
        if shift {
            if let Some(plane) = self.shifted {
                return plane.chars().nth(index);
            }
        }
        let c = self.plain.chars().nth(index)?;
        Some(if shift { c.to_uppercase().next()? } else { c })
    }
    pub fn extras(&self) -> &'static str {
        self.extra
    }
}

pub fn lookup(id: &str) -> Option<&'static Locale> {
    catalogue().iter().find(|l| l.id == id)
}

pub fn catalogue() -> &'static [Locale] {
    static ALL: LazyLock<Vec<Locale>> = LazyLock::new(|| {
        crate::language::catalogue()
            .iter()
            .filter_map(|source| {
                let id = source.id;
                let mut mode = Mode::Direct;
                let mut shifted = None;
                let (plain, extra) = match id {
                    "ko" => {
                        mode = Mode::Korean;
                        ("", "")
                    }
                    "pinyin" | "chewing" | "ja" => {
                        mode = Mode::Conversion;
                        ("", "")
                    }
                    "ar" => ("ضصثقفغعهخحشسيبلاتنمئءؤرلىة", "جدكطذوزظإأآًٌٍَُِّْٰ،؛؟"),
                    "az" => ("qwertyuiopasdfghjklzxcvbnm", "əğıöşüçİ"),
                    "be" => ("йцукенгшўзфывапролдячсміть", "хэжбюё'"),
                    "bg" => ("явертъуиопасдфгхйклзжцвбнм", "щючьш"),
                    "bs" | "hr" => (Z, "čćđšž"),
                    "ca" => (BASE, "àçèéíïòóúü·"),
                    "cs" => (Z, "áčďéěíňóřšťúůýž"),
                    "da" => (BASE, "æøå"),
                    "nb" => (BASE, "æøåàéòóô"),
                    "de" => (Z, "äöüßẞ"),
                    "el" => (";ςερτυθιοπασδφγηξκλζχψωβνμ", "άέήίόύώϊϋΐΰ"),
                    "en" => (BASE, ""),
                    "en@dv" => {
                        shifted = Some("\"<>PYFGCRLAOEUIDHTN:QJKXBM");
                        ("',.pyfgcrlaoeuidhtn;qjkxbm", "swvz")
                    }
                    "eo" => (BASE, "ĉĝĥĵŝŭ"),
                    "es" => (BASE, "áéíñóúü¿¡"),
                    "fa" => ("ضصثقفغعهخحشسیبلاتنمظطزرذدپ", "جچگکآوژؤئءٓ‌أةًٌٍّٔ،؛؟ي"),
                    "fi" => (BASE, "åäöšž"),
                    "sv" => (BASE, "åäöàé"),
                    "fr" => ("azertyuiopqsdfghjklwxcvbnm", "àâæçéèêëîïôœùûüÿ"),
                    "fr-ch" => (Z, "àâäæçéèêëîïôöœùûüÿ"),
                    "gd" => (BASE, "àèìòù"),
                    "he" => ("'/קראטוןםפשדגכעיחלךזסבהנמצ", "תץף"),
                    "hu" => (Z, "áéíóöőúüű"),
                    "is" => (BASE, "áéíóúýþæöð"),
                    "it" => (BASE, "àèéìíòóùú"),
                    "lt" => (BASE, "ąčęėįšųūž"),
                    "lv" => (BASE, "āčēģīķļņšūž"),
                    "mk" => ("љњертѕуиопасдфгхјклзџцвбнм", "шѓжчќ"),
                    "nl" => (BASE, "áàäéèëêïíóöüú́"),
                    "pl" => (BASE, "ąćęłńóśźż"),
                    "pt" => (BASE, "áàâãçéêíóôõúüò"),
                    "ro" => (BASE, "ăâîșț"),
                    "ru" => ("йцукенгшщзфывапролдячсмить", "ёхъэжбю"),
                    "sl" => (Z, "čšž"),
                    "sr" => ("љњертзуиопасдфгхјклѕџцвбнм", "шђжчћ"),
                    "th" => (
                        "ๆไำพะัีรนยฟหกดเ้่าสผปแอิืท",
                        "ขคฆงจตบมลวึุูโใ็๊๋์ชซธภศษฤฉฌญฎฏฐฑฒณถฝฬฮฃฅฦฺๅํ",
                    ),
                    "tr" => {
                        shifted = Some("QWERTYUIOPASDFGHJKLZXCVBNM");
                        ("qwertyuıopasdfghjklzxcvbnm", "çğiöşüİ")
                    }
                    "uk" => ("йцукенгшщзфівапролдячсмить", "хїжєбюґ'ʼ"),
                    _ => return None,
                };
                Some(Locale {
                    id,
                    mode,
                    rtl: source.rtl,
                    plain,
                    shifted,
                    extra,
                })
            })
            .collect()
    });
    &ALL
}
