//! Deterministic CPU scale test, not a UI or prediction-quality measurement.
use gauss_keyboard::language::LanguageEngine;
use std::hint::black_box;
use std::time::Instant;

fn corpus() -> Vec<String> {
    let mut words = Vec::with_capacity(32768);
    for (prefix, alphabet) in [
        ("test", "abcdefghijklmnop"),
        ("가상", "가나다라마바사아자차카타파하거너"),
        ("пример", "абвгдежзиклмнопр"),
        ("かな", "あいうえおかきくけこさしすせそた"),
    ] {
        let chars: Vec<char> = alphabet.chars().collect();
        for index in 0..8192 {
            let mut word = String::from(prefix);
            for shift in [12, 8, 4, 0] {
                word.push('x');
                word.push(chars[(index >> shift) & 15]);
            }
            words.push(word);
        }
    }
    words
}

fn stats(mut samples: Vec<u128>) -> [u128; 3] {
    samples.sort_unstable();
    [50, 95, 99].map(|p| samples[(samples.len() * p).div_ceil(100) - 1])
}

fn sample(label: &str, words: &[String], query: impl Fn(&str) -> Vec<String>) {
    let mut timings = Vec::with_capacity(400);
    for i in 0..440 {
        let word = &words[(i * 8191) % words.len()];
        let start = Instant::now();
        let results = black_box(query(black_box(word)));
        let elapsed = start.elapsed().as_nanos();
        assert!(
            results.iter().any(|v| v == word),
            "missing {word} in {results:?}"
        );
        if i >= 40 {
            timings.push(elapsed);
        }
    }
    let [p50, p95, p99] = stats(timings);
    println!("{label}: ns/query n=400 p50={p50} p95={p95} p99={p99}");
}

fn load(words: &[String]) -> std::io::Result<LanguageEngine> {
    let path = std::env::temp_dir().join(format!("gauss-synthetic-{}.json", std::process::id()));
    let freq: std::collections::BTreeMap<_, _> = words.iter().map(|word| (word, 1)).collect();
    let pack = serde_json::json!({"language":"mul","words":freq});
    let file = std::fs::File::create_new(&path)?;
    let mut engine = LanguageEngine::default();
    let result = serde_json::to_writer(file, &pack)
        .map_err(std::io::Error::other)
        .and_then(|()| engine.load_pack(&path));
    std::fs::remove_file(path)?;
    result?;
    Ok(engine)
}

fn main() -> std::io::Result<()> {
    let words = corpus();
    let engine = load(&words)?;
    println!(
        "CPU only; built-in + {} synthetic entries; warmup=40 per workload",
        words.len()
    );
    for run in 1..=3 {
        println!("run={run}");
        sample("suggest", &words, |w| engine.suggest(w));
        sample("swipe", &words, |w| engine.swipe(w));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_words_are_distinct_and_retrievable() {
        let words = corpus();
        assert_eq!(
            words.iter().collect::<std::collections::HashSet<_>>().len(),
            32768
        );
        let engine = load(&words).unwrap();
        for word in words.iter().step_by(4096) {
            assert_eq!(engine.suggest(word).first(), Some(word));
        }
    }

    #[test]
    fn nearest_rank() {
        assert_eq!(stats((1..=100).rev().collect()), [50, 95, 99]);
    }
}
