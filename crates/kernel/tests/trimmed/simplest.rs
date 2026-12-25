use feruscad_kernel::{
    Axis, EdgeCurve, EdgeSpline, ORIGIN, Surface, SurfaceSpline, TrimmedSurface, V3, v2, v3,
};

use crate::make::{Arc, Z_LINE, egg, ellipse, half_round, near, round, turned};

const EVEN: [f64; 4] = [0.0, 0.0, 1.0, 1.0];
const UP: V3 = v3(0.0, 0.0, 1.0);

/// The plain surface that a spline is, if it is one
fn plain(s: SurfaceSpline, outward: bool) -> Option<Surface> {
    match s.simplest(outward) {
        TrimmedSurface::Plain(s) => Some(s),
        TrimmedSurface::Spline { .. } => None,
    }
}

/// A straight line that turns around z, from one distance and height to another
fn turned_line(from: [f64; 2], to: [f64; 2]) -> SurfaceSpline {
    let line = Arc {
        controls: vec![v2(from[0], from[1]), v2(to[0], to[1])],
        weights: vec![1.0, 1.0],
        knots: EVEN.to_vec(),
    };
    turned(1, &line, [1.0, 1.0]).unwrap()
}

#[test]
fn a_cylinder_and_a_cone_that_are_written_as_splines_get_their_sizes_back() {
    for outward in [true, false] {
        let found = plain(turned_line([3.0, 1.0], [3.0, 5.0]), outward);
        let Some(Surface::Cylinder {
            axis,
            radius,
            hollow,
        }) = found
        else {
            panic!("{found:?} is no cylinder")
        };
        near(radius, 3.0, 1e-9);
        assert_eq!(hollow, !outward);
        assert!(axis.direction.vector().cross(UP).len() < 1e-9);
        assert!(v2(axis.through.x, axis.through.y).len() < 1e-9);
    }
    let found = plain(turned_line([3.0, 1.0], [1.0, 3.0]), true);
    let Some(Surface::Cone {
        axis,
        degrees,
        hollow,
    }) = found
    else {
        panic!("{found:?} is no cone")
    };
    near(degrees, 45.0, 1e-7);
    near(axis.through.z, 4.0, 1e-7);
    assert!(!hollow && axis.direction.vector().z < 0.0);
}

#[test]
fn a_ball_and_a_ring_that_are_written_as_splines_get_their_sizes_back() {
    let found = plain(egg(4.0, 4.0, 4.0), true);
    let Some(Surface::Sphere {
        center,
        radius,
        hollow: false,
    }) = found
    else {
        panic!("{found:?} is no ball")
    };
    near(radius, 4.0, 1e-9);
    assert!(center.len() < 1e-9);
    // a strip that bows inward is none, though its ends lie on a ball
    assert_eq!(plain(egg(4.0, 4.0, 4.1), true), None);
    let mut tube = half_round();
    for p in &mut tube.controls {
        p.x += 6.0;
    }
    let found = plain(turned(2, &tube, [1.0, 1.0]).unwrap(), true);
    let Some(Surface::Torus {
        ring_radius,
        tube_radius,
        hollow: false,
        ..
    }) = found
    else {
        panic!("{found:?} is no ring")
    };
    near(ring_radius, 6.0, 1e-7);
    near(tube_radius, 1.0, 1e-7);
}

#[test]
fn a_leaning_cylinder_in_a_file_that_rounds_to_four_decimals_is_one() {
    let up = v3(0.37, 0.51, 0.78).unit();
    let x = up.cross(v3(1.0, 0.0, 0.0)).unit();
    let y = up.cross(x);
    let four = |p: V3| {
        let round = |x: f64| (x * 1e4).round() / 1e4;
        v3(round(p.x), round(p.y), round(p.z))
    };
    let around = round();
    let rows: Vec<Vec<V3>> = around
        .controls
        .iter()
        .map(|c| {
            let side = x * (3.0 * c.x) + y * (3.0 * c.y);
            vec![four(side + up), four(side + up * 5.0)]
        })
        .collect();
    let weights: Vec<f64> = around.weights.iter().flat_map(|&w| [w, w]).collect();
    let s = SurfaceSpline::weighted([2, 1], &rows, &around.knots, &EVEN, &weights).unwrap();
    let found = plain(s, true);
    let Some(Surface::Cylinder { axis, radius, .. }) = found else {
        panic!("{found:?} is no cylinder")
    };
    near(radius, 3.0, 1e-4);
    assert!(axis.direction.vector().cross(up).len() < 1e-4);
}

#[test]
fn a_flat_spline_is_a_plane_and_a_low_hill_only_when_it_is_nothing() {
    let square = [
        vec![v3(0.0, 0.0, 1.0), v3(0.0, 1.0, 1.0)],
        vec![v3(2.0, 0.0, 1.0), v3(3.0, 2.0, 1.0)],
    ];
    let s = SurfaceSpline::new([1, 1], &square, &EVEN, &EVEN).unwrap();
    let Some(Surface::Flat { outward, .. }) = plain(s, true) else {
        panic!("a flat spline is a plane")
    };
    assert_eq!(outward.vector(), UP);
    // flat at one side, and at 0.7 of its length 0.1715 of `a` high, just too much to be nothing
    for (high, is_flat) in [(0.000_200_5, false), (0.0001, true)] {
        let a = high / 0.1715;
        let rows: Vec<Vec<V3>> = [(0.0, 0.0), (1.0, 0.0), (2.0, 0.35 * a), (3.0, 0.05 * a)]
            .into_iter()
            .map(|(x, z)| vec![v3(x, 0.0, z), v3(x, 2.0, z)])
            .collect();
        let knots = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let hill = SurfaceSpline::new([3, 1], &rows, &knots, &EVEN).unwrap();
        let found = plain(hill, true);
        assert_eq!(matches!(found, Some(Surface::Flat { .. })), is_flat);
    }
}

#[test]
fn a_circle_that_is_pulled_or_turned_is_a_plain_surface() {
    let up = [v3(0.0, 0.0, 1.0), v3(9.0, 0.0, 6.0)];
    let circle = ellipse(v3(2.0, 1.0, 0.0), v3(3.0, 0.0, 0.0), v3(0.0, 3.0, 0.0));
    let wall = SurfaceSpline::pulled(&circle, Z_LINE.direction, &up).unwrap();
    let found = plain(wall, true);
    let Some(Surface::Cylinder { axis, radius, .. }) = found else {
        panic!("{found:?} is no cylinder")
    };
    near(radius, 3.0, 1e-9);
    let Axis { through, .. } = axis;
    assert!(v2(through.x - 2.0, through.y - 1.0).len() < 1e-9);
    let wave = EdgeCurve::Spline(
        EdgeSpline::new(
            3,
            vec![
                ORIGIN,
                v3(1.0, 2.0, 0.0),
                v3(2.0, -2.0, 0.0),
                v3(3.0, 0.0, 0.0),
            ],
            &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        )
        .unwrap(),
    );
    let wall = SurfaceSpline::pulled(&wave, Z_LINE.direction, &up).unwrap();
    assert_eq!(plain(wall, true), None);

    let turned = |curve: &EdgeCurve, reach: V3| {
        let swept = SurfaceSpline::turned(curve, Z_LINE, &[reach], None).unwrap();
        plain(swept.spline, true)
    };
    let far = v3(7.0, 0.0, 0.0);
    let aside = ellipse(v3(6.0, 0.0, 2.0), v3(1.0, 0.0, 0.0), UP);
    let found = turned(&aside, far);
    let Some(Surface::Torus {
        axis,
        ring_radius,
        tube_radius,
        ..
    }) = found
    else {
        panic!("{found:?} is no ring")
    };
    near(ring_radius, 6.0, 1e-7);
    near(tube_radius, 1.0, 1e-7);
    near(axis.through.z, 2.0, 1e-7);
    // around the axis itself the circle makes a ball
    let own = ellipse(v3(0.0, 0.0, 2.0), v3(3.0, 0.0, 0.0), UP * 3.0);
    let found = turned(&own, v3(3.0, 0.0, 2.0));
    let Some(Surface::Sphere { center, radius, .. }) = found else {
        panic!("{found:?} is no ball")
    };
    near(radius, 3.0, 1e-9);
    assert!(center.distance_to(v3(0.0, 0.0, 2.0)) < 1e-9);
    let leg = vec![v3(1.0, 0.0, 0.0), v3(3.0, 0.0, 2.0)];
    let leg = EdgeCurve::Spline(EdgeSpline::new(1, leg, &EVEN).unwrap());
    let found = turned(&leg, far);
    let Some(Surface::Cone { axis, degrees, .. }) = found else {
        panic!("{found:?} is no cone")
    };
    near(degrees, 45.0, 1e-7);
    near(axis.through.z, -1.0, 1e-7);
}
