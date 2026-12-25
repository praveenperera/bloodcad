//! The room below what hangs

use bloodcad_kernel::{Affine, Solid, v2, v3};

use crate::{angle, assert_near, boxed, cut, moved, prism, shifted, slab, stood, union};

/// A base with a narrow roof over a gap of 1 mm, held at one end
fn narrow_roof() -> Solid {
    let outline = [
        v2(0.0, 0.0),
        v2(250.0, 0.0),
        v2(250.0, 10.0),
        v2(2.0, 10.0),
        v2(2.0, 11.0),
        v2(250.0, 11.0),
        v2(250.0, 12.0),
        v2(0.0, 12.0),
    ];
    moved(&prism(&outline, 0.3), Affine::turn_x(90.0))
}

#[test]
fn support_below_a_narrow_face_is_exact() {
    let s = narrow_roof();
    assert_near(s.overhang(angle(45.0)), 74.4, 1e-9);
    assert_near(s.support_volume(angle(45.0)), 74.4, 1e-9);
    // turned away from the grid, and above a base that covers half of it
    let turned = moved(&s, Affine::turn_z(37.0));
    assert_near(turned.support_volume(angle(45.0)), 74.4, 1e-6);
    let half = cut(&s, &stood(126.0, 5.0, 10.0, v3(126.0, -2.0, 0.0)));
    assert_near(half.support_volume(angle(45.0)), 37.2 + 37.2 * 11.0, 4.0);
}

#[test]
fn support_below_a_slope_is_exact() {
    // a roof on a post of 2 mm that rises from 10 to 40 mm along 98 mm
    let outline = [
        v2(0.0, 0.0),
        v2(2.0, 0.0),
        v2(2.0, 10.0),
        v2(100.0, 40.0),
        v2(100.0, 41.0),
        v2(0.0, 41.0),
    ];
    let turn = Affine::turn_x(90.0).then(Affine::turn_z(37.0));
    let slope = moved(&prism(&outline, 0.3), turn);
    assert_near(slope.support_volume(angle(45.0)), 98.0 * 25.0 * 0.3, 1e-6);
}

#[test]
fn support_stands_on_the_nearest_shelf_below() {
    // shelves on a wall, made in several orders, with ceilings at 10, 20 and 34 mm
    let shelves = [(2.0, 10.0), (4.0, 20.0), (1.0, 34.0)];
    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
        let rack = order.into_iter().fold(boxed(2.0, 5.0, 40.0), |rack, i| {
            let (thick, low) = shelves[i];
            union(&rack, &slab([0.0, 22.0], [0.0, 5.0], [low, low + thick]))
        });
        assert_near(
            rack.support_volume(angle(45.0)),
            100.0 * (10.0 + 8.0 + 10.0),
            1e-9,
        );
    }
}

#[test]
fn support_over_level_ground_beside_an_edge_is_exact() {
    // a roof of 100 x 100 mm at a height of 30 mm, half of it over the bed and half over a step
    let step = slab([0.0, 50.0], [0.0, 100.0], [0.0, 10.0]);
    let post = slab([0.0, 4.0], [0.0, 100.0], [9.0, 31.0]);
    let roof = slab([0.0, 100.0], [0.0, 100.0], [30.0, 32.0]);
    let s = union(&union(&step, &post), &roof);
    let exact = 46.0 * 100.0 * 20.0 + 50.0 * 100.0 * 30.0;
    // a piece on the edge has its middle on one of the sides
    assert_near(s.support_volume(angle(45.0)), exact, 1e-3 * exact);
}

#[test]
fn what_stands_on_the_bed_needs_no_support() {
    assert_eq!(boxed(20.0, 20.0, 5.0).support_volume(angle(90.0)), 0.0);
    // at 0 degrees nothing hangs
    let raised = shifted(&boxed(10.0, 10.0, 5.0), 0.0, 0.0, 7.0);
    assert_eq!(raised.support_volume(angle(0.0)), 0.0);
    assert_near(raised.support_volume(angle(45.0)), 700.0, 1e-9);
}

#[test]
fn a_small_angle_still_finds_level_faces() {
    let s = narrow_roof();
    for degrees in [0.001, 0.5, 1.0, 90.0] {
        assert_near(s.overhang(angle(degrees)), 74.4, 1e-9);
    }
    assert_eq!(s.overhang(angle(0.0)), 0.0);
    // a roof that slopes by one degree hangs at 1.1 degrees, and not at 0.9
    let slope = shifted(&moved(&s, Affine::turn_y(1.0)), 0.0, 0.0, 20.0);
    assert_eq!(slope.overhang(angle(0.9)), 0.0);
    assert!(slope.overhang(angle(1.1)) > 74.4 - 1e-9);
}
