//! Drilled holes against their volumes, and holes that cannot be drilled

use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine, Direction, DrillHead, DrillOptions, FeatureError, FeatureErrorKind, ORIGIN,
    ReliefOptions, RoundOptions, ShapeErrorKind, Solid, Tolerance, V3, cylinder, relief, v3,
};

use crate::support::{around, assert_near, rod, shifted, stood};

fn down() -> Direction {
    Direction::Z.reversed()
}

fn why(made: Result<Solid, FeatureError>) -> FeatureErrorKind {
    made.expect_err("a refusal").kind
}

/// A block of 20 x 20 whose top rises from 5 to 15 along x
fn ramp() -> Solid {
    let options = ReliefOptions {
        width: Some(20.0),
        depth: Some(20.0),
        base: 5.0,
        ..ReliefOptions::default()
    };
    relief(&[vec![5.0, 15.0], vec![5.0, 15.0]], options).unwrap()
}

fn sink(radius: f64, degrees: f64) -> DrillHead {
    DrillHead::Countersink { radius, degrees }
}

fn bore(radius: f64, depth: f64) -> DrillHead {
    DrillHead::Counterbore { radius, depth }
}

#[test]
fn holes_have_plain_stepped_and_cone_mouths() {
    let plate = around(20.0, 20.0, 6.0, ORIGIN);
    let tolerance = Tolerance::new(0.0005, 2.0).unwrap();
    let top = v3(0.0, 0.0, 3.0);
    let gone = |options: DrillOptions, euler: i64| {
        let made = plate
            .drill(&DrillOptions {
                tolerance,
                ..options
            })
            .unwrap();
        assert_eq!(made.euler(), euler);
        plate.volume() - made.volume()
    };
    let through = |at, radius| DrillOptions::through(at, down(), radius);
    // the axis of a plain hole may start anywhere, and run either way
    for axis in [Direction::Z, down()] {
        let far = DrillOptions::through(v3(3.0, 2.0, 50.0), axis, 2.0);
        assert_near(gone(far, 0), 24.0 * PI, 0.05);
    }
    let blind = DrillOptions {
        depth: Some(4.0),
        ..through(top, 2.0)
    };
    assert_near(gone(blind, 2), 16.0 * PI, 0.05);
    let stepped = DrillOptions {
        head: bore(3.0, 2.0),
        ..through(top, 1.5)
    };
    assert_near(gone(stepped, 0), PI * (9.0 * 2.0 + 2.25 * 4.0), 0.05);
    let sunk = DrillOptions {
        head: sink(3.0, 90.0),
        ..through(top, 1.5)
    };
    let cone = 1.5 / 3.0 * (9.0 + 2.25 + 4.5);
    assert_near(gone(sunk, 0), PI * (cone + 2.25 * 4.5), 0.05);
}

#[test]
fn sizes_and_angles_that_make_no_hole_are_refused() {
    let plate = around(20.0, 20.0, 6.0, ORIGIN);
    let hole = DrillOptions::through(v3(0.0, 0.0, 3.0), down(), 2.0);
    let refused = |options: DrillOptions| why(plate.drill(&options));
    for radius in [0.0, -1.0, f64::NAN, 2e6] {
        let options = DrillOptions { radius, ..hole };
        assert_eq!(refused(options), FeatureErrorKind::BadSize);
        let depth = Some(radius);
        assert_eq!(
            refused(DrillOptions { depth, ..hole }),
            FeatureErrorKind::BadSize
        );
        for head in [bore(radius, 1.0), bore(4.0, radius), sink(radius, 90.0)] {
            assert_eq!(
                refused(DrillOptions { head, ..hole }),
                FeatureErrorKind::BadSize
            );
        }
    }
    // a head that is narrower than the hole, or wider by less than its facets are off
    for head in [bore(1.0, 1.0), bore(2.005, 2.0), sink(2.005, 90.0)] {
        assert_eq!(
            refused(DrillOptions { head, ..hole }),
            FeatureErrorKind::BadSize
        );
    }
    for degrees in [9.0, 171.0, f64::NAN] {
        let head = sink(4.0, degrees);
        assert_eq!(
            refused(DrillOptions { head, ..hole }),
            FeatureErrorKind::BadAngle
        );
    }
    let far = DrillOptions::through(v3(f64::NAN, 0.0, 0.0), down(), 2.0);
    let out = FeatureErrorKind::Shape(ShapeErrorKind::OutOfReach);
    assert_eq!(refused(far), out);
}

#[test]
fn a_drill_that_misses_or_runs_the_wrong_way_is_refused_with_its_place() {
    let plate = around(20.0, 20.0, 6.0, ORIGIN);
    let beside = DrillOptions::through(v3(30.0, 0.0, 0.0), Direction::Z, 2.0);
    assert_eq!(why(plate.drill(&beside)), FeatureErrorKind::Missed);
    let top = v3(0.0, 0.0, 3.0);
    let out = DrillOptions {
        depth: Some(4.0),
        ..DrillOptions::through(top, Direction::Z, 2.0)
    };
    let e = plate.drill(&out).unwrap_err();
    assert_eq!((e.kind, e.place), (FeatureErrorKind::Backwards, Some(top)));
}

/// Drills three kinds of holes into the middle of the ramp, after turning it
fn check_slope(way: Affine) {
    let tolerance = Tolerance::new(0.002, 5.0).unwrap();
    let at = v3(10.0, 10.0, 10.0);
    let part = ramp().moved(way).unwrap();
    let [_, _, z, _] = way.columns();
    let hole = |radius| DrillOptions {
        tolerance,
        ..DrillOptions::through(way.point(at), Direction::new(z * -1.0).unwrap(), radius)
    };
    // what stands above the mouth uphill is what is missing below it downhill
    let blind = part
        .drill(&DrillOptions {
            depth: Some(4.0),
            ..hole(2.0)
        })
        .unwrap();
    assert_near(part.volume() - blind.volume(), 16.0 * PI, 0.1);
    assert_eq!((blind.euler(), blind.shell_count()), (2, 1));
    let head = bore(4.0, 3.0);
    let stepped = part.drill(&DrillOptions { head, ..hole(1.5) }).unwrap();
    let gone = PI * (16.0 * 3.0 + 2.25 * 7.0);
    assert_near(part.volume() - stepped.volume(), gone, 0.2);
    assert_eq!(stepped.euler(), 0);
    let head = sink(3.0, 60.0);
    let sunk = part.drill(&DrillOptions { head, ..hole(1.0) }).unwrap();
    assert_eq!((sunk.euler(), sunk.shell_count()), (0, 1));
    let above = rod(2.9, 9.0, at + v3(0.0, 0.0, 4.51), Direction::Z);
    let above = above.moved(way).unwrap();
    for s in [sunk, stepped] {
        let left = s.intersect(&above).unwrap_err();
        assert_eq!(left.kind, ShapeErrorKind::Nothing);
    }
}

#[test]
fn holes_on_a_slope_are_open_to_the_top() {
    check_slope(Affine::turn_z(0.0));
    check_slope(Affine::turn_x(33.0).then(Affine::turn_z(17.0)));
}

#[test]
fn a_drill_that_leaves_the_part_at_the_mouth_is_refused() {
    let shelf = stood(20.0, 20.0, 5.0).union(&stood(4.0, 20.0, 15.0));
    // on a flat top, on a slope, and beside a wall that the head cuts into
    let parts = [
        (stood(20.0, 20.0, 5.0), v3(10.0, 10.0, 5.0)),
        (ramp(), v3(10.0, 10.0, 10.0)),
        (shelf.unwrap(), v3(5.5, 10.0, 5.0)),
    ];
    let kinds = [
        (sink(3.0, 90.0), None),
        (bore(3.0, 1.0), None),
        (DrillHead::Plain, Some(2.0)),
    ];
    for (part, at) in &parts {
        for (head, depth) in kinds {
            let hole = |at: V3, axis| {
                part.drill(&DrillOptions {
                    depth,
                    head,
                    ..DrillOptions::through(at, axis, 1.0)
                })
            };
            assert_eq!(why(hole(*at, Direction::Z)), FeatureErrorKind::Backwards);
            // a mouth below the surface is wrong in both directions
            for axis in [Direction::Z, down()] {
                let below = *at - v3(0.0, 0.0, 0.5);
                assert_eq!(why(hole(below, axis)), FeatureErrorKind::Buried);
            }
            let gone = part.volume() - hole(*at, down()).unwrap().volume();
            assert!(gone > 6.0 && gone < 110.0, "{gone}");
        }
    }
}

#[test]
fn a_mouth_in_a_round_wall_or_at_an_edge_is_found() {
    // the wall of the bore of a pipe, where facets reach past the true circle
    let middle = v3(0.0, 0.0, 10.0);
    let pipe = rod(10.0, 20.0, middle, Direction::Z)
        .cut(&rod(6.0, 22.0, middle, Direction::Z))
        .unwrap();
    let hole = |x: f64, depth| DrillOptions {
        depth,
        head: bore(2.0, 1.0),
        ..DrillOptions::through(v3(x, 0.0, 10.0), Direction::X, 1.0)
    };
    assert_eq!(pipe.drill(&hole(6.0, Some(6.0))).unwrap().euler(), -2);
    let outward = why(pipe.drill(&hole(10.0, None)));
    assert_eq!(outward, FeatureErrorKind::Backwards);
    // at the foot of a wall, and at the edge of the top
    let corner = stood(20.0, 20.0, 15.0)
        .cut(&shifted(&stood(20.0, 22.0, 12.0), 4.0, -1.0, 5.0))
        .unwrap();
    for at in [v3(4.0, 10.0, 5.0), v3(20.0, 10.0, 5.0)] {
        let hole = |axis| DrillOptions {
            depth: Some(2.0),
            ..DrillOptions::through(at, axis, 1.0)
        };
        let made = corner.drill(&hole(down())).unwrap();
        assert!(made.volume() < corner.volume() - 2.0);
        let back = why(corner.drill(&hole(Direction::Z)));
        assert_eq!(back, FeatureErrorKind::Backwards);
    }
}

#[test]
fn an_axis_along_the_top_or_a_head_in_the_air_enters_nothing() {
    let slab = stood(20.0, 20.0, 5.0);
    let top = v3(10.0, 10.0, 5.0);
    // also when it leans by less than anyone can see
    for lean in [0.0, 1e-6, -1e-6] {
        let axis = Direction::new(v3(1.0, 0.0, lean)).unwrap();
        let hole = DrillOptions {
            depth: Some(2.0),
            ..DrillOptions::through(top, axis, 1.0)
        };
        assert_eq!(why(slab.drill(&hole)), FeatureErrorKind::Buried);
    }
    let over = DrillOptions {
        head: bore(2.0, 1.0),
        ..DrillOptions::through(top + v3(0.0, 0.0, 0.5), Direction::Z, 1.0)
    };
    assert_eq!(why(slab.drill(&over)), FeatureErrorKind::Missed);
    // a plain hole through the whole part has no mouth
    let plain = DrillOptions::through(top, Direction::Z, 1.0);
    assert_eq!(slab.drill(&plain).unwrap().euler(), 0);
}

#[test]
fn an_arm_above_the_mouth_of_a_hole_stays_whole() {
    let gap = |high: f64| {
        let room = shifted(&stood(26.0, 10.0, high), 4.0, 0.0, 5.0);
        stood(30.0, 10.0, 20.0).cut(&room).unwrap()
    };
    let gone = |part: &Solid, tolerance| {
        let hole = DrillOptions {
            depth: Some(3.0),
            tolerance,
            ..DrillOptions::through(v3(20.0, 5.0, 5.0), down(), 2.0)
        };
        part.volume() - part.drill(&hole).unwrap().volume()
    };
    let bracket = gone(&gap(10.0), Tolerance::new(0.001, 5.0).unwrap());
    assert_near(bracket, 12.0 * PI, 0.05);
    // an arm closer than the tolerance does not close the mouth either
    let slit = gone(&gap(0.2), Tolerance::new(0.2, 8.0).unwrap());
    assert!(slit > 11.0 * PI && slit < 12.0 * PI, "{slit}");
}

/// A plate with a grid of countersunk holes, 8 mm apart, made one by one
fn drilled_plate(columns: u32, rows: u32) -> Solid {
    let [x, y] = [columns, rows].map(|n| 8.0 * f64::from(n));
    let places = (0..columns).flat_map(|i| (0..rows).map(move |j| (i, j)));
    places.fold(stood(x, y, 5.0), |s, (i, j)| {
        let at = v3(8.0 * f64::from(i) + 4.0, 8.0 * f64::from(j) + 4.0, 5.0);
        s.drill(&DrillOptions {
            head: sink(3.0, 90.0),
            ..DrillOptions::through(at, down(), 1.5)
        })
        .unwrap()
    })
}

#[test]
fn many_holes_one_by_one_take_the_same_as_each_alone() {
    let one = 320.0 - drilled_plate(1, 1).volume();
    let s = drilled_plate(6, 4);
    // a plate with a hole through it is a ring, and each hole adds a handle
    assert_eq!((s.shell_count(), s.euler()), (1, 2 - 2 * 24));
    // a rod of 1.5 mm and the ring around it, as wide as it is deep
    let cone = 1.5 / 3.0 * (9.0 + 4.5 + 2.25);
    let gone = PI * (1.5 * 1.5 * 5.0 + cone - 2.25 * 1.5);
    assert_near(one, gone, 0.005 * gone);
    assert_near(24.0 * 320.0 - s.volume(), 24.0 * one, 1e-6);
}

#[test]
fn a_hole_that_is_there_already_is_not_drilled_again() {
    // the drill has the facets of a cylinder of the same radius, also where it comes with a head
    let pin = rod(2.0, 5.0, ORIGIN, Direction::Z);
    let whole = DrillOptions::through(ORIGIN, Direction::Z, 2.0);
    let nothing = FeatureErrorKind::Shape(ShapeErrorKind::Nothing);
    assert_eq!(why(pin.drill(&whole)), nothing);
    let middle = v3(10.0, 10.0, 0.0);
    let plate = stood(20.0, 20.0, 5.0)
        .cut(&rod(2.0, 14.0, middle, Direction::Z))
        .unwrap();
    let again = DrillOptions::through(middle, Direction::Z, 2.0);
    assert_eq!(why(plate.drill(&again)), FeatureErrorKind::Missed);
    let cone = 5.0 / 3.0 * (49.0 + 14.0 + 4.0) - 4.0 * 5.0;
    for (head, gone) in [
        (bore(7.0, 2.0), PI * (49.0 - 4.0) * 2.0),
        (sink(7.0, 90.0), PI * cone),
    ] {
        let made = plate
            .drill(&DrillOptions {
                head,
                ..DrillOptions::through(v3(10.0, 10.0, 5.0), down(), 2.0)
            })
            .unwrap();
        assert_near(plate.volume() - made.volume(), gone, 0.004 * gone);
        assert_eq!((made.shell_count(), made.euler()), (1, 0));
        // only the head is new, so the wall of the hole keeps its corners
        assert!(made.triangle_count() < plate.triangle_count() + 700);
    }
}

#[test]
fn a_head_that_starts_in_the_open_before_the_part_goes_on_into_it() {
    let plate = stood(20.0, 20.0, 5.0);
    let through = |z: f64, head| DrillOptions {
        head,
        ..DrillOptions::through(v3(10.0, 10.0, z), down(), 1.5)
    };
    let gone = |options: DrillOptions| {
        let made = plate.drill(&options).unwrap();
        assert_eq!(made.euler(), 0);
        plate.volume() - made.volume()
    };
    let shaft = PI * 2.25;
    for above in [0.2, 0.9, 1.0, 1.5, 2.0, 2.4] {
        // the cone has the radius 4 at the mouth and gets narrower by as much as it goes down
        let wide = 4.0 - above;
        let deep = wide - 1.5;
        let cone = PI * deep / 3.0 * (wide * wide + 2.25 + 1.5 * wide);
        let sunk = gone(through(5.0 + above, sink(4.0, 90.0)));
        assert_near(sunk, cone + shaft * (5.0 - deep), 0.3);
    }
    for (above, deep) in [(0.5, 0.5), (1.0, 0.0), (2.0, 0.0), (3.0, 0.0)] {
        let head = 16.0 * PI * deep;
        let options = through(5.0 + above, bore(4.0, 1.0));
        assert_near(gone(options), head + shaft * (5.0 - deep), 0.3);
        let blind = DrillOptions {
            depth: Some(above + 2.0),
            ..options
        };
        let made = plate.drill(&blind).unwrap();
        assert_near(
            plate.volume() - made.volume(),
            head + shaft * (2.0 - deep),
            0.3,
        );
    }
}

#[test]
fn a_head_that_is_deeper_than_its_blind_hole_is_refused() {
    let plate = stood(20.0, 20.0, 5.0);
    let blind = |depth, head| {
        plate.drill(&DrillOptions {
            depth: Some(depth),
            head,
            ..DrillOptions::through(v3(10.0, 10.0, 5.0), down(), 1.5)
        })
    };
    assert_eq!(why(blind(2.0, bore(4.0, 4.0))), FeatureErrorKind::BadSize);
    assert_eq!(why(blind(1.0, sink(5.0, 90.0))), FeatureErrorKind::BadSize);
    // one that ends in its head is only the head
    let flat = blind(2.0, bore(4.0, 2.0)).unwrap();
    assert_near(plate.volume() - flat.volume(), 32.0 * PI, 0.3);
    assert_near(
        plate.volume() - blind(3.5, sink(5.0, 90.0)).unwrap().volume(),
        PI * 3.5 / 3.0 * (25.0 + 2.25 + 7.5),
        0.3,
    );
}

/// A pipe around z with a wall of 10 mm around a bore of 20 mm
fn bored_pipe(tolerance: Tolerance) -> Solid {
    let round = |radius, height, low| {
        let options = RoundOptions {
            at: v3(0.0, 0.0, low),
            tolerance,
            ..RoundOptions::default()
        };
        cylinder(radius, height, options).unwrap()
    };
    round(30.0, 20.0, 0.0)
        .cut(&round(20.0, 22.0, -1.0))
        .unwrap()
}

/// How much a hole of 1 mm and 4 mm deep takes from a pipe, whose drill may not run the other way
#[track_caller]
fn gone_from_bore(pipe: &Solid, at: V3, axis: Direction) -> f64 {
    let hole = |axis| DrillOptions {
        depth: Some(4.0),
        ..DrillOptions::through(at, axis, 1.0)
    };
    let back = why(pipe.drill(&hole(axis.reversed())));
    assert_eq!(back, FeatureErrorKind::Backwards, "{at:?} {axis:?}");
    let made = pipe.drill(&hole(axis)).unwrap();
    assert_eq!((made.shell_count(), made.euler()), (1, 0));
    assert!(made.to_mesh().to_solid().is_ok());
    pipe.volume() - made.volume()
}

#[test]
fn a_slanted_hole_starts_on_the_true_wall_of_a_bore() {
    let pipe = bored_pipe(Tolerance::STANDARD);
    for degrees in [0.0, 1.8, 4.0, 5.3, 11.0] {
        let turn = Affine::turn_z(degrees);
        let at = turn.point(v3(20.0, 0.0, 10.0));
        for rise in [0.4, 1.0, 2.5] {
            let axis = Direction::new(turn.vector(v3(1.0, 0.0, rise))).unwrap();
            let gone = gone_from_bore(&pipe, at, axis);
            // the slant takes as much away on one side of the mouth as it leaves on the other
            assert!(gone > 12.0 && gone < 12.9, "{gone} at {degrees} and {rise}");
        }
    }
}

#[test]
fn a_hole_starts_on_the_true_wall_of_a_coarse_bore() {
    for chord in [0.01, 0.05, 0.1] {
        let pipe = bored_pipe(Tolerance::new(chord, 8.0).unwrap());
        for i in 0..7 {
            let turn = Affine::turn_z(11.3 * f64::from(i));
            let out = Direction::new(turn.x).unwrap();
            let at = turn.point(v3(20.0, 0.0, 10.0));
            let gone = gone_from_bore(&pipe, at, out);
            assert!(gone > 12.0 && gone < 12.8, "{gone} at {i} of {chord}");
            let deeper = DrillOptions {
                depth: Some(4.0),
                ..DrillOptions::through(turn.point(v3(21.0, 0.0, 10.0)), out, 1.0)
            };
            assert_eq!(why(pipe.drill(&deeper)), FeatureErrorKind::Buried);
        }
    }
}
