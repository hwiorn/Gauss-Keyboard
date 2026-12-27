//! cargo run --locked --release --example compose_latency
//! CPU-only push/backspace + text snapshot, not display or candidate latency.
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
        let count = samples.len();
        let [p50, p95, p99] = percentiles(samples);
        println!("{label} n={count} p50={p50} p95={p95} p99={p99}");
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
}
