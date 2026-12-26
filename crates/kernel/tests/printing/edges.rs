//! Low edges with a narrow flat, and those beside a wall

use std::f64::consts::PI;

use feruscad_kernel::{AirStart, Growth, ORIGIN, Solid, v2, v3};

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

/// A bar of 12 mm that starts 10 mm above the bed with a flat `wide`, between two sides of 45
/// degrees
fn blunt_bar(wide: f64) -> Solid {
    let outline = [
        v2(-wide / 2.0, 10.0),
        v2(wide / 2.0, 10.0),
        v2(wide / 2.0 + 5.0, 15.0),
        v2(-wide / 2.0 - 5.0, 15.0),
    ];
    bar(&outline, 12.0)
}

#[test]
fn a_start_with_a_flat_too_small_for_a_slicer_to_support_is_steep() {
    let post = stood(4.0, 4.0, 30.0, v3(-2.0, -2.0, 0.0));
    let beam = union(&post, &stood(20.0, 4.0, 4.0, v3(0.0, -2.0, 26.0)));
    for (radius, is_steep) in [(0.3, true), (0.55, true), (0.6, false), (1.0, false)] {
        let a = only(&union(
            &beam,
            &cone_at(radius, 1.9, 9.0, v3(17.0, 0.0, 18.0)),
        ));
        assert_eq!((a.growth, a.is_steep()), (Growth::Free, is_steep));
        assert_near(a.overhang, PI * radius * radius, 0.03);
        assert_eq!(a.area, a.overhang);
        assert_near(a.gap, 18.0, 1e-9);
    }
    let wall = stood(1.0, 12.0, 30.0, v3(-0.5, -6.0, 0.0));
    for wide in [0.02, 0.08, 1.0] {
        // free at both ends below a slab on a wall behind it, and held between two walls
        let blunt = blunt_bar(wide);
        let free = union(&blunt, &stood(12.0, 12.0, 30.0, v3(0.0, 4.0, 0.0)));
        let held = union(&union(&blunt, &wall), &shifted(&wall, 12.0, 0.0, 0.0));
        if wide == 1.0 {
            assert!(!only(&free).is_steep());
            assert_eq!(starts(&held), []);
            continue;
        }
        let a = only(&free);
        assert_eq!((a.growth, a.is_steep()), (Growth::Free, true));
        assert_near(a.length, 12.0, 0.01);
        assert_near(a.overhang, 12.0 * wide, 1e-6);
        // both borders of the flat are one place
        let a = only(&held);
        assert_eq!((a.growth, a.is_steep()), (Growth::FromPart, true));
        assert_near(a.length, 11.0, 0.01);
        assert_near(a.overhang, 11.0 * wide, 1e-6);
    }
}

/// A wall 60 mm wide with a bead of 40 mm on its front, whose lowest edge is `out` in front of the
/// wall and 17 mm up
fn bead_on_wall(out: f64) -> Solid {
    let outline = [
        v2(-out, 17.0),
        v2(3.0 - out, 20.0),
        v2(-out, 23.0),
        v2(-3.0 - out, 20.0),
    ];
    union(
        &stood(60.0, 10.0, 40.0, v3(-10.0, 0.0, 0.0)),
        &bar(&outline, 40.0),
    )
}

#[test]
fn an_edge_that_its_own_layer_joins_to_a_wall_beside_it_does_not_start_in_the_air() {
    for out in [-0.1, 0.05, 0.1, 0.19] {
        let s = bead_on_wall(out);
        assert_eq!(starts(&s), []);
        assert_eq!(starts(&moved(&s, Affine::turn_z(27.0))), []);
    }
    // the wall is 0.3 mm away, and a layer of 0.2 mm does not reach it
    let far = bead_on_wall(0.3);
    assert_near(only(&far).length, 40.0, 1e-6);
    assert_eq!(far.air_starts(angle(STANDARD), layer(0.35)), []);
    // a window behind 8 mm of the bead leaves that much in the air
    let window = stood(8.0, 30.0, 6.0, v3(12.0, 0.0, 15.0));
    let a = only(&cut(&bead_on_wall(0.1), &window));
    assert_near(a.length, 8.0, 0.3);
    assert_near(a.bounds.center().x, 16.0, 0.2);
    assert_eq!(a.growth, Growth::FromPart);
    // ledges so narrow that they count as specks
    for deep in [0.01, 0.08] {
        let s = union(
            &stood(12.0, 4.0, 30.0, ORIGIN),
            &stood(12.0, 1.0, 5.0, v3(0.0, -deep, 10.0)),
        );
        assert_near(s.overhang(angle(STANDARD)), 12.0 * deep, 1e-9);
        assert_eq!(starts(&s), []);
    }
}
