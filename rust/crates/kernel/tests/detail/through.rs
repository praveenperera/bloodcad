use std::f64::consts::{PI, TAU};

use bloodcad_kernel::{
    DetailErrorKind::{self, Blocked, OffFace, OverlapsItself, TooDeep},
    Direction, Profile, RingOptions, Skin, Solid, Tolerance, V3, torus,
    trig::cos,
    v3,
};

use super::made::{
    assert_sound, ball, ball_fine, bar, bar_at, cube, disk, fine, pointed, post, radius_of,
    standing, upright,
};
use crate::support::{around, assert_near, stood};

const PLAIN: Tolerance = Tolerance::STANDARD;

/// A tube of 4 mm around 11 mm
fn tube() -> Solid {
    post(15.0, 30.0, 0.0, fine())
        .cut(&post(11.0, 40.0, -5.0, fine()))
        .unwrap()
}

#[test]
fn a_slot_through_a_tube_takes_one_wall_and_has_its_exact_volume() {
    let tube = tube();
    // from outside and from inside. Through 4 mm the slot changes its width with the radius
    for radius in [15.0, 11.0] {
        let on = standing(&tube, v3(0.0, -radius, 15.0));
        let s = tube.pierced(&[bar(12.0, 5.0)], &on, fine()).unwrap();
        let wanted = 5.0 * 12.0 / radius * (15.0 * 15.0 - 11.0 * 11.0) / 2.0;
        assert_near(tube.volume() - s.volume(), wanted, 60.0 * 0.0022);
        // a tube with a hole in its wall has two handles
        assert_eq!((s.shell_count(), s.euler()), (1, -2));
        assert_sound(&s);
    }
}

#[test]
fn a_hole_through_a_hollow_ball_has_its_exact_volume() {
    let shell = ball(12.0, ball_fine())
        .cut(&ball(9.0, ball_fine()))
        .unwrap();
    let on = standing(&shell, v3(0.0, -12.0, 0.0));
    let s = shell.pierced(&[disk(3.0)], &on, ball_fine()).unwrap();
    // a cone of a quarter of a radian from the center
    let angle = TAU * (1.0 - cos(0.25));
    let wanted = angle * (cube(12.0) - cube(9.0)) / 3.0;
    assert_near(shell.volume() - s.volume(), wanted, 28.0 * 0.0088);
    assert_eq!(s.euler(), 2);
    assert_sound(&s);
}

#[test]
fn a_hole_through_a_funnel_and_a_plate_leaves_one_part_with_one_more_handle() {
    let funnel = pointed(20.0, 10.0, 24.0, fine())
        .cut(&post(8.0, 30.0, -2.0, fine()))
        .unwrap();
    let on = standing(&funnel, v3(0.0, -15.0, 12.0));
    let s = funnel.pierced(&[disk(3.0)], &on, fine()).unwrap();
    assert_eq!((s.shell_count(), s.euler()), (1, -2));
    assert_sound(&s);
    let plate = stood(20.0, 20.0, 3.0);
    let top = plate.skin_at(v3(10.0, 10.0, 3.0), Direction::Y).unwrap();
    let s = plate.pierced(&[disk(3.0)], &top, fine()).unwrap();
    assert_near(plate.volume() - s.volume(), 27.0 * PI, 0.05);
    assert_eq!(s.euler(), 0);
}

#[track_caller]
fn fault(s: &Solid, on: &Skin, area: Profile) -> (DetailErrorKind, V3) {
    let e = s.pierced(&[area], on, PLAIN).unwrap_err();
    (e.kind, e.spot().unwrap())
}

#[test]
fn a_hole_ends_in_the_space_behind_the_wall_and_leaves_the_core() {
    // a core of 6 mm in the tube, 5 mm behind its wall
    let ends = upright(12.0, 2.0);
    let with_core = |core: Solid| tube().union(&core).unwrap().union(&ends).unwrap();
    let part = with_core(upright(6.0, 30.0));
    let on = standing(&part, v3(15.0, 0.0, 15.0));
    let s = part.pierced(&[bar(6.0, 5.0)], &on, fine()).unwrap();
    assert_near(part.volume() - s.volume(), 30.0 / 15.0 * 52.0, 0.1);
    assert_eq!(s.shell_count(), 1);
    // a core that leaves 0.03 mm, and one that fills the tube
    let tight = with_core(post(10.97, 30.0, 0.0, fine()));
    let (kind, place) = fault(&tight, &on, bar(6.0, 5.0));
    assert_eq!(kind, Blocked);
    assert_near(radius_of(place), 10.97, 0.01);
    assert!(place.x > 0.0);
    let rod = upright(15.0, 30.0);
    let side = standing(&rod, v3(15.0, 0.0, 15.0));
    let (kind, place) = fault(&rod, &side, bar(6.0, 5.0));
    assert_eq!(kind, TooDeep);
    assert_near(place.x, 15.0, 1e-9);
}

#[test]
fn a_hole_that_runs_off_the_face_or_around_the_part_is_refused_with_the_place() {
    let tube = tube();
    let on = standing(&tube, v3(15.0, 0.0, 15.0));
    let s = tube.pierced(&[bar(6.0, 28.0)], &on, PLAIN).unwrap();
    assert_eq!(s.euler(), -2);
    let (kind, place) = fault(&tube, &on, bar_at(6.0, 28.0, (0.0, 2.0)));
    assert_eq!(kind, OffFace);
    assert!(place.z > 29.0);
    assert_near(radius_of(place), 15.0, 0.1);
    let (kind, far) = fault(&tube, &on, bar(95.0, 2.0));
    assert_eq!(kind, OverlapsItself);
    assert!(far.x < -14.9);
}

#[test]
fn a_hole_goes_through_a_sheet_of_a_thousandth() {
    for thick in [0.001, 0.01, 0.2] {
        let sheet = stood(10.0, 10.0, thick);
        let on = sheet.skin_at(v3(5.0, 5.0, thick), Direction::Y).unwrap();
        let s = sheet.pierced(&[bar(2.0, 2.0)], &on, PLAIN).unwrap();
        assert_near(s.volume(), 96.0 * thick, 1e-9);
        assert_eq!(s.euler(), 0);
        assert_sound(&s);
        assert_eq!(fault(&sheet, &on, bar(2.0, 11.0)).0, OffFace);
    }
}

#[test]
fn a_square_hole_inside_of_a_tube_does_not_hide_how_thick_the_wall_is() {
    // the flat inner face is 5 mm from the axis in its middle, and farther at its ends
    let square = around(10.0, 10.0, 30.0, v3(0.0, 0.0, 10.0));
    let part = upright(10.0, 20.0).cut(&square).unwrap();
    let on = standing(&part, v3(10.0, 0.0, 10.0));
    let s = part.pierced(&[bar(16.0, 4.0)], &on, PLAIN).unwrap();
    assert_eq!((s.shell_count(), s.euler()), (1, -2));
    assert_sound(&s);
}

/// A part of 0.4 or 0.5 mm radius with a hollow of 0.1 mm less
fn hollow(outer: &Solid, inner: &Solid) -> Solid {
    outer.cut(inner).unwrap()
}

#[test]
fn a_thin_wall_around_a_small_axis_is_pierced_as_far_as_it_goes() {
    // half of the radius is less than the first look for the end of the wall
    let slot = bar(0.2, 0.2);
    for r in [0.5, 0.4] {
        let part = hollow(&upright(r, 10.0), &post(r - 0.1, 14.0, -2.0, PLAIN));
        let on = standing(&part, v3(r, 0.0, 5.0));
        let s = part
            .pierced(std::slice::from_ref(&slot), &on, fine())
            .unwrap();
        assert_eq!((s.shell_count(), s.euler()), (1, -2), "{r}");
        assert_sound(&s);
        // the part has flat sides, which take up to 4 percent of its wall
        let wanted = 0.2 * 0.2 / r * (r * r - (r - 0.1) * (r - 0.1)) / 2.0;
        assert_near(part.volume() - s.volume(), wanted, 0.05 * wanted);
    }
    let shell = hollow(&ball(0.4, fine()), &ball(0.3, fine()));
    let on = standing(&shell, v3(0.4, 0.0, 0.0));
    let s = shell.pierced(&[disk(0.1)], &on, fine()).unwrap();
    let wanted = TAU * (1.0 - cos(0.25)) * (cube(0.4) - cube(0.3)) / 3.0;
    assert_near(shell.volume() - s.volume(), wanted, 0.05 * wanted);
    assert_eq!(s.euler(), 2);
    let hat = hollow(
        &pointed(1.0, 0.0, 10.0, PLAIN),
        &pointed(0.8, 0.0, 8.0, PLAIN),
    );
    let on = standing(&hat, v3(0.425, 0.0, 5.75));
    let s = hat
        .pierced(std::slice::from_ref(&slot), &on, PLAIN)
        .unwrap();
    // a hat without a hole is a ball, and with one it is a ring
    assert_eq!((hat.euler(), s.euler()), (2, 0));
    assert_sound(&s);
    for r in [1.0, 1.2, 1.5, 1.7, 1.9, 2.0] {
        let tube = |r: f64| torus(10.0, r, RingOptions::default()).unwrap();
        let part = hollow(&tube(r), &tube(r - 0.2));
        let on = standing(&part, v3(10.0 + r, 0.0, 0.0));
        let s = part.pierced(&[bar(0.4, 0.4)], &on, PLAIN).unwrap();
        // the shell within goes over into the one around it
        assert_eq!((part.shell_count(), s.shell_count()), (2, 1), "{r}");
        assert_eq!(s.euler(), -2, "{r}");
        let taken = part.volume() - s.volume();
        assert!((0.2..1.1).contains(&(taken / 0.032)), "{r}: {taken}");
        assert_sound(&s);
    }
}

#[test]
fn a_small_rod_without_an_inside_has_no_wall_to_pierce() {
    for r in [0.5, 0.4] {
        let rod = upright(r, 10.0);
        let on = standing(&rod, v3(r, 0.0, 5.0));
        let (kind, place) = fault(&rod, &on, bar(0.2, 0.2));
        assert_eq!(kind, TooDeep);
        assert_near(place.x, r, 1e-9);
        // a hollow so thin that the sides of the hole meet before they reach it
        let vein = hollow(&rod, &post(0.001, 14.0, -2.0, PLAIN));
        assert_eq!(fault(&vein, &on, bar(0.2, 0.2)).0, TooDeep);
    }
}
