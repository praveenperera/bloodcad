//! Faces that go away although holes run into them, or that must not go

use std::f64::consts::PI;

use feruscad_kernel::{
    Affine, Affine2, ChosenFaces, Direction, DrillHead, FeatureKind, Loop, RemoveError, Solid,
    Surface, V3, trig, v2, v3,
};

use super::parts::{
    STANDARD, any, assert_gains, assert_same_part, both_ways, cube, drilled, flat_faces, holed,
    only, pin, rod, rounded, smooth_faces, without,
};
use crate::support::{assert_near, raised};

/// The faces that a test takes, by their surface and center
fn faces_where(s: &Solid, takes: impl Fn(Surface, V3) -> bool) -> ChosenFaces {
    let t = s.topology().unwrap();
    let faces = t.faces().iter().filter(|f| takes(f.surface(), f.center()));
    let all: Vec<_> = faces.flat_map(|f| f.triangles().iter().copied()).collect();
    s.choose_faces(&all).unwrap()
}

#[test]
fn a_groove_in_a_bore_goes_away_where_other_bores_cross_it() {
    let bore = without(
        &cube([60.0, 60.0, 40.0], [0.0; 3]),
        &pin(12.0, 60.0, [30.0, 30.0, -10.0]),
    );
    let across = rod(5.0, 80.0, [-10.0, 30.0, 20.0], Direction::X);
    let whole = without(&bore, &across);
    let grooved = without(&bore, &pin(15.0, 6.0, [30.0, 30.0, 17.0]));
    for part in both_ways(without(&grooved, &across)) {
        let ring = faces_where(&part, |surface, center| match surface {
            Surface::Cylinder { axis, radius, .. } => {
                axis.direction.vector().z.abs() > 0.9 && (radius - 15.0).abs() < 1e-3
            }
            Surface::Flat { outward, .. } => {
                outward.vector().z.abs() > 0.9 && center.z > 1.0 && center.z < 39.0
            }
            _ => false,
        });
        assert_same_part("groove", part.without_faces(&ring), &whole);
    }
}

#[test]
fn a_slot_goes_away_where_holes_start_in_its_floor() {
    let block = cube([60.0, 40.0, 20.0], [0.0; 3]);
    let slot = cube([80.0, 10.0, 6.0], [-10.0, 15.0, 14.0]);
    let made = holed(&block, v3(12.0, 20.0, 20.0), 3.0);
    let made = drilled(
        &made,
        v3(40.0, 20.0, 20.0),
        3.0,
        Some(9.0),
        DrillHead::Plain,
    );
    for part in both_ways(without(&made, &slot)) {
        let sides = [
            v3(30.0, 15.0, 17.0),
            v3(30.0, 25.0, 17.0),
            v3(30.0, 20.0, 14.0),
        ];
        let sides = smooth_faces(&part, &sides);
        assert_same_part("slot", part.without_faces(&sides), &made);
    }
}

#[test]
fn steps_and_notches_in_edges_and_corners_go_away() {
    let block = cube([60.0, 40.0, 20.0], [0.0; 3]);
    // in an edge, in a corner, and along a whole edge
    for (at, size) in [
        ([20.0, -5.0, 14.0], [9.0, 12.0, 9.0]),
        ([50.0, 30.0, 12.0], [20.0, 20.0, 20.0]),
        ([-5.0, 32.0, 11.0], [90.0, 20.0, 20.0]),
    ] {
        for part in both_ways(without(&block, &cube(size, at))) {
            let inner = faces_where(&part, |_, c| {
                [(c.x, 60.0), (c.y, 40.0), (c.z, 20.0)]
                    .into_iter()
                    .all(|(x, end)| x > 0.01 && x < end - 0.01)
            });
            let done = part.without_faces(&inner);
            let t = done.as_ref().unwrap().topology().unwrap();
            assert_eq!([t.faces().len(), t.edges().len()], [6, 12], "{at:?}");
            assert_same_part("notch", done.clone(), &block);
        }
    }
}

#[test]
fn a_hole_into_a_tunnel_that_closes_makes_no_new_opening() {
    let block = cube([60.0, 40.0, 20.0], [0.0; 3]);
    let tunnel = without(&block, &cube([80.0, 10.0, 5.0], [-10.0, 15.0, 5.0]));
    let walls = [
        v3(10.0, 15.0, 7.0),
        v3(10.0, 25.0, 7.0),
        v3(10.0, 20.0, 5.0),
        v3(10.0, 20.0, 10.0),
    ];
    for part in both_ways(without(&tunnel, &pin(2.0, 20.0, [30.0, 20.0, 7.0]))) {
        let made = part.without_faces(&flat_faces(&part, &walls));
        assert!(matches!(made, Err(RemoveError::NoEdge(_))), "{made:?}");
    }
    // one that goes on behind the tunnel runs through afterwards
    for part in both_ways(without(&tunnel, &pin(2.0, 40.0, [30.0, 20.0, -7.0]))) {
        let closed = part.without_faces(&flat_faces(&part, &walls)).unwrap();
        assert_near(closed.volume(), 48000.0 - 80.0 * PI, 2.0);
        let hole = only(&closed, &any().holes());
        assert_eq!(hole.kind().goes_through(), Some(true));
    }
}

/// A disk with three slots that follow a circle, so that a ring stays inside of them
fn guard() -> Solid {
    let on_circle = |r: f64, a: f64| v2(r * trig::cos(a), r * trig::sin(a));
    let ring = without(
        &pin(14.0, 6.0, [0.0, 0.0, -2.0]),
        &pin(10.0, 8.0, [0.0, 0.0, -3.0]),
    );
    let mut part = pin(20.0, 2.0, [0.0; 3]);
    for i in 0..3 {
        let from = 2.0 * PI / 3.0 * f64::from(i);
        let to = from + 1.5;
        let outline = [
            v2(0.0, 0.0),
            on_circle(40.0, from),
            on_circle(40.0, f64::midpoint(from, to)),
            on_circle(40.0, to),
        ];
        let sector = raised(Loop::polygon(&outline).unwrap(), 5.0, STANDARD);
        let sector = sector.moved(Affine::shift(v3(0.0, 0.0, -1.0))).unwrap();
        let opening = ring.intersect(&sector).unwrap();
        let mut corners = Vec::new();
        for a in [from, to] {
            for r in [10.0, 14.0] {
                let p = on_circle(r, a);
                corners.push(v3(p.x, p.y, 1.0));
            }
        }
        part = without(&part, &rounded(&opening, &corners, 1.0));
    }
    part
}

#[test]
fn a_ring_between_slots_does_not_go_away_with_the_slots_filled() {
    let part = guard();
    let ring = only(&part, &any().bosses().with_radius(10.0));
    let made = part.without_faces(&ring.faces());
    assert!(matches!(made, Err(RemoveError::NoEdge(_))), "{made:?}");
    // the wall around the slots is that of a hole
    let wall = only(&part, &any().holes().with_radius(14.0));
    let filled = part.without_faces(&wall.faces()).unwrap();
    assert_near(filled.volume(), pin(20.0, 2.0, [0.0; 3]).volume(), 0.01);
}

#[test]
fn a_pocket_with_two_depths_does_not_lose_only_its_rounded_corners() {
    let block = cube([40.0, 30.0, 10.0], [0.0; 3]);
    let tool = |z: f64| {
        let outline = Loop::rounded_rectangle(
            20.0,
            14.0,
            3.0,
            feruscad_kernel::RectanglePosition::Center(v2(0.0, 0.0)),
        );
        let outline = outline.unwrap().moved(Affine2::shift(20.0, 15.0)).unwrap();
        let tool = raised(outline, 15.0, STANDARD);
        tool.moved(Affine::shift(v3(0.0, 0.0, z))).unwrap()
    };
    let deep = without(&tool(5.0), &cube([20.0, 30.0, 30.0], [0.0; 3]));
    let part = without(&without(&block, &tool(7.0)), &deep);
    let pocket = only(&part, &any().pockets());
    let made = part.without_faces(&pocket.faces());
    assert!(matches!(made, Err(RemoveError::NoEdge(_))), "{made:?}");
    // with both floors and the step between them it closes
    let all = faces_where(&part, |_, c| {
        c.x > 9.5 && c.x < 30.5 && c.y > 7.5 && c.y < 22.5 && c.z > 4.9 && c.z < 9.9
    });
    let whole = part.without_faces(&all).unwrap();
    assert_gains(&whole, &block, 0.0, 1e-9);
}

#[test]
fn a_crossed_hole_that_cannot_be_drilled_again_keeps_the_faces() {
    // the tunnel is wider than what lies behind the hole, so the hole has nowhere to end
    let block = cube([60.0, 40.0, 20.0], [0.0; 3]);
    let slot = without(&block, &cube([80.0, 10.0, 6.0], [-10.0, 15.0, 14.0]));
    let part = without(&slot, &rod(2.0, 60.0, [30.0, -10.0, 17.0], Direction::Y));
    let t = part.topology().unwrap();
    let holes = t
        .features()
        .iter()
        .filter(|x| matches!(x.kind(), FeatureKind::Hole { .. }))
        .count();
    assert_eq!(holes, 2);
    let sides = [
        v3(10.0, 15.0, 17.0),
        v3(10.0, 25.0, 17.0),
        v3(10.0, 20.0, 14.0),
    ];
    let closed = part.without_faces(&flat_faces(&part, &sides)).unwrap();
    // both halves become one hole through all of the block
    assert_near(closed.volume(), 48000.0 - 160.0 * PI, 2.0);
}
