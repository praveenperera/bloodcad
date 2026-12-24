use std::f64::consts::PI;

use bloodcad_kernel::{
    Arrival, Curve, EllipseOptions, Loop, Path, ShapeErrorKind, SmoothOptions, V2, trig::tan, v2,
};

use crate::support::{assert_close, assert_near, assert_refused};

fn pen(x: f64, y: f64) -> Path {
    Path::start(v2(x, y)).unwrap()
}

/// The area between the curves of a path and the straight way back, positive when they run around
/// it counterclockwise
fn cap(p: &Path) -> f64 {
    let mut curves = p.curves().to_vec();
    curves.push(Curve::Line {
        from: p.place(),
        to: p.first_place(),
    });
    // an outline can only be made one way around, so the side of a point on the curve tells which
    let area = Loop::from_curves(&curves).unwrap().area();
    let way = p.place() - p.first_place();
    let bulge = p.curves()[0].at(0.5) - p.first_place();
    if way.cross(bulge) > 0.0 {
        -area.abs()
    } else {
        area.abs()
    }
}

#[test]
fn relative_and_polar_pen_moves() {
    let mut p = pen(1.0, 1.0);
    assert_eq!(p.pen_angle(), 0.0);
    p.line(3.0, 0.0).unwrap().line(0.0, 2.0).unwrap();
    assert_near(p.pen_angle(), 90.0, 1e-12);
    p.polar_line(2.0, 180.0).unwrap();
    assert_close(p.place(), 2.0, 3.0, 1e-12);
    p.line(-1.0, 0.0)
        .unwrap()
        .line_to(v2(1.0, 2.0))
        .unwrap()
        .tangent_line(0.5)
        .unwrap();
    assert_close(p.place(), 1.0, 1.5, 1e-12);
    p.line_to(v2(-1.0, 1.5))
        .unwrap()
        .polar_line_to(2f64.sqrt(), 225.0)
        .unwrap();
    assert_close(p.place(), -1.0, -1.0, 1e-12);
    assert_refused(p.line(0.0, 0.0), ShapeErrorKind::Degenerate);
    assert_refused(pen(0.0, 0.0).tangent_line(1.0), ShapeErrorKind::Degenerate);
    // a rectangle of 3 x 2 and a trapezoid of area 3 beside it
    assert_near(p.close().unwrap().area(), 9.0, 1e-12);
}

#[test]
fn arcs_by_height_bulge_and_ellipse() {
    // positive heights lie left of the way, so the arc runs clockwise
    let mut p = pen(0.0, 0.0);
    p.sagitta_arc_to(v2(4.0, 0.0), 2.0).unwrap();
    assert_close(p.curves()[0].at(0.5), 2.0, 2.0, 1e-12);
    assert_near(cap(&p), -2.0 * PI, 1e-12);
    let mut p = pen(0.0, 0.0);
    p.bulge_arc_to(v2(4.0, 0.0), 1.0).unwrap();
    assert_close(p.curves()[0].at(0.5), 2.0, -2.0, 1e-12);
    assert_near(cap(&p), 2.0 * PI, 1e-12);
    // a bulge is the tangent of a quarter of the angle, and none of it is a line
    let mut p = pen(0.0, 0.0);
    p.bulge_arc_to(v2(0.0, 3.0), tan(PI / 8.0)).unwrap();
    let Curve::Arc { sweep, .. } = p.curves()[0] else {
        panic!("a bulge makes an arc");
    };
    assert_near(sweep, PI / 2.0, 1e-12);
    p.bulge_arc_to(v2(3.0, 3.0), 0.0).unwrap();
    assert_eq!(
        p.curves()[1],
        Curve::Line {
            from: v2(0.0, 3.0),
            to: v2(3.0, 3.0)
        }
    );
    let mut p = pen(0.0, 0.0);
    p.half_ellipse_to(v2(6.0, 0.0), 1.0, true).unwrap();
    assert_close(p.curves()[0].at(0.5), 3.0, -1.0, 1e-9);
    assert_near(cap(&p), 1.5 * PI, 1e-9);
    // the four quarter arcs of an ellipse with half axes 3 and 2
    for (long, counterclockwise, area) in [
        (false, true, 1.5 * PI - 3.0),
        (true, true, 4.5 * PI + 3.0),
        (false, false, 3.0 - 1.5 * PI),
        (true, false, -4.5 * PI - 3.0),
    ] {
        let mut p = pen(3.0, 0.0);
        let options = EllipseOptions {
            long,
            counterclockwise,
            ..EllipseOptions::default()
        };
        p.ellipse_to(v2(0.0, 2.0), 3.0, 2.0, options).unwrap();
        assert_near(cap(&p), area, 1e-9);
    }
    // half axes that are too short grow in proportion
    let plain = EllipseOptions::default();
    let mut p = pen(0.0, 0.0);
    p.ellipse_to(v2(8.0, 0.0), 2.0, 1.0, plain).unwrap();
    assert_near(cap(&p), -4.0 * PI, 1e-9);
    assert_refused(
        p.sagitta_arc_to(v2(9.0, 0.0), 0.0),
        ShapeErrorKind::StraightArc,
    );
    assert_refused(
        p.ellipse_to(v2(9.0, 0.0), 0.0, 1.0, plain),
        ShapeErrorKind::Degenerate,
    );
    assert_refused(
        p.half_ellipse_to(v2(f64::NAN, 0.0), 1.0, false),
        ShapeErrorKind::OutOfReach,
    );
}

fn blend(a: V2, b: V2, t: f64) -> V2 {
    a * (1.0 - t) + b * t
}

#[test]
fn bezier_curves_of_any_degree_and_smooth_curves() {
    let mut p = pen(-1.0, 1.0);
    p.quadratic_to(v2(0.0, -1.0), v2(1.0, 1.0)).unwrap();
    assert_near(cap(&p), 4.0 / 3.0, 1e-12);
    // a cubic written with four control points instead of two
    let ends = [v2(0.0, 0.0), v2(1.0, 3.0), v2(4.0, -2.0), v2(5.0, 1.0)];
    let fourth = [
        blend(ends[0], ends[1], 0.75),
        blend(ends[1], ends[2], 0.5),
        blend(ends[2], ends[3], 0.25),
    ];
    let mut long = pen(0.0, 0.0);
    long.bezier_to(&fourth, ends[3]).unwrap();
    let mut short = pen(0.0, 0.0);
    short.bezier_to(&ends[1..3], ends[3]).unwrap();
    assert_eq!(short.curves().len(), 1);
    // around a far corner, where neither path crosses the way back
    let around = |mut p: Path| {
        p.line_to(v2(5.0, -9.0))
            .unwrap()
            .line_to(v2(0.0, -9.0))
            .unwrap();
        p.close().unwrap().area().abs()
    };
    assert_near(around(long), around(short), 5e-6);
    let mut p = pen(0.0, 0.0);
    p.line_to(v2(0.0, 2.0)).unwrap();
    let symmetric = SmoothOptions {
        arrive: Arrival::Symmetric,
        leave_factor: 2.0,
        ..SmoothOptions::default()
    };
    p.smooth_to(v2(4.0, 2.0), symmetric).unwrap();
    let Curve::Bezier { a, b, .. } = p.curves()[1] else {
        panic!("a smooth curve is a Bezier");
    };
    assert_close(a, 0.0, 4.0, 1e-12);
    assert_close(b, 4.0, 3.0, 1e-12);
    let nowhere = SmoothOptions {
        leave: Some(v2(0.0, 0.0)),
        ..SmoothOptions::default()
    };
    assert_refused(
        p.smooth_to(v2(5.0, 2.0), nowhere),
        ShapeErrorKind::Degenerate,
    );
    assert_refused(
        p.cubic_to(v2(f64::INFINITY, 0.0), v2(0.0, 0.0), v2(1.0, 0.0)),
        ShapeErrorKind::OutOfReach,
    );
}
