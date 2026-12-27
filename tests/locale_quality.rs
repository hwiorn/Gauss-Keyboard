//! Compare the active session with the actual locale engine; this is a
//! regression check for wiring, not a general lexical accuracy benchmark.
//! Full release audit: cargo test --release --test locale_quality -- --ignored --nocapture
use gauss_keyboard::{
    dictionary::builtin, language::LanguageEngine, runtime::Session, settings::Settings,
};
use std::{collections::BTreeSet, process::Command};

const PROBES: &str = "
ar ماء بيت شكرا
az su ev salam
be вада дом дзякуй
bg вода къща благодаря
bs voda kuća hvala
ca aigua casa gràcies
chewing 水 家 謝謝
cs voda dům děkuji
da vand hus tak
de wasser haus danke
el νερό σπίτι ευχαριστώ
en water house thanks
en@dv water house thanks
eo akvo domo dankon
es agua casa gracias
fa آب خانه ممنون
fi vesi talo kiitos
fr eau maison merci
fr-ch eau maison merci
gd uisge taigh tapadh
he מים בית תודה
hr voda kuća hvala
hu víz ház köszönöm
is vatn hús takk
it acqua casa grazie
ja 水 家 ありがとう
ko 물 집 감사합니다
lt vanduo namas ačiū
lv ūdens māja paldies
mk вода куќа благодарам
nb vann hus takk
nl water huis bedankt
pinyin 水 家 谢谢
pl woda dom dziękuję
pt água casa obrigado
ro apă casă mulțumesc
ru вода дом спасибо
sl voda hiša hvala
sr вода кућа хвала
sv vatten hus tack
th น้ำ บ้าน ขอบคุณ
tr su ev teşekkürler
uk вода дім дякую
";

const SMOKE: &[&str] = &["en", "fr", "ko", "th"];

#[test]
fn locale_routing_smoke() {
    check("locale_routing_smoke", false)
}

#[test]
#[ignore = "release audit: 129 independent word probes across all three session paths"]
fn locale_routing_full() {
    check("locale_routing_full", true)
}

fn check(test_name: &str, full: bool) {
    // Isolate both optional local packs and personal learning.
    if std::env::var_os("GAUSS_ISOLATED_LOCALE_TEST").is_none() {
        let dir = tempfile::tempdir().unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .env_clear()
            .env("GAUSS_ISOLATED_LOCALE_TEST", "1")
            .env("HOME", dir.path())
            .env("XDG_DATA_HOME", dir.path().join("data"))
            .env("XDG_CONFIG_HOME", dir.path().join("config"))
            .current_dir(dir.path())
            .args(["--exact", test_name, "--include-ignored", "--nocapture"])
            .output()
            .unwrap();
        println!("{}", String::from_utf8_lossy(&output.stdout));
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let mut settings = Settings {
        show_suggestions: true,
        languages: gauss_keyboard::locale::catalogue()
            .iter()
            .map(|l| l.id.to_owned())
            .collect(),
        ..Settings::default()
    };
    settings.primary_language("en").unwrap();
    let mut live = Session::new(settings.clone());
    let mut switched = Session::new(settings.clone());
    live.focus(21, "org.example.editor", "text", false);
    switched.focus(22, "org.example.editor", "text", false);
    let mut ids = BTreeSet::new();
    let mut hits = [0usize; 4];
    let mut mismatches = [0usize; 3];
    let mut total = 0;
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("settings.json");
    for row in PROBES.trim().lines() {
        let mut parts = row.split_whitespace();
        let tag = parts.next().unwrap();
        if !full && !SMOKE.contains(&tag) {
            continue;
        }
        assert!(ids.insert(tag));
        settings.primary_language(tag).unwrap();
        settings.save_to(&path).unwrap();
        let saved = Settings::load_from(&path).unwrap();
        let mut cold = Session::new(saved.clone());
        cold.focus(20, "org.example.editor", "text", false);
        live.replace_settings(saved);
        switched.set_language(tag).unwrap();
        let dictionary = builtin(tag).unwrap();
        let engine = LanguageEngine::from_dictionary(tag, &dictionary);
        for word in parts {
            assert!(
                dictionary.frequency(word).is_some(),
                "{tag}: missing {word}"
            );
            let length = word.chars().count().saturating_sub(1).clamp(1, 2);
            let prefix: String = word.chars().take(length).collect();
            let expected = engine.suggest(&prefix);
            assert!(
                !expected.is_empty(),
                "{tag}: empty suggestions for {prefix}"
            );
            hits[0] += usize::from(expected.iter().any(|w| w == word));
            total += 1;
            for (index, session) in [&cold, &live, &switched].iter().enumerate() {
                let actual = session.suggest(&prefix);
                hits[index + 1] += usize::from(actual.iter().any(|w| w == word));
                if actual != expected || session.language() != tag {
                    if mismatches[index] < 3 {
                        println!(
                            "{tag}: {prefix} route {index} = {actual:?}; expected {expected:?}"
                        );
                    }
                    mismatches[index] += 1;
                }
            }
        }
        cold.focus(23, "org.example.editor", "text", true);
        assert!(cold.suggest("to").is_empty());
    }
    let expected_ids: BTreeSet<_> = if full {
        gauss_keyboard::locale::catalogue()
            .iter()
            .map(|l| l.id)
            .collect()
    } else {
        SMOKE.iter().copied().collect()
    };
    assert_eq!(ids, expected_ids);
    assert_eq!(total, ids.len() * 3);
    println!(
        "top-five direct/cold/primary/switch={hits:?} total={total} mismatches={mismatches:?}"
    );
    assert_eq!(mismatches, [0; 3]);
}
