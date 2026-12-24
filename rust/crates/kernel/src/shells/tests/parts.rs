//! Whole parts, most of which the exact way refuses or takes minutes for

use super::{assert_near, beside, by_grid, exact_layer, held, rod};
use crate::affine::Affine;
use crate::shells::{WallUse, Walled};
use crate::solid::Solid;
use crate::vector::v3;

/// A pipe with an arm of 30 mm that leans by 40 degrees. `less` makes both thinner all around, but
/// not at the open top
fn slanted_branch(less: f64) -> Solid {
    let foot = v3(0.0, 0.0, less);
    let lean = Affine::turn_x(40.0).then(Affine::shift(v3(0.0, 0.0, 15.0)));
    let arm = rod(6.0 - less, 30.0 - 2.0 * less, foot)
        .moved(lean)
        .unwrap();
    rod(8.0 - less, 40.0 - less, foot).union(&arm).unwrap()
}

/// Checks that a part is in one piece that a file can hold, with nothing missing
#[track_caller]
fn assert_good(made: &Walled) {
    assert!(made.solid.keeps_every_triangle_in_file());
    assert_eq!(made.solid.shell_count(), 1);
    assert_eq!(by_grid(made).left_out, 0.0);
}

#[test]
fn a_shell_of_a_pipe_with_a_slanted_branch() {
    let s = slanted_branch(0.0);
    let open = beside(&s, |n, _| n.z > 0.99);
    // the hollow also has a small round where the two rods meet
    let shell = exact_layer(&s, &open, WallUse::Wall, 1.2);
    assert_near(
        s.volume() - shell.volume(),
        slanted_branch(1.2).volume(),
        30.0,
    );
    let wall = held(&s, &open, WallUse::Wall, [1.2, 0.4], None);
    assert_good(&wall);
    assert_near(wall.solid.volume(), shell.volume(), 0.01 * shell.volume());
}

#[test]
fn an_offset_of_a_pipe_with_a_slanted_branch() {
    let s = slanted_branch(0.0);
    let less = held(&s, &s.all_kept(), WallUse::Shrunk, [1.2, 0.4], None);
    assert_good(&less);
    // the shrunk part ends 1.2 mm below the open top
    let bounds = less.solid.bounds();
    assert_near(bounds.low.z, 1.2, 0.1);
    assert_near(bounds.high.z, 40.15, 0.15);
    let exact = exact_layer(&s, &s.all_kept(), WallUse::Shrunk, 1.2);
    assert_near(less.solid.volume(), exact.volume(), 0.01 * exact.volume());
}
