//! Where a part starts in the air

use std::f64::consts::PI;

use feruscad_kernel::{
    AirStart, Growth, Loop, Profile, RectanglePosition, RingOptions, Solid, Tolerance, extrude,
    sphere, trig, v2, v3,
};

use super::super::*;

fn starts(s: &Solid) -> Vec<AirStart> {
    s.air_starts(angle(STANDARD), layer(0.2))
}

#[track_caller]
fn only(s: &Solid) -> AirStart {
    let found = starts(s);
    assert_eq!(found.len(), 1, "{found:?}");
    found[0]
}

/// A wall with a bar of 12 mm on it, whose lowest edge starts `high` above the bed and has two
/// sides of 45 degrees
fn bar_in_the_air(high: f64) -> Solid {
    // the bar reaches 6 mm out of a wall that is thinner than it is long
    let wall = stood(12.0, 4.0, 30.0, v3(0.0, 10.0, 0.0));
    let side = [
        v2(0.0, high),
        v2(5.0, high + 5.0),
        v2(5.0, high + 8.0),
        v2(-5.0, high + 8.0),
        v2(-5.0, high + 5.0),
    ];
    let bar = moved(&prism(&side, 12.0), along_x(v3(0.0, 6.0, 0.0)));
    union(&wall, &bar)
}

#[test]
fn an_edge_that_starts_in_the_air_is_found_also_between_steep_sides() {
    let s = bar_in_the_air(10.3);
    assert_eq!(s.overhang(angle(STANDARD)), 0.0);
    let a = only(&s);
    assert_near(a.length, 12.0, 1e-9);
    assert_near(a.gap, 10.3, 1e-9);
    assert_eq!((a.area, a.overhang, a.growth), (0.0, 0.0, Growth::Free));
    assert_near((a.bounds.center() - v3(6.0, 6.0, 10.3)).len(), 0.0, 1e-9);
    // turned on the bed it is the same place
    let turned = only(&moved(&s, Affine::turn_z(33.0)));
    assert_near(turned.length, 12.0, 1e-9);
    assert_near(turned.gap, 10.3, 1e-9);
    // less than a layer above the bed it prints on the bed
    assert_eq!(starts(&bar_in_the_air(0.15)), []);
    assert_eq!(starts(&bar_in_the_air(0.25)).len(), 1);
}

#[test]
fn points_and_patches_start_in_the_air_and_pits_do_not() {
    // a mushroom upside down has no start, and one with a tip on each of two arms has two
    let post = stood(4.0, 4.0, 30.0, v3(-2.0, -2.0, 0.0));
    let beam = stood(40.0, 4.0, 4.0, v3(-20.0, -2.0, 26.0));
    let arms = union(&post, &beam);
    let tips = [-18.0, 18.0].into_iter().fold(arms.clone(), |s, x| {
        union(&s, &cone_at(0.0, 1.9, 9.0, v3(x, 0.0, 18.0)))
    });
    let two = starts(&tips);
    assert_eq!(two.len(), 2);
    for a in two {
        assert!(a.length < 0.01);
        assert_eq!((a.area, a.overhang), (0.0, 0.0));
        assert_near(a.gap, 18.0, 1e-9);
    }
    // a table that hangs its leg into the air: a level patch, which is an overhang already
    let leg = union(&arms, &stood(3.0, 3.0, 20.0, v3(15.0, -1.5, 8.0)));
    let patch = only(&leg);
    assert!(!patch.is_steep());
    assert_near(patch.area, 9.0, 1e-9);
    assert_near(patch.overhang, 9.0, 1e-9);
    assert_near(patch.gap, 8.0, 1e-9);
    assert_near(patch.bounds.center().x, 16.5, 1e-9);
    // blind holes, pockets with a tip and sealed hollows have low points of their own, but no
    // material starts there
    let block = stood(30.0, 30.0, 20.0, v3(-15.0, -15.0, 0.0));
    let pit = cut(&block, &cone_at(0.0, 5.0, 8.0, v3(-7.0, 0.0, 12.0)));
    let holed = cut(&pit, &shifted(&centered(5.0, 5.0, 5.0), 6.0, 0.0, 10.0));
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    for s in [holed, block, shifted(&ball, 0.0, 0.0, 5.0)] {
        assert_eq!(starts(&s), []);
    }
    // a ball above the bed is one start, and its bottom hangs
    let high = only(&shifted(&ball, 0.0, 0.0, 9.0));
    assert!(high.overhang > 20.0);
    assert_near(high.gap, 4.0, 0.02);
}

#[test]
fn a_corner_whose_upper_side_starts_there_too_is_found() {
    // a plate that leans on a post, with one corner down in the air
    let lean = Affine::turn_z(45.0).then(Affine::turn_y(60.0));
    let plate = moved(&centered(20.0, 20.0, 3.0), lean);
    let s = shifted(&union(&plate, &centered(6.0, 6.0, 40.0)), 0.0, 0.0, 20.0);
    let low = plate.bounds().low.z + 20.0;
    let free: Vec<AirStart> = s
        .air_starts(angle(20.0), layer(0.2))
        .into_iter()
        .filter(|a| a.growth == Growth::Free)
        .collect();
    assert_eq!(free.len(), 1);
    assert_near(free[0].bounds.low.z, low, 1e-9);
    assert_near(free[0].gap, low, 1e-9);
}

/// How far to turn a bar of this length so that its far end climbs by so much
fn climbing(climb: f64, long: f64) -> Affine {
    Affine::turn_y(-trig::atan2(climb, long) * 180.0 / PI)
}

#[test]
fn a_long_edge_that_starts_at_a_free_corner_is_one_place_with_it() {
    // the lowest edge of the bar climbs by 0.5 mm over 12 mm, away from a wall at its high end
    let side = [v2(0.0, 10.0), v2(5.0, 16.0), v2(-5.0, 16.0)];
    let leaning = moved(&bar(&side, 12.0), climbing(0.5, 12.0));
    let a = only(&union(
        &leaning,
        &stood(6.0, 20.0, 30.0, v3(11.0, -10.0, 0.0)),
    ));
    assert_eq!((a.growth, a.overhang), (Growth::Free, 0.0));
    assert!(a.length > 11.0 && a.length < 12.0, "{}", a.length);
}

/// Two posts 20 mm apart, and between them a bar whose lowest edge climbs by `rise` and has two
/// sides of 50 degrees
fn edge_between_posts(rise: f64) -> Solid {
    let (sin, cos) = trig::sin_cos_degrees(50.0);
    let tall = 5.0 * sin / cos;
    let sections = [
        (-1.0, 10.0 - rise / 20.0),
        (21.0, 10.0 + rise * 21.0 / 20.0),
    ]
    .map(|(x, z)| Section {
        profile: polygon(&[v2(0.0, z), v2(5.0, z + tall), v2(-5.0, z + tall)]),
        place: along_x(v3(x, 0.0, 0.0)),
    });
    let bar = loft(&sections, Tolerance::STANDARD).unwrap();
    [-6.0, 20.0].into_iter().fold(bar, |s, x| {
        union(&s, &stood(6.0, 12.0, 60.0, v3(x, -6.0, 0.0)))
    })
}

#[test]
fn a_low_edge_between_two_posts_is_a_place_of_its_own_when_it_is_near_level() {
    for rise in [0.0, 0.7, 1.9] {
        let a = only(&edge_between_posts(rise));
        assert_eq!((a.growth, a.overhang), (Growth::FromPart, 0.0));
        assert_near(a.length, 20.0, 1e-6);
        assert_near(a.bounds.low.z, 10.0, 0.01);
        assert_near(a.bounds.size().z, rise, 1e-6);
        assert_near(a.gap, 10.0 + rise, 0.01);
    }
    // each layer reaches 1.6 mm farther than the one below it
    assert_eq!(starts(&edge_between_posts(2.5)), []);
}

#[test]
fn the_upper_bar_of_a_leaning_link_starts_in_the_air() {
    let rounded = |x, y, r| {
        Loop::rounded_rectangle(x, y, r, RectanglePosition::Center(v2(0.0, 0.0))).unwrap()
    };
    let shape =
        Profile::with_holes(rounded(32.0, 20.0, 10.0), vec![rounded(24.0, 12.0, 6.0)]).unwrap();
    let place = Affine::shift(v3(0.0, 0.0, -2.0))
        .then(Affine::turn_x(45.0))
        .then(Affine::shift(v3(0.0, 0.0, 7.5)));
    let link = moved(&extrude(&shape, 4.0, Tolerance::STANDARD).unwrap(), place);
    let below = shifted(&centered(80.0, 60.0, 20.0), 0.0, 0.0, -10.0);
    let a = only(&cut(&link, &below));
    assert_eq!((a.growth, a.overhang), (Growth::FromPart, 0.0));
    // 12 mm of it are level at the top, and it bends down into both sides
    let top = 7.5 + (6.0 - 2.0) * trig::sin_cos_degrees(45.0).0;
    assert_near(a.bounds.high.z, top, 1e-9);
    assert!(a.length > 12.0 && a.length < 14.0, "{}", a.length);
}

#[test]
fn what_rests_on_another_body_does_not_start_in_the_air() {
    let plate = boxed(20.0, 20.0, 2.0);
    // a prism that stands on its edge on the plate, and one 1 mm above it
    let edge = prism(&[v2(0.0, 0.0), v2(3.0, 5.0), v2(-3.0, 5.0)], 10.0);
    let edge = moved(&edge, Affine::turn_x(90.0));
    let at = |z| union(&plate, &shifted(&edge, 10.0, 15.0, z));
    assert_eq!(starts(&at(2.0)), []);
    let above = only(&at(3.0));
    assert_near(above.gap, 1.0, 1e-9);
    assert_near(above.length, 10.0, 1e-9);
}

/// A sharp edge 20 mm long, 0.1 mm above a plate that has a pocket 8.9 mm deep below each of the
/// stretches
fn edge_over_pockets(pockets: &[(f64, f64)]) -> Solid {
    let whole = stood(20.0, 20.0, 9.9, v3(0.0, -10.0, 0.0));
    let plate = pockets.iter().fold(whole, |plate, &(from, to)| {
        cut(&plate, &stood(to - from, 6.0, 20.0, v3(from, -3.0, 1.0)))
    });
    let sharp = bar(&[v2(0.0, 10.0), v2(5.0, 16.0), v2(-5.0, 16.0)], 20.0);
    // a wall joins them at the far end
    union(
        &union(&plate, &sharp),
        &stood(3.0, 20.0, 20.0, v3(19.0, -10.0, 0.0)),
    )
}

#[test]
fn only_the_stretches_of_an_edge_over_air_are_places() {
    assert_eq!(starts(&edge_over_pockets(&[])), []);
    for from in [1.5, 2.0, 7.0, 12.5] {
        let s = edge_over_pockets(&[(from, from + 5.0)]);
        for turned in [s.clone(), moved(&s, Affine::turn_z(31.0))] {
            let a = only(&turned);
            assert_near(a.length, 5.0, 1e-5);
            assert_near(a.gap, 9.0, 1e-6);
            assert_eq!(a.growth, Growth::FromPart);
        }
        let at = only(&s).bounds.center();
        assert_near(at.x, from + 2.5, 1e-5);
        assert_near(at.y, 0.0, 1e-9);
        assert_near(at.z, 10.0, 1e-9);
    }
    // a slot of 0.05 mm in the floor of a pocket is where the most air is
    let slot = stood(0.05, 6.0, 1.0, v3(9.0, -3.0, 0.5));
    let slotted = only(&cut(&edge_over_pockets(&[(7.0, 12.0)]), &slot));
    assert_near(slotted.gap, 9.5, 1e-6);
    // two pockets are two places, the longest first, and one of 1.5 mm prints as a bridge that
    // nobody sees
    let three = starts(&edge_over_pockets(&[(1.0, 4.0), (6.0, 7.5), (9.0, 16.0)]));
    let lengths: Vec<f64> = three
        .iter()
        .map(|a| (a.length * 1e4).round() / 1e4)
        .collect();
    assert_eq!(lengths, [7.0, 3.0]);
}

#[test]
fn a_free_end_that_rests_farther_on_is_held_and_its_stretches_are_not_told_twice() {
    let whole = stood(20.0, 20.0, 9.9, v3(0.0, -10.0, 0.0));
    let plate = [(-1.0, 4.0), (9.0, 16.0)]
        .into_iter()
        .fold(whole, |plate, (from, to)| {
            cut(&plate, &stood(to - from, 30.0, 20.0, v3(from, -15.0, 1.0)))
        });
    let sharp = bar(&[v2(0.0, 0.0), v2(5.0, 6.0), v2(-5.0, 6.0)], 20.0);
    for climb in [0.0, 0.05, 1.0] {
        // a wall along the side of the bar joins them high up
        let by = climbing(climb, 20.0).then(Affine::shift(v3(0.0, 0.0, 10.0)));
        let s = union(
            &union(&plate, &moved(&sharp, by)),
            &stood(20.0, 8.0, 20.0, v3(0.0, 4.5, 0.0)),
        );
        if climb < 1.0 {
            let found = starts(&s);
            let lengths: Vec<f64> = found.iter().map(|a| a.length.round()).collect();
            assert_eq!(lengths, [7.0, 4.0]);
            assert!(found.iter().all(|a| a.growth == Growth::FromPart));
        } else {
            // it rises by a layer before the plate is below it, and then the plate is too far down
            let a = only(&s);
            assert_eq!(a.growth, Growth::Free);
            assert!(a.length > 19.0, "{}", a.length);
        }
    }
}
