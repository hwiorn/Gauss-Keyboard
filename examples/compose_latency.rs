//! cargo run --locked --release --example compose_latency
//! CPU-only push/backspace + text snapshot, and candidate lookup; no display timing.
use gauss_keyboard::hangul::Composer;
use std::{hint::black_box, time::Instant};

fn percentiles(mut samples: Vec<u128>) -> [u128; 3] {
    assert!(!samples.is_empty());
    samples.sort_unstable();
    [50, 95, 99].map(|p| samples[(samples.len() * p).div_ceil(100) - 1])
}

fn measure(keys: &str, expected: &str, warmup: usize, iterations: usize) -> Vec<u128> {
    let mut samples = Vec::with_capacity(keys.chars().count() * iterations);
    for round in 0..warmup + iterations {
        let mut composer = Composer::default();
        for key in keys.chars() {
            let start = Instant::now();
            if key == '\u{8}' {
                composer.backspace();
            } else {
                composer.push(key);
            }
            let snapshot = black_box(composer.text());
            let elapsed = start.elapsed().as_nanos();
            drop(snapshot);
            if round >= warmup {
                samples.push(elapsed);
            }
        }
        assert_eq!(composer.text(), expected);
    }
    samples
}

fn candidate_samples(
    lookup: impl Fn() -> Vec<String>,
    expected: &str,
    warmup: usize,
    iterations: usize,
) -> Vec<u128> {
    let mut samples = Vec::with_capacity(iterations);
    for round in 0..warmup + iterations {
        let start = Instant::now();
        let words = black_box(lookup());
        let elapsed = start.elapsed().as_nanos();
        assert_eq!(words.first().map(String::as_str), Some(expected));
        if round >= warmup {
            samples.push(elapsed);
        }
    }
    samples
}

fn report(label: &str, samples: Vec<u128>) {
    let count = samples.len();
    let [p50, p95, p99] = percentiles(samples);
    println!("{label} n={count} p50={p50} p95={p95} p99={p99}");
}

fn main() {
    const WARMUP: usize = 1_000;
    const ITERATIONS: usize = 10_000;
    println!("CPU-only, ns/key including text snapshot, warmup={WARMUP}, rounds={ITERATIONS}");
    for (label, keys, expected) in [
        ("greeting", "dkssudgktpdy", "안녕하세요"),
        ("correction", "rks\u{8}r", "각"),
        ("compound-final", "rkqt", "값"),
    ] {
        let samples = measure(keys, expected, WARMUP, ITERATIONS);
        report(label, samples);
    }

    println!("CPU-only, built-in dictionary, ns/query, warmup={WARMUP}, rounds={ITERATIONS}");
    let engine = gauss_keyboard::language::LanguageEngine::default();
    for (label, keys, expected) in [
        ("suggest-en", "keyb", "keyboard"),
        ("suggest-ko", "학교", "학교에서"),
    ] {
        report(
            label,
            candidate_samples(
                || engine.suggest(black_box(keys)),
                expected,
                WARMUP,
                ITERATIONS,
            ),
        );
    }
    for (label, keys, expected) in [
        ("swipe-en", "keuyboaard", "keyboard"),
        ("swipe-ko", "gkrrydptj", "학교에서"),
    ] {
        report(
            label,
            candidate_samples(
                || engine.swipe(black_box(keys)),
                expected,
                WARMUP,
                ITERATIONS,
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_rank_handles_small_and_unsorted_samples() {
        assert_eq!(percentiles(vec![7, 3, 1, 9]), [3, 9, 9]);
        assert_eq!(percentiles((1..=100).rev().collect()), [50, 95, 99]);
    }

    #[test]
    fn records_one_sample_per_key_after_warmup() {
        assert_eq!(measure("dkssud", "안녕", 2, 3).len(), 18);
        assert_eq!(measure("rks\u{8}r", "각", 0, 1).len(), 5);
    }

    #[test]
    fn candidate_warmup_excluded_and_top_word_checked() {
        let engine = gauss_keyboard::language::LanguageEngine::default();
        assert_eq!(
            candidate_samples(|| engine.suggest("keyb"), "keyboard", 3, 5).len(),
            5
        );
        assert_eq!(
            candidate_samples(|| engine.swipe("gkrrydptj"), "학교에서", 1, 4).len(),
            4
        );
    }
}
