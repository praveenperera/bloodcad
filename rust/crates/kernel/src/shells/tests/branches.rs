//! Two rods through each other, whose seam the exact way cannot always follow

use std::f64::consts::PI;

use super::{
    assert_near, below_highest, by_grid, crossing_rods, distance, held, section_at, spots,
};
use crate::shells::{WallUse, Walled};
use crate::solid::Solid;

/// Tries places all over the new faces, and whether one is farther off than the wall says
#[track_caller]
fn assert_error_covers(s: &Solid, made: &Walled, depth: f64) {
    let error = by_grid(made).error;
    let old = s.facets();
    for t in made.solid.triangles() {
        for p in spots(made.solid.triangle(t), 6) {
            let gap = distance(&old, p);
            if gap > 1e-6 {
                assert_near(gap, depth, error + 1e-9);
            }
        }
    }
}

#[test]
fn a_wall_keeps_its_thickness() {
    let s = crossing_rods();
    let made = held(&s, &s.all_kept(), WallUse::Wall, [1.2, 0.2], None);
    assert_eq!(made.solid.shell_count(), 2);
    assert_near(by_grid(&made).cell, 0.3, 1e-12);
    assert_error_covers(&s, &made, 1.2);
    // the outside is the old surface itself
    let (is, was) = (made.solid.bounds(), s.bounds());
    assert!((is.low - was.low).len() + (is.high - was.high).len() < 1e-9);
}

#[test]
fn an_open_wall_has_a_flat_rim() {
    let s = crossing_rods();
    let made = held(&s, &below_highest(&s), WallUse::Wall, [1.2, 0.2], None);
    assert_eq!((made.solid.shell_count(), made.solid.euler()), (1, 2));
    // a ring between the rod and its hollow
    let (area, loops) = section_at(&made.solid, 17.9);
    assert_eq!(loops, 2);
    assert_near(area, PI * (36.0 - 4.8 * 4.8), 0.6);
}

#[test]
fn they_grow() {
    let s = crossing_rods();
    let more = held(&s, &s.all_kept(), WallUse::Grown, [1.2, 0.3], Some(0.5));
    assert_eq!(more.solid.shell_count(), 1);
    assert_near(more.solid.bounds().high.z, 19.2, 1e-3);
    assert_error_covers(&s, &more, 1.2);
}

#[test]
fn they_shrink() {
    let s = crossing_rods();
    let less = held(&s, &s.all_kept(), WallUse::Shrunk, [1.2, 0.2], None);
    assert_eq!(less.solid.shell_count(), 1);
    assert_near(less.solid.bounds().high.z, 16.8, 1e-3);
    assert_error_covers(&s, &less, 1.2);
    assert_eq!(by_grid(&less).left_out, 0.0);
}

#[test]
fn a_wall_around_them_ends_in_line_with_the_open_face() {
    let s = crossing_rods();
    let made = held(&s, &below_highest(&s), WallUse::Around, [1.2, 0.3], None);
    assert_eq!((made.solid.shell_count(), made.solid.euler()), (1, 2));
    assert_near(made.solid.bounds().high.z, 18.0, 0.02);
    let (area, loops) = section_at(&made.solid, 17.5);
    assert_eq!(loops, 2);
    assert_near(area, PI * (7.2 * 7.2 - 36.0), 0.6);
}
