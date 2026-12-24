//! Walls and offsets around the tips of cones

use std::f64::consts::PI;

use bloodcad_kernel::trig::atan2;
use bloodcad_kernel::{BoxPosition, ORIGIN, RoundOptions, Solid, V3, block, cone, v3};

use super::support::{STANDARD, assert_near, centered, cornered, shaped, sound};

fn cone_at(bottom: f64, top: f64, height: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cone(bottom, top, height, options).unwrap()
}

#[test]
fn a_pointed_cone_shrinks_and_can_be_hollow() {
    let s = cone_at(10.0, 0.0, 20.0, ORIGIN);
    // 1 mm from sides that rise by 2 for each mm, the tip comes down by the root of 5
    let made = sound(s.offset(-1.0, STANDARD));
    assert_near(made.bounds().high.z, 20.0 - 5.0_f64.sqrt(), 1e-6);
    assert_near(made.bounds().low.z, 1.0, 1e-9);
    let height = 19.0 - 5.0_f64.sqrt();
    let room = PI * height * height * height / 12.0;
    assert_near(made.volume(), room, 0.004 * room);
    let hollow = s.hollow(1.0, STANDARD).unwrap();
    assert_eq!(hollow.shell_count(), 2);
    assert_near(hollow.volume(), s.volume() - made.volume(), 1e-6);
}

/// Volume of a cone together with all points within `d` of it, by the formula of Steiner for convex
/// solids
fn grown_cone(r: f64, h: f64, d: f64) -> f64 {
    let slant = (r * r + h * h).sqrt();
    let rim = PI * r * (PI / 2.0 + atan2(r, h));
    PI * r * r * h / 3.0
        + PI * r * (r + slant) * d
        + (rim + PI * h) * d * d
        + 4.0 / 3.0 * PI * d * d * d
}

#[test]
fn a_pointed_cone_grows_a_ball_at_its_tip() {
    let grown = shaped(cone_at(10.0, 0.0, 20.0, ORIGIN).offset(1.0, STANDARD), 1, 2);
    assert_near(grown.bounds().high.z, 21.0, 1e-6);
    assert_near(grown.bounds().low.z, -1.0, 1e-6);
    assert_near(grown.volume(), grown_cone(10.0, 20.0, 1.0), 8.0);
    let upside_down = sound(cone_at(0.0, 10.0, 20.0, ORIGIN).offset(1.0, STANDARD));
    assert_near(upside_down.volume(), grown.volume(), 1e-3);
    assert_near(upside_down.bounds().low.z, -1.0, 1e-6);
    let flat = sound(cone_at(10.0, 0.0, 3.0, ORIGIN).offset(2.0, STANDARD));
    assert_near(flat.bounds().high.z, 5.0, 1e-6);
    assert_near(flat.volume(), grown_cone(10.0, 3.0, 2.0), 6.0);
}

#[test]
fn a_cone_that_is_cut_through_its_tip_grows_a_ball_there_too() {
    let part = cone_at(10.0, 0.0, 20.0, ORIGIN)
        .cut(&cornered(30.0, 30.0, 30.0, v3(0.0, 0.0, -1.0)))
        .unwrap();
    let made = shaped(part.offset(1.0, STANDARD), 1, 2);
    assert_near(made.bounds().high.z, 21.0, 1e-6);
}

#[test]
fn a_pointed_pit_grows_a_ball_at_its_tip() {
    // the pit from z = -2 on, as a cone 1 mm larger up to where the ball around its tip takes over
    let around = block(
        v3(30.0, 30.0, 30.0),
        BoxPosition::Center(v3(0.0, 0.0, 12.0)),
    )
    .unwrap();
    let pit = around
        .cut(&cone_at(10.0, 0.0, 20.0, v3(0.0, 0.0, -3.0)))
        .unwrap();
    let made = shaped(pit.offset(-1.0, STANDARD), 1, 2);
    let lean = 5.0_f64.sqrt();
    let (foot, neck, cap) = (9.5 + lean / 2.0, 2.0 / lean, 1.0 - 1.0 / lean);
    let trunk = PI * (19.0 + 1.0 / lean) / 3.0 * (foot * foot + foot * neck + neck * neck);
    let gone = trunk + PI * cap * cap * (3.0 - cap) / 3.0;
    assert_near(
        made.volume(),
        centered(28.0, 28.0, 28.0).volume() - gone,
        5.0,
    );
}
