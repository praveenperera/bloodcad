//! Surfaces that hang on others, and walls inside of a body

use feruscad_kernel::{ORIGIN, RepairErrorKind, Solid, V3, v3};

use super::soups::{
    assert_doubted, cut_at, doubted, level, mended, mended_with, soup, square_at, turned,
};
use crate::support::{around, assert_near, stood};

/// The two triangles between neighbors on two squares, for each side of them
fn walls(low: [V3; 4], high: [V3; 4]) -> Vec<[V3; 3]> {
    let side = |i: usize| {
        let k = (i + 1) % 4;
        [[low[i], low[k], high[k]], [low[i], high[k], high[i]]]
    };
    (0..4).flat_map(side).collect()
}

fn pyramid(rim: [V3; 4], tip: V3) -> [[V3; 3]; 4] {
    [0, 1, 2, 3].map(|i| [rim[i], rim[(i + 1) % 4], tip])
}

#[test]
fn a_loose_flap_on_an_edge_is_dropped() {
    let s = stood(2.0, 2.0, 2.0);
    // it stands out from the top edge or lies inside, turned either way. The last one is a sheet
    // that has three common edges
    let (a, b) = (v3(0.0, 0.0, 2.0), v3(2.0, 0.0, 2.0));
    let (above, below) = (v3(1.0, -1.0, 3.0), v3(1.0, 1.0, 1.0));
    for flap in [
        [a, b, above],
        [b, a, above],
        [a, b, below],
        [b, a, below],
        [v3(0.0, 0.0, 0.0), b, v3(2.0, 2.0, 2.0)],
    ] {
        let r = mended(&soup(&[&s], &[flap]));
        assert_eq!(r.report.dropped.len(), 1);
        assert_eq!(r.solid.triangle_count(), 12);
        assert_near(r.solid.volume(), 8.0, 1e-9);
    }
}

#[test]
fn a_face_with_a_flap_along_every_edge_stays() {
    let s = around(2.0, 2.0, 2.0, v3(0.0, 0.0, 1.0));
    let rim = square_at(1.0, 2.0);
    // larger than the face and smaller than it, up and outward
    for (out, up) in [(3.0, 5.0), (0.5, 0.5)] {
        let ways = [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)];
        let flaps = [0, 1, 2, 3].map(|i| {
            let (x, y) = ways[i];
            [rim[i], rim[(i + 1) % 4], v3(x * out, y * out, 2.0 + up)]
        });
        let r = mended(&soup(&[&s], &flaps));
        assert_eq!(r.report.dropped.len(), 4);
        assert_eq!(r.solid.triangle_count(), 12);
        assert_near(r.solid.volume(), 8.0, 1e-9);
    }
}

#[test]
fn a_lip_around_a_face_is_dropped_with_its_doubt() {
    let s = around(4.0, 4.0, 4.0, v3(0.0, 0.0, 2.0));
    // straight up holds 16 mm3 up to its rim, and one that opens outward more
    for (wide, volume) in [(2.0, 16.0), (2.5, 61.0 / 3.0)] {
        let m = soup(&[&s], &walls(square_at(2.0, 4.0), square_at(wide, 5.0)));
        assert_doubted(&m);
        let r = mended_with(&m, &doubted(f64::INFINITY));
        assert_near(r.solid.volume(), 64.0, 1e-9);
        assert_eq!(r.report.dropped.len(), 1);
        assert!(r.report.holes.is_empty());
        assert_near(r.report.volume_doubt, volume, 1e-9);
        assert_near(r.report.dropped[0].volume, volume, 1e-9);
    }
}

#[test]
fn a_folded_flap_leaves_neither_a_body_nor_a_notch() {
    let s = stood(10.0, 30.0, 40.0);
    let (a, b) = (v3(0.0, 0.0, 40.0), v3(0.0, 30.0, 40.0));
    for (p, q) in [
        (v3(-2.0, 10.0, 41.0), v3(-2.0, 20.0, 43.0)),
        (v3(2.0, 10.0, 39.0), v3(2.0, 20.0, 37.0)),
    ] {
        for flap in [[[a, p, b], [p, q, b]], [[a, b, p], [p, b, q]]] {
            let r = mended(&soup(&[&s], &flap));
            assert_near(r.solid.volume(), 12000.0, 1e-6);
            assert_eq!(r.solid.bodies().unwrap().len(), 1);
            assert_eq!(r.report.dropped.len(), 1);
            assert!(r.report.volume_doubt > 1.0 && r.report.volume_doubt < 100.0);
        }
    }
}

#[test]
fn a_wall_inside_of_a_body_goes_however_it_is_bent() {
    let rim = square_at(3.0, 6.0);
    let halves = [3.0, 9.0].map(|z| around(6.0, 6.0, 6.0, v3(0.0, 0.0, z)));
    // the outside of a box of 12 mm that has corners at half height
    let is_outside = |t: &[V3; 3]| !t.iter().all(|p| p.z == 6.0);
    let all = halves.iter().flat_map(Solid::places);
    let outside: Vec<[V3; 3]> = all.filter(is_outside).collect();
    for tip in [4.5, 6.0, 7.5] {
        for over in [false, true] {
            let wall = pyramid(rim, v3(0.0, 0.0, tip));
            let mut all = outside.clone();
            all.extend(if over { wall.map(turned) } else { wall });
            let r = mended(&soup(&[], &all));
            assert_near(r.solid.volume(), 432.0, 1e-9);
            assert_eq!(r.solid.shell_count(), 1);
            assert_eq!(r.report.dropped.len(), 1);
            assert_eq!(r.report.dropped[0].triangles, 4);
            assert_eq!(r.report.volume_doubt, 0.0);
            // the same with a hole in the upper half, which first has to close: nothing tells the
            // half from a flap then
            all.remove(all.len() - 5);
            assert_doubted(&soup(&[], &all));
        }
    }
}

#[test]
fn a_flat_bottom_is_no_wall_when_a_bent_one_lies_above_it() {
    // a pyramid with its base, and a lower pyramid inside of it that stands on the same edges
    let rim = square_at(3.0, 0.0);
    let mut all = vec![[rim[0], rim[2], rim[1]], [rim[0], rim[3], rim[2]]];
    for tip in [6.0, 2.0] {
        all.extend(pyramid(rim, v3(0.0, 0.0, tip)));
    }
    let r = mended(&soup(&[], &all));
    assert_near(r.solid.volume(), 72.0, 1e-9);
    assert_eq!(r.report.dropped.len(), 1);
    assert_eq!(r.report.dropped[0].triangles, 4);
}

#[test]
fn several_walls_in_one_body_all_go() {
    let mut all = Vec::new();
    for k in 0..5 {
        let low = square_at(2.0, f64::from(k));
        all.extend(walls(low, square_at(2.0, f64::from(k + 1))));
        all.extend([[low[0], low[2], low[1]], [low[0], low[3], low[2]]]);
    }
    let top = square_at(2.0, 5.0);
    all.extend([[top[0], top[1], top[2]], [top[0], top[2], top[3]]]);
    let r = mended(&soup(&[], &all));
    assert_near(r.solid.volume(), 80.0, 1e-9);
    assert_eq!(r.report.dropped.len(), 4);
    assert_eq!(r.solid.shell_count(), 1);
}

#[test]
fn a_body_that_is_inside_out_keeps_its_cavity_beside_others_that_are_not() {
    let at = v3(30.0, 0.0, 9.0);
    let hollow = around(6.0, 6.0, 6.0, at).cut(&around(4.0, 4.0, 4.0, at));
    let inward: Vec<[V3; 3]> = hollow.unwrap().places().map(turned).collect();
    let r = mended(&soup(&[&stood(10.0, 10.0, 20.0)], &inward));
    assert_near(r.solid.volume(), 2152.0, 1e-9);
    assert_eq!(r.report.flipped, 24);
}

#[test]
fn a_body_that_touches_itself_along_an_edge_is_no_flap() {
    // two blocks on a floor whose top edges touch, so four triangles meet at an edge of one surface
    let floor = stood(8.0, 4.0, 2.0);
    let left = around(3.0, 2.0, 4.0, v3(2.5, 1.0, 3.0));
    let right = around(3.0, 2.0, 4.0, v3(5.5, 3.0, 3.0));
    let s = floor.union(&left).unwrap().union(&right).unwrap();
    assert_near(s.volume(), 64.0 + 36.0, 1e-9);
    let (low, high) = (v3(4.0, 2.0, 2.0), v3(4.0, 2.0, 5.0));
    let all: Vec<[V3; 3]> = s.places().collect();
    let is_there = |t: &[V3; 3]| t.contains(&low) && t.contains(&high);
    assert_eq!(all.iter().filter(|t| is_there(t)).count(), 4);
    // a point in the middle of one of the four sides there, whose triangle has its tip on the floor
    let is_low = |t: &[V3; 3]| is_there(t) && t.iter().filter(|p| p.z == 2.0).count() == 2;
    let row = all.iter().position(is_low).unwrap();
    let mut split = all;
    let t = split.remove(row);
    let k = (0..3).find(|&k| t[k] != low && t[k] != high).unwrap();
    let (tip, a, b) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
    let middle = (a + b) * 0.5;
    split.extend([[tip, a, middle], [tip, middle, b]]);
    let r = mended(&soup(&[], &split));
    assert_near(r.solid.volume(), 100.0, 1e-9);
    assert_eq!(r.report.split_edges, 3);
    assert!(r.report.dropped.is_empty() && r.report.holes.is_empty());

    // without the lower half of that triangle, which a cut takes away
    let is_lower = |t: &[V3; 3]| t.contains(&middle) && t.contains(&low);
    let row = split.iter().position(is_lower).unwrap();
    split.remove(row);
    let r = mended_with(&soup(&[], &split), &cut_at(level(4.0)));
    assert_near(r.solid.volume(), 12.0, 1e-9);
    assert!(r.report.dropped.is_empty() && r.report.holes.is_empty());
}

#[test]
fn a_flap_that_touches_itself_along_an_edge_has_its_whole_volume() {
    // two blocks that touch along an edge on a floor, which hangs on a larger body by three triangles
    // at an edge
    let left = around(3.0, 2.0, 4.0, v3(2.5, 1.0, 3.0));
    let right = around(3.0, 2.0, 4.0, v3(5.5, 3.0, 3.0));
    let floor = stood(8.0, 4.0, 2.0);
    let open = floor.union(&left).unwrap().union(&right).unwrap();
    let mut open: Vec<[V3; 3]> = open.places().collect();
    let is_missing =
        |t: &[V3; 3]| t.iter().all(|p| p.x == 0.0) && t.iter().filter(|p| p.z == 0.0).count() == 2;
    open.remove(open.iter().position(is_missing).unwrap());
    let beside = around(10.0, 4.0, 10.0, v3(-5.0, 2.0, -5.0));
    let r = mended_with(&soup(&[&beside], &open), &doubted(1.0));
    assert_near(r.solid.volume(), 400.0, 1e-9);
    assert_eq!(r.report.dropped.len(), 1);
    assert_near(r.report.dropped[0].volume, 100.0, 1e-9);
    assert_near(r.report.volume_doubt, 100.0, 1e-9);
}

#[test]
fn a_wall_that_a_dropped_flap_hung_on_leaves_its_volume_open() {
    // a cube with a cavity and a wall across both. The upper half of the cavity has a hole, so it goes
    // as a flap, and with it nothing tells the lower half from a bent wall
    let halves = |size: f64, height: f64| {
        let side = |z: f64| around(size, size, height, v3(0.0, 0.0, z));
        let both = [side(-height / 2.0), side(height / 2.0)];
        let all: Vec<[V3; 3]> = both.iter().flat_map(|s| s.places()).collect();
        all.into_iter().filter(|t| !t.iter().all(|p| p.z == 0.0))
    };
    let frame = around(10.0, 10.0, 5.0, v3(0.0, 0.0, -2.5));
    let frame = frame.cut(&around(4.0, 4.0, 9.0, ORIGIN)).unwrap();
    let wall = frame.places().filter(|t| t.iter().all(|p| p.z == 0.0));
    let mut all: Vec<[V3; 3]> = halves(10.0, 5.0).chain(wall).collect();
    all.extend(halves(4.0, 2.0).map(turned));
    let whole = mended(&soup(&[], &all));
    assert_near(whole.solid.volume(), 936.0, 1e-9);
    assert_eq!(whole.report.volume_doubt, 0.0);

    let is_top = |t: &[V3; 3]| t.iter().all(|p| p.z == 2.0);
    all.remove(all.iter().position(is_top).unwrap());
    let r = mended_with(&soup(&[], &all), &doubted(1.0));
    assert_near(r.solid.volume(), 1000.0, 1e-9);
    assert_near(r.report.volume_doubt, 64.0, 1e-9);
}

#[test]
fn half_of_a_cavity_is_not_taken_for_a_wall() {
    // a slab with a pocket, and over the pocket the upper half of a cavity, which closes the slab as
    // well as the pocket does, but inside out
    let slab = around(10.0, 10.0, 5.0, v3(0.0, 0.0, -2.5));
    let slab = slab.cut(&around(4.0, 4.0, 2.0, ORIGIN)).unwrap();
    let cap = around(4.0, 4.0, 3.0, v3(0.0, 0.0, 1.5));
    let cap = cap.places().filter(|t| !t.iter().all(|p| p.z == 0.0));
    let mesh = soup(&[&slab], &cap.map(turned).collect::<Vec<_>>());
    let e = mesh.repair(&doubted(1.0)).unwrap_err();
    assert_eq!(e.kind, RepairErrorKind::BranchingEdge);
    let place = e.place.unwrap();
    assert_eq!((place.x.abs(), place.y.abs(), place.z), (2.0, 2.0, 0.0));
}
