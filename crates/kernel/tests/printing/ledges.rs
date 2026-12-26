//! Which overhangs print without help

use feruscad_kernel::{Affine, LongestBridge, SMALL_OVERHANG, Solid, v3};

use super::super::*;

/// The area that needs help. Something has to hang at all, as otherwise nothing was tried
#[track_caller]
fn in_need(s: &Solid) -> f64 {
    assert!(s.overhang(angle(STANDARD)) > SMALL_OVERHANG);
    s.overhang_in_need(angle(STANDARD), Some(layer(0.2)), LongestBridge::USUAL)
        .iter()
        .map(|p| p.area)
        .sum()
}

fn ledge(wide: f64, long: f64) -> Solid {
    union(
        &slab([0.0, 20.0], [-5.0, long + 5.0], [0.0, 30.0]),
        &slab([10.0, 20.0 + wide], [0.0, long], [25.0, 30.0]),
    )
}

/// An upright plate of 6 mm with marks `deep` in its front, which are upright and level strokes of
/// 1.5 mm, as an E has them
fn labeled(deep: f64, wide: f64) -> Solid {
    let plate = slab([0.0, 60.0], [0.0, 6.0], [0.0, 40.0]);
    let upright = cut(&plate, &slab([10.0, 11.5], [-1.0, deep], [10.0, 25.0]));
    [10.0, 16.75, 23.5].into_iter().fold(upright, |out, z| {
        cut(&out, &slab([10.0, 10.0 + wide], [-1.0, deep], [z, z + 1.5]))
    })
}

/// The same plate with a round hole along y, whose head sinks in at 45 degrees
fn screwed(hole: f64, head: f64) -> Solid {
    let plate = cut(
        &slab([0.0, 40.0], [0.0, 6.0], [0.0, 40.0]),
        &rod_along_y(hole / 2.0, 10.0, v3(20.0, -2.0, 20.0)),
    );
    if head <= hole {
        return plate;
    }
    // the cone starts in front of the plate, so that no face lies on another
    let options = RoundOptions {
        at: v3(20.0, -1.0, 20.0),
        axis: Direction::Y,
        ..RoundOptions::default()
    };
    let sunk = cone(
        head / 2.0 + 1.0,
        hole / 2.0,
        (head - hole) / 2.0 + 1.0,
        options,
    );
    cut(&plate, &sunk.unwrap())
}

fn gate(wide: f64, long: f64) -> Solid {
    cut(
        &slab([0.0, 20.0 + wide], [0.0, long], [0.0, 30.0]),
        &slab([10.0, 10.0 + wide], [-1.0, long + 1.0], [-1.0, 25.0]),
    )
}

#[test]
fn a_ledge_needs_help_from_a_width_on_and_a_short_one_may_be_wider() {
    for (wide, long, needs) in [
        (0.6, 100.0, false),
        (0.7, 100.0, true),
        (0.95, 9.0, false),
        (1.05, 9.0, true),
        (0.95, 12.0, true),
        (3.0, 20.0, true),
    ] {
        let wanted = if needs { wide * long } else { 0.0 };
        assert_near(in_need(&ledge(wide, long)), wanted, 1e-6);
    }
}

#[test]
fn engraved_letters_and_sunk_screw_holes_in_an_upright_plate_need_no_help() {
    for (deep, wide, needs) in [
        (0.8, 8.0, false),
        (0.8, 11.0, false),
        (3.0, 8.0, true),
        (0.8, 22.0, true),
    ] {
        let found = in_need(&labeled(deep, wide));
        assert_eq!(found > 1.0, needs, "{deep} x {wide}: {found}");
    }
    for (hole, head, needs) in [
        (4.5, 9.0, false),
        (5.0, 8.4, false),
        (8.0, 8.0, false),
        (5.0, 14.0, false),
        (9.5, 9.5, true),
        (9.5, 14.0, true),
    ] {
        let found = in_need(&screwed(hole, head));
        assert_eq!(found > 1.0, needs, "{hole} with {head}: {found}");
    }
}

#[test]
fn a_bridge_needs_help_when_it_is_long_sags_or_has_a_loose_end() {
    for (wide, long, needs) in [
        (12.0, 100.0, false),
        (19.5, 5.0, false),
        (20.5, 100.0, true),
    ] {
        let wanted = if needs { wide * long } else { 0.0 };
        assert_near(in_need(&gate(wide, long)), wanted, 1e-6);
    }
    // however the part is turned
    for degrees in [7.5, 23.0, 82.5] {
        let turned = |wide| moved(&gate(wide, 30.0), Affine::turn_z(degrees));
        assert_near(in_need(&turned(19.9)), 0.0, 1e-6);
        assert!(in_need(&turned(20.5)) > 600.0);
    }
    // held all around, as the end of a blind hole
    let blind = cut(
        &slab([-20.0, 20.0], [-20.0, 20.0], [0.0, 20.0]),
        &round_post(8.0, 11.0, v3(0.0, 0.0, -1.0)),
    );
    assert_near(in_need(&blind), 0.0, 1e-6);
    assert!(in_need(&roofed(20.0, 15.0, 20.0)) > 1.0);
    // a slot through the roof cuts the bridge off from one of its walls, and takes nothing from one
    // that goes along it
    let across = slab([15.0, 16.0], [-1.0, 101.0], [20.0, 40.0]);
    assert!(in_need(&cut(&gate(12.0, 100.0), &across)) > 1.0);
    let along = slab([0.0, 40.0], [49.0, 50.0], [20.0, 40.0]);
    assert_near(in_need(&cut(&gate(12.0, 100.0), &along)), 0.0, 1e-6);
    // the arm goes on, but nothing carries its tip
    let post = slab([0.0, 10.0], [0.0, 10.0], [0.0, 40.0]);
    let arm = union(&post, &slab([0.0, 18.0], [0.0, 10.0], [35.0, 40.0]));
    let hook = union(&arm, &slab([14.0, 18.0], [0.0, 10.0], [20.0, 40.0]));
    let found = hook.overhang_in_need(angle(STANDARD), Some(layer(0.2)), LongestBridge::USUAL);
    assert_eq!(found.len(), 2);
}

#[test]
fn the_largest_place_that_needs_help_comes_first_and_the_others_are_left_out() {
    // a ledge that is fine, one that is not, and a larger one that is not
    let part = [(5.0, 3.0), (25.0, 6.0)]
        .into_iter()
        .fold(ledge(0.5, 60.0), |part, (y, wide)| {
            union(&part, &slab([-wide, 10.0], [y, y + 10.0], [25.0, 30.0]))
        });
    let found = part.overhang_in_need(angle(STANDARD), Some(layer(0.2)), LongestBridge::USUAL);
    assert_eq!(found.len(), 2);
    assert_near(found[0].area, 60.0, 1e-6);
    assert_near(found[1].area, 30.0, 1e-6);
    assert_eq!(found[0].bounds.low.x, -6.0);
    let all = part.overhang_places(angle(STANDARD));
    let areas: Vec<f64> = all.iter().map(|p| (p.area * 1e6).round() / 1e6).collect();
    assert_eq!(areas, [60.0, 30.0, 30.0]);
}
