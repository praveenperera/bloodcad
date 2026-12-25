//! Chains of curves with the rounded numbers of a file

use std::f64::consts::{PI, TAU};

use feruscad_kernel::{
    Affine2, Chain, ChainPen, CurveKind, Drawing, FillRule, Loop, Path, RectanglePosition,
    ShapeErrorKind, V2, trig, v2,
};

const AS_IS: Affine2 = Affine2::shift(0.0, 0.0);

fn pen(at: V2) -> ChainPen {
    ChainPen::new(AS_IS, at).unwrap()
}

/// The loop of a chain that is closed
fn closed(p: ChainPen, is_closed: bool) -> Loop {
    match p.finish(is_closed).unwrap() {
        Some(Chain::Closed(l)) => l,
        other => panic!("{other:?} instead of a closed chain"),
    }
}

/// The curves of a chain that is not finished
fn kinds(p: &ChainPen) -> Vec<CurveKind> {
    let chain = p.clone().finish(false).unwrap().unwrap();
    chain.curves().iter().map(|c| c.kind()).collect()
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[test]
fn a_cubic_curve_stays_what_it_is() {
    let c = [v2(0.0, 0.0), v2(0.0, 40.0), v2(60.0, -30.0), v2(50.0, 20.0)];
    let mut p = pen(c[0]);
    p.cubic_to(c[1], c[2], c[3]).unwrap();
    assert_eq!(kinds(&p), [CurveKind::Bezier]);
    // Green's theorem on the cubic gives the area between it and the line back to the start
    p.line_to(c[0]).unwrap();
    let twice = 0.6 * c[0].cross(c[1])
        + 0.3 * c[0].cross(c[2])
        + 0.1 * c[0].cross(c[3])
        + 0.3 * c[1].cross(c[2])
        + 0.3 * c[1].cross(c[3])
        + 0.6 * c[2].cross(c[3]);
    let wanted = twice / 2.0 + c[3].cross(c[0]) / 2.0;
    assert_near(closed(p, true).area(), wanted, 1e-9);
}

#[test]
fn a_quadratic_curve_is_a_cubic_one() {
    let mut p = pen(v2(0.0, 0.0));
    p.quadratic_to(v2(6.0, 12.0), v2(12.0, 0.0)).unwrap();
    assert_eq!(kinds(&p), [CurveKind::Bezier]);
    // two thirds of the triangle of its points, clockwise
    assert_near(closed(p, true).area(), -48.0, 1e-9);
}

#[test]
fn drops_straight_and_tiny_curves() {
    let mut p = pen(v2(0.0, 0.0));
    p.cubic_to(v2(1.0, 0.0), v2(2.0, 0.0), v2(9.0, 0.0))
        .unwrap();
    assert_eq!(kinds(&p), [CurveKind::Line]);
    // too short to be an edge
    p.cubic_to(v2(9.00001, 0.0), v2(9.0, 0.00001), v2(9.00001, 0.00001))
        .unwrap();
    assert_eq!(p.curve_count(), 1);
    // a drop that comes back to its start is closed. Its area is 0.3 a x b
    let mut drop = pen(v2(0.0, 0.0));
    drop.cubic_to(v2(10.0, 0.0), v2(0.0, 10.0), v2(0.0, 0.0))
        .unwrap();
    assert_near(closed(drop, false).area(), 15.0, 1e-9);
}

#[test]
fn a_squeezed_circle_is_an_ellipse_and_a_full_turn_is_closed() {
    let squeezed = Affine2 {
        x: v2(2.0, 0.0),
        y: v2(0.0, -1.0),
        origin: v2(5.0, 5.0),
    };
    let mut p = ChainPen::new(squeezed, v2(3.0, 0.0)).unwrap();
    let axes = [v2(3.0, 0.0), v2(0.0, 3.0)];
    p.arc_to(v2(3.0, 0.0), v2(0.0, 0.0), axes, 0.0, TAU)
        .unwrap();
    let l = closed(p, false);
    assert_near(l.area(), -18.0 * PI, 1e-9);
    assert_eq!(l.curves().len(), 2);
}

#[test]
fn places_and_arcs_without_meaning_are_refused() {
    let flat = |x: V2, y: V2| {
        let place = Affine2 {
            x,
            y,
            origin: v2(0.0, 0.0),
        };
        ChainPen::new(place, v2(0.0, 0.0)).unwrap_err().kind
    };
    for (x, y) in [
        (v2(1.0, 0.0), v2(2.0, 0.0)),
        (v2(0.0, 0.0), v2(0.0, 1.0)),
        (v2(f64::NAN, 0.0), v2(0.0, 1.0)),
    ] {
        assert_eq!(flat(x, y), ShapeErrorKind::Singular);
    }
    let arc = |start: f64, sweep: f64, size: f64| {
        let axes = [v2(size, 0.0), v2(0.0, size)];
        let end = v2(0.0, size);
        let mut p = pen(v2(1.0, 0.0));
        p.arc_to(end, v2(0.0, 0.0), axes, start, sweep)
    };
    assert_eq!(arc(0.0, 1.0, 1.0), Ok(()));
    for (start, sweep, size) in [
        (0.0, 7.0, 1.0),
        (0.0, f64::NAN, 1.0),
        (0.0, f64::INFINITY, 1.0),
        (f64::NAN, 1.0, 1.0),
        (0.0, 3.0, 1e300),
        (0.0, 3.0, f64::NAN),
    ] {
        let kind = arc(start, sweep, size).unwrap_err().kind;
        assert_eq!(kind, ShapeErrorKind::OutOfReach, "{start} {sweep} {size}");
    }
}

#[test]
fn ends_that_nearly_meet_close_the_chain() {
    let through = |last: Option<V2>| {
        let mut p = pen(v2(0.0, 0.0));
        for to in [v2(4.0, 0.0), v2(4.0, 3.0)].into_iter().chain(last) {
            p.line_to(to).unwrap();
        }
        p
    };
    let l = closed(through(Some(v2(0.00001, 0.0))), false);
    assert_near(l.area(), 6.0, 1e-4);
    // the end moved onto the start
    assert_eq!(l.curves()[2].to_point(), v2(0.0, 0.0));
    let open = through(None).finish(false).unwrap();
    assert!(matches!(open, Some(Chain::Open(_))));
    assert_near(closed(through(None), true).area(), 6.0, 1e-12);
    assert_eq!(pen(v2(1.0, 1.0)).finish(true).unwrap(), None);
}

#[test]
fn a_side_around_a_center_far_away_becomes_lines_close_to_it() {
    // the arc rises from its chord of 1000 mm by 0.025 mm
    let r: f64 = 5e6;
    let deep = r - (r * r - 500.0 * 500.0).sqrt();
    let half = trig::asin(500.0 / r);
    let mut p = pen(v2(-500.0, 0.0));
    let axes = [v2(0.0, r), v2(r, 0.0)];
    p.arc_to(v2(500.0, 0.0), v2(0.0, deep - r), axes, -half, 2.0 * half)
        .unwrap();
    let Some(Chain::Open(path)) = p.finish(false).unwrap() else {
        panic!("the ends are apart");
    };
    let ends: Vec<V2> = path.curves().iter().map(|c| c.to_point()).collect();
    let high = ends.iter().map(|p| p.y).fold(0.0, f64::max);
    assert_eq!(ends.last().unwrap().x, 500.0);
    assert!(ends.len() < 10 && high > deep - 0.001 && high < deep + 1e-6);
}

#[test]
fn paths_join_in_either_direction() {
    let line = |a: V2, b: V2| {
        let mut p = Path::start(a).unwrap();
        p.line_to(b).unwrap();
        p
    };
    // a triangle whose second side is written backward, and whose ends are a bit apart
    let sides = [
        line(v2(0.0, 0.0), v2(4.0, 0.0)),
        line(v2(4.0, 3.0), v2(4.0001, 0.0)),
        line(v2(4.0, 3.0001), v2(0.0001, 0.0)),
    ];
    let order = || sides.iter().zip([false, true, false]);
    let Chain::Closed(ring) = Chain::of_paths(order(), true).unwrap() else {
        panic!("a ring was asked for");
    };
    let starts: Vec<V2> = ring.curves().iter().map(|c| c.from_point()).collect();
    assert_eq!(starts, [v2(0.0, 0.0), v2(4.0, 0.0), v2(4.0, 3.0)]);
    let Chain::Open(row) = Chain::of_paths(order().take(2), false).unwrap() else {
        panic!("no ring was asked for");
    };
    assert_eq!(row.curves()[1].from_point(), v2(4.0, 0.0));
    let none = Chain::of_paths([], true).unwrap_err().kind;
    assert_eq!(none, ShapeErrorKind::Nothing);
}

fn ring(radius: f64, x: f64) -> Loop {
    let l = Loop::circle(radius).unwrap();
    l.moved(Affine2::shift(x, 0.0)).unwrap()
}

fn areas(loops: &[Loop], rule: FillRule) -> Result<Vec<f64>, ShapeErrorKind> {
    let d = Drawing::from_loops(loops, rule).map_err(|e| e.kind)?;
    Ok(d.profiles().iter().map(|p| p.area()).collect())
}

#[track_caller]
fn assert_areas(loops: &[Loop], rule: FillRule, wanted: &[f64]) {
    let found = areas(loops, rule).unwrap();
    assert_eq!(found.len(), wanted.len());
    for (&f, &w) in found.iter().zip(wanted) {
        assert_near(f, w, 1e-9);
    }
}

#[test]
fn nested_outlines_take_turns_between_material_and_hole() {
    let square = Loop::rectangle(40.0, 40.0, RectanglePosition::default()).unwrap();
    // in any order: an island in the hole of a plate, and a part next to it
    let all = [ring(3.0, 0.0), ring(10.0, 0.0), ring(5.0, 40.0), square];
    let wanted = [9.0 * PI, 25.0 * PI, 1600.0 - 100.0 * PI];
    assert_areas(&all, FillRule::EvenOdd, &wanted);
}

#[test]
fn under_the_nonzero_rule_only_a_loop_that_runs_backward_cuts() {
    let (out, inside) = (ring(10.0, 0.0), ring(4.0, 0.0));
    // a mirror turns the way around
    let back = inside.moved(Affine2::scale(1.0, -1.0)).unwrap();
    assert_areas(&[out.clone(), inside], FillRule::NonZero, &[100.0 * PI]);
    assert_areas(&[out, back], FillRule::NonZero, &[84.0 * PI]);
}

#[test]
fn outlines_that_cross_touch_or_repeat_are_refused() {
    for x in [6.0, 0.0, 10.0] {
        let both = [ring(5.0, 0.0), ring(5.0, x)];
        let found = areas(&both, FillRule::EvenOdd);
        assert_eq!(found, Err(ShapeErrorKind::Touching), "{x}");
    }
    let none = areas(&[], FillRule::EvenOdd);
    assert_eq!(none, Err(ShapeErrorKind::Nothing));
}

#[test]
fn a_tall_stack_of_wide_outlines_is_sorted_quickly() {
    let bar = |width: f64, x: f64, y: f64| {
        let l = Loop::rectangle(width, 1.0, RectanglePosition::default()).unwrap();
        l.moved(Affine2::shift(x, y)).unwrap()
    };
    let mut loops: Vec<Loop> = (0..8000)
        .map(|i| bar(1000.0, 0.0, 2.0 * f64::from(i)))
        .collect();
    assert_eq!(areas(&loops, FillRule::EvenOdd).unwrap().len(), 8000);
    loops.push(bar(1.0, 500.0, 8000.0));
    let meets = areas(&loops, FillRule::EvenOdd);
    assert_eq!(meets, Err(ShapeErrorKind::Touching));
}
