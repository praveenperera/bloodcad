//! Rounds along the edges between curved walls, against integrals over the way of the ball

use std::f64::consts::{PI, TAU};

use bloodcad_kernel::trig::{atan2, cos, sin, tan};
use bloodcad_kernel::{
    Affine, Direction, ORIGIN, Path, Profile, RoundOptions, Solid, V3, cone, revolve, v2, v3,
};

use super::support::{
    GAP, MIDDLE, STANDARD, assert_near, assert_no_room, bar, cornered, flat, places_on_edges, rod,
    round, sound, stood,
};

/// The center of a ball that touches a bar around x and a stem along z that it carries
fn ball_at(bar: f64, stem: f64, r: f64, phi: f64) -> V3 {
    let y = (stem + r) * sin(phi);
    let z = -((bar + r) * (bar + r) - y * y).sqrt();
    v3((stem + r) * cos(phi), y, z)
}

/// How far a ray runs until it hits a circle around the origin
fn first_hit([x, y]: [f64; 2], [dx, dy]: [f64; 2], radius: f64) -> f64 {
    let a = dx * dx + dy * dy;
    let b = x * dx + y * dy;
    let under = b * b - a * (x * x + y * y - radius * radius);
    if under < 0.0 || a < 1e-12 {
        1e9
    } else {
        (-b - under.sqrt()) / a
    }
}

/// The volume that a ball of radius `r` leaves between a bar around x and a stem along z,
/// integrated over the path of the ball without any facet
///
/// In the plane square to the path, rays from the center of the ball run on until they hit the bar
/// or the stem
fn round_at_crossing(bar: f64, stem: f64, r: f64) -> f64 {
    let (around, rays) = (360, 400);
    let step = TAU / f64::from(around);
    let mut total = 0.0;
    for i in 0..around {
        let phi = f64::from(i) * step;
        let at = |more: f64| ball_at(bar, stem, r, phi + more);
        let c = at(0.0);
        let speed = (at(1e-3) - at(-1e-3)) * 500.0;
        let bend = (at(1e-3) + at(-1e-3) - c * 2.0) * 1e6;
        let way = speed.unit();
        // how the unit direction of the path changes
        let turn = (bend - way * bend.dot(way)) * (1.0 / speed.len());
        let a = v3(0.0, -c.y, -c.z).unit();
        let b = v3(-c.x, -c.y, 0.0).unit();
        let angle = atan2(a.cross(b).len(), a.dot(b));
        for k in 0..rays {
            let t = (f64::from(k) + 0.5) / f64::from(rays);
            let d = (a * sin((1.0 - t) * angle) + b * sin(t * angle)) * (1.0 / sin(angle));
            let far =
                first_hit([c.y, c.z], [d.y, d.z], bar).min(first_hit([c.x, c.y], [d.x, d.y], stem));
            let slice = speed.len() * (far * far - r * r) / 2.0
                - d.dot(turn) * (far * far * far - r * r * r) / 3.0;
            total += slice * step * angle / f64::from(rays);
        }
    }
    total
}

/// What facets of up to 0.01 mm may change at the foot of a stem. On average they move the round
/// by less than half of that
fn facets(stem: f64, r: f64) -> f64 {
    0.004 * TAU * (stem + r) * 1.5 * r
}

/// A bar around x with a stem that hangs down from it
fn stem_on(radius: f64, stem: f64) -> Solid {
    bar(radius, 80.0, Direction::X)
        .union(&rod(stem, 80.0, v3(0.0, 0.0, -80.0)))
        .unwrap()
}

/// Rounds the foot of three stems on a bar with four radii
fn stems_on(radius: f64) {
    for stem in [3.0, 6.0, 9.0] {
        let s = stem_on(radius, stem);
        for r in [0.5, 2.0, 5.0, 8.0] {
            let made = sound(round(&s, &[v3(stem, 0.0, -radius)], r));
            let exact = round_at_crossing(radius, stem, r);
            assert_near(made.volume() - s.volume(), exact, facets(stem, r));
        }
    }
}

#[test]
fn the_integral_of_a_round_is_right_for_a_flat_plate() {
    // on a bar this wide the foot is almost flat, and Pappus gives the volume
    let r = 2.0;
    let plain = TAU * (5.0 + r * MIDDLE) * GAP * r * r;
    assert_near(round_at_crossing(1e6, 5.0, r), plain, 1e-3);
}

#[test]
fn stems_on_a_bar_of_10_mm_are_rounded() {
    stems_on(10.0);
}

#[test]
fn stems_on_a_bar_of_13_mm_are_rounded() {
    stems_on(13.0);
}

#[test]
fn stems_on_a_bar_of_20_mm_are_rounded() {
    stems_on(20.0);
}

#[test]
fn stems_on_a_bar_of_40_mm_are_rounded() {
    stems_on(40.0);
}

#[test]
fn the_rim_between_a_swelling_bar_and_a_stem_is_rounded() {
    let mut up = Path::start(v2(0.0, -35.0)).unwrap();
    up.line_to(v2(10.0, -35.0)).unwrap();
    up.arc_through(v2(13.0, 0.0), v2(10.0, 35.0)).unwrap();
    up.line_to(v2(0.0, 35.0)).unwrap();
    let half = Profile::new(up.close().unwrap()).unwrap();
    let grip = revolve(&half, 360.0, STANDARD)
        .unwrap()
        .moved(Affine::turn_y(90.0))
        .unwrap()
        .union(&rod(9.0, 50.0, v3(0.0, 0.0, -50.0)))
        .unwrap();
    // the arc has a radius of 205.667 mm, so the bar is a little thinner beside its middle
    let arc = 205.0 + 2.0 / 3.0;
    let rim = v3(9.0, 0.0, arc - 13.0 - (arc * arc - 81.0_f64).sqrt());
    // the volumes with facets of 0.001 mm. The ones on a straight bar are 12% larger
    for (r, want) in [
        (0.2, 0.2183),
        (0.5, 1.3657),
        (2.0, 21.583),
        (4.0, 84.143),
        (8.0, 320.67),
    ] {
        let made = sound(round(&grip, &[rim], r));
        assert_near(made.volume() - grip.volume(), want, facets(9.0, r));
    }
}

#[test]
fn a_stem_nearly_as_wide_as_its_bar_is_rounded() {
    // the two faces meet almost flat at the sides of the bar, where the edge bends tightly
    for (stem, r) in [(9.5, 0.5), (9.7, 0.5), (9.7, 5.0), (9.9, 2.0), (9.95, 5.0)] {
        let s = stem_on(10.0, stem);
        let made = sound(round(&s, &[v3(stem, 0.0, -10.0)], r));
        assert_eq!(made.shell_count(), 1);
        let exact = round_at_crossing(10.0, stem, r);
        assert_near(made.volume() - s.volume(), exact, facets(stem, r));
    }
    // two of the same width go over into each other at the sides, where a ball has no room
    let same = stem_on(10.0, 10.0);
    assert_no_room(round(&same, &[v3(10.0, 0.0, -10.0)], 2.0));
}

#[test]
fn a_round_runs_on_over_a_shallow_crease() {
    // the top falls by some mm from 1 mm beside the edge on
    for fall in [0.5, 3.0] {
        let turn = Affine::turn_y(-atan2(fall, 19.0).to_degrees());
        let over = cornered(60.0, 60.0, 30.0, v3(-60.0, -30.0, 0.0))
            .moved(turn.then(Affine::shift(v3(19.0, 0.0, 20.0))))
            .unwrap();
        let s = stood(20.0, 10.0, 20.0).cut(&over).unwrap();
        let edge = [v3(20.0, 5.0, 20.0)];
        // 1 mm on the flat part, and 1 mm down the slope
        let slope = (19.0 * 19.0 + fall * fall).sqrt();
        let gone = 10.0 * (1.0 + 19.0 / slope + 0.5 * fall / slope);
        let cut = sound(flat(&s, &edge, 2.0));
        assert_near(s.volume() - cut.volume(), gone, 1e-6);
        let made = sound(round(&s, &edge, 2.0));
        assert!(made.volume() > cut.volume() && made.volume() < s.volume() - 8.0);
    }
    let band = cone(19.0, 20.0, 10.0, RoundOptions::default())
        .unwrap()
        .union(&rod(20.0, 1.0, v3(0.0, 0.0, 10.0)))
        .unwrap();
    let made = sound(round(&band, &[v3(20.0, 0.0, 11.0)], 2.0));
    assert_eq!(made.shell_count(), 1);
    // the ball touches the cone, whose side meets the top 0.1 mm outside of the band at an angle a
    // little below 90 degrees. The band itself lacks the sliver between
    let corner = PI / 2.0 - atan2(1.0, 10.0);
    let area = 4.0 * (1.0 / tan(corner / 2.0) - (PI - corner) / 2.0) - 0.05;
    let gone = band.volume() - made.volume();
    assert_near(gone, TAU * (20.0 - 2.0 * MIDDLE) * area, 0.02 * gone);
}

/// A pipe of 24 mm with an arm of 18 mm that leans over by some degrees, and the edges between them
fn leaning_arm(degrees: f64) -> (Solid, Vec<V3>) {
    let arm = rod(9.0, 50.0, ORIGIN)
        .moved(Affine::turn_y(degrees))
        .unwrap();
    let s = bar(12.0, 80.0, Direction::X).union(&arm).unwrap();
    // the crotch lies on the pipe, away from its ends and from the end of the arm
    let crotch = places_on_edges(&s, |p| {
        p.x.abs() < 39.0 && (v3(0.0, p.y, p.z).len() - 12.0).abs() < 0.1
    });
    (s, crotch)
}

#[test]
fn a_round_that_would_come_back_into_itself_is_refused() {
    // in the narrow side of the crotch a large ball turns on the spot and cuts into its own round
    let (slanted, crotch) = leaning_arm(45.0);
    assert_no_room(round(&slanted, &crotch, 8.0));
    // a smaller one fits, and so does a large one around an arm that stands upright
    let made = sound(round(&slanted, &crotch, 5.0));
    assert!(made.volume() > slanted.volume() + 100.0);
    let (upright, foot) = leaning_arm(0.0);
    let made = sound(round(&upright, &foot, 5.0));
    let exact = round_at_crossing(12.0, 9.0, 5.0);
    assert_near(made.volume() - upright.volume(), exact, facets(9.0, 5.0));
    assert!(exact > 4.0 * PI);
}
