//! Shapes given by distances

use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine, Axis, Direction, FieldError, FieldErrorKind, Graded, Implicit, ORIGIN, PathEnds, Plane,
    PlaneName, Ramp, V3, trig, v3,
};

use super::{assert_near, assert_sound, assert_too_thin, cells, kind_of, miss};

const UP: Axis = Axis {
    through: ORIGIN,
    direction: Direction::Z,
};

fn ball(radius: f64) -> Implicit {
    Implicit::sphere(radius).unwrap()
}

fn block(x: f64, y: f64, z: f64) -> Implicit {
    Implicit::block(v3(x, y, z)).unwrap()
}

fn shifted(shape: &Implicit, x: f64, y: f64, z: f64) -> Implicit {
    shape.moved(Affine::shift(v3(x, y, z))).unwrap()
}

fn ramp(from: f64, to: f64, first: f64, last: f64) -> Ramp {
    Ramp {
        from,
        to,
        first,
        last,
    }
}

#[test]
fn distances_of_the_basic_shapes_are_exact() {
    let near = |shape: Result<Implicit, FieldError>, at: V3, distance: f64| {
        assert_near(shape.unwrap().at(at), distance, 1e-12);
    };
    near(Implicit::sphere(5.0), v3(3.0, 4.0, 12.0), 8.0);
    near(Implicit::block(v3(4.0, 6.0, 8.0)), v3(5.0, 7.0, 4.0), 5.0);
    near(Implicit::block(v3(4.0, 6.0, 8.0)), v3(1.5, 0.0, 0.0), -0.5);
    let soft = Implicit::rounded_block(v3(4.0, 6.0, 8.0), 1.0);
    near(soft.clone(), v3(2.0, 0.0, 0.0), 0.0);
    near(soft, v3(4.0, 5.0, 0.0), 18f64.sqrt() - 1.0);
    near(Implicit::cylinder(3.0, 10.0), v3(6.0, 0.0, 9.0), 5.0);
    near(Implicit::cylinder(3.0, 10.0), ORIGIN, -3.0);
    // the base lies at -4 and the tip at 4. The side falls 3 over 8
    near(Implicit::cone(3.0, 8.0), v3(0.0, 0.0, 6.0), 2.0);
    near(Implicit::cone(3.0, 8.0), v3(0.0, 0.0, -5.5), 1.5);
    near(Implicit::cone(3.0, 8.0), ORIGIN, -12.0 / 73f64.sqrt());
    let bar = Implicit::capsule(v3(-2.0, 0.0, 0.0), v3(2.0, 0.0, 0.0), 1.0);
    near(bar, v3(5.0, 4.0, 0.0), 4.0);
    near(Implicit::torus(5.0, 1.0), v3(0.0, 8.0, 4.0), 4.0);
    let plane = Plane::named(PlaneName::Xy, 2.0).unwrap();
    near(Ok(Implicit::half_space(plane)), v3(9.0, 9.0, 5.0), 3.0);
}

#[test]
fn shapes_combine_blend_and_move() {
    let a = ball(5.0);
    let b = shifted(&a, 8.0, 0.0, 0.0);
    let middle = v3(4.0, 0.0, 0.0);
    let near = |shape: &Implicit, at: V3, value: f64| assert_near(shape.at(at), value, 1e-12);
    near(&a.union(&b), middle, -1.0);
    near(&a.intersect(&b), ORIGIN, 3.0);
    near(&a.cut(&b), middle, 1.0);
    // where both distances are equal, a blend adds a quarter of its width
    near(&a.smooth_union(&b, 2.0).unwrap(), middle, -1.5);
    near(&a.smooth_intersect(&b, 2.0).unwrap(), middle, -0.5);
    // the ball lies 4 mm in front of the tool here, which is out of reach for the blend
    let less = a.smooth_cut(&b, 2.0).unwrap();
    near(&less, v3(0.0, 0.0, 5.5), 0.5);
    // 2 mm inside the ball and on the tool, and 4 mm inside the ball and away from the tool
    near(&less, v3(3.0, 0.0, 0.0), 0.0);
    near(&less, v3(-1.0, 0.0, 0.0), -3.5);
    let wider = Graded::along(UP, ramp(0.0, 10.0, 2.0, 4.0)).unwrap();
    near(&a.smooth_union_by(&b, &wider).unwrap(), middle, -1.5);
    near(&a.offset(2.0).unwrap(), ORIGIN, -7.0);
    near(&a.onion(0.5).unwrap(), v3(5.2, 0.0, 0.0), -0.3);
    // a map that turns and scales keeps distances true
    let map = Affine::scale(3.0, 3.0, 3.0, ORIGIN).then(Affine::turn_z(90.0));
    let big = block(2.0, 4.0, 6.0).moved(map).unwrap();
    assert_near(big.at(v3(8.0, 0.0, 0.0)), 2.0, 1e-9);
    assert_near(big.at(v3(0.0, 5.0, 0.0)), 2.0, 1e-9);
}

#[test]
fn graded_values_follow_their_ramps() {
    let climb = ramp(10.0, 20.0, 1.0, 3.0);
    let along = Graded::along(UP, climb).unwrap();
    assert_near(along.at(v3(7.0, 0.0, 15.0)), 2.0, 1e-12);
    assert_near(along.at(v3(0.0, 0.0, 99.0)), 3.0, 1e-12);
    let around = Graded::around(UP, climb).unwrap();
    assert_near(around.at(v3(9.0, 12.0, -4.0)), 2.0, 1e-12);
    let far = Graded::distance(&ball(5.0), 0.5, 1.0).unwrap();
    assert_near(far.at(v3(9.0, 0.0, 0.0)), 3.0, 1e-12);
    assert_eq!(along.clamped(1.5, 2.5).unwrap().limits(), (1.5, 2.5));
    assert_eq!(kind_of(along.clamped(3.0, 2.0)), FieldErrorKind::BadRange);
    assert_eq!(
        kind_of(along.clamped(f64::NAN, 2.0)),
        FieldErrorKind::BadSize
    );
    assert_eq!(kind_of(Graded::constant(f64::NAN)), FieldErrorKind::BadSize);
    assert_eq!(
        kind_of(Graded::distance(&ball(5.0), f64::INFINITY, 0.0)),
        FieldErrorKind::BadSize
    );
    let level = ramp(5.0, 5.0, 1.0, 2.0);
    assert_eq!(kind_of(Graded::along(UP, level)), FieldErrorKind::BadRange);
    assert_eq!(kind_of(Graded::around(UP, level)), FieldErrorKind::BadRange);
}

#[test]
fn implicit_shapes_refuse_sizes_that_make_no_shape() {
    for x in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        for refused in [
            Implicit::sphere(x),
            Implicit::block(v3(1.0, x, 1.0)),
            Implicit::cylinder(1.0, x),
            Implicit::cone(x, 1.0),
            Implicit::torus(5.0, x),
            Implicit::capsule(ORIGIN, v3(1.0, 0.0, 0.0), x),
        ] {
            assert_eq!(kind_of(refused), FieldErrorKind::BadSize);
        }
    }
    let too_round = Implicit::rounded_block(v3(4.0, 4.0, 4.0), 3.0);
    assert_eq!(kind_of(too_round), FieldErrorKind::BadSize);
    assert_eq!(kind_of(Implicit::torus(5.0, 5.0)), FieldErrorKind::BadSize);
    let ball = ball(5.0);
    assert_eq!(
        kind_of(ball.moved(Affine::scale(1.0, 2.0, 1.0, ORIGIN))),
        FieldErrorKind::Stretched
    );
    assert_eq!(
        kind_of(ball.moved(Affine::scale(0.0, 0.0, 0.0, ORIGIN))),
        FieldErrorKind::BadSize
    );
    for refused in [
        ball.smooth_union(&ball, -1.0),
        ball.smooth_intersect(&ball, f64::NAN),
        ball.smooth_cut(&ball, -1.0),
        ball.offset(f64::NAN),
    ] {
        assert_eq!(kind_of(refused), FieldErrorKind::BadSize);
    }
    assert_eq!(kind_of(ball.onion(0.0)), FieldErrorKind::BadRange);
    let below = Graded::along(UP, ramp(0.0, 1.0, -1.0, 1.0)).unwrap();
    assert_eq!(kind_of(ball.onion_by(&below)), FieldErrorKind::BadRange);
    assert_eq!(
        kind_of(ball.smooth_union_by(&ball, &below)),
        FieldErrorKind::BadRange
    );
    let half = Implicit::half_space(Plane::named(PlaneName::Xy, 0.0).unwrap());
    assert_eq!(
        kind_of(half.to_solid(Default::default())),
        FieldErrorKind::Unbounded
    );
    let gone = ball.offset(-6.0).unwrap();
    assert_eq!(
        kind_of(gone.to_solid(Default::default())),
        FieldErrorKind::Nothing
    );
}

#[test]
fn a_blend_keeps_both_shapes_and_fills_the_corner_between_them() {
    let a = block(20.0, 20.0, 4.0);
    let b = Implicit::cylinder(3.0, 20.0).unwrap();
    let fine = cells(0.25);
    let sharp = a.union(&b).to_solid(fine).unwrap();
    let soft = a.smooth_union(&b, 3.0).unwrap().to_solid(fine).unwrap();
    assert_sound(&sharp);
    assert_sound(&soft);
    assert!(miss(&sharp, 1600.0 + 9.0 * PI * 16.0) < 0.005);
    // the fillet has an area of 3^2 / 6 and goes around the cylinder twice
    assert_near(soft.volume() - sharp.volume(), 67.9, 2.0);
    // a wall on both sides of a ball, then one that gets thicker upward
    let ball = ball(8.0);
    let shell = ball.onion(0.5).unwrap().to_solid(fine).unwrap();
    let wall = 4.0 / 3.0 * PI * (8.5 * 8.5 * 8.5 - 7.5 * 7.5 * 7.5);
    assert!(miss(&shell, wall) < 5e-3);
    let thicker = Graded::along(UP, ramp(-8.0, 8.0, 0.5, 1.5)).unwrap();
    let uneven = ball.onion_by(&thicker).unwrap().to_solid(fine).unwrap();
    assert_sound(&uneven);
    assert!((1.5..2.2).contains(&(uneven.volume() / shell.volume())));
}

/// Places on a circle of 10 mm, this far along half of it
fn on_circle(share: f64) -> V3 {
    let (s, c) = trig::sin_cos(share * PI);
    v3(10.0 * c, 10.0 * s, 0.0)
}

#[test]
fn a_sweep_follows_its_path() {
    let round = ball(2.0);
    let swept = |path: &[V3], ends| {
        let tube = Implicit::sweep(path, &round, ends).unwrap();
        let s = tube.to_solid(cells(0.25)).unwrap();
        assert_sound(&s);
        s
    };
    let straight = swept(&[ORIGIN, v3(0.0, 0.0, 20.0)], PathEnds::Open);
    assert!(miss(&straight, 80.0 * PI) < 0.01);
    assert_near(straight.bounds().size().z, 20.0, 0.05);
    let bend: Vec<V3> = (0..33).map(|k| on_circle(f64::from(k) / 32.0)).collect();
    assert!(miss(&swept(&bend, PathEnds::Open), 40.0 * PI * PI) < 0.01);
    let ring: Vec<V3> = (0..64).map(|k| on_circle(f64::from(k) / 32.0)).collect();
    assert!(miss(&swept(&ring, PathEnds::Closed), 80.0 * PI * PI) < 0.01);
    // the first point again at the end makes no difference
    let again = [ring.as_slice(), &[ring[0]]].concat();
    let whole = swept(&ring, PathEnds::Closed);
    assert_eq!(whole.points(), swept(&again, PathEnds::Closed).points());
    for (path, ends) in [
        (vec![ORIGIN], PathEnds::Open),
        (vec![ORIGIN, ORIGIN], PathEnds::Open),
        (vec![ORIGIN, v3(f64::NAN, 0.0, 0.0)], PathEnds::Open),
        (vec![ORIGIN, v3(1.0, 0.0, 0.0)], PathEnds::Closed),
        (
            (0..10_001).map(|k| v3(f64::from(k), 0.0, 0.0)).collect(),
            PathEnds::Open,
        ),
    ] {
        assert_eq!(
            kind_of(Implicit::sweep(&path, &round, ends)),
            FieldErrorKind::BadSpine
        );
    }
}

#[test]
fn a_sweep_keeps_its_size_up_to_and_around_a_corner() {
    let round = ball(2.0);
    // two straight parts of 20 mm with bends of 60, 90, 120, 150 and 180 degrees
    for bend in [60.0, 90.0, 120.0, 150.0, 180.0] {
        let (s, c) = trig::sin_cos(bend * PI / 180.0);
        let path = [v3(-20.0, 0.0, 0.0), ORIGIN, v3(20.0 * c, 20.0 * s, 0.0)];
        let tube = Implicit::sweep(&path, &round, PathEnds::Open).unwrap();
        // 2.5 mm from the path everywhere on the outer side, and above it
        for x in [-10.0, -1.0, -0.01] {
            assert_near(tube.at(v3(x, -2.5, 0.0)), 0.5, 1e-9);
            assert_near(tube.at(v3(x, 0.0, 2.5)), 0.5, 1e-9);
        }
        for turn in [0.0, 0.3, 0.7, 1.0] {
            let (u, v) = trig::sin_cos(turn * bend * PI / 180.0);
            assert_near(tube.at(v3(2.5 * u, -2.5 * v, 0.0)), 0.5, 1e-9);
        }
    }
    // a flat bar stands on its narrow side, whichever way the path turns
    let path = [
        v3(-20.0, 0.0, 0.0),
        ORIGIN,
        v3(0.0, 20.0, 0.0),
        v3(20.0, 20.0, 0.0),
    ];
    let bar = Implicit::sweep(&path, &block(1.0, 6.0, 2.0), PathEnds::Open).unwrap();
    let is_tall = bar.at(v3(-10.0, 0.0, 2.0)) < 0.0;
    for p in [v3(-10.0, 0.0, 0.0), v3(0.0, 10.0, 0.0), v3(10.0, 20.0, 0.0)] {
        assert_eq!(bar.at(p + v3(0.0, 0.0, 2.0)) < 0.0, is_tall);
        assert_eq!(bar.at(p + v3(0.0, 0.0, 0.7)) < 0.0, is_tall);
        assert!(bar.at(p) < 0.0);
    }
    for bend in [90.0, 150.0] {
        let (s, c) = trig::sin_cos(bend * PI / 180.0);
        let path = [v3(-10.0, 0.0, 0.0), ORIGIN, v3(10.0 * c, 10.0 * s, 0.0)];
        let tube = Implicit::sweep(&path, &round, PathEnds::Open).unwrap();
        let tube = tube.to_solid(cells(0.25)).unwrap();
        assert_sound(&tube);
        assert_near(tube.bounds().low.y, -2.0, 0.02);
    }
}

#[test]
fn grown_shapes_stay_inside_of_their_grid() {
    let slab = block(20.0, 2.0, 20.0);
    let column = slab.intersect(&slab.moved(Affine::turn_z(90.0)).unwrap());
    for by in [2.0, 5.0] {
        let grown = |turn: f64| {
            let turned = column.moved(Affine::turn_z(turn)).unwrap();
            turned.offset(by).unwrap().to_solid(cells(0.5)).unwrap()
        };
        let straight = grown(0.0);
        for turn in [30.0, 45.0] {
            let s = grown(turn);
            assert_sound(&s);
            assert!(miss(&s, straight.volume()) < 0.02);
        }
    }
}

#[test]
fn offsets_of_a_shape_know_the_walls_and_gaps_that_are_left() {
    let cell = cells(0.5);
    let bars = |radius| Implicit::struts(5.0, &Graded::constant(radius).unwrap()).unwrap();
    // both leave gaps of 0.2 mm between the bars
    for bars in [bars(2.4), bars(1.2).offset(1.2).unwrap()] {
        let filled = block(18.0, 18.0, 18.0).intersect(&bars);
        assert_too_thin(filled.to_solid(cell), 0.5);
    }
    let plate = block(20.0, 20.0, 3.2);
    let grown = |shape: &Implicit, by| shape.offset(by).unwrap().to_solid(cell);
    assert_too_thin(grown(&plate, -1.5), 0.5);
    assert!(miss(&grown(&plate, -1.0).unwrap(), 18.0 * 18.0 * 1.2) < 0.05);
    assert_eq!(kind_of(grown(&plate, -1.7)), FieldErrorKind::Nothing);
    // a slot of 3 mm that closes is no gap anymore
    let slot = block(20.0, 12.0, 12.0).cut(&block(3.0, 20.0, 20.0));
    assert_sound(&grown(&slot, 2.0).unwrap());
    assert_too_thin(grown(&slot, 1.4), 0.5);
}
