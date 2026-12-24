use std::f64::consts::{PI, TAU};

use bloodcad_kernel::{
    Affine2, BoxPosition, DetailErrorKind,
    DetailErrorKind::{OffFace, OverlapsItself, ThroughWall, TooDeep, TooSteep},
    Direction, END_FACE, FaceNumber, Loop, ORIGIN, Path, Profile, RingOptions, START_FACE, Solid,
    Surface, Tolerance, V2, V3, block, revolve, torus,
    trig::{asin, hypot, sin, sin_cos, sin_cos_degrees},
    v2, v3,
};

use super::made::{
    assert_one_body, assert_sound, ball_fine, bar, bar_at, corners, cube, engrave_fault, radius_of,
    raise_fault, standing,
};
use crate::support::{assert_at, assert_near};

const PLAIN: Tolerance = Tolerance::STANDARD;

fn spot(center: V2, radius: f64, degrees: f64) -> V2 {
    let (s, c) = sin_cos_degrees(degrees);
    center + v2(radius * c, radius * s)
}

/// An arc around a point of the sketch, turned around the z axis
struct Barrel {
    center: V2,
    radius: f64,
    /// The angles at the ends in degrees
    ends: [f64; 2],
}

impl Barrel {
    /// The material lies towards the axis, up to 1 mm from it
    fn build(&self, tolerance: Tolerance) -> Solid {
        let [low, high] = self.ends;
        let at = |degrees: f64| spot(self.center, self.radius, degrees);
        let (first, last) = (at(low), at(high));
        let mut side = Path::start(v2(1.0, first.y)).unwrap();
        side.line_to(first)
            .unwrap()
            .arc_through(at(0.5 * (low + high)), last)
            .unwrap()
            .line_to(v2(1.0, last.y))
            .unwrap();
        turned(side, tolerance)
    }
}

fn barrel(x: f64, radius: f64, ends: [f64; 2]) -> Solid {
    let center = v2(x, 0.0);
    Barrel {
        center,
        radius,
        ends,
    }
    .build(PLAIN)
}

fn turned(side: Path, tolerance: Tolerance) -> Solid {
    let outline = Profile::new(side.close().unwrap()).unwrap();
    revolve(&outline, 360.0, tolerance).unwrap()
}

/// The space between two radii around the middle of a tube, over a turn around the axis and between
/// two angles
fn space(ring: f64, turn: f64, angles: [f64; 2], radii: [f64; 2]) -> f64 {
    let ([from, to], [low, high]) = (angles, radii);
    let flat = ring * (high * high - low * low) / 2.0 * (to - from);
    let bent = (cube(high) - cube(low)) / 3.0 * (sin(to) - sin(from));
    (turn * (flat + bent)).abs()
}

#[test]
fn a_drawing_goes_nearly_all_the_way_around_a_barrel_until_its_ends_meet() {
    let fine = Tolerance::new(0.001, 5.0).unwrap();
    let part = Barrel {
        center: v2(5.0, 0.0),
        radius: 20.0,
        ends: [-30.0, 30.0],
    }
    .build(fine);
    let on = standing(&part, v3(0.0, -25.0, 0.0));
    let around = TAU * 25.0;
    let band = part
        .raised(&[bar(around - 0.3, 4.0)], &on, 0.5, fine)
        .unwrap();
    // a ring at a mean radius of 25.25 mm. It is as wide outside as on the barrel, so it widens with
    // both of its radii
    let wanted = 4.0 * 0.5 * (around - 0.3) * (25.25 / 25.0) * (20.25 / 20.0);
    assert_near(band.volume() - part.volume(), wanted, 1.0);
    assert_one_body(&band, &part);
    let closed = raise_fault(&part, bar(around, 4.0), &on, 0.5);
    assert_eq!(closed.0, OverlapsItself);
}

/// The largest distance of a corner of one face from the surface that the face names
fn worst_miss(s: &Solid, face: FaceNumber) -> f64 {
    let surface = s.surface(face).unwrap();
    let miss = |p: V3| {
        // the axis of all these parts is that of the sketch
        let seen = v2(radius_of(p), p.z);
        match surface {
            Surface::Torus {
                axis,
                ring_radius,
                tube_radius,
                ..
            } => ((seen - v2(ring_radius, axis.through.z)).len() - tube_radius).abs(),
            Surface::Turned { axis, curve, off } => {
                let on_curve = seen - v2(0.0, axis.through.z);
                (curve.nearest(on_curve).distance - off.abs()).abs()
            }
            _ => f64::INFINITY,
        }
    };
    corners(s, face)
        .into_iter()
        .fold(0.0, |worst, p| worst.max(miss(p)))
}

/// A barrel, a waist or a part of a ring, with a place on its arc
struct Bulge {
    ring: f64,
    radius: f64,
    at: f64,
    ends: [f64; 2],
    /// 1 where the material lies around the middle of the arc
    side: f64,
}

const BULGES: [Bulge; 4] = [
    Bulge {
        ring: -6.0,
        radius: 39.0,
        at: 5.0,
        ends: [-20.0, 20.0],
        side: 1.0,
    },
    Bulge {
        ring: 4.0,
        radius: 8.0,
        at: -20.0,
        ends: [-70.0, 70.0],
        side: 1.0,
    },
    Bulge {
        ring: 30.0,
        radius: 18.0,
        at: 170.0,
        ends: [215.0, 145.0],
        side: -1.0,
    },
    Bulge {
        ring: 22.0,
        radius: 6.0,
        at: 200.0,
        ends: [260.0, 100.0],
        side: -1.0,
    },
];

#[test]
fn a_block_on_a_barrel_a_waist_and_a_ring_has_its_exact_volume_and_an_even_depth() {
    let (wide, tall) = (5.0, 4.0);
    for b in &BULGES {
        let center = v2(b.ring, 3.0);
        let part = Barrel {
            center,
            radius: b.radius,
            ends: b.ends,
        }
        .build(ball_fine());
        let p = spot(center, b.radius, b.at);
        let on = standing(&part, v3(0.0, -p.x, p.y));
        let (half, middle) = (tall / b.radius / 2.0, b.at * PI / 180.0);
        let area = [bar(wide, tall)];
        for (height, made) in [
            (0.8, part.raised(&area, &on, 0.8, ball_fine())),
            (-0.8, part.engraved(&area, &on, 0.8, None, ball_fine())),
        ] {
            let solid = made.unwrap();
            let far = b.radius + b.side * height;
            let angles = [middle - half, middle + half];
            let wanted = space(b.ring, wide / p.x, angles, [b.radius, far]);
            // facets of both surfaces may be off by 0.004 mm
            let changed = (solid.volume() - part.volume()).abs();
            assert_near(changed, wanted, wide * tall * 0.0088);
            let face = if height > 0.0 { END_FACE } else { START_FACE }.behind(&part);
            let reach = |p: V3| hypot(radius_of(p) - b.ring, p.z - 3.0);
            for c in corners(&solid, face) {
                assert_near(reach(c), far, 0.0045);
            }
            // a corner of the drawing lies on the surface that the face names
            let corner = on.place(v2(2.5, 2.0), height);
            assert_near(reach(corner), far, 1e-6);
            match solid.surface(face).unwrap() {
                Surface::Torus {
                    tube_radius,
                    ring_radius,
                    hollow,
                    ..
                } => {
                    assert_near(tube_radius, far, 1e-9);
                    assert_near(ring_radius, b.ring, 1e-9);
                    assert_eq!(hollow, b.side < 0.0);
                }
                Surface::Turned { off, .. } => assert_near(off, height, 1e-9),
                other => panic!("the face became {other:?}"),
            }
            assert!(worst_miss(&solid, face) < 0.0045);
            assert_one_body(&solid, &part);
        }
    }
}

/// A vase of two Bezier curves and a round shoulder that go on into each other, 60 mm high
fn vase() -> Solid {
    let mut side = Path::start(v2(1.0, 0.0)).unwrap();
    side.line_to(v2(15.0, 0.0))
        .unwrap()
        .cubic_to(v2(19.0, 6.0), v2(24.0, 12.0), v2(24.0, 22.0))
        .unwrap()
        .cubic_to(v2(24.0, 34.0), v2(14.0, 36.0), v2(14.0, 48.0))
        .unwrap()
        .line_to(v2(14.0, 60.0))
        .unwrap()
        .line_to(v2(1.0, 60.0))
        .unwrap();
    turned(side, PLAIN)
}

/// How far a turned face lies from its curve
#[track_caller]
fn off_of(s: &Solid, face: FaceNumber) -> f64 {
    match s.surface(face) {
        Some(Surface::Turned { off, .. }) => off,
        other => panic!("the face is {other:?}"),
    }
}

#[test]
fn a_drawing_goes_on_over_all_smooth_faces_of_a_vase() {
    let vase = vase();
    let floor = START_FACE.behind(&vase);
    // from the belly across the waist up to the straight neck
    let on = standing(&vase, v3(0.0, -24.0, 21.0));
    let stripe = [bar(3.0, 20.0)];
    let up = vase.raised(&stripe, &on, 0.7, PLAIN).unwrap();
    let down = vase.engraved(&stripe, &on, 0.7, None, PLAIN).unwrap();
    assert_one_body(&up, &vase);
    assert_one_body(&down, &vase);
    assert_eq!(down.surface(floor), Some(Surface::Free));
    let short = vase
        .engraved(&[bar(4.0, 4.0)], &on, 0.5, None, PLAIN)
        .unwrap();
    assert_eq!(short.surface(floor), Some(Surface::Free));
    // on the lower curve alone, the floor knows its curve
    let belly = standing(&vase, on.place(v2(0.0, -8.0), 0.0));
    let made = vase
        .engraved(&[bar(4.0, 4.0)], &belly, 0.5, None, PLAIN)
        .unwrap();
    assert_near(off_of(&made, floor), -0.5, 1e-9);
    assert!(worst_miss(&made, floor) < 0.011);
    // a second drawing goes into the floor of the first
    let below = standing(&made, belly.place(v2(0.0, 0.0), -0.5));
    let deeper = made
        .engraved(&[bar(2.0, 2.0)], &below, 0.5, None, PLAIN)
        .unwrap();
    assert_near(off_of(&deeper, START_FACE.behind(&made)), -1.0, 1e-9);
    assert_sound(&deeper);
}

#[test]
fn a_place_on_a_turned_face_keeps_lengths_along_the_curve_and_around_its_own_circle() {
    let part = barrel(-6.0, 39.0, [-25.0, 25.0]);
    let place = v3(0.0, -33.0, 0.0);
    let on = standing(&part, place);
    assert_near(on.turn_length().unwrap(), TAU * 33.0, 1e-6);
    assert_eq!(on.bend(), None);
    // 6.6 mm to the right are 0.2 radians, and 7.8 mm up are 0.2 radians of the arc
    let (s, c) = sin_cos(0.2);
    let right = on.place(v2(6.6, 0.0), 0.0);
    assert_at(right, v3(33.0 * s, -33.0 * c, 0.0), 1e-7);
    let up = on.place(v2(0.0, 7.8), 1.0);
    assert_at(up, v3(0.0, -(40.0 * c - 6.0), 40.0 * s), 1e-7);
    assert!((on.point(up) - v2(0.0, 7.8)).len() < 1e-6);
    // a skin that is upside down turns the drawing by half a turn, and one on its side by a quarter
    let over = part.skin_at(place, Direction::Z.reversed()).unwrap();
    assert_at(over.place(v2(-6.6, 0.0), 0.0), right, 1e-9);
    let aside = part.skin_at(place, Direction::X).unwrap();
    assert_at(aside.place(v2(0.0, 6.6), 0.0), right, 1e-9);
}

#[test]
fn drawings_that_do_not_fit_a_turned_face_are_refused() {
    let part = barrel(4.0, 10.0, [-80.0, 80.0]);
    let place = v3(0.0, -14.0, 0.0);
    let on = standing(&part, place);
    // the circle is 1.25 times shorter where the cosine is 0.72, which is 0.7670 radians up
    let tall = part.raised(&[bar(2.0, 15.2)], &on, 0.5, PLAIN).unwrap();
    assert_one_body(&tall, &part);
    let raise = |x: f64, y: f64| raise_fault(&part, bar(x, y), &on, 0.5);
    let (kind, steep) = raise(2.0, 15.5);
    assert_eq!(kind, TooSteep);
    assert_near(radius_of(steep.unwrap()), 14.0 / 1.25, 0.2);
    assert_eq!(raise(90.0, 2.0).0, OverlapsItself);
    assert_eq!(engrave_fault(&part, bar(2.0, 2.0), &on, 10.0).0, TooDeep);
    let e = part
        .engraved(&[bar(2.0, 2.0)], &on, 2.0, Some(1.5), PLAIN)
        .unwrap_err();
    assert_eq!(e.kind, ThroughWall);
    let short = barrel(4.0, 10.0, [-20.0, 20.0]);
    let on = standing(&short, place);
    assert_eq!(engrave_fault(&short, bar(2.0, 8.0), &on, 0.5).0, OffFace);
}

#[test]
fn a_slot_goes_through_the_wall_of_a_hollow_barrel() {
    let part = barrel(-6.0, 39.0, [-20.0, 20.0])
        .cut(&barrel(-6.0, 36.5, [-25.0, 25.0]))
        .unwrap();
    let on = standing(&part, v3(0.0, -33.0, 0.0));
    let open = part.pierced(&[bar(6.0, 10.0)], &on, PLAIN).unwrap();
    // one more hole through the wall, on top of the one along the axis
    assert_sound(&open);
    assert_eq!(open.euler(), part.euler() - 2);
    assert_eq!(open.shell_count(), part.shell_count());
    let half = 5.0 / 39.0;
    let wanted = space(-6.0, 6.0 / 33.0, [-half, half], [36.5, 39.0]);
    assert_near(part.volume() - open.volume(), wanted, 60.0 * 0.03);
}

#[test]
fn a_drawing_goes_over_the_far_side_of_a_tube_but_not_into_itself() {
    let options = RingOptions {
        tolerance: Tolerance::new(0.002, 5.0).unwrap(),
        ..RingOptions::default()
    };
    let ring = torus(10.0, 1.0, options).unwrap();
    let on = standing(&ring, v3(11.0, 0.0, 0.0));
    // 5 of the 6.28 mm around the tube
    let band = ring.raised(&[bar(2.0, 5.0)], &on, 0.3, PLAIN).unwrap();
    let wanted = space(10.0, 2.0 / 11.0, [-2.5, 2.5], [1.0, 1.3]);
    assert_near(band.volume() - ring.volume(), wanted, 0.03 * wanted);
    assert_sound(&band);
    let refused = raise_fault(&ring, bar(2.0, 6.3), &on, 0.3);
    assert_eq!(refused.0, OverlapsItself);
}

/// A bottle whose side goes on into a straight neck at a height of 10 mm
fn bottle() -> Solid {
    let mut side = Path::start(v2(0.0, 0.0)).unwrap();
    side.line_to(v2(10.0, 0.0))
        .unwrap()
        .cubic_to(v2(10.0, 5.0), v2(12.0, 5.0), v2(12.0, 10.0))
        .unwrap()
        .line_to(v2(12.0, 20.0))
        .unwrap()
        .line_to(v2(0.0, 20.0))
        .unwrap();
    turned(side, PLAIN)
}

#[test]
fn a_drawing_goes_from_a_cylinder_on_to_its_smooth_neighbor() {
    let bottle = bottle();
    let top = END_FACE.behind(&bottle);
    let on = standing(&bottle, v3(12.0, 0.0, 12.0));
    let up = bottle.raised(&[bar(2.0, 8.0)], &on, 0.5, PLAIN).unwrap();
    // 16 mm², less where the neighbor gets narrower, and a little more farther out
    let wanted = 16.0 * 0.5 * (1.0 + 0.25 / 12.0);
    assert_near(up.volume() - bottle.volume(), wanted, 0.15);
    assert_sound(&up);
    assert_eq!(up.surface(top), Some(Surface::Free));
    // the same place from the other side of the edge gives the same letters
    let from_below = standing(&bottle, on.place(v2(0.0, -3.0), 0.0));
    let area = [bar_at(2.0, 8.0, (0.0, 3.0))];
    let same = bottle.raised(&area, &from_below, 0.5, PLAIN).unwrap();
    assert_near(same.volume(), up.volume(), 0.05);
    // within the neck nothing changes
    let short = bottle.raised(&[bar(2.0, 3.0)], &on, 0.5, PLAIN).unwrap();
    let Some(Surface::Cylinder { radius, .. }) = short.surface(top) else {
        panic!("the neck lost its cylinder");
    };
    assert_near(radius, 12.5, 1e-9);
}

#[test]
fn a_skin_over_a_whole_face_ends_where_the_face_was_cut() {
    let vase = barrel(-6.0, 26.0, [-60.0, 60.0]);
    let place = v3(20.0, 0.0, 0.0);
    let whole = vase.whole_skin_at(place, Direction::Z).unwrap();
    assert_near(whole.length, 26.0 * 120.0 * PI / 180.0, 1e-6);
    let middle = BoxPosition::Center(v3(0.0, 0.0, -5.0));
    let part = vase
        .intersect(&block(v3(60.0, 60.0, 30.0), middle).unwrap())
        .unwrap();
    let on = part.whole_skin_at(place, Direction::Z).unwrap();
    let reach = asin(20.0 / 26.0) + asin(10.0 / 26.0);
    assert_near(on.length, 26.0 * reach, 0.01);
    let end = |half: f64| on.skin.place(v2(0.0, half * on.length), 0.0).z;
    assert_near(end(0.5), 10.0, 0.01);
    assert_near(end(-0.5), -20.0, 0.01);
}

#[test]
fn a_skin_does_not_close_where_a_ring_was_cut() {
    let outline = Loop::ellipse(4.0, 6.0)
        .unwrap()
        .moved(Affine2::shift(20.0, 0.0))
        .unwrap();
    let ring = revolve(&Profile::new(outline).unwrap(), 360.0, PLAIN).unwrap();
    let place = v3(24.0, 0.0, 0.0);
    let all = ring.whole_skin_at(place, Direction::Z).unwrap().length;
    let middle = BoxPosition::Center(v3(0.0, 0.0, 7.0));
    let part = ring
        .intersect(&block(v3(80.0, 80.0, 20.0), middle).unwrap())
        .unwrap();
    let left = part.whole_skin_at(place, Direction::Z).unwrap().length;
    // half of the ring is above the middle, and the rest reaches down to z = -3 on both sides
    assert!(all > 31.0, "{all}");
    assert!(left > 0.5 * all + 6.0 && left < 0.5 * all + 7.5, "{left}");
}

#[test]
fn a_skin_over_a_whole_ball_runs_from_pole_to_pole() {
    let part = super::made::ball(10.0, PLAIN);
    let whole = part
        .whole_skin_at(v3(0.0, -10.0, 0.0), Direction::Z)
        .unwrap();
    assert_near(whole.length, 10.0 * PI, 1e-9);
    // a band around the middle, but for a gap on the far side
    let band = [bar(TAU * 10.0 - 1.0, 6.0)];
    let s = part.raised(&band, &whole.skin, 0.5, PLAIN).unwrap();
    assert_one_body(&s, &part);
    let far = bar(2.0, 14.0);
    let e = part.raised(&[far], &whole.skin, 0.5, PLAIN).unwrap_err();
    assert_eq!(e.kind, DetailErrorKind::TooSteep);
    assert_ne!(e.spot(), Some(ORIGIN));
}
