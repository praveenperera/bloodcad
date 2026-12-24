use std::f64::consts::{FRAC_PI_2, PI};

use bloodcad_kernel::{
    Affine2, Curve, Loop, Path, RectanglePosition, ShapeErrorKind, Tolerance, V2, extrude,
    polyside_inner_radius, toward, trig::asin, trig::sin, v2,
};

use crate::support::{
    assert_close, assert_near, assert_refused, circle, corners_of, drawing, profile, rectangle,
};

fn at_corner(x: f64, y: f64) -> RectanglePosition {
    RectanglePosition::Corner(v2(x, y))
}

fn around(x: f64, y: f64) -> RectanglePosition {
    RectanglePosition::Center(v2(x, y))
}

fn rounded(width: f64, height: f64, radius: f64) -> Loop {
    Loop::rounded_rectangle(width, height, radius, RectanglePosition::default()).unwrap()
}

#[test]
fn arc_profiles_have_exact_areas() {
    assert_near(circle(3.0).area(), 9.0 * PI, 1e-12);
    let egg = Loop::ellipse(3.0, 2.0).unwrap();
    let turned = egg.moved(Affine2::turn(30.0)).unwrap();
    assert_near(turned.area(), 6.0 * PI, 1e-12);
    assert_near(
        rounded(10.0, 6.0, 2.0).area(),
        60.0 - (4.0 - PI) * 4.0,
        1e-12,
    );
    // half disc from a mirrored quarter
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    let half = 2f64.sqrt();
    p.line_to(v2(2.0, 0.0))
        .unwrap()
        .arc_through(v2(half, half), v2(0.0, 2.0))
        .unwrap();
    assert_near(p.close_mirrored().unwrap().area(), 2.0 * PI, 1e-12);
}

#[test]
fn a_tangent_arc_leaves_along_the_line() {
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    p.line_to(v2(4.0, 0.0))
        .unwrap()
        .tangent_arc_to(v2(6.0, 2.0))
        .unwrap();
    let l = p.close().unwrap();
    let Curve::Arc { center, sweep, .. } = l.curves()[1] else {
        panic!("an arc stays one");
    };
    assert_close(center, 4.0, 2.0, 1e-12);
    assert_near(sweep, FRAC_PI_2, 1e-12);
}

#[test]
fn polygons_soft_rectangles_and_single_curves() {
    let six = Loop::polysides(4.0, 6, 0.0).unwrap();
    assert_near(six.area(), 1.5 * 3f64.sqrt() * 16.0, 1e-12);
    assert_close(six.curves()[0].from_point(), 0.0, 4.0, 1e-12);
    let inner = |sagitta: f64| polyside_inner_radius(4.0, 6, sagitta).unwrap();
    assert_near(inner(0.0), 2.0 * 3f64.sqrt(), 1e-12);
    // arcs on the sides add six circle segments, and corners stay the farthest points
    let r = (2.0 * 2.0 + 0.5 * 0.5) / (2.0 * 0.5);
    let half = asin(2.0 / r);
    let cap = r * r * (half - sin(2.0 * half) / 2.0);
    let out = Loop::polysides(4.0, 6, 0.5).unwrap();
    assert_near(out.area(), six.area() + 6.0 * cap, 1e-9);
    let hollow = Loop::polysides(4.0, 6, -0.5).unwrap();
    assert_near(hollow.area(), six.area() - 6.0 * cap, 1e-9);
    assert_near(inner(-0.5), 2.0 * 3f64.sqrt() - 0.5, 1e-9);
    let soft = |rx, ry| Loop::soft_rectangle(10.0, 6.0, rx, ry).unwrap();
    assert_near(soft(3.0, 1.0).area(), 60.0 - (4.0 - PI) * 3.0, 1e-12);
    // corners as large as half a side make a stadium and an ellipse
    let slot = rounded(10.0, 6.0, 3.0);
    assert_near(slot.area(), 24.0 + 9.0 * PI, 1e-12);
    assert_eq!(slot.curves().len(), 6);
    assert_near(soft(5.0, 3.0).area(), 15.0 * PI, 1e-12);
    let ring = Loop::from_curves(&[Curve::circle(v2(1.0, 2.0), 3.0).unwrap()]).unwrap();
    assert_near(ring.length(), 6.0 * PI, 1e-12);
    let disc = extrude(&profile(ring), 1.0, Tolerance::STANDARD).unwrap();
    assert_near(disc.volume(), 9.0 * PI, 0.1);
    assert_refused(Loop::polysides(4.0, 2, 0.0), ShapeErrorKind::Degenerate);
    assert_refused(
        Loop::soft_rectangle(4.0, 4.0, 2.5, 1.0),
        ShapeErrorKind::Degenerate,
    );
    assert_refused(
        Curve::ellipse_arc(v2(0.0, 0.0), 1.0, 1.0, 0.0, 400.0, 0.0),
        ShapeErrorKind::BadAngle,
    );
}

/// The area under a curve, seen from the origin
fn swept(curves: &[Curve]) -> f64 {
    // a closed outline of the curves alone, so that `area` adds up nothing else
    Loop::from_curves(curves).unwrap().area()
}

#[test]
fn loops_from_curves_have_to_close() {
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    p.line_to(v2(4.0, 0.0))
        .unwrap()
        .tangent_arc_to(v2(4.0, 2.0))
        .unwrap();
    let (a, b) = (p.curves()[0], p.curves()[1]);
    let c = Curve::Bezier {
        from: v2(4.0, 2.0),
        a: v2(3.0, 3.0),
        b: v2(1.0, 3.0),
        to: v2(0.0, 0.0),
    };
    let back = Curve::Line {
        from: v2(4.0, 2.0),
        to: v2(0.0, 0.0),
    };
    let cap = Curve::Line {
        from: v2(0.0, 0.0),
        to: v2(4.0, 2.0),
    };
    // the outline is the triangle with its half disc, and the cap over it
    let l = Loop::from_curves(&[a, b, c]).unwrap();
    assert_near(l.area(), swept(&[a, b, back]) + swept(&[cap, c]), 1e-12);
    assert_near(l.area(), 4.0 + FRAC_PI_2 + swept(&[cap, c]), 1e-12);
    assert_refused(Loop::from_curves(&[a, c]), ShapeErrorKind::Apart);
    assert_refused(Loop::from_curves(&[a, b]), ShapeErrorKind::Apart);
    assert_refused(Loop::from_curves(&[]), ShapeErrorKind::Nothing);
    // an arc whose ends are not on its circle
    let Curve::Arc {
        from,
        center,
        u,
        v,
        start,
        sweep,
        ..
    } = b
    else {
        panic!("an arc stays one");
    };
    let broken = Curve::Arc {
        from,
        to: v2(9.0, 2.0),
        center,
        u,
        v,
        start,
        sweep,
    };
    assert_refused(Path::from_curves(&[broken]), ShapeErrorKind::Apart);
}

#[test]
fn a_rectangle_starts_at_the_corner_that_it_is_given() {
    let corners = |w: f64, h: f64, at| corners_of(&Loop::rectangle(w, h, at).unwrap());
    assert_eq!(
        corners(130.0, 12.0, at_corner(-50.0, -30.0)),
        [
            v2(-50.0, -30.0),
            v2(80.0, -30.0),
            v2(80.0, -18.0),
            v2(-50.0, -18.0)
        ]
    );
    assert_eq!(
        corners(4.0, 2.0, around(10.0, 5.0)),
        [v2(8.0, 4.0), v2(12.0, 4.0), v2(12.0, 6.0), v2(8.0, 6.0)]
    );
    assert_eq!(
        corners_of(&rectangle(4.0, 2.0)),
        [v2(-2.0, -1.0), v2(2.0, -1.0), v2(2.0, 1.0), v2(-2.0, 1.0)]
    );
    let round = Loop::rounded_rectangle(30.0, 20.0, 4.0, at_corner(5.0, 7.0)).unwrap();
    assert_eq!(round.curves().len(), 8);
    assert_near(round.area(), 600.0 - (4.0 - PI) * 16.0, 1e-9);
    assert_close(profile(round).bounds().low(), 5.0, 7.0, 1e-9);
    let sharp = Loop::rounded_rectangle(30.0, 20.0, 0.0, at_corner(5.0, 7.0)).unwrap();
    assert_close(profile(sharp).bounds().high(), 35.0, 27.0, 1e-9);
    // corners that use up a side
    let slot = Loop::rounded_rectangle(20.0, 5.0, 2.5, at_corner(1.0, 2.0)).unwrap();
    assert_close(profile(slot).bounds().low(), 1.0, 2.0, 1e-9);
    assert_refused(
        Loop::rectangle(1.0, 1.0, at_corner(1e7, 0.0)),
        ShapeErrorKind::OutOfReach,
    );
    assert_refused(
        Loop::rounded_rectangle(4.0, 4.0, 1.0, around(f64::NAN, 0.0)),
        ShapeErrorKind::OutOfReach,
    );
}

#[test]
fn a_sector_goes_counterclockwise_from_one_angle_to_the_other() {
    let sector = |radius, from, to, inner| Loop::sector(radius, from, to, inner).unwrap();
    let middle = |c: Curve, angle: f64, radius: f64| {
        let V2 { x, y } = toward(angle) * radius;
        assert_close(c.at(0.5), x, y, 1e-9);
    };
    let quarter = sector(10.0, 0.0, 90.0, 0.0);
    assert_near(quarter.area(), 25.0 * PI, 1e-9);
    assert_eq!(quarter.curves().len(), 3);
    assert_eq!(
        corners_of(&quarter),
        [v2(0.0, 0.0), v2(10.0, 0.0), v2(0.0, 10.0)]
    );
    // over 0, and more than half a turn
    let over = sector(13.0, 288.0, 25.0, 0.0);
    assert_near(over.area(), 169.0 * PI * 97.0 / 360.0, 1e-9);
    middle(over.curves()[1], 336.5, 13.0);
    assert_near(sector(3.0, -45.0, 225.0, 0.0).area(), 9.0 * PI * 0.75, 1e-9);
    let ring = sector(10.0, 90.0, 180.0, 6.0);
    assert_near(ring.area(), 16.0 * PI, 1e-9);
    assert_eq!(ring.curves().len(), 4);
    middle(ring.curves()[3], 135.0, 6.0);
    let solid = extrude(&profile(ring), 2.0, Tolerance::STANDARD).unwrap();
    assert_near(solid.volume(), 32.0 * PI, 0.1);
    assert_near(solid.bounds().low.x, -10.0, 1e-9);
    assert_near(solid.bounds().high.x, 0.0, 1e-9);
    for (from, to) in [
        (0.0, 0.0),
        (0.0, 360.0),
        (10.0, 380.0),
        (90.0, 90.0),
        (0.0, 1e-9),
        (0.0, 359.9999999999),
    ] {
        assert_refused(Loop::sector(1.0, from, to, 0.0), ShapeErrorKind::Degenerate);
    }
    for (radius, from, inner, kind) in [
        (5.0, 0.0, 5.0, ShapeErrorKind::Degenerate),
        (5.0, 0.0, -1.0, ShapeErrorKind::Degenerate),
        (f64::NAN, 0.0, 0.0, ShapeErrorKind::OutOfReach),
        (5.0, f64::NAN, 0.0, ShapeErrorKind::OutOfReach),
    ] {
        assert_refused(Loop::sector(radius, from, 90.0, inner), kind);
    }
}

#[test]
fn a_drawing_knows_its_size_and_the_distance_to_another_one() {
    let d = drawing(rectangle(4.0, 2.0));
    assert_near(d.area(), 8.0, 1e-12);
    assert_near(d.edge_length(), 12.0, 1e-12);
    let disc = drawing(circle(1.0));
    let away = |x: f64| disc.moved(Affine2::shift(x, 0.0)).unwrap();
    assert_near(d.distance(&away(5.0)).unwrap(), 2.0, 1e-9);
    assert_eq!(d.distance(&away(3.0)).unwrap(), 0.0);
    // one of them lies in the other
    assert_eq!(drawing(rectangle(9.0, 9.0)).distance(&disc).unwrap(), 0.0);
}
