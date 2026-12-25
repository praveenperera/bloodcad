//! What a refusal says about the size that fits

use std::f64::consts::TAU;

use feruscad_kernel::{
    DetailError,
    DetailErrorKind::{OverlapsItself, TooSteep},
    Direction, MOST_STRETCH, Plane, RingOptions, Room, Skin, Solid, Tolerance, torus,
    trig::{acos, cos},
    v3,
};

use super::made::{ball, bar, bar_at, disk, pointed, standing, upright};
use crate::support::assert_near;

const PLAIN: Tolerance = Tolerance::STANDARD;

/// Raises a bar of a length, a little below the most that fits, a little above it, and far above
#[track_caller]
fn length_that_fits(part: &Solid, on: &Skin, is_upright: bool, far: f64) -> f64 {
    let raise = |long: f64| {
        let area = if is_upright {
            bar(2.0, long)
        } else {
            bar(long, 2.0)
        };
        part.raised(&[area], on, 0.5, PLAIN)
    };
    let e = raise(far).unwrap_err();
    assert_eq!(e.kind, OverlapsItself);
    let Some(Room::Length { found, most }) = e.room else {
        panic!("{e:?}")
    };
    assert_near(found, far, 1e-9);
    assert!(raise(most - 1e-6).unwrap().volume() > part.volume());
    assert_eq!(raise(most + 1e-6).unwrap_err().kind, OverlapsItself);
    most
}

#[test]
fn a_drawing_around_a_part_hears_how_long_it_may_be() {
    let rod = upright(10.0, 20.0);
    let on = standing(&rod, v3(10.0, 0.0, 10.0));
    // the ends keep 0.001 mm apart at the surface, or 0.0001 of a turn
    let most = length_that_fits(&rod, &on, false, 70.0);
    assert_near(most, TAU * 10.0, 0.0011);
    assert!(most < on.turn_length().unwrap());
    let ring = torus(20.0, 6.0, RingOptions::default()).unwrap();
    let on = standing(&ring, v3(26.0, 0.0, 0.0));
    assert_near(
        length_that_fits(&ring, &on, false, 180.0),
        TAU * 26.0,
        0.003,
    );
    // the long way through the hole of a thin one
    let thin = torus(10.0, 1.0, RingOptions::default()).unwrap();
    let on = standing(&thin, v3(11.0, 0.0, 0.0));
    assert_near(length_that_fits(&thin, &on, true, 7.0), TAU, 0.0011);
}

#[test]
fn a_drawing_that_closes_the_circle_with_another_hears_the_length_of_both() {
    let rod = upright(10.0, 20.0);
    let on = standing(&rod, v3(10.0, 0.0, 10.0));
    let areas = [
        bar_at(32.0, 2.0, (-15.5, 3.0)),
        bar_at(32.0, 2.0, (15.5, -3.0)),
    ];
    let e = rod.raised(&areas, &on, 0.5, PLAIN).unwrap_err();
    let Some(Room::Length { found, most }) = e.room else {
        panic!("{e:?}")
    };
    assert_near(found, 63.0, 1e-9);
    assert_near(most, TAU * 10.0, 0.0011);
}

#[test]
fn a_drawing_around_a_cone_has_no_single_length() {
    let tip = pointed(20.0, 4.0, 16.0, PLAIN);
    let on = standing(&tip, v3(12.0, 0.0, 8.0));
    // a square over the tip, which the cone does not reach
    let over = bar_at(4.0, 4.0, (0.0, 12.0 * 2.0_f64.sqrt()));
    let e = tip.raised(&[over], &on, 0.5, PLAIN).unwrap_err();
    assert_eq!((e.kind, e.room), (OverlapsItself, None));
}

fn stretch_of(e: DetailError) -> (f64, f64) {
    assert_eq!(e.kind, TooSteep);
    match e.room {
        Some(Room::Stretch { found, most }) => (found, most),
        _ => panic!("{e:?}"),
    }
}

#[test]
fn a_drawing_where_a_part_curves_away_hears_how_far_it_may_reach() {
    let part = ball(10.0, PLAIN);
    let on = standing(&part, v3(10.0, 0.0, 0.0));
    let raise = |radius: f64| part.raised(&[disk(radius)], &on, 0.5, PLAIN);
    let e = raise(14.0).unwrap_err();
    let Some(Room::Reach { found, most }) = e.room else {
        panic!("{e:?}")
    };
    assert_near(found, 14.0, 1e-9);
    assert_near(most, 11.31, 1e-9);
    assert!(raise(most - 1e-6).is_ok());
    assert_eq!(raise(most + 1e-6).unwrap_err().kind, TooSteep);

    // 12 mm up along the tube the circle around the axis is shorter by a third of the tube
    let ring = torus(20.0, 6.0, RingOptions::default()).unwrap();
    let on = standing(&ring, v3(26.0, 0.0, 0.0));
    let e = ring.raised(&[bar(2.0, 24.0)], &on, 0.5, PLAIN).unwrap_err();
    let (found, most) = stretch_of(e);
    let there = 20.0 + 6.0 * cos(2.0);
    assert_near(found, 26.0 / there, 1e-3);
    assert_near(most, MOST_STRETCH, 0.0);
    // the longest bar that stays above 26 / 1.25 = 20.8
    let long = 2.0 * 6.0 * acos(0.8 / 6.0);
    let fits = ring.raised(&[bar(2.0, long - 0.02)], &on, 0.5, PLAIN);
    assert!(fits.is_ok());
}

#[test]
fn a_projection_hears_how_much_the_surface_stretches_it() {
    let part = ball(10.0, PLAIN);
    let front = Plane::facing(v3(30.0, 0.0, 0.0), Direction::X).unwrap();
    let raise = |most: f64| part.raised_along(&[disk(8.0)], front, 0.5, most, PLAIN);
    let (found, most) = stretch_of(raise(1.5).unwrap_err());
    assert_near(most, 1.5, 0.0);
    // the edge leans by the angle whose cosine is 0.6, and the facet around it a little more
    assert!(found > 1.0 / 0.6 && found < 1.0 / 0.55, "{found}");
    assert_near(raise(found).unwrap().longest_stretch, found, 1e-12);
}
