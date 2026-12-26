//! Ties between `Double` sums and `proofs/lean/Proofs/Float/Steps.lean`
//!
//! Lean rounds each step to nearest-even over exact rationals. Matching the exact IEEE-754 bits here is evidence that the
//! formulas are those of the proofs

use super::Double;

const POCKET: &str = include_str!("../../../../proofs/lean/examples/pocket.txt");

fn bits(words: &str) -> Vec<u64> {
    words
        .split_whitespace()
        .map(|w| w.parse::<u64>().expect("bits of an f64"))
        .collect()
}

fn examples(name: &str, least: usize) -> Vec<(Vec<u64>, Vec<u64>)> {
    let all: Vec<_> = POCKET
        .lines()
        .filter_map(|l| l.strip_prefix(name)?.split_once(" = "))
        .map(|(a, b)| (bits(a), bits(b)))
        .collect();
    assert!(all.len() >= least, "only {} of {name}", all.len());
    all
}

/// Normalizes `-0.0` to `+0.0`, since Lean's rounding model has one zero
fn canon(x: f64) -> u64 {
    if x == 0.0 { 0 } else { x.to_bits() }
}

#[test]
fn double_sums_agree_bit_for_bit_with_the_proofs() {
    for (g, wish) in examples("fast ", 200) {
        let (a, b) = (f64::from_bits(g[0]), f64::from_bits(g[1]));
        let got = Double::of(a, b);
        assert_eq!(
            [canon(got.0), canon(got.1)],
            [wish[0], wish[1]],
            "Double::of mismatch: {a} {b}"
        );
    }
    for (g, wish) in examples("sum ", 200) {
        let (a, b) = (f64::from_bits(g[0]), f64::from_bits(g[1]));
        let got = Double::sum(a, b);
        assert_eq!(
            [canon(got.0), canon(got.1)],
            [wish[0], wish[1]],
            "Double::sum mismatch: {a} {b}"
        );
    }
}
