use super::*;

fn intervals(sequence: &[(usize, f32)]) -> Vec<(u64, u64)> {
    let mut gate = Gate::default();
    let mut results = vec![];
    for &(frames, prob) in sequence {
        for _ in 0..frames {
            if let Some(pair) = gate.push(prob, 512) {
                results.push(pair);
            }
        }
    }
    results.extend(gate.finish());
    results
}

#[test]
fn silence_and_clicks_are_not_speech() {
    assert_eq!(intervals(&[(8, 0.01), (2, 0.95), (40, 0.02)]), vec![]);
}

#[test]
fn pauses_are_bridged_and_padding_is_clamped() {
    assert_eq!(
        intervals(&[(5, 0.9), (7, 0.0), (4, 0.88), (11, 0.1), (4, 0.7)]),
        vec![(0, 19 * 512), (24 * 512, 31 * 512)]
    );
}

#[test]
fn very_long_speech_is_split_without_a_gap_or_overlap() {
    assert_eq!(
        intervals(&[(1252, 0.95)]),
        vec![(0, 320000), (320000, 640000), (640000, 641024)]
    );
}

#[test]
fn short_last_frame_excludes_zero_padding() {
    let mut gate = Gate::default();
    for _ in 0..3 {
        assert_eq!(gate.push(0.9, 512), None);
    }
    assert_eq!(gate.push(0.5, 10), None);
    assert_eq!(gate.finish(), Some((0, 1546)));
}

#[test]
fn embedded_network_classifies_real_silence() {
    let mut out = vec![];
    let mut vad = SileroVad::new().unwrap();
    process(&mut vad, &[0; 32782][..], &mut out).unwrap();
    assert!(out.is_empty());
}
