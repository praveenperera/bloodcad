use std::f64::consts::PI;

use feruscad_kernel::{
    Affine2, Loop, Path, Place, Profile, RectanglePosition, ShapeErrorKind, Tolerance, extrude,
    trig::sin_cos_degrees, v2,
};

use crate::support::{
    aside, assert_near, assert_refused, circle, polygon, profile, rectangle, tolerance,
};

const FINE: Tolerance = Tolerance::STANDARD;

#[test]
fn inset_moves_lines_and_arcs_and_refuses_to_erase_them() {
    let round = Loop::rounded_rectangle(10.0, 6.0, 2.0, RectanglePosition::default()).unwrap();
    let p = profile(round);
    let small = p.inset(0.5).unwrap();
    assert_near(small.area(), 45.0 - (4.0 - PI) * 2.25, 1e-12);
    assert_refused(p.inset(2.0), ShapeErrorKind::BadInset);
    let l = profile(polygon(&[
        v2(0.0, 0.0),
        v2(4.0, 0.0),
        v2(4.0, 1.0),
        v2(1.0, 1.0),
        v2(1.0, 4.0),
        v2(0.0, 4.0),
    ]));
    assert_near(
        l.inset(0.1).unwrap().area(),
        7.0 - 16.0 * 0.1 + 4.0 * 0.01,
        1e-12,
    );
    assert_refused(l.inset(0.6), ShapeErrorKind::BadInset);
    assert_refused(l.inset(f64::NAN), ShapeErrorKind::OutOfReach);
}

#[test]
fn bad_profiles_are_refused() {
    let bow = polygon(&[v2(0.0, 0.0), v2(2.0, 2.0), v2(2.0, 0.0), v2(0.0, 2.0)]);
    assert_refused(Profile::new(bow), ShapeErrorKind::SelfCrossing);
    let holed = |holes: Vec<Loop>| Profile::with_holes(rectangle(4.0, 4.0), holes);
    assert_refused(
        holed(vec![aside(&circle(1.0), 9.0, 0.0)]),
        ShapeErrorKind::StrayHole,
    );
    assert_refused(holed(vec![circle(2.0)]), ShapeErrorKind::SelfCrossing);
    assert_refused(
        holed(vec![circle(1.5), circle(0.5)]),
        ShapeErrorKind::StrayHole,
    );
    assert_refused(
        Loop::rounded_rectangle(4.0, 4.0, 2.5, RectanglePosition::default()),
        ShapeErrorKind::Degenerate,
    );
    assert_refused(Loop::circle(f64::INFINITY), ShapeErrorKind::OutOfReach);
    assert_refused(Tolerance::new(0.0, 5.0), ShapeErrorKind::BadTolerance);
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    assert_refused(
        p.arc_through(v2(1.0, 0.0), v2(2.0, 0.0)),
        ShapeErrorKind::StraightArc,
    );
    assert_refused(p.line_to(v2(0.0, 0.0)), ShapeErrorKind::Degenerate);
}

#[test]
fn a_notch_that_touches_the_other_side_is_refused_at_its_tip() {
    // the tip ends 1e-10 mm below the upper side, which counts as touching, and the side that leads
    // to it begins 14 mm away
    let notched = polygon(&[
        v2(0.0, 0.0),
        v2(10.0, 10.0 - 1e-10),
        v2(20.0, 0.0),
        v2(15.0, 10.0),
        v2(5.0, 10.0),
    ]);
    let e = Profile::new(notched).unwrap_err();
    assert_eq!(e.kind, ShapeErrorKind::SelfCrossing);
    let Some(Place::Sketch(at)) = e.place else {
        panic!("{:?} is no place in the sketch", e.place);
    };
    assert!((at - v2(10.0, 10.0)).len() < 1e-5, "{at:?}");
}

#[test]
fn sides_that_run_along_each_other_are_refused_where_both_are() {
    // a tooth ends flat on a side that begins 30 mm before it and goes on for 50 mm after it
    let toothed = polygon(&[
        v2(0.0, 20.0),
        v2(100.0, 20.0),
        v2(100.0, 15.0),
        v2(50.0, 15.0),
        v2(50.0, 5.0),
        v2(40.0, 5.0),
        v2(40.0, 15.0),
        v2(10.0, 15.0),
        v2(10.0, 5.0),
        v2(100.0, 5.0),
        v2(100.0, 0.0),
        v2(0.0, 0.0),
    ]);
    let e = Profile::new(toothed).unwrap_err();
    assert_eq!(e.kind, ShapeErrorKind::SelfCrossing);
    let Some(Place::Sketch(at)) = e.place else {
        panic!("{:?} is no place in the sketch", e.place);
    };
    assert!((40.0..=50.0).contains(&at.x) && at.y == 5.0, "{at:?}");
}

#[test]
fn a_chain_without_a_way_between_its_ends_has_no_mirror() {
    let still = Path::start(v2(1.0, 2.0)).unwrap();
    assert_refused(still.close_mirrored(), ShapeErrorKind::BadMirror);
    let mut there_and_back = Path::start(v2(0.0, 0.0)).unwrap();
    there_and_back
        .line_to(v2(3.0, 0.0))
        .unwrap()
        .line_to(v2(0.0, 0.0))
        .unwrap();
    assert_refused(there_and_back.close_mirrored(), ShapeErrorKind::BadMirror);
}

#[test]
fn holes_that_cross_by_less_than_a_facet_can_show_are_refused_by_a_finer_sweep() {
    let (s, c) = sin_cos_degrees(3.75);
    let hole = circle(1.0);
    let other = hole.moved(Affine2::shift(1.9994 * c, 1.9994 * s)).unwrap();
    let p = Profile::with_holes(rectangle(10.0, 10.0), vec![hole, other]).unwrap();
    assert_eq!(extrude(&p, 1.0, FINE).unwrap().euler(), -2);
    assert_refused(
        extrude(&p, 1.0, tolerance(0.00002, 1.0)),
        ShapeErrorKind::SelfCrossing,
    );
}

#[test]
fn a_profile_without_its_holes_is_the_whole_outline() {
    let holes = vec![circle(2.0), aside(&circle(0.5), 3.5, 0.0)];
    let washer = Profile::with_holes(circle(5.0), holes).unwrap();
    let disc = washer.without_holes();
    assert_eq!((washer.loops().len(), disc.loops().len()), (3, 1));
    assert_near(disc.area(), 25.0 * PI, 1e-9);
    assert_eq!(extrude(&disc, 2.0, FINE).unwrap().euler(), 2);
}
