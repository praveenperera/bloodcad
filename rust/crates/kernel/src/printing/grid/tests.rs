//! What the grid finds against a look at all faces

use super::*;
use crate::mesh::Mesh;
use crate::printing::LayerHeight;
use crate::printing::bridges::{Bridge, LowEdge, Surroundings};
use crate::test_support::{ringed_plate, stood};
use crate::vector::v3;

/// The highest face that looks up at `z` or lower, or the bed, and the next faces above `z` that
/// look up and down
fn all_around(s: &Solid, at: V2, z: f64) -> (f64, f64, f64) {
    let (mut floor, mut next_up, mut next_down) = (0.0_f64, f64::INFINITY, f64::INFINITY);
    for t in s.triangles() {
        let (face, n) = (s.triangle(t), s.normal(t));
        if n.z.abs() <= WALL_TILT * n.len() || !covers(face, at, border) {
            continue;
        }
        let high = height_on(face, n, at);
        if n.z > 0.0 && high <= z + ON_BED {
            floor = floor.max(high);
        }
        if high > z {
            let next = if n.z > 0.0 {
                &mut next_up
            } else {
                &mut next_down
            };
            *next = next.min(high);
        }
    }
    (floor, next_up, next_down)
}

#[test]
fn the_room_below_and_above_a_place_is_what_a_look_at_all_faces_finds() {
    let s = ringed_plate();
    let up = SupportGrid::new(&s, Facing::Up);
    let down = SupportGrid::new(&s, Facing::Down);
    let (low, size) = (s.bounds().low, s.bounds().size());
    let (mut inside, mut held) = (0, 0);
    for i in 0..400 {
        // steps that fill the box evenly
        let share = |step: f64| (f64::from(i) * step) % 1.0;
        let at = v2(
            low.x + size.x * share(0.618034),
            low.y + size.y * share(0.414214),
        );
        let z = low.z + size.z * share(0.732051);
        let (floor, next_up, next_down) = all_around(&s, at, z);
        assert_eq!(up.room_at(v3(at.x, at.y, z)), z - floor.min(z));
        assert_eq!(up.next_above(at, z), next_up);
        assert_eq!(down.next_above(at, z), next_down);
        assert_eq!(up.is_inside(&down, at, z), next_up < next_down);
        held += usize::from(floor > 0.0);
        inside += usize::from(next_up < next_down);
    }
    assert!(held > 50 && inside > 10, "{held} {inside}");
}

#[test]
fn the_low_part_of_a_tall_face_is_found_below_a_lower_top() {
    // a ramp that climbs from 1 to 50 mm, with a small plate over its low end
    let outline = [(0.0, 0.0), (10.0, 0.0), (0.0, 1.0), (10.0, 50.0)];
    let corners = outline.map(|(x, z)| [0.0, 4.0].map(|y| v3(x, y, z)));
    let ramp = Solid::hull_of_points(corners.as_flattened()).unwrap();
    let s = ramp
        .union(&stood(0.5, 4.0, 1.0, v3(0.0, 0.0, 4.0)))
        .unwrap();
    let up = SupportGrid::new(&s, Facing::Up);
    let down = SupportGrid::new(&s, Facing::Down);
    for x in [0.1, 0.2, 0.4] {
        let (at, high) = (v2(x, 1.7), 1.0 + 4.9 * x);
        assert!((up.next_above(at, 0.5) - high).abs() < 1e-9);
        assert!((up.next_above(at, 3.5) - 5.0).abs() < 1e-9);
        assert!((up.room_at(v3(x, 1.7, 3.5)) - (3.5 - high)).abs() < 1e-9);
        assert!((up.room_at(v3(x, 1.7, 6.0)) - 1.0).abs() < 1e-9);
        assert!(up.is_inside(&down, at, 0.5) && !up.is_inside(&down, at, 3.5));
    }
}

#[test]
fn a_face_is_found_beside_its_narrow_tip_as_far_as_it_counts_there() {
    let tip = v3(0.0, 0.0, 1.0);
    let (left, right) = (v3(100.0, -0.001, 1.0), v3(100.0, 0.001, 1.0));
    let foot = v3(100.0, 0.0, 0.0);
    let s = Mesh::from_places(&[
        [tip, left, right],
        [tip, foot, left],
        [tip, right, foot],
        [left, foot, right],
    ])
    .unwrap()
    .to_solid()
    .unwrap();
    let grid = SupportGrid::new(&s, Facing::Up);
    // the sides meet at such a small angle that rounding covers places 0.01 mm before the tip
    for x in [-0.002, -0.009] {
        assert!(covers([tip, left, right], v2(x, 0.0), border));
        assert_eq!(grid.room_at(v3(x, 0.0, 2.0)), 1.0);
        assert_eq!(grid.next_above(v2(x, 0.0), 0.0), 1.0);
    }
    assert!(!covers([tip, left, right], v2(-0.02, 0.0), border));
    assert_eq!(grid.room_at(v3(-0.02, 0.0, 2.0)), 2.0);
    assert_eq!(grid.next_above(v2(-0.02, 0.0), 0.0), f64::INFINITY);
}

#[test]
fn an_edge_is_held_by_the_same_faces_as_after_a_look_at_all_in_its_cells() {
    let s = ringed_plate();
    let layer = LayerHeight::new(0.2).unwrap();
    let up = SupportGrid::new(&s, Facing::Up);
    let mut wide = SupportGrid::new(&s, Facing::Up);
    for l in &mut wide.landings {
        l.around = Bounds2::around(v2(-1e6, -1e6)).with(v2(1e6, 1e6));
    }
    let around = |grid| {
        let Ok(around) = Surroundings::new::<ToTheEnd>(&s, grid, layer);
        around
    };
    let (near, all) = (around(&up), around(&wide));
    let told = |b: &Bridge| (b.gap, b.corners, b.ends);
    let (mut free, mut resting) = (0, 0);
    for h in s.corners().ids() {
        let ends = [s.corners()[h], s.corners()[h.after()]];
        if ends[0] >= ends[1] {
            continue;
        }
        let (mut own, mut of_all) = (Vec::new(), Vec::new());
        let Ok(rests) = near.bridges_along::<ToTheEnd>(LowEdge { ends }, &mut own);
        let Ok(rests_of_all) = all.bridges_along::<ToTheEnd>(LowEdge { ends }, &mut of_all);
        assert_eq!(rests, rests_of_all);
        let same = own.iter().map(told).eq(of_all.iter().map(told));
        assert!(same, "{ends:?}");
        free += own.len();
        resting += usize::from(rests.is_some());
    }
    assert!(free > 20 && resting > 20, "{free} {resting}");
}
