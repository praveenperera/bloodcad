//! Thin walls that a check passes. Those that are still open are ignored with their reason
//!
//! `cargo test --test walls -- --ignored` shows which of them still go wrong

use bloodcad::{Direction, Solid, Subject, Verdict, degrees, mm};
use bloodcad::{Move, Point3};
use bloodcad_kernel as kernel;
use bloodcad_proofs_files::narrow::Walls;
use bloodcad_proofs_files::{about, block, judged, part, rod, stair, stl_of};

/// A block 40 x 20 x 20 with two level bores along y, `web` apart, with their middle at `z`
fn two_bores(z: f64, web: f64) -> Solid {
    let bore = |x| rod(2.5, 30.0, [x, -5.0, z], Direction::Y);
    let one = block([40.0, 20.0, 20.0], [0.0; 3])
        .cut(&bore(15.0))
        .unwrap();
    one.cut(&bore(20.0 + web)).unwrap()
}

/// A plate 3 mm thick with a groove of 53 degrees that ends `web` over its other side
fn grooved(web: f64) -> Solid {
    let bar = block([3.0, 30.0, 3.0], [-1.5, -5.0, -1.5]);
    let bar = bar.moved(Move::turn(degrees(45.0), Direction::Y)).unwrap();
    let slim = Move::stretch(0.5, 1.0, 1.0, Point3::ORIGIN);
    let place = Move::shift((mm(20.0), mm(0.0), mm(web + 3.0 / 2.0_f64.sqrt())));
    let bar = bar.moved(slim.then(place)).unwrap();
    block([40.0, 20.0, 3.0], [0.0; 3]).cut(&bar).unwrap()
}

/// Two square pockets whose corners are `web` apart
fn corner_to_corner(web: f64) -> Solid {
    let at = 10.0 + web / 2.0_f64.sqrt();
    let one = block([40.0, 20.0, 20.0], [0.0; 3]).cut(&block([5.0, 5.0, 30.0], [5.0, 5.0, -5.0]));
    one.unwrap()
        .cut(&block([5.0, 5.0, 30.0], [at, at, -5.0]))
        .unwrap()
}

/// A prism along y with this outline in x and z
fn prism(outline: &[(f64, f64)]) -> Solid {
    let at: Vec<kernel::V2> = outline.iter().map(|&(x, z)| kernel::v2(x, z)).collect();
    let profile = kernel::Profile::new(kernel::Loop::polygon(&at).unwrap()).unwrap();
    let flat = kernel::extrude(&profile, 30.0, kernel::Tolerance::STANDARD).unwrap();
    let upright = Move::turn(degrees(90.0), Direction::X);
    Solid::from(flat).moved(upright).unwrap()
}

/// A bar with a dovetail slot whose lower edge comes within `web` of the outer side, 4 mm above the
/// bed. The wall beside it leans by 30 degrees and stands on its thin end
fn dovetailed(web: f64) -> Solid {
    let foot = 20.0 - web;
    let top = foot - 6.0 * 30.0_f64.to_radians().tan();
    prism(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 10.0),
        (top, 10.0),
        (foot, 4.0),
        (4.0, 4.0),
        (4.0, 10.0),
        (0.0, 10.0),
    ])
}

/// A wall 1.6 mm thick and 20 mm high with a groove for a snap, 0.55 mm deep with its bottom at z 7
fn notched() -> Solid {
    prism(&[
        (0.0, 0.0),
        (1.6, 0.0),
        (1.6, 6.45),
        (1.05, 7.0),
        (1.6, 7.55),
        (1.6, 20.0),
        (0.0, 20.0),
    ])
}

/// How thin the thinnest place really is
fn truth(s: &Solid) -> f64 {
    let faces = s
        .kernel()
        .places()
        .map(|t| t.map(|p| [p.x, p.y, p.z]))
        .collect();
    Walls::new(faces).thinnest(3.0, |_| true).unwrap().size
}

/// What the SDK says when the part asks for walls of 1 mm
fn width(s: &Solid) -> Verdict {
    let asked = part(s).with_least_width(mm(1.0)).unwrap();
    about(asked, Subject::BodyWidth)[0].verdict
}

fn judge_passes(s: &Solid) -> bool {
    judged(&stl_of(s), "wall min 1\n").contains("no wall is thinner")
}

#[test]
fn the_shapes_are_as_thin_as_they_are_meant_to_be() {
    for (s, size) in [
        (two_bores(5.0, 0.2), 0.2),
        (grooved(0.3), 0.3),
        (grooved(0.05), 0.05),
        (corner_to_corner(0.3), 0.3),
        (stair(300), 0.05),
        (dovetailed(0.25), 0.25),
        (notched(), 1.05),
    ] {
        assert!(
            (truth(&s) - size).abs() < 1e-3,
            "{} in place of {size}",
            truth(&s)
        );
    }
}

#[test]
fn what_each_check_does_find() {
    // halfway up the block, where the SDK cuts
    assert_eq!(width(&two_bores(10.0, 0.2)), Verdict::Fails);
    assert_eq!(width(&corner_to_corner(0.3)), Verdict::Fails);
    assert_eq!(width(&stair(200)), Verdict::Fails);
    assert!(!judge_passes(&two_bores(5.0, 0.2)));
}

#[test]
#[ignore = "open: the SDK cuts halfway between flat faces and beside them, and nowhere else"]
fn two_level_bores_side_by_side_are_too_close_at_any_height() {
    assert_eq!(width(&two_bores(5.0, 0.2)), Verdict::Fails);
}

#[test]
#[ignore = "open: the SDK drops all but the 256 largest levels and says nothing"]
fn a_neck_beside_a_stair_with_many_steps_is_too_thin() {
    assert_ne!(width(&stair(300)), Verdict::Holds);
}

#[test]
#[ignore = "open: `wall min` passes over a far side that leans by more than 45 degrees"]
fn a_groove_that_nearly_cuts_a_plate_leaves_a_thin_wall() {
    let passed = [0.3, 0.05].map(|web| judge_passes(&grooved(web)));
    assert_eq!(passed, [false; 2]);
}

#[test]
#[ignore = "open: `wall min` looks straight in from faces and meets no corner"]
fn pockets_corner_to_corner_leave_a_thin_wall() {
    assert!(!judge_passes(&corner_to_corner(0.3)));
}

#[test]
#[ignore = "open: the SDK cuts halfway between flat faces and beside them, and nowhere else"]
fn a_groove_for_a_snap_makes_a_wall_too_thin() {
    let asked = part(&notched()).with_least_width(mm(1.2)).unwrap();
    assert_eq!(about(asked, Subject::BodyWidth)[0].verdict, Verdict::Fails);
}

#[test]
#[ignore = "open: the SDK takes a wall that stands on its thin end for a pointed tip"]
fn a_wall_beside_a_dovetail_stands_on_a_thin_foot() {
    assert_eq!(width(&dovetailed(0.25)), Verdict::Fails);
    // without a request it has to warn
    assert!(about(part(&dovetailed(0.25)), Subject::BodyWidth)[0].is_warning);
}
