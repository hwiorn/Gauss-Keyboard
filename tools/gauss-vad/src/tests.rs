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
    process(&mut vad, &[0; 32782][..], &mut out, false).unwrap();
    assert!(out.is_empty());
}

#[test]
fn live_emits_contiguous_speech_before_endpoint_then_matches_batch() {
    let mut gate = Gate::default();
    let mut report = Report::new(true);
    let mut out = Vec::new();
    for _ in 0..3 {
        let segment = gate.push(0.95, 512);
        report.update(&mut out, &gate, segment).unwrap();
    }
    assert_eq!(out, b"{\"start\":0,\"end\":1536,\"final\":false}\n");
    for _ in 0..11 {
        let segment = gate.push(0.01, 512);
        report.update(&mut out, &gate, segment).unwrap();
    }
    assert_eq!(out,b"{\"start\":0,\"end\":1536,\"final\":false}\n{\"start\":1536,\"end\":3072,\"final\":true}\n");
}

#[test]
fn live_end_at_checkpoint_still_sends_exactly_one_boundary() {
    let mut gate = Gate::default();
    let mut report = Report::new(true);
    let mut out = Vec::new();
    for _ in 0..3 {
        let segment = gate.push(0.8, 512);
        report.update(&mut out, &gate, segment).unwrap();
    }
    let segment = gate.finish();
    report.update(&mut out, &gate, segment).unwrap();
    assert_eq!(out,b"{\"start\":0,\"end\":1536,\"final\":false}\n{\"start\":1536,\"end\":1536,\"final\":true}\n");
}

#[test]
fn live_traces_preserve_original_frames_across_split_and_silence() {
    let mut gate = Gate::default();
    let mut live = Report::new(true);
    let mut batch = Report::new(false);
    let mut live_out = Vec::new();
    let mut batch_out = Vec::new();
    for (frames, p) in [(2, 0.9), (30, 0.01), (1252, 0.95), (12, 0.0), (3, 0.99)] {
        for _ in 0..frames {
            let segment = gate.push(p, 512);
            live.update(&mut live_out, &gate, segment).unwrap();
            batch.update(&mut batch_out, &gate, segment).unwrap();
        }
    }
    let last = gate.finish();
    live.update(&mut live_out, &gate, last).unwrap();
    batch.update(&mut batch_out, &gate, last).unwrap();
    let mut cursor = None;
    let mut merged = Vec::new();
    let mut start = 0;
    for line in std::str::from_utf8(&live_out).unwrap().lines() {
        let fields: Vec<_> = line.split([',', ':', '}']).collect();
        let a: u64 = fields[1].parse().unwrap();
        let b: u64 = fields[3].parse().unwrap();
        if let Some(c) = cursor {
            assert_eq!(a, c);
        } else {
            start = a;
        }
        assert!(b >= a);
        cursor = Some(b);
        if fields[5] == "true" {
            emit(&mut merged, (start, b)).unwrap();
            cursor = None;
        }
    }
    assert_eq!(cursor, None);
    assert_eq!(merged, batch_out);
    assert!(!merged.is_empty());
}
