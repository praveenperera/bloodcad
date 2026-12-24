//! Tubes and ducts, whose walls are measured square to their surface

use std::f64::consts::{FRAC_PI_8, PI, TAU};

use bloodcad_kernel::trig::{cos, hypot};
use bloodcad_kernel::{
    Blend, BoxPosition, Direction, Loop, ORIGIN, Plane, Profile, RoundOptions, Solid, SweepChange,
    SweepError, SweepGuides, SweepOptions, SweepSize, SweepStop, SweepTwist, SweepWall, Taper,
    Tolerance, TurnOptions, V2, V3, Wire, block, cylinder, sweep, sweep_between, v2, v3,
};

use super::support::{
    arc, assert_near, bar, circle, elbow, filled, holed, polygon, refused, rounded, sound, stop,
    tolerance, up,
};

fn walled(wall: SweepWall) -> SweepOptions {
    SweepOptions {
        wall,
        ..SweepOptions::default()
    }
}

fn upright(wall: SweepWall) -> SweepOptions {
    SweepOptions {
        up: Direction::Y,
        ..walled(wall)
    }
}

fn facing(p: V3, along: V3) -> Plane {
    Plane::facing(p, Direction::new(along).unwrap()).unwrap()
}

fn height_over(plane: Plane, p: V3) -> f64 {
    (p - plane.origin()).dot(plane.normal().vector())
}

/// The least and the most distance from the inside of a tube to the outside of the full shape around
/// it
///
/// Looks at the middle and at a corner of every inner triangle that is further than `skip` from both
/// end planes
fn wall_range(tube: &Solid, full: &Solid, ends: [Plane; 2], skip: f64) -> (f64, f64) {
    let outside = full.nearby();
    let (mut least, mut most) = (f64::INFINITY, 0.0f64);
    for t in tube.triangles() {
        let [a, b, c] = tube.triangle(t);
        for p in [(a + b + c) * (1.0 / 3.0), a] {
            let away = |e: Plane| height_over(e, p).abs();
            let gap = outside.nearest(p).distance_to(p);
            // the outside lies on the full shape
            if ends.into_iter().any(|e| away(e) <= skip) || gap < 0.3 * skip {
                continue;
            }
            least = least.min(gap);
            most = most.max(gap);
        }
    }
    (least, most)
}

#[test]
fn a_tube_has_its_wall_square_to_a_cone_and_around_a_bend() {
    let round = filled(circle(10.0));
    let tube = |path: &Wire, wall, size| {
        let options = SweepOptions {
            size,
            tolerance: tolerance(0.002, 4.0),
            ..walled(wall)
        };
        sound(sweep(&round, path, &options))
    };
    let cone = tube(&up(30.0), SweepWall::Inside(2.0), SweepSize::To(2.0));
    // the wall leans by one part in three, so it is wider in a level cut
    let d = 2.0 * (10.0f64 / 9.0).sqrt();
    let (low, high) = (10.0 - d, 20.0 - d);
    let wanted = PI * 10.0 * (700.0 - low * low - low * high - high * high);
    assert_near(cone.volume(), wanted, 3.0);
    assert_eq!(cone.euler(), 0);
    let bend = arc(25.0, 0.0, 90.0);
    let pipe = tube(&bend, SweepWall::Inside(1.5), SweepSize::Same);
    let way = 12.5 * PI;
    assert_near(pipe.volume(), PI * (100.0 - 8.5 * 8.5) * way, 3.0);
    let sleeve = tube(&bend, SweepWall::Outside(1.5), SweepSize::Same);
    assert_near(sleeve.volume(), PI * (11.5 * 11.5 - 100.0) * way, 3.0);
    assert_eq!(sleeve.euler(), 0);
}

/// The points of a tube in one end plane, and how far any point is beyond it
fn rim(tube: &Solid, end: Plane) -> (Vec<V3>, f64) {
    let heights = || tube.points().iter().map(|&p| (p, height_over(end, p)));
    let on = heights().filter(|(_, h)| h.abs() < 1e-9).map(|(p, _)| p);
    let beyond = heights().fold(0.0, |most, (_, h)| h.max(most));
    (on.collect(), beyond)
}

#[test]
fn a_tube_ends_flat_square_to_its_path_and_with_its_whole_wall() {
    // square to a cone that leans by one part in three
    let level = 2.0 * (10.0f64 / 9.0).sqrt();
    let round = filled(circle(10.0));
    for (wall, inward) in [
        (SweepWall::Inside(2.0), 1.0),
        (SweepWall::Outside(2.0), -1.0),
    ] {
        let options = SweepOptions {
            size: SweepSize::To(2.0),
            ..walled(wall)
        };
        let cone = sweep(&round, &up(30.0), &options).unwrap();
        for (z, way, r) in [(0.0, -1.0, 10.0), (30.0, 1.0, 20.0)] {
            let end = facing(v3(0.0, 0.0, z), v3(0.0, 0.0, way));
            let (rim, beyond) = rim(&cone, end);
            assert!(rim.len() > 100);
            assert_near(beyond, 0.0, 0.0);
            for p in rim {
                let off = |r: f64| (hypot(p.x, p.y) - r).abs();
                assert!(off(r).min(off(r - inward * level)) <= 0.011, "{p:?}");
            }
        }
    }
    // after a bend, and with a wall that arrives upright
    let stops = [stop(&round, 0.0), stop(&filled(circle(14.0)), 1.0)];
    let options = upright(SweepWall::Inside(2.0));
    let duct = sweep_between(&stops, &elbow(40.0), SweepChange::Eased, &options).unwrap();
    for (at, way, r) in [
        (ORIGIN, v3(0.0, 0.0, -1.0), 10.0),
        (v3(60.0, 0.0, 60.0), v3(1.0, 0.0, 0.0), 14.0),
    ] {
        let (rim, beyond) = rim(&duct, facing(at, way));
        assert!(rim.len() > 100 && beyond < 1e-9);
        for p in rim {
            let off = |r: f64| (p.distance_to(at) - r).abs();
            assert!(off(r) <= 0.011 || off(r - 2.0) <= 0.03, "{p:?}");
        }
    }
}

#[test]
fn a_duct_from_round_to_rectangular_around_a_bend_keeps_its_wall() {
    let path = elbow(40.0);
    let stops = [
        stop(&filled(circle(20.0)), 0.0),
        stop(&filled(rounded(60.0, 25.0, 4.0)), 1.0),
    ];
    let made = |wall| sweep_between(&stops, &path, SweepChange::Eased, &upright(wall));
    let full = made(SweepWall::Solid).unwrap();
    let duct = sound(made(SweepWall::Inside(2.0)));
    let ends = [
        facing(ORIGIN, v3(0.0, 0.0, 1.0)),
        facing(v3(60.0, 0.0, 60.0), v3(1.0, 0.0, 0.0)),
    ];
    let (least, most) = wall_range(&duct, &full, ends, 2.0);
    assert!(least > 1.96 && most < 2.08, "{least} to {most}");
    assert_eq!((duct.shell_count(), duct.euler()), (1, 0));
}

#[test]
fn a_twisted_duct_keeps_its_wall() {
    let (above, top) = (v3(0.0, 0.0, 1.0), v3(50.0, 0.0, 100.0));
    let poles = [ORIGIN, v3(0.0, 0.0, 60.0), v3(50.0, 0.0, 40.0), top];
    let path = Wire::bezier(&poles).unwrap();
    let outline = filled(rounded(40.0, 20.0, 4.0));
    let made = |wall| {
        let options = SweepOptions {
            twist: SweepTwist::Total(90.0),
            ..walled(wall)
        };
        sweep(&outline, &path, &options).unwrap()
    };
    let duct = made(SweepWall::Inside(2.0));
    let ends = [facing(ORIGIN, above), facing(top, above)];
    let (least, most) = wall_range(&duct, &made(SweepWall::Solid), ends, 2.0);
    assert!(least > 1.96 && most < 2.08, "{least} to {most}");
    assert_eq!((duct.shell_count(), duct.euler()), (1, 0));
}

#[test]
fn walls_go_around_corners_fill_small_rounds_and_close_on_themselves() {
    // corners of 2 mm have no room behind a wall of 5 mm, and leave a sharp inner corner
    let options = SweepOptions {
        tolerance: tolerance(0.0005, 3.0),
        ..walled(SweepWall::Inside(5.0))
    };
    let thick = sound(sweep(
        &filled(rounded(40.0, 20.0, 2.0)),
        &up(10.0),
        &options,
    ));
    let wanted = 10.0 * (800.0 - (4.0 - PI) * 4.0 - 300.0);
    assert_near(thick.volume(), wanted, 0.1);
    let square = bar(10.0, 10.0);
    let corners = [
        ORIGIN,
        v3(0.0, 0.0, 50.0),
        v3(60.0, 0.0, 50.0),
        v3(60.0, 40.0, 50.0),
    ];
    let path = Wire::lines(&corners).unwrap();
    let bent = sweep(&square, &path, &walled(SweepWall::Inside(1.5))).unwrap();
    assert_near(bent.volume(), (100.0 - 49.0) * 150.0, 1e-6);
    assert_eq!(bent.euler(), 0);
    let around = [
        ORIGIN,
        v3(60.0, 0.0, 0.0),
        v3(60.0, 40.0, 0.0),
        v3(0.0, 40.0, 0.0),
        ORIGIN,
    ];
    let path = Wire::lines(&around).unwrap();
    let frame = sweep(&square, &path, &walled(SweepWall::Outside(1.0))).unwrap();
    assert_near(frame.volume(), (144.0 - 100.0) * 200.0, 1e-6);
    assert_eq!(frame.shell_count(), 2);
    // the inside turns with the outline and comes back to itself after a quarter turn
    let options = SweepOptions {
        twist: SweepTwist::Total(90.0),
        tolerance: tolerance(0.005, 4.0),
        ..walled(SweepWall::Inside(1.5))
    };
    let circle = Wire::circle(30.0, TurnOptions::default()).unwrap();
    let ring = sweep(&square, &circle, &options).unwrap();
    assert_near(ring.volume(), 51.0 * 30.0 * TAU, 20.0);
    assert_eq!(ring.shell_count(), 2);
}

#[test]
fn walls_without_room_or_without_an_outline_of_their_own_are_refused() {
    let square = bar(10.0, 10.0);
    // a wall below zero is no wall on the other side
    for wall in [
        SweepWall::Inside(-1.0),
        SweepWall::Outside(-1.0),
        SweepWall::Inside(0.0),
        SweepWall::Outside(f64::INFINITY),
        SweepWall::Inside(f64::NAN),
    ] {
        let e = refused(sweep(&square, &up(20.0), &walled(wall)));
        assert_eq!(e, SweepError::BadSize);
    }
    let narrow = sweep(&bar(20.0, 6.0), &up(10.0), &walled(SweepWall::Inside(3.5)));
    let closed = SweepError::NoRoom {
        along: 0.0,
        wall: 3.5,
    };
    assert_eq!(refused(narrow), closed);
    let holed = holed(circle(9.0), circle(2.0));
    let e = refused(sweep(&holed, &up(10.0), &walled(SweepWall::Inside(1.0))));
    assert_eq!(e, SweepError::Mismatch);
}

/// A tube of 10 mm around or inside of an outline with these corners
fn around(corners: &[(f64, f64)], wall: SweepWall) -> Result<Solid, SweepError> {
    let corners: Vec<V2> = corners.iter().map(|&(x, y)| v2(x, y)).collect();
    sweep(&filled(polygon(&corners)), &up(10.0), &walled(wall))
}

/// Two rooms of 16 mm with a neck of 8 mm between them, 24 and 14 mm high
fn rooms(neck: f64) -> [(f64, f64); 12] {
    [
        (-20.0, -12.0),
        (-4.0, -12.0),
        (-4.0, -neck),
        (4.0, -neck),
        (4.0, -7.0),
        (20.0, -7.0),
        (20.0, 7.0),
        (4.0, 7.0),
        (4.0, neck),
        (-4.0, neck),
        (-4.0, 12.0),
        (-20.0, 12.0),
    ]
}

#[test]
fn a_wall_keeps_the_passage_through_a_neck_or_is_refused() {
    // sides of 2 mm beside the neck are shorter than the wall is thick
    let open = sound(around(&rooms(5.0), SweepWall::Inside(4.0)));
    let wanted = 10.0 * (688.0 - 8.0 * 16.0 - 16.0 * 2.0 - 8.0 * 6.0);
    assert_near(open.volume(), wanted, 1e-3);
    assert_eq!(open.euler(), 0);
    // slanted to a neck of 3.8 mm
    let glass = [
        (-20.0, -10.0),
        (0.0, -1.9),
        (20.0, -10.0),
        (20.0, 10.0),
        (0.0, 1.9),
        (-20.0, 10.0),
    ];
    // a ring with a mouth of 2 mm, which a wall around the outside closes
    let mouth = [
        (-10.0, -10.0),
        (10.0, -10.0),
        (10.0, 10.0),
        (1.0, 10.0),
        (1.0, 7.0),
        (6.0, 7.0),
        (6.0, -6.0),
        (-6.0, -6.0),
        (-6.0, 7.0),
        (-1.0, 7.0),
        (-1.0, 10.0),
        (-10.0, 10.0),
    ];
    let closed = SweepError::NoRoom {
        along: 0.0,
        wall: 2.0,
    };
    for made in [
        around(&rooms(1.5), SweepWall::Inside(2.0)),
        around(&glass, SweepWall::Inside(2.0)),
        around(&mouth, SweepWall::Outside(2.0)),
    ] {
        assert_eq!(refused(made), closed);
    }
}

#[test]
fn a_wall_fills_slots_that_are_narrower_than_two_walls() {
    // 5 mm deep between two sides, one of which is 3 mm lower
    let slot = [
        (-10.0, 0.0),
        (10.0, 0.0),
        (10.0, 17.0),
        (1.0, 17.0),
        (1.0, 12.0),
        (-1.0, 12.0),
        (-1.0, 20.0),
        (-10.0, 20.0),
    ];
    let outside = sound(around(&slot, SweepWall::Outside(2.0)));
    // the higher side goes on alone, 2 mm beside the slot
    let area = 9.0 * 20.0 + 2.0 * 12.0 + 9.0 * 17.0;
    let wanted = 10.0 * (13.0 * 24.0 + 11.0 * 21.0 - area);
    assert_near(outside.volume(), wanted, 1e-3);
    // a stub of 2 mm on a square of 20 mm has no passage of its own
    let stub = [
        (-10.0, -10.0),
        (10.0, -10.0),
        (10.0, 10.0),
        (1.0, 10.0),
        (1.0, 15.0),
        (-1.0, 15.0),
        (-1.0, 10.0),
        (-10.0, 10.0),
    ];
    let within = sound(around(&stub, SweepWall::Inside(2.0)));
    assert_near(within.volume(), 10.0 * (410.0 - 256.0), 1e-3);
}

fn post(radius: f64, height: f64, z: f64) -> Solid {
    let options = RoundOptions {
        at: v3(0.0, 0.0, z),
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

#[test]
fn a_duct_from_round_to_oval_gets_a_round_at_its_foot() {
    let oval = filled(Loop::ellipse(7.0, 22.0).unwrap());
    let stops = [stop(&filled(circle(12.0)), 0.0), stop(&oval, 1.0)];
    let options = upright(SweepWall::Outside(2.4));
    let duct = sweep_between(&stops, &up(40.0), SweepChange::Straight, &options).unwrap();
    let plate = post(18.0, 3.0, -3.0).cut(&post(12.0, 5.0, -4.0)).unwrap();
    let how = Blend {
        cell: Some(0.5),
        ..Blend::of(2.0)
    };
    let made = duct.blend(&plate, how).unwrap();
    let sharp = duct.union(&plate).unwrap();
    // a round of 2 mm around 14.4 mm fills (1 - pi / 4) 4 mm2 along its way, if the wall stood upright
    let fill = made.volume() - sharp.volume();
    assert_eq!((made.self_crossing(), made.euler()), (Ok(None), 0));
    assert!(fill > 60.0 && fill < 100.0, "{fill}");
    // the wall leans outward there, so its foot is a little wider than 2.4 mm
    let foot = duct
        .points()
        .iter()
        .filter(|p| p.z.abs() < 1e-9 && p.x.abs() < 1e-6);
    let far = foot.map(|p| p.y).fold(0.0, f64::max);
    let edge = sharp.edges_at(&[v3(0.0, far, 0.0)]).unwrap();
    let rolled = sharp.fillet(&edge, 1.0, Tolerance::STANDARD).unwrap();
    // a quarter of the round of 2 mm
    assert_eq!((rolled.self_crossing(), rolled.euler()), (Ok(None), 0));
    assert_near(rolled.volume() - sharp.volume(), fill / 4.0, 0.15 * fill);
}

/// Builds a tube around a corner of 45 degrees and measures its wall from the full shape
fn corner_wall(outline: &Profile, options: &SweepOptions) -> (f64, f64) {
    let end = v3(30.0, 0.0, 70.0);
    let path = Wire::lines(&[ORIGIN, v3(0.0, 0.0, 40.0), end]).unwrap();
    let tube = sound(sweep(outline, &path, options));
    assert_eq!(tube.euler(), 0);
    let solid = SweepOptions {
        wall: SweepWall::Solid,
        ..options.clone()
    };
    let full = sweep(outline, &path, &solid).unwrap();
    let ends = [
        facing(ORIGIN, v3(0.0, 0.0, 1.0)),
        facing(end, v3(1.0, 0.0, 1.0)),
    ];
    wall_range(&tube, &full, ends, 2.0)
}

#[test]
fn a_wall_that_grows_or_shrinks_around_a_sharp_corner_keeps_its_thickness() {
    for outline in [
        filled(circle(8.0)),
        bar(16.0, 12.0),
        filled(rounded(16.0, 12.0, 3.0)),
    ] {
        for end in [0.6, 1.6] {
            let measured = |wall| {
                let options = SweepOptions {
                    size: SweepSize::To(end),
                    ..upright(wall)
                };
                corner_wall(&outline, &options)
            };
            let (least, most) = measured(SweepWall::Inside(1.5));
            // around the outside of the corner it goes on to a sharp edge
            let sharp = 1.5 / cos(FRAC_PI_8) + 0.03;
            assert!(least > 1.49 && most < sharp, "{least} to {most}");
            let (least, _) = measured(SweepWall::Outside(1.5));
            assert!(least > 1.49, "{least}");
        }
    }
}

#[test]
fn a_wall_that_turns_around_a_sharp_corner_is_nowhere_too_thin() {
    for outline in [filled(circle(8.0)), bar(16.0, 12.0)] {
        let options = SweepOptions {
            twist: SweepTwist::Total(40.0),
            ..upright(SweepWall::Inside(1.5))
        };
        let (least, most) = corner_wall(&outline, &options);
        assert!(least > 1.485 && most < 1.65, "{least} to {most}");
    }
}

/// The widest place of a part around the z axis between two heights
fn widest_between(part: &Solid, from: f64, to: f64) -> f64 {
    let middle = v3(0.0, 0.0, (from + to) / 2.0);
    let band = block(v3(200.0, 200.0, to - from), BoxPosition::Center(middle)).unwrap();
    let cut = part.intersect(&band).unwrap();
    let widths = cut.points().iter().map(|p| hypot(p.x, p.y));
    widths.fold(0.0, f64::max)
}

/// A bar of 10 mm that grows to 16 mm between two shares of the way
fn cone(from: f64, to: f64) -> [SweepStop; 4] {
    let (small, large) = (filled(circle(10.0)), filled(circle(16.0)));
    [
        stop(&small, 0.0),
        stop(&small, from),
        stop(&large, to),
        stop(&large, 1.0),
    ]
}

#[test]
fn a_straight_piece_beside_a_cone_keeps_its_wall_even() {
    let tube = |wall| {
        let options = walled(wall);
        let made = sweep_between(&cone(0.5, 0.75), &up(60.0), SweepChange::Straight, &options);
        let tube = sound(made);
        assert_eq!(tube.euler(), 0);
        let thinnest = tube.thinnest_wall(Taper::STANDARD).unwrap().unwrap();
        assert_near(thinnest.size, 3.0, 0.02);
        tube
    };
    // the cone leans by 21.8 degrees, so the walls meet 0.58 mm beside its ends
    let outside = tube(SweepWall::Outside(3.0));
    assert_near(widest_between(&outside, 1.0, 29.4), 13.0, 0.003);
    assert_near(widest_between(&outside, 45.1, 59.0), 19.0, 0.003);
    let inside = tube(SweepWall::Inside(3.0));
    let passage = post(9.0, 60.0, 0.0).cut(&inside).unwrap();
    assert_near(widest_between(&passage, 1.0, 29.9), 7.0, 0.003);
}

#[test]
fn a_round_neck_before_a_bend_to_an_oval_stays_round() {
    // 22 mm of neck, a bend of 45 mm to an oval of 14 x 44 mm, and 4 mm that go on
    let (start, mouth) = (v3(0.0, 0.0, 22.0), v3(45.0, 0.0, 67.0));
    let path = Wire::joined(&[
        Wire::line(ORIGIN, start).unwrap(),
        Wire::tangent_arc(start, Direction::Z, mouth).unwrap(),
        Wire::line(mouth, v3(49.0, 0.0, 67.0)).unwrap(),
    ])
    .unwrap();
    let oval = |a, b| filled(Loop::ellipse(a, b).unwrap());
    let (round, oval) = (oval(12.0, 12.0), oval(7.0, 22.0));
    let along = path.length();
    let stops = [
        stop(&round, 0.0),
        stop(&round, 22.0 / along),
        stop(&oval, 1.0 - 4.0 / along),
        stop(&oval, 1.0),
    ];
    let options = SweepOptions {
        tolerance: tolerance(0.002, 3.0),
        ..upright(SweepWall::Outside(2.4))
    };
    let tube = sound(sweep_between(
        &stops,
        &path,
        SweepChange::Straight,
        &options,
    ));
    // also close to the bend
    assert_near(widest_between(&tube, 1.0, 21.0), 14.4, 0.003);
    // the flat end keeps its size too
    let end = tube.points().iter().filter(|p| p.x > 46.0);
    assert_near(end.map(|p| p.y).fold(0.0, f64::max), 24.4, 0.003);
}

#[test]
fn a_straight_piece_between_a_sharp_corner_and_a_cone_keeps_its_wall_even() {
    let way = [v3(-60.0, 0.0, 0.0), ORIGIN, v3(0.0, 0.0, 60.0)];
    let way = Wire::lines(&way).unwrap();
    let stops = cone(100.0 / 120.0, 115.0 / 120.0);
    let options = upright(SweepWall::Outside(3.0));
    let tube = sound(sweep_between(&stops, &way, SweepChange::Straight, &options));
    // the miter reaches 13 mm along the piece
    assert_near(widest_between(&tube, 14.0, 39.4), 13.0, 0.003);
}

#[test]
fn a_ring_that_starts_to_grow_at_its_seam_keeps_its_wall_even() {
    // two straight sides of 80 mm, with the seam in the middle of one
    let corners = [
        v3(40.0, 0.0, 0.0),
        v3(40.0, 60.0, 0.0),
        v3(-40.0, 60.0, 0.0),
        v3(-40.0, 0.0, 0.0),
    ];
    let [a, b, c, d] = corners;
    let line = |points: &[V3]| Wire::lines(points).unwrap();
    let turn = |from, way, to| Wire::tangent_arc(from, way, to).unwrap();
    let (out, back) = (Direction::X, Direction::X.reversed());
    let path = Wire::joined(&[
        line(&[ORIGIN, a]),
        turn(a, out, b),
        line(&[b, c]),
        turn(c, back, d),
        line(&[d, ORIGIN]),
    ]);
    let (low, high) = (v3(0.0, 0.0, 10.0), v3(0.0, 0.0, 16.0));
    let (rise, fall) = (v3(30.0, 0.0, 16.0), v3(-30.0, 60.0, 10.0));
    let top = Wire::joined(&[
        line(&[low, rise, a + high]),
        turn(a + high, out, b + high),
        line(&[b + high, v3(30.0, 60.0, 16.0), fall, c + low]),
        turn(c + low, back, d + low),
        line(&[d + low, low]),
    ]);
    let options = SweepOptions {
        size: SweepSize::Guides(SweepGuides {
            top: Some(top.unwrap()),
            ..SweepGuides::default()
        }),
        ..walled(SweepWall::Outside(3.0))
    };
    let tube = sound(sweep(&filled(circle(10.0)), &path.unwrap(), &options));
    let position = BoxPosition::Center(v3(-20.0, 0.0, 0.0));
    let band = block(v3(38.0, 40.0, 60.0), position).unwrap();
    // also at the seam
    let band = tube.intersect(&band).unwrap();
    assert_near(band.bounds().high.z, 13.0, 0.003);
}
