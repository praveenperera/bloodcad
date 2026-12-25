//! Bodies of one part that have to come apart

use feruscad_kernel::Affine;

use super::super::Outcome::{Failed, Passed, Warned};
use super::*;

fn wall(x: (f64, f64), z: (f64, f64)) -> Solid {
    span(x, (0.0, 10.0), z)
}

#[test]
fn bodies_of_one_part_that_come_too_close_are_named_with_the_gap_and_the_place() {
    // three blocks, 0.1 and 5 mm apart, which print upside down
    let row = joined(
        &wall((0.0, 10.0), (0.0, 5.0)),
        &wall((10.1, 20.0), (0.0, 5.0)),
    );
    let row = part("row", &joined(&row, &wall((25.0, 30.0), (0.0, 3.0))));
    let row = turned(&row.with_pieces(3).unwrap(), Affine::turn_x(180.0));
    let all = answers(vec![row]);
    let gaps = of(Subject::BodyGap, all.clone());
    assert_eq!(gaps.len(), 1);
    assert_is(&gaps[0], Subject::BodyGap, Failed, 0.1);
    let start = "body-gap:row: 0.1mm (should be at least 0.18mm) between row body 1 around (5, 5, 2.5) and row body 2 around (15.05, 5, 2.5) at (10.05, ";
    assert!(gaps[0].to_string().starts_with(start), "{}", gaps[0]);
    assert_says(
        &gaps[0],
        ". Wanted 0.2 mm for a sliding fit, or they may print as one",
    );
    // the third block hangs 2 mm above the bed and does not count there
    let low = of(Subject::FirstLayer, all);
    assert_eq!(low.len(), 1);
    assert_is(&low[0], Subject::FirstLayer, Warned, 0.0);
    assert_eq!(least(&low[0]), Some(0.03));
    let start = "warning: left between row body 1 around (5, 5, 2.5) and row body 2 around (15.05, 5, 2.5) in the first layer at (10.05, ";
    assert!(low[0].text.starts_with(start), "{}", low[0]);
    // the top of the blocks is on the bed
    let is_there = |z: &str| {
        let words = format!(", {z}). They are 0.1 mm apart there");
        low[0].text.contains(&words)
    };
    assert!(is_there("5") || is_there("4.9"), "{}", low[0]);
}

/// The answers about two walls with a gap between them, the second one a little above the bed
fn walls(gap: f64, low: f64) -> Vec<Answer> {
    let pair = joined(
        &wall((0.0, 10.0), (0.0, 5.0)),
        &wall((10.0 + gap, 20.0), (low, 5.0)),
    );
    answers(vec![thing(&pair).with_pieces(2).unwrap()])
}

#[test]
fn a_gap_that_the_first_layer_closes_only_warns() {
    // the bed squeezes both walls by 0.15 mm on each side
    let all = walls(0.3, 0.0);
    let gaps = of(Subject::BodyGap, all.clone());
    assert_eq!(gaps.len(), 1);
    assert_is(&gaps[0], Subject::BodyGap, Passed, 0.3);
    let low = of(Subject::FirstLayer, all);
    assert_eq!(low.len(), 1);
    assert_is(&low[0], Subject::FirstLayer, Warned, 0.0);
    assert_eq!(of(Subject::FirstLayer, walls(0.329, 0.0)).len(), 1);
    let wide = of(Subject::FirstLayer, walls(0.4, 0.0));
    assert_eq!(wide.len(), 1);
    assert_is(&wide[0], Subject::FirstLayer, Passed, 0.1);
}

#[test]
fn a_body_that_starts_in_the_middle_of_the_first_layer_does_not_end_the_check() {
    for (low, count) in [(0.099_99, 0), (0.1, 0), (0.05, 1)] {
        let there = of(Subject::FirstLayer, walls(0.3, low));
        assert_eq!(there.len(), count, "{low}");
    }
}

#[test]
fn many_bodies_that_are_too_close_are_told_up_to_eight_and_a_count() {
    let mut comb = wall((0.0, 1.0), (0.0, 5.0));
    for i in 1..11 {
        let x = 1.1 * f64::from(i);
        comb = joined(&comb, &wall((x, x + 1.0), (0.0, 5.0)));
    }
    let gaps = of(
        Subject::BodyGap,
        answers(vec![thing(&comb).with_pieces(11).unwrap()]),
    );
    let [all] = &gaps[..] else {
        panic!("{gaps:#?}");
    };
    assert_is(all, Subject::BodyGap, Failed, 0.1);
    assert_eq!(
        all.text.matches("where these bodies come closest").count(),
        8
    );
    assert!(all.text.ends_with(". 2 more pairs of bodies are too close"));
}
