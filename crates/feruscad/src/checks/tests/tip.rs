//! Wedges and thin walls between marks in an upright wall

use feruscad_kernel::{Affine, RoundOptions, cylinder, v3};

use super::super::Outcome::{Passed, Warned};
use super::width::part_width;
use super::*;

/// The corners of a mark as x and z
type Mark = Vec<(f64, f64)>;

/// An upright wall, 40 mm wide, 3 mm thick and 40 mm high, with marks 0.8 mm deep in its front
fn engraved(marks: &[Mark]) -> Solid {
    engraved_by(0.8, marks)
}

fn engraved_by(depth: f64, marks: &[Mark]) -> Solid {
    // the turn puts the drawing upright, and its height goes to the front
    let upright = Affine::turn_x(90.0).then(Affine::shift(v3(0.0, depth, 0.0)));
    let wall = span((-20.0, 20.0), (0.0, 3.0), (0.0, 40.0));
    marks.iter().fold(wall, |wall, m| {
        without(&wall, &prism(m, depth + 1.0).moved(upright).unwrap())
    })
}

/// Two strokes of 3 mm that lean by `lean` mm over their height of 20. The gap between them has the
/// width `low` at the lower end and `high` at the upper one
fn strokes(low: f64, high: f64, lean: f64) -> Vec<Mark> {
    let (a, b) = (low / 2.0, high / 2.0);
    vec![
        vec![
            (-a - 3.0, 10.0),
            (-a, 10.0),
            (lean - b, 30.0),
            (lean - b - 3.0, 30.0),
        ],
        vec![
            (a, 10.0),
            (a + 3.0, 10.0),
            (lean + b + 3.0, 30.0),
            (lean + b, 30.0),
        ],
    ]
}

#[test]
fn the_wedge_between_two_strokes_in_a_wall_is_no_thin_wall() {
    // sharp and blunt, upright and leaning, and with the point up or down
    for (low, high, lean) in [
        (8.0, 0.02, 0.0),
        (8.0, 0.2, 0.0),
        (8.0, 0.4, 0.0),
        (20.0, 0.1, 0.0),
        (8.0, 0.1, 3.0),
        (4.0, 0.05, 0.0),
        (0.1, 8.0, 0.0),
        (0.3, 8.0, -3.0),
    ] {
        let told = part_width(&engraved(&strokes(low, high, lean)));
        assert_eq!(outcome(&told), Some(Passed), "{low} {high} {lean}: {told}");
    }
}

#[test]
fn a_rib_whose_thin_end_stands_on_something_has_to_be_short() {
    // the marks are deeper here, and so the wall behind holds the wedge less
    for (depth, wanted) in [(0.98, Passed), (1.2, Warned), (2.0, Warned)] {
        let told = part_width(&engraved_by(depth, &strokes(8.0, 0.1, 0.0)));
        assert_eq!(outcome(&told), Some(wanted), "{depth}: {told}");
        if wanted == Warned {
            assert_says(&told, "It is the thin end of a rib that reaches");
            assert_says(
                &told,
                "Up to 1 mm of that is no fault, so marks that are less deep help",
            );
        }
    }
    // a wedge on its thin foot, 0.8 mm long. Held by a wall behind it, by none, and by one that is
    // there only above the foot
    let wedge = |back: f64| {
        let shape = prism(&[(-0.1, 0.0), (0.1, 0.0), (2.0, 6.0), (-2.0, 6.0)], back);
        let upright = Affine::turn_x(90.0).then(Affine::shift(v3(0.0, back, 5.0)));
        joined(
            &span((-10.0, 10.0), (0.0, 8.0), (0.0, 5.0)),
            &shape.moved(upright).unwrap(),
        )
    };
    let wall = |low: f64| span((-10.0, 10.0), (0.8, 8.0), (low, 12.0));
    let held = joined(&wedge(4.0), &wall(4.0));
    assert_eq!(outcome(&part_width(&held)), Some(Passed));
    assert_eq!(outcome(&part_width(&wedge(0.8))), Some(Warned));
    let half = joined(&wedge(4.0), &wall(5.5));
    assert_eq!(outcome(&part_width(&half)), Some(Warned));
}

#[test]
fn thin_walls_between_strokes_in_a_wall_still_count() {
    // a bar that is thin all along, upright and leaning
    for lean in [0.0, 4.0] {
        let bar = part_width(&engraved(&strokes(0.4, 0.4, lean)));
        assert_eq!(outcome(&bar), Some(Warned));
        assert!(number(&bar).is_some_and(|w| w > 0.38 && w < 0.401));
        assert_says(
            &bar,
            "It reaches only 0.8 mm out of a wider place, as a raised stroke does, or what is left between two marks",
        );
    }
    // one that closes so slowly that 5 mm of it are too thin
    let slow = part_width(&engraved(&strokes(2.0, 0.05, 0.0)));
    assert_eq!(outcome(&slow), Some(Warned));
    // a rib with a wedge for its outline that is too thin even at its foot
    let wedge = prism(
        &[(-0.22, 0.0), (0.22, 0.0), (0.15, 0.7), (-0.15, 0.7)],
        30.0,
    );
    let to_plate = Affine::turn_x(90.0).then(Affine::shift(v3(0.0, 15.0, 2.99)));
    let rib = wedge.moved(to_plate).unwrap();
    let plate = cube(40.0, 40.0, 3.0, v3(0.0, 0.0, 1.5));
    assert_eq!(outcome(&part_width(&joined(&plate, &rib))), Some(Warned));
}

#[test]
fn a_narrow_place_says_what_wider_part_it_belongs_to() {
    let plate = cube(40.0, 20.0, 3.0, v3(0.0, 0.0, 1.5));
    let raised = cube(12.0, 0.4, 1.6, v3(0.0, 0.0, 3.0));
    // a bore 0.3 mm away from the side of the plate, and one far from it
    let beside = RoundOptions {
        at: v3(0.0, 7.7, -1.0),
        ..RoundOptions::default()
    };
    let bored = without(&plate, &cylinder(2.0, 5.0, beside).unwrap());
    let post = cube(12.0, 0.4, 8.0, v3(0.0, 0.0, 6.0));
    for (part, words) in [
        (
            joined(&plate, &raised),
            "nothing in its place. It reaches only 0.8 mm out of a wider place, as a raised stroke does, or what is left between two marks. `least_width`",
        ),
        (
            bored,
            "nothing in its place. A hole or a mark comes close to another side there, and 1 mm beside it the wall is wide enough. `least_width`",
        ),
        (joined(&plate, &post), "nothing in its place. `least_width`"),
    ] {
        let told = part_width(&part);
        assert_eq!(outcome(&told), Some(Warned));
        assert_says(&told, words);
    }
}

#[test]
fn the_tip_of_a_wedge_between_levels_that_lie_close_together_is_no_thin_wall() {
    // steps of 0.1 mm beside the wedge, as the short sides of a round letter give, so that no level
    // has a wall that leans for long
    let mut stairs = vec![(6.0, 10.0)];
    for i in 0..30 {
        let i = f64::from(i);
        stairs.push((8.0 + 0.05 * i, 10.0 + 0.1 * i));
        stairs.push((8.0 + 0.05 * i, 10.1 + 0.1 * i));
    }
    stairs.push((6.0, 13.0));
    let mut marks = strokes(0.1, 8.0, 0.0);
    marks.push(stairs);
    let told = part_width(&engraved(&marks));
    assert_eq!(outcome(&told), Some(Passed), "{told}");
}
