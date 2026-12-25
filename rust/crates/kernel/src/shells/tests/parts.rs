//! Whole parts, most of which the exact way refuses or takes minutes for

use super::{assert_near, beside, by_grid, exact_layer, held, oval, rod, round_to_oval};
use crate::affine::Affine;
use crate::pick::FaceReach;
use crate::shells::{WallUse, WallWay, Walled};
use crate::solid::Solid;
use crate::sweep::{LoftCourse, LoftOptions, Section, loft_shaped};
use crate::tolerance::Tolerance;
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
    // no grid takes part where the exact way works
    let top = s.faces_at(&[v3(0.0, 0.0, 40.0)], FaceReach::Smooth);
    let any = s.any_shell(&top.unwrap(), 1.2, Tolerance::STANDARD, None);
    let any = any.unwrap();
    assert!(matches!(any.way, WallWay::Exact), "{:?}", any.way);
    assert_near(any.solid.volume(), shell.volume(), 1e-9);
    let wall = held(&s, &open, WallUse::Wall, [1.2, 0.3], None);
    assert_good(&wall);
    assert_near(wall.solid.volume(), shell.volume(), 0.01 * shell.volume());
}

#[test]
fn an_offset_of_a_pipe_with_a_slanted_branch() {
    let s = slanted_branch(0.0);
    let less = held(&s, &s.all_kept(), WallUse::Shrunk, [1.2, 0.3], None);
    assert_good(&less);
    // the shrunk part ends 1.2 mm below the open top
    let bounds = less.solid.bounds();
    assert_near(bounds.low.z, 1.2, 0.1);
    assert_near(bounds.high.z, 40.15, 0.15);
    let exact = exact_layer(&s, &s.all_kept(), WallUse::Shrunk, 1.2);
    assert_near(less.solid.volume(), exact.volume(), 0.01 * exact.volume());
}

#[test]
fn a_wall_around_a_pipe_from_round_to_oval_ends_in_line_with_it() {
    let s = round_to_oval(22.0, Tolerance::new(0.1, 15.0).unwrap());
    let open = beside(&s, |n, _| n.z.abs() > 0.99999);
    let made = held(&s, &open, WallUse::Around, [2.4, 0.6], Some(1.2));
    assert_good(&made);
    let bounds = made.solid.bounds();
    // as counted in places 1 mm apart that are nearer than 2.4 to the pipe, between its ends
    assert_near(made.solid.volume(), 9021.0, 200.0);
    assert!(bounds.low.z > -0.1 && bounds.high.z < 40.1);
    assert_near(bounds.high.y, 24.4, 0.3);
}

/// A handle that is thicker in the middle, with one end rounded
fn round_handle() -> Solid {
    let tolerance = Tolerance::new(0.05, 12.0).unwrap();
    let cuts = [(12.0, 10.0, 0.0), (17.0, 13.0, 30.0), (12.0, 10.0, 60.0)]
        .map(|(x, y, z)| Section::at_height(oval(x, y), z));
    let options = LoftOptions {
        course: LoftCourse::SMOOTH,
        tolerance,
        ..LoftOptions::default()
    };
    let s = loft_shaped(&cuts, &options).unwrap();
    let rim = s.edges_at(&[v3(12.0, 0.0, 0.0)]).unwrap();
    s.fillet(&rim, 3.0, tolerance).unwrap()
}

#[test]
fn a_rounded_handle_shrinks() {
    let s = round_handle();
    let made = held(&s, &s.all_kept(), WallUse::Shrunk, [3.0, 0.6], Some(1.0));
    assert_good(&made);
    let bounds = made.solid.bounds();
    assert_near(bounds.low.z, 3.0, 0.2);
    assert_near(bounds.high.z, 57.0, 0.2);
    assert_near(bounds.high.x, 14.0, 0.2);
}
