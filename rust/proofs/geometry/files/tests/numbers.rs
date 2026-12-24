//! Whether the text of a coordinate in a 3MF file is that coordinate, for every one there is

/// The farthest that a file may hold, in mm
const FAR: f32 = 100_000.0;

/// How many of every `step`th number from zero up come back as another one, and the first of them.
/// Readers take the text as 32 bits, or as 64 bits and round it after that
fn changed(from: u32, step: u32) -> (u64, Option<f32>) {
    let (mut looked, mut first) = (0, None);
    let mut bits = from;
    while bits <= FAR.to_bits() {
        let x = f32::from_bits(bits);
        // as `push_mesh` in print/threemf.rs writes it
        let text = format!("{x:?}");
        let straight: f32 = text.parse().unwrap();
        let wide: f64 = text.parse().unwrap();
        if straight.to_bits() != bits || (wide as f32).to_bits() != bits {
            first = first.or(Some(x));
        }
        looked += 1;
        bits += step;
    }
    (looked, first)
}

#[test]
fn a_number_in_a_3mf_file_reads_back_as_itself() {
    let (looked, first) = changed(0, 1009);
    assert_eq!(first, None);
    assert_eq!(looked, u64::from(FAR.to_bits() / 1009 + 1));
}

/// The sign is one character more, so numbers below zero need no look of their own
#[test]
#[ignore = "takes minutes: all 1.2 billion numbers. Run it with --release"]
fn every_number_in_a_3mf_file_reads_back_as_itself() {
    let half = |from| std::thread::spawn(move || changed(from, 2));
    let both = [half(0), half(1)].map(|h| h.join().unwrap());
    assert_eq!(both.map(|b| b.1), [None, None]);
    assert_eq!(both[0].0 + both[1].0, u64::from(FAR.to_bits()) + 1);
}
