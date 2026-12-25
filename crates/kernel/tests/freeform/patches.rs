//! Surfaces across loops in space

use std::f64::consts::PI;

use feruscad_kernel::{
    Direction, END_FACE, FaceNumber, FreePatch,
    FreeformErrorKind::{
        Askew, BelowFloor, Crowded, NotClosed, Outside, Overhang, Overlaps, TooThick,
    },
    ORIGIN, PatchOptions, Plane, PlaneName, RoundOptions, START_FACE, TurnOptions, V3, WallSide,
    Wire, cylinder,
    trig::{atan2, sin_cos_degrees},
    v3,
};

use super::{
    assert_near, assert_sound, coarse, face, gap_to_all, kind_of, refusal, shell_count,
    wall_between,
};

fn free() -> PatchOptions {
    PatchOptions::default()
}

fn through(points: &[V3]) -> PatchOptions {
    PatchOptions {
        points: points.to_vec(),
        ..free()
    }
}

fn along(guides: &[&Wire]) -> PatchOptions {
    PatchOptions {
        guides: guides.iter().map(|&w| w.clone()).collect(),
        ..free()
    }
}

/// A level circle around the z axis
fn circle(radius: f64, z: f64) -> Wire {
    let at = v3(0.0, 0.0, z);
    Wire::circle(
        radius,
        TurnOptions {
            at,
            ..TurnOptions::default()
        },
    )
    .unwrap()
}

fn toward(v: V3) -> Direction {
    Direction::new(v).unwrap()
}

fn level(z: f64) -> Plane {
    Plane::named(PlaneName::Xy, z).unwrap()
}

/// A square of 10 mm whose second and fourth corner lie at `height`
fn square(height: f64) -> Wire {
    let corners = [
        ORIGIN,
        v3(10.0, 0.0, height),
        v3(10.0, 10.0, 0.0),
        v3(0.0, 10.0, height),
        ORIGIN,
    ];
    Wire::lines(&corners).unwrap()
}

#[test]
fn a_patch_across_four_straight_sides_is_a_saddle() {
    let [a, b, c, d] = [
        v3(-20.0, -20.0, 0.0),
        v3(20.0, -20.0, 10.0),
        v3(20.0, 20.0, 0.0),
        v3(-20.0, 20.0, 10.0),
    ];
    let p = FreePatch::across(&Wire::lines(&[a, b, c, d, a]).unwrap(), &free()).unwrap();
    for (i, j) in (0..21).flat_map(|i| (0..21).map(move |j| (i, j))) {
        let (x, y) = (2.0 * f64::from(i) - 20.0, 2.0 * f64::from(j) - 20.0);
        let s = p.spot(v3(x, y, 0.0)).unwrap();
        assert_near(s.at.z, 5.0 - x * y / 80.0, 0.01);
        let front = v3(y / 80.0, x / 80.0, 1.0).unit();
        assert_near((s.front.vector() - front).len(), 0.0, 0.008);
    }
    let block = p.down_to(level(-5.0), coarse()).unwrap();
    assert_near(block.volume(), 16000.0, 10.0);
    assert_eq!(block.euler(), 2);
    assert_sound(&block);
    // one wall for every side, in the order of the loop
    let off: [fn(V3) -> f64; 4] = [
        |q| q.y + 20.0,
        |q| q.x - 20.0,
        |q| q.y - 20.0,
        |q| q.x + 20.0,
    ];
    for (i, off) in off.into_iter().enumerate() {
        let wall = face(&block, FaceNumber::wall(i));
        assert!(!wall.is_empty());
        for &q in wall.iter().flatten() {
            assert_near(off(q), 0.0, 1e-9);
        }
    }
    let wall = p.with_thickness(2.0, WallSide::Front, coarse()).unwrap();
    let [least, most] = wall_between(&wall, END_FACE, START_FACE);
    assert!(least > 1.9 && most < 2.1, "{least} {most}");
    assert_sound(&wall);
}

#[test]
fn a_patch_goes_through_its_points_and_caps_a_part() {
    let t = coarse();
    let top = circle(20.0, 10.0);
    let points = [v3(0.0, 0.0, 18.0), v3(8.0, 3.0, 17.0)];
    let p = FreePatch::across(&top, &through(&points)).unwrap();
    for q in points {
        assert_near((p.spot(q).unwrap().at - q).len(), 0.0, 1e-9);
    }
    let cap = p.filled(t).unwrap();
    assert_eq!(cap.euler(), 2);
    assert_near(cap.bounds().low.z, 10.0, 1e-9);
    assert!(cap.bounds().high.z >= 18.0);
    let skin = face(&cap, FaceNumber::wall(0));
    for q in points {
        assert_near(gap_to_all(&skin, q), 0.0, 1e-9);
    }
    // turned around, the loop gives the same patch
    let options = PatchOptions {
        facing: Some(Direction::Z),
        ..through(&points)
    };
    let other = FreePatch::across(&top.reversed(), &options).unwrap();
    let height = |p: &FreePatch| p.spot(v3(-5.0, 7.0, 0.0)).unwrap().at.z;
    assert_near(height(&other), height(&p), 1e-3);

    let round = RoundOptions {
        tolerance: t,
        ..RoundOptions::default()
    };
    let rod = cylinder(20.0, 10.0, round).unwrap();
    let part = rod.union(&cap).unwrap();
    assert_eq!(shell_count(&part), 1);
    assert_near(part.volume(), rod.volume() + cap.volume(), 5.0);
}

#[test]
fn a_patch_goes_on_as_the_surface_around_its_loop() {
    // a bowl that opens by its square is what costs nothing
    let rim = Wire::ellipse(18.0, 12.0, TurnOptions::default()).unwrap();
    let bowl = FreePatch::meeting(&rim, &free(), |q| {
        toward(v3(-2.0 * q.x / 324.0, -2.0 * q.y / 144.0, 0.2))
    });
    let bowl = bowl.unwrap();
    for (x, y) in [(0.0, 0.0), (5.0, -8.0), (-12.0, 3.0)] {
        let height = 5.0 * (x * x / 324.0 + y * y / 144.0 - 1.0);
        assert_near(bowl.spot(v3(x, y, 0.0)).unwrap().at.z, height, 0.01);
    }
    // a loop on a ball, 60 degrees up. The ball needs its top as well
    let (up, out) = sin_cos_degrees(60.0);
    let rim = circle(30.0 * out, 30.0 * up);
    let p = FreePatch::meeting(&rim, &through(&[v3(0.0, 0.0, 30.0)]), toward).unwrap();
    for (i, j) in (0..15).flat_map(|i| (0..24).map(move |j| (i, j))) {
        let (s, k) = sin_cos_degrees(15.0 * f64::from(j));
        let one = p.spot(v3(f64::from(i) * k, f64::from(i) * s, 0.0)).unwrap();
        assert_near(one.at.len(), 30.0, 0.05);
        assert_near((one.front.vector() - one.at.unit()).len(), 0.0, 0.02);
    }
    // at the loop itself there is no edge
    for j in 0..50 {
        let q = rim.at(f64::from(j) / 50.0).unwrap();
        let one = p.spot(q).unwrap();
        assert_near((one.at - q).len(), 0.0, 0.003);
        assert_near((one.front.vector() - q.unit()).len(), 0.0, 0.003);
    }
    // the ball ends in a circle of radius 15 at 25.98 mm
    let cap = p.filled(coarse()).unwrap();
    let height = 30.0 - 30.0 * 0.75f64.sqrt();
    assert_near(
        cap.volume(),
        PI * height * height * (30.0 - height / 3.0),
        20.0,
    );
}

#[test]
fn a_patch_follows_curves_inside_of_its_loop() {
    // two arcs that cross in the middle, from side to side of a flat circle
    let ring = circle(20.0, 0.0);
    let arc =
        |from: V3, height: f64| Wire::arc_through(from, v3(0.0, 0.0, height), from * -1.0).unwrap();
    let one = arc(v3(-20.0, 0.0, 0.0), 6.0);
    let two = arc(v3(0.0, -20.0, 0.0), 6.0);
    let p = FreePatch::across(&ring, &along(&[&one, &two])).unwrap();
    for i in 0..41 {
        let at = one.at(f64::from(i) / 40.0).unwrap();
        assert_near((p.spot(at).unwrap().at - at).len(), 0.0, 0.004);
    }
    let cap = p.filled(coarse()).unwrap();
    // near the part of a ball that both arcs lie on, 6 mm high over a circle of 20
    assert_near(cap.volume(), PI * 6.0 * (3.0 * 400.0 + 36.0) / 6.0, 80.0);

    // a guide that passes over another one or ends over the loop
    let over = arc(v3(0.0, -20.0, 0.0), 9.0);
    let e = refusal(FreePatch::across(&ring, &along(&[&one, &over])));
    assert_eq!(e.kind, Crowded);
    let at = e.place.unwrap();
    assert_near((v3(at.x, at.y, 0.0)).len(), 0.0, 0.01);
    let ends = Wire::line(ORIGIN, v3(20.0, 0.0, 5.0)).unwrap();
    let e = refusal(FreePatch::across(&ring, &along(&[&ends])));
    assert_eq!((e.kind, e.place), (Crowded, Some(v3(20.0, 0.0, 5.0))));
    let out = Wire::line(ORIGIN, v3(30.0, 0.0, 0.0)).unwrap();
    let e = refusal(FreePatch::across(&ring, &along(&[&out])));
    assert_eq!(e.kind, Outside);
    assert!(e.place.unwrap().x > 20.0);
}

#[test]
fn loops_that_take_no_patch_are_refused() {
    let across = |w: &Wire, options: &PatchOptions| refusal(FreePatch::across(w, options));
    let open = Wire::lines(&[ORIGIN, v3(10.0, 0.0, 0.0), v3(10.0, 10.0, 0.0)]).unwrap();
    assert_eq!(across(&open, &free()).kind, NotClosed);
    // two sides cross in the middle
    let [a, b, c] = [v3(10.0, 0.0, 0.0), v3(0.0, 10.0, 0.0), v3(10.0, 10.0, 0.0)];
    let eight = Wire::lines(&[ORIGIN, a, b, c, ORIGIN]).unwrap();
    assert_eq!(across(&eight, &free()).kind, Overlaps);
    // seen from the side, a flat loop is a line
    let aside = PatchOptions {
        facing: Some(Direction::X),
        ..free()
    };
    assert_eq!(across(&square(0.0), &aside).kind, Overlaps);
    let bent = square(2.0);
    let outside = v3(12.0, 5.0, 0.0);
    let e = across(&bent, &through(&[outside]));
    assert_eq!((e.kind, e.place), (Outside, Some(outside)));
    for points in [
        vec![v3(5.0, 5.0, 3.0), v3(5.0, 5.001, 6.0)],
        vec![v3(4.0, 0.0, 6.0)],
    ] {
        let e = across(&bent, &through(&points));
        assert_eq!((e.kind, e.place), (Crowded, points.last().copied()));
    }
    // the front of a neighbor leans over, or does not fit to the loop
    let meeting = |front: V3| refusal(FreePatch::meeting(&square(0.0), &free(), |_| toward(front)));
    assert_eq!(meeting(v3(0.0, 0.0, -1.0)).kind, Overhang);
    assert_eq!(meeting(v3(0.3, 0.3, 1.0)).kind, Askew);
    // a steep hill has no room for a thick wall
    let hill = FreePatch::across(&square(0.0), &through(&[v3(5.0, 5.0, 12.0)])).unwrap();
    let e = refusal(hill.with_thickness(6.0, WallSide::Back, coarse()));
    let (TooThick { radius }, Some(at)) = (e.kind, e.place) else {
        panic!("{e}")
    };
    assert!((at.x - 5.0).abs() < 1.0 && (at.y - 5.0).abs() < 1.0 && radius < 3.0);
    assert_eq!(kind_of(hill.down_to(level(1.0), coarse())), BelowFloor);
    let bent = FreePatch::across(&bent, &free()).unwrap();
    let e = refusal(bent.filled(coarse()));
    assert_eq!(e.kind, NotClosed);
    assert!(e.place.is_some());
}

/// Front of a surface that rises toward the middle by a slope of 0.1 to 0.9
fn wave(q: V3, waves: f64) -> Direction {
    let out = v3(q.x, q.y, 0.0).unit();
    let turn = atan2(q.y, q.x) * 180.0 / PI;
    let (_, k) = sin_cos_degrees(waves * turn);
    let slope = 0.5 + 0.4 * k;
    toward(v3(out.x * slope, out.y * slope, 1.0))
}

#[test]
fn a_neighbor_that_turns_between_its_first_places_holds_a_patch_as_well() {
    // the slope goes up and down 6 and 12 times around the circle, so it is the same at regular
    // places
    for waves in [6.0, 12.0] {
        let p = FreePatch::meeting(&circle(20.0, 0.0), &free(), |q| wave(q, waves)).unwrap();
        for j in 0..90 {
            let (s, k) = sin_cos_degrees(4.0 * f64::from(j) + 1.0);
            let at = v3(20.0 * k, 20.0 * s, 0.0);
            let front = p.spot(at).unwrap().front.vector();
            assert!(front.dot(wave(at, waves).vector()) > 0.9995);
        }
    }
    // a corner between two sides has one direction only
    let e = refusal(FreePatch::meeting(&square(0.0), &free(), |q| {
        if q.y < 1e-9 {
            toward(v3(0.0, -0.3, 1.0))
        } else {
            Direction::Z
        }
    }));
    assert_eq!(e.kind, Askew);
}
