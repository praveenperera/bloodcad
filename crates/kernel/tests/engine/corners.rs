use std::f64::consts::{FRAC_PI_2, PI};

use feruscad_kernel::{
    Corner, CornerCut, Drawing, Loop, Path, RectanglePosition, ShapeError, ShapeErrorKind,
    trig::atan2, v2,
};

use crate::support::{assert_near, assert_refused, circle, drawing, polygon, rectangle};

fn cut(d: &Drawing, cut: CornerCut) -> Result<Drawing, ShapeError> {
    d.cut_corners(cut, |_| true)
}

#[test]
fn corners_are_rounded_beveled_and_opened_up() {
    let d = drawing(rectangle(10.0, 6.0));
    let area = |c: CornerCut| cut(&d, c).unwrap().area();
    assert_near(area(CornerCut::Round(2.0)), 60.0 - (4.0 - PI) * 4.0, 1e-10);
    assert_near(area(CornerCut::Bevel(2.0)), 60.0 - 8.0, 1e-10);
    // the rounds use up both short edges
    assert_near(area(CornerCut::Round(3.0)), 60.0 - (4.0 - PI) * 9.0, 1e-9);
    let stadium = cut(&d, CornerCut::Round(3.0)).unwrap();
    assert_eq!(stadium.profiles()[0].loops()[0].curves().len(), 4);
    let is_first = |c: &Corner| c.at.x > 0.0 && c.at.y > 0.0;
    let one = d.cut_corners(CornerCut::Round(2.0), is_first).unwrap();
    assert_near(one.area(), 60.0 - (4.0 - PI), 1e-10);
    // each corner gains the half circle that bulges beyond the triangle
    let open = 60.0 + 4.0 * (FRAC_PI_2 - 1.0);
    assert_near(area(CornerCut::Dogbone(1.0)), open, 1e-9);
    // a triangle keeps its area less r² (1 / tan(a/2) - (pi - a) / 2) per corner, which adds up to
    // this
    let t = drawing(polygon(&[v2(0.0, 0.0), v2(4.0, 0.0), v2(0.0, 3.0)]));
    assert_near(
        cut(&t, CornerCut::Round(0.5)).unwrap().area(),
        6.0 - 0.25 * (6.0 - PI),
        1e-10,
    );
    assert_refused(
        cut(&d, CornerCut::Round(3.1)),
        ShapeErrorKind::CornerTooLarge,
    );
    for r in [-1.0, 1e-6, f64::NAN] {
        assert_refused(cut(&d, CornerCut::Round(r)), ShapeErrorKind::BadSize);
    }
    assert_refused(
        cut(&drawing(circle(1.0)), CornerCut::Round(0.1)),
        ShapeErrorKind::NoCorner,
    );
    // and nobody picks one here
    assert_refused(
        d.cut_corners(CornerCut::Round(1.0), |_| false),
        ShapeErrorKind::NoCorner,
    );
}

#[test]
fn rounds_touch_arcs_and_splines_on_both_sides() {
    // a half disc: the center of the round is r above the line and R - r from the middle
    let mut p = Path::start(v2(5.0, 0.0)).unwrap();
    p.arc_through(v2(0.0, 5.0), v2(-5.0, 0.0)).unwrap();
    let smooth = cut(&drawing(p.close().unwrap()), CornerCut::Round(1.0)).unwrap();
    let x = (16f64 - 1.0).sqrt();
    let l = &smooth.profiles()[0].loops()[0];
    assert_eq!(l.curves().len(), 4);
    assert_eq!(smooth.profiles()[0].corners(), []);
    assert_near(l.nearest(v2(x, 1.0)).distance, 1.0, 1e-9);
    // area of the half disc less what lies outside of the two rounds
    let angle = atan2(1.0, x);
    let lost = 25.0 * angle / 2.0 - x / 2.0 - (FRAC_PI_2 + angle) / 2.0;
    assert_near(smooth.area(), 12.5 * PI - 2.0 * lost, 1e-9);
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    p.line_to(v2(6.0, 0.0))
        .unwrap()
        .cubic_to(v2(6.0, 4.0), v2(2.0, 5.0), v2(0.0, 4.0))
        .unwrap()
        .cut_corner(CornerCut::Round(0.7))
        .unwrap();
    let [side, bend, spline] = p.curves()[..] else {
        panic!("a round adds one curve");
    };
    assert!(bend.heading(0.0).distance_to(side.heading(1.0)) < 1e-9);
    assert!(bend.heading(1.0).distance_to(spline.heading(0.0)) < 1e-9);
    assert_eq!(
        p.close_cut(CornerCut::Bevel(0.2)).unwrap().curves().len(),
        5
    );
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    p.line_to(v2(1.0, 0.0)).unwrap();
    assert_refused(
        p.cut_corner(CornerCut::Round(0.1)),
        ShapeErrorKind::NoCorner,
    );
}

#[test]
fn a_size_of_zero_changes_nothing() {
    let d = drawing(rectangle(10.0, 6.0));
    let slot = |r| Loop::rounded_rectangle(10.0, 6.0, r, RectanglePosition::default());
    // what is left of 0.3 - 3 * 0.1 is no size either
    for zero in [0.0, -0.0, 0.3 - 3.0 * 0.1] {
        for c in [
            CornerCut::Round(zero),
            CornerCut::Bevel(zero),
            CornerCut::Dogbone(zero),
        ] {
            assert_eq!(cut(&d, c).unwrap(), d);
            assert_eq!(d.cut_corners(c, |c| c.at.x < 0.0).unwrap(), d);
        }
        // a disc has no corner to cut, but nothing is asked for
        let disc = cut(&drawing(circle(1.0)), CornerCut::Round(zero)).unwrap();
        assert_near(disc.area(), PI, 1e-12);
        assert_near(slot(zero).unwrap().area(), 60.0, 1e-12);
        let mut p = Path::start(v2(0.0, 0.0)).unwrap();
        p.line_to(v2(4.0, 0.0))
            .unwrap()
            .line_to(v2(0.0, 3.0))
            .unwrap()
            .cut_corner(CornerCut::Round(zero))
            .unwrap();
        let l = p.close_cut(CornerCut::Bevel(zero)).unwrap();
        assert_eq!(l.curves().len(), 3);
        assert_near(l.area(), 6.0, 1e-12);
    }
    assert_refused(slot(-1.0), ShapeErrorKind::Degenerate);
}
