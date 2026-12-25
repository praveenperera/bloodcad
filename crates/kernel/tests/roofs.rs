//! Roofs and skeletons of outlines, measured against what arithmetic says

use std::f64::consts::PI;
use std::sync::{Arc, atomic::AtomicBool};

use feruscad_kernel::{
    Affine2, Budget, Drawing, FillRule, Limit, Loop, Profile, RectanglePosition, ShapeErrorKind,
    Solid, Tolerance, V2, v2,
};

const FINE: Tolerance = Tolerance::STANDARD;

fn rectangle(x: f64, y: f64) -> Loop {
    Loop::rectangle(x, y, RectanglePosition::default()).unwrap()
}

fn of(outline: Loop) -> Drawing {
    Profile::new(outline).unwrap().into()
}

fn polygon(points: &[(f64, f64)]) -> Drawing {
    let points: Vec<V2> = points.iter().map(|&(x, y)| v2(x, y)).collect();
    of(Loop::polygon(&points).unwrap())
}

fn roof(d: &Drawing, degrees: f64) -> Solid {
    let s = d.roof(degrees, FINE).unwrap();
    assert_eq!(s.self_crossing(), Ok(None));
    s
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[test]
fn a_hipped_roof_is_half_as_high_as_wide() {
    let hip = roof(&of(rectangle(10.0, 6.0)), 45.0);
    // a gable over the ridge, and a pyramid of both ends
    assert_near(hip.volume(), 3.0 * 6.0 * 4.0 / 2.0 + 36.0 * 3.0 / 3.0, 1e-9);
    assert_near(hip.bounds().high.z, 3.0, 1e-9);
    assert_eq!((hip.triangle_count(), hip.face_count()), (8, 5));
}

#[test]
fn all_corners_of_a_square_meet_in_a_tip() {
    let tent = roof(&of(rectangle(6.0, 6.0)), 60.0);
    assert_near(tent.volume(), 36.0 * 3.0 * 3.0_f64.sqrt() / 3.0, 1e-9);
    assert_eq!(tent.triangle_count(), 6);
}

#[test]
fn an_angle_has_straight_gables_with_hipped_ends() {
    let bent = roof(
        &polygon(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 4.0),
            (4.0, 4.0),
            (4.0, 9.0),
            (0.0, 9.0),
        ]),
        45.0,
    );
    // gables of area 4, and a corner that adds as much as it takes
    assert_near(
        bent.volume(),
        4.0 * (8.0 + 7.0) - 2.0 * (8.0 - 16.0 / 3.0),
        1e-9,
    );
}

#[test]
fn inner_corners_run_into_the_opposite_side() {
    let tee = roof(
        &polygon(&[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 8.0),
            (12.0, 8.0),
            (12.0, 14.0),
            (9.0, 14.0),
            (9.0, 8.0),
            (0.0, 8.0),
        ]),
        45.0,
    );
    assert_eq!(tee.euler(), 2);
    assert_near(tee.bounds().high.z, 4.0, 1e-9);
}

#[test]
fn slopes_rise_away_from_a_hole() {
    let ring = Profile::with_holes(rectangle(10.0, 8.0), vec![rectangle(6.0, 4.0)]).unwrap();
    let frame = roof(&ring.into(), 45.0);
    assert_eq!(frame.euler(), 0);
    assert_near(frame.bounds().high.z, 1.0, 1e-9);
    assert_near(frame.volume(), 28.0, 1e-9);
}

#[test]
fn a_round_outline_gets_a_cone() {
    let circle = of(Loop::circle(5.0).unwrap());
    let fine = Tolerance::new(0.001, 3.0).unwrap();
    let cap = circle.roof(45.0, fine).unwrap();
    assert_near(cap.volume(), PI * 125.0 / 3.0, 0.2);
    assert_eq!(cap.self_crossing(), Ok(None));
}

#[test]
fn every_area_of_a_drawing_gets_a_roof() {
    let one = rectangle(6.0, 6.0);
    let other = one.moved(Affine2::shift(20.0, 0.0)).unwrap();
    let both = Drawing::from_loops(&[one, other], FillRule::EvenOdd).unwrap();
    let roofs = roof(&both, 45.0);
    assert_eq!(roofs.shell_count(), 2);
    assert_near(roofs.volume(), 2.0 * 36.0, 1e-9);
    assert_eq!(both.straight_skeleton(FINE).unwrap().len(), 2);
}

#[test]
fn a_roof_is_neither_flat_nor_a_wall() {
    let square = of(rectangle(6.0, 6.0));
    for degrees in [0.0, 0.99, 89.01, 90.0, -45.0, f64::NAN] {
        let refused = square.roof(degrees, FINE).unwrap_err();
        assert_eq!(refused.kind, ShapeErrorKind::BadAngle, "{degrees}");
    }
}

#[test]
fn the_skeleton_of_a_rectangle_has_a_ridge_and_four_hips() {
    let all = of(rectangle(10.0, 6.0)).straight_skeleton(FINE).unwrap();
    let [lines] = all.as_slice() else {
        panic!("{} profiles", all.len());
    };
    assert_eq!(lines.len(), 5);
    let (level, rising): (Vec<_>, Vec<_>) = lines.iter().partition(|l| l.from.z == l.to.z);
    let length = |lines: &[&feruscad_kernel::SkeletonLine]| -> f64 {
        lines.iter().map(|l| (l.to - l.from).len()).sum()
    };
    assert_near(length(&level), 4.0, 1e-9);
    assert_near(length(&rising), 4.0 * 27.0_f64.sqrt(), 1e-9);
}

#[test]
fn a_roof_ends_with_the_budget() {
    let stopped = Budget {
        stop: Some(Arc::new(AtomicBool::new(true))),
        ..Budget::default()
    };
    let square = of(rectangle(6.0, 6.0));
    let refused = stopped.run(|| square.roof(45.0, FINE));
    assert_eq!(refused.unwrap_err(), Limit::Stopped);
}
