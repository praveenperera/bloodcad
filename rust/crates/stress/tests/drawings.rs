//! Flat drawings that are hard to combine or to move the edges of

use std::f64::consts::PI;

use bloodcad_kernel::{Affine2, CornerJoin, Drawing, FillRule, Loop, RectanglePosition, trig, v2};
use bloodcad_stress::drawings::{Flat, Sizes, flat_judge};
use rayon::prelude::*;

/// Drawings that once ran forever, gave a wrong area or side, were refused without need, or left
/// a flat triangle
const FIXED: [(Flat, u64); 23] = [
    (Flat::Grid, 8),
    (Flat::Grid, 19),
    (Flat::Grid, 54),
    (Flat::Grid, 59),
    (Flat::Turned, 1),
    (Flat::Turned, 59),
    (Flat::Flush, 33),
    (Flat::Flush, 1005),
    (Flat::Flush, 1029),
    (Flat::Flush, 1039),
    (Flat::Flush, 1092),
    (Flat::Flush, 1157),
    (Flat::Flush, 5328),
    (Flat::Walls, 68),
    (Flat::Flush, 32622),
    (Flat::Flush, 32755),
    (Flat::Bent, 30730),
    (Flat::Bent, 31013),
    // steps of 0.00003 mm in the outline once made the shrink fail
    (Flat::Flush, 1954),
    (Flat::Flush, 3259),
    (Flat::Flush, 20108876),
    // joined ends once laid a line along an arc that it was not cut at
    (Flat::Flush, 20000915),
    (Flat::Flush, 20207550),
];

#[test]
fn drawings_that_went_wrong_before_stay_right() {
    FIXED.par_iter().for_each(|&(family, seed)| {
        let v = flat_judge(family, seed);
        assert_eq!(v.faults, [""; 0], "{family:?} {seed}");
        assert!(v.samples >= 25 && v.solids >= 3, "{family:?} {seed}: {v:?}");
    });
}

#[test]
fn hard_drawings_keep_their_area_and_their_sides_and_give_clean_solids() {
    for family in Flat::ALL {
        let made: Vec<_> = (1..13_u64)
            .into_par_iter()
            .map(|seed| flat_judge(family, seed))
            .collect();
        for (v, seed) in made.iter().zip(1..) {
            assert_eq!(v.faults, [""; 0], "{family:?} {seed}");
        }
        let samples: usize = made.iter().map(|v| v.samples).sum();
        let solids: usize = made.iter().map(|v| v.solids).sum();
        assert!(
            samples > 350 && solids > 40,
            "{family:?}: {samples} {solids}"
        );
    }
}

#[test]
fn an_offset_that_leaves_out_short_steps_keeps_a_small_hole_of_nothing_but_short_edges() {
    // this drawing fails with its short steps, so the offset leaves out those of the plate and the
    // hole as well
    let [drawing, _] = Flat::Flush.pair(1954).unwrap();
    let depth = Sizes::new(1954).width;
    let mut loops: Vec<Loop> = drawing.loops().cloned().collect();
    let middle = RectanglePosition::Center(v2(100.0, 0.0));
    loops.push(Loop::rectangle(3.0, 3.0, middle).unwrap());
    let hole: Vec<_> = (0..30)
        .map(|i| f64::from(i) * PI / 29.0)
        .map(|a| v2(0.0006 * trig::cos(a), 0.0006 * trig::sin(a)))
        .collect();
    let shift = Affine2::shift(100.0, 0.0);
    loops.push(Loop::polygon(&hole).and_then(|l| l.moved(shift)).unwrap());
    let all = Drawing::from_loops(&loops, FillRule::EvenOdd).unwrap();
    let s = all.offset(-depth, CornerJoin::Round).unwrap();
    // nothing is left of the drawing itself
    let side = 3.0 - 2.0 * depth;
    assert_eq!(s.loops().count(), 2);
    assert!((s.area() - (side * side - PI * depth * depth)).abs() < 0.004);
}
