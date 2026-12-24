use std::f64::consts::PI;

use super::{
    EdgeCurve, EdgeSpline, SurfaceSpline, TrimmedBody, TrimmedFace, TrimmedSurface,
    sheet::SplineSheet,
};
use crate::plane::{Axis, Direction};
use crate::tolerance::Tolerance;
use crate::trig::{cos, sin};
use crate::vector::{ORIGIN, V3, v2, v3};

const EVEN: [f64; 4] = [0.0, 0.0, 1.0, 1.0];
const BENT: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];

/// An eighth of an egg that leans, whose last v is its pole
fn eighth(lean: f64, is_mirrored: bool) -> SurfaceSpline {
    let mut round = [v2(1.0, 0.0), v2(1.0, 1.0), v2(0.0, 1.0)];
    let up = round;
    if is_mirrored {
        round.reverse();
    }
    let share = [1.0, 0.5f64.sqrt(), 1.0];
    let rows = round.map(|a| {
        let place = |p| {
            let (x, y) = (3.0 * a.x - lean * 4.0 * a.y, 4.0 * a.y);
            v3(7.1 + x * p, -3.3 + y * p, 1.7)
        };
        up.map(|p| place(p.x) + v3(0.0, 0.0, 5.0 * p.y)).to_vec()
    });
    let weights = share.map(|w| share.map(|x| w * x)).concat();
    SurfaceSpline::weighted([2, 2], &rows, &BENT, &BENT, &weights).unwrap()
}

#[test]
fn places_near_a_pole_are_found_from_any_start() {
    // the corner at the pole is wider than a right angle, or narrower
    for lean in [0.2, 0.5, 1.0] {
        for is_mirrored in [false, true] {
            let s = SplineSheet::new(&eighth(lean, is_mirrored), true, Tolerance::STANDARD);
            let pole = s.poles.high.unwrap();
            assert!(pole.distance_to(v3(7.1, -3.3, 6.7)) < 1e-12);
            assert!(s.poles.low.is_none());
            for u in [0.0, 0.1, 0.5, 0.9, 1.0] {
                for v in [0.2, 0.9, 0.99, 0.9999, 1.0] {
                    let p = s.at(v2(u, v)).at;
                    let starts = [None, Some(0.0), Some(0.5), Some(1.0)];
                    for start in starts.map(|x| x.map(|x| v2(x, 1.0))) {
                        let off = s.at(s.nearest(p, start)).at.distance_to(p);
                        assert!(off < 1e-6, "{lean} {is_mirrored} {u} {v} {start:?} {off}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_search_from_the_far_side_does_not_stop_on_its_way() {
    let side = [(4.9, 3.4), (4.5, 5.0), (4.9, 7.0), (5.2, 8.6)].map(|(x, z)| v3(x, 0.0, z));
    let knots = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let bulge = EdgeSpline::weighted(3, side.to_vec(), &knots, &[1.0, 0.96, 0.87, 1.0]).unwrap();
    let z = Axis {
        through: ORIGIN,
        direction: Direction::Z,
    };
    let wall = SurfaceSpline::turned(&EdgeCurve::Spline(bulge), z, &[], None).unwrap();
    let s = SplineSheet::new(&wall.spline, true, Tolerance::STANDARD);
    for i in 0..=40 {
        let p = s.at(v2(0.5, f64::from(i) / 40.0)).at;
        for j in 0..=40 {
            let start = v2(0.0, f64::from(j) / 40.0);
            let off = s.at(s.nearest(p, Some(start))).at.distance_to(p);
            assert!(off < 1e-9, "{i} {j} {off}");
        }
    }
}

#[test]
fn places_beside_the_poles_of_a_turned_egg_are_found() {
    let center = v3(7.1, -3.3, 1.7);
    let mut missed = Vec::new();
    for lean in 0..12 {
        let lean = 0.3 + f64::from(lean) / 12.0 * 2.0 * PI;
        // two directions square to each other
        let y = v3(cos(lean) * 0.8, sin(lean) * 0.8, 0.6);
        let x = v3(sin(lean), -cos(lean), 0.0);
        let z = x.cross(y);
        let egg = EdgeCurve::Ellipse {
            center,
            x: x * 3.0,
            y: y * 7.0,
        };
        let axis = Axis {
            through: center,
            direction: Direction::new(y).unwrap(),
        };
        // the second half starts at a knot, which rounding can miss by the last digits
        let whole = SurfaceSpline::turned(&egg, axis, &[center + x * 3.0], None).unwrap();
        for low in [0.5, 0.5f64.next_down().next_down()] {
            let half = whole.spline.clone().with_v_ends((low, 1.0));
            let s = SplineSheet::new(&half, true, Tolerance::STANDARD);
            // so close to a pole that every row of places beside it is farther away
            for (angle, end) in [(0.05, 1.0), (0.05, -1.0), (0.2, 1.0), (0.2, -1.0)] {
                for i in 0..12 {
                    let around = f64::from(i) / 12.0 * 2.0 * PI;
                    let out = x * cos(around) + z * sin(around);
                    let p = center + out * (3.0 * sin(angle)) + y * (7.0 * end * cos(angle));
                    let off = s.at(s.nearest(p, None)).at.distance_to(p);
                    if off > 1e-9 {
                        missed.push((lean, low, angle * end, i, off));
                    }
                }
            }
        }
    }
    assert!(missed.is_empty(), "{} {missed:?}", missed.len());
}

#[test]
fn a_ball_may_have_its_poles_at_the_ends_of_u() {
    let ball = EdgeCurve::Ellipse {
        center: ORIGIN,
        x: v3(3.0, 0.0, 0.0),
        y: v3(0.0, 0.0, 3.0),
    };
    let z = Axis {
        through: ORIGIN,
        direction: Direction::Z,
    };
    let spline = SurfaceSpline::turned(&ball, z, &[], None).unwrap().spline;
    let volume = |spline: SurfaceSpline, outward: bool| {
        let face = TrimmedFace {
            surface: TrimmedSurface::Spline { spline, outward },
            outlines: Vec::new(),
            is_open_side: false,
        };
        let body = TrimmedBody {
            faces: vec![face].into(),
            ..TrimmedBody::default()
        };
        body.to_solid(Tolerance::STANDARD).unwrap().volume()
    };
    let whole = 36.0 * PI;
    for v in [volume(spline.swapped(), true), volume(spline, false)] {
        assert!(v < whole && v > whole - 0.6, "{v}");
    }
}

#[test]
fn an_oval_that_lies_slanted_across_the_way_still_reaches_both_ends() {
    let slanted = EdgeCurve::Ellipse {
        center: v3(0.0, 0.0, 20.0),
        x: v3(3.0, 0.0, 2.0),
        y: v3(0.0, 4.0, 0.0),
    };
    let reach = [v3(0.0, 0.0, 1.0), v3(9.0, 0.0, 6.0)];
    let wall = SurfaceSpline::pulled(&slanted, Direction::Z, &reach).unwrap();
    let side = SplineSheet::new(&wall, true, Tolerance::STANDARD);
    for z in [1.0, 6.0] {
        let p = v3(0.0, 4.0, z);
        assert!(side.at(side.nearest(p, None)).at.distance_to(p) < 1e-9);
    }
}

#[test]
fn a_wave_that_is_pulled_down_stays_under_itself() {
    let controls = [(0.0, 0.0), (1.0, 2.0), (2.0, -2.0), (3.0, 0.0)];
    let knots = [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let controls = controls.map(|(x, y)| v3(x, y, 0.0)).to_vec();
    let wave = EdgeSpline::new(3, controls, &knots).unwrap();
    let reach = [v3(0.0, 0.0, 1.0), v3(9.0, 0.0, 6.0)];
    let down = Direction::Z.reversed();
    let wall = SurfaceSpline::pulled(&EdgeCurve::Spline(wave.clone()), down, &reach).unwrap();
    let (at, on) = (wall.at(0.3, 0.5).at, wave.at(0.3));
    assert!((v2(at.x, at.y) - v2(on.x, on.y)).len() < 1e-9);
    assert!((at.z - 3.5).abs() < 1e-9, "{at:?}");
}

#[test]
fn only_the_ratios_of_knots_and_weights_count() {
    let rows: [Vec<V3>; 2] = [
        vec![ORIGIN, v3(0.0, 1.0, 0.0)],
        vec![v3(1.0, 0.0, 0.0), v3(1.0, 1.0, 1.0)],
    ];
    let new = |u: &[f64], v: &[f64], by: f64| {
        let weights = [1.0, 1.0, 2.0, 1.0].map(|w| w * by);
        SurfaceSpline::weighted([1, 1], &rows, u, v, &weights).unwrap()
    };
    let huge = [-1e300, -1e300, 1e300, 1e300];
    let odd = new(&[0.0, 0.0, 1e-300, 1e-300], &huge, 1e-300);
    let at = odd.at(0.5, 0.5).at;
    assert!(at.distance_to(new(&EVEN, &EVEN, 1.0).at(0.5, 0.5).at) < 1e-12);
    // the third control counts for two of five
    assert!(at.distance_to(v3(0.6, 0.4, 0.2)) < 1e-12, "{at:?}");
}
