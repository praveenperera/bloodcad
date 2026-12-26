//! The decision of the program beside `Machine.decide` in Lean

use feruscad_strength::{
    Coverage, Finding, Findings, LimitRange, Range, Safety, Standing, Verdict, decide,
};
use feruscad_strength_ties::{number, rows};

/// What the program makes of five numbers, whatever they are
fn verdict(low: f64, high: f64, careful: f64, average: f64, safety: f64) -> Verdict {
    let range = Range::new(low, high);
    let limit = LimitRange::new(careful, average);
    let (Some(range), Some(limit), Some(safety)) = (range, limit, Safety::new(safety)) else {
        return Verdict::NotSupported;
    };
    let finding = Finding::Stands(Standing::of(range, safety, limit));
    decide(Findings {
        coverage: Coverage::Within,
        lines: finding,
        bonds: finding,
        moves: None,
    })
}

#[test]
fn the_program_decides_as_the_specification() {
    let mut seen = [0; 4];
    for row in rows("decisions.txt") {
        let [low, high, careful, average, safety] = [0, 1, 2, 3, 4].map(|i| number(&row[i]));
        let found = verdict(low, high, careful, average, safety);
        assert_eq!(found.as_str(), row[5], "{row:?}");
        seen[found as usize] += 1;
    }
    // each answer has to come up, or the examples say nothing about it
    assert!(seen.iter().all(|&count| count >= 5), "{seen:?}");
}
