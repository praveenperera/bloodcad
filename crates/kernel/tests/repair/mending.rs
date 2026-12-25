//! Loose, turned, doubled and missing triangles

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use feruscad_kernel::{
    Affine, Axis, Budget, Direction, Id, InnerFacing, Limit, Loop, Mesh, MeshFaults, ORIGIN,
    Profile, RepairErrorKind, RepairOptions, RingOptions, ShapeErrorKind, Solid, Surface,
    Tolerance, V3, extrude, sphere, torus, trig::sin_cos_degrees, v2, v3,
};

use super::soups::{
    assert_doubted, cube, doubted, heap, loose, mended, mended_with, refusal, soup, those, turned,
};
use crate::support::{around, assert_near, rod, stood};

#[test]
fn a_clean_mesh_comes_back_unchanged() {
    let ring = torus(10.0, 3.0, RingOptions::default()).unwrap();
    let hollow = cube(6.0, 0.0, 0.0, 0.0).cut(&cube(4.0, 0.0, 0.0, 0.0));
    for s in [stood(1.0, 2.0, 3.0), hollow.unwrap(), ring] {
        let r = mended(&s.to_mesh());
        assert!(r.report.is_unchanged(), "{:?}", r.report);
        assert_eq!(r.solid.corners(), s.corners());
        assert_eq!(r.solid.points(), s.points());
        assert_near(r.report.volume_before, s.volume(), 1e-9);
        assert!(s.to_mesh().faults().is_clean());
    }
}

#[test]
fn loose_cracked_and_turned_triangles_come_together() {
    let bore = rod(4.0, 30.0, v3(15.0, 10.0, 0.0), Direction::Z);
    let s = stood(30.0, 20.0, 10.0).cut(&bore).unwrap();
    let m = loose(&s, &[], &[1, 5, 20, 33]);
    assert_eq!(m.faults().open_edges, 3 * s.triangle_count());
    let r = mended(&m);
    assert_eq!(r.report.flipped, 4);
    assert!(r.report.holes.is_empty() && !r.report.was_closed);
    assert_near(r.solid.volume(), s.volume(), 1e-9);
    assert_eq!(r.solid.points().len(), s.points().len());

    // cracks of up to half a micron, larger than the rounding of a file
    let mut points = m.points().as_slice().to_vec();
    for (i, p) in points.iter_mut().enumerate() {
        p.x += 5e-4 * ((i * 7 % 11) as f64 / 10.0 - 0.5);
    }
    let triangles = m.triangles().iter().map(|t| t.map(|p| p.row() as u32));
    let torn = Mesh::new(points, triangles.collect()).unwrap();
    let cracked = mended(&torn);
    assert_near(cracked.solid.volume(), s.volume(), 0.2);
    assert!(cracked.report.farthest_move > 0.0 && cracked.report.farthest_move <= 0.001);
    // without welding the same mesh stays in pieces, and the repair says so
    let unwelded = RepairOptions {
        weld: 0.0,
        largest_hole: 1.0,
        ..RepairOptions::default()
    };
    assert!(torn.repair(&unwelded).is_err());
}

#[test]
fn a_surface_that_is_inside_out_is_turned_over_and_its_cavity_stays() {
    let s = cube(6.0, 0.0, 0.0, 0.0).cut(&cube(4.0, 0.0, 0.0, 0.0));
    let s = s.unwrap();
    let r = mended(&loose(&s, &[], &those(&s, |_| true)));
    assert_near(r.solid.volume(), 152.0, 1e-9);
    assert_eq!(r.report.flipped, s.triangle_count());
    assert_near(r.report.volume_before, -152.0, 1e-9);
}

#[test]
fn holes_are_closed_and_reported_and_wide_ones_are_refused() {
    let s = cube(4.0, 0.0, 0.0, 0.0);
    // one triangle missing, a whole face missing, and two faces that meet at an edge
    for skip in [&[0][..], &[0, 1], &[0, 1, 4, 5]] {
        let m = loose(&s, skip, &[]);
        let r = mended_with(&m, &doubted(1.0));
        assert_eq!(r.report.holes.len(), 1);
        if skip.len() < 4 {
            assert_near(r.solid.volume(), 64.0, 1e-9);
            assert_near(r.report.holes[0].area, 8.0 * skip.len() as f64, 1e-9);
            mended(&m);
        } else {
            // without two faces the rim fits a wedge as well as a cube
            assert_doubted(&m);
        }
        let narrow = RepairOptions {
            largest_hole: 4.0,
            ..RepairOptions::default()
        };
        let RepairErrorKind::HoleTooWide { width, most } = refusal(&m, &narrow) else {
            panic!("another reason");
        };
        assert!(width > 5.6 && most == 4.0);
    }
}

#[test]
fn the_ring_between_two_walls_is_one_hole_with_an_island() {
    // not two covers on top of each other
    let rods = [4.0, 2.0].map(|r| rod(r, 5.0 / r * 4.0, ORIGIN, Direction::Z));
    let pipe = rods[0].cut(&rods[1]).unwrap();
    let high = pipe.bounds().high.z;
    let top = those(&pipe, |t| t.iter().all(|p| p.z == high));
    let area = top.iter().fold(0.0, |sum, &t| {
        sum + pipe.normal(feruscad_kernel::Triangle::new(t)).len() / 2.0
    });
    let wide = RepairOptions {
        largest_hole: 20.0,
        ..RepairOptions::default()
    };
    let r = mended_with(&loose(&pipe, &top, &[]), &wide);
    assert_near(r.solid.volume(), pipe.volume(), 1e-9);
    assert_eq!(r.report.holes.len(), 1);
    assert_near(r.report.holes[0].area, area, 1e-9);
}

#[test]
fn a_hole_in_a_round_wall_has_a_bent_cover() {
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    let gap = those(&ball, |t| (t[0] - v3(5.0, 0.0, 0.0)).len() < 1.5);
    let r = mended(&loose(&ball, &gap, &[]));
    assert_eq!(r.report.holes.len(), 1);
    assert_near(r.solid.volume(), ball.volume(), 1.5);
    assert!(r.solid.volume() < ball.volume());
}

#[test]
fn a_point_in_the_middle_of_an_edge_leaves_no_crack() {
    // the top of the box is cut in three, the wall below it is not
    let points = [
        (0.0, 0.0, 0.0),
        (4.0, 0.0, 0.0),
        (4.0, 3.0, 0.0),
        (0.0, 3.0, 0.0),
        (0.0, 0.0, 2.0),
        (4.0, 0.0, 2.0),
        (4.0, 3.0, 2.0),
        (0.0, 3.0, 2.0),
        (1.0, 0.0, 2.0),
        (2.5, 0.0, 2.0),
    ];
    let triangles = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 8, 7],
        [8, 9, 7],
        [9, 6, 7],
        [9, 5, 6],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    let points = points.iter().map(|&(x, y, z)| v3(x, y, z)).collect();
    let m = Mesh::new(points, triangles.to_vec()).unwrap();
    let four = MeshFaults {
        open_edges: 4,
        ..MeshFaults::default()
    };
    assert_eq!(m.faults(), four);
    let r = mended(&m);
    assert_near(r.solid.volume(), 24.0, 1e-12);
    assert_eq!(r.report.split_edges, 2);
    assert!(r.report.holes.is_empty());
}

#[test]
fn copies_flat_scraps_and_tiny_pieces_go_and_the_report_lists_them() {
    let s = cube(4.0, 0.0, 0.0, 0.0);
    let crumb = cube(0.1, 9.0, 0.0, 0.0);
    let both = heap(&[&s, &crumb]);
    let mut triangles: Vec<[u32; 3]> = both
        .triangles()
        .iter()
        .map(|t| t.map(|p| p.row() as u32))
        .collect();
    triangles.extend([triangles[0], [0, 0, 1]]);
    let m = Mesh::new(both.points().as_slice().to_vec(), triangles).unwrap();
    assert_eq!(m.faults().collapsed, 1);
    let coarse = RepairOptions {
        smallest_piece: 0.01,
        ..RepairOptions::default()
    };
    let r = mended_with(&m, &coarse);
    assert_eq!((r.report.copies, r.report.collapsed), (1, 1));
    let [piece] = r.report.dropped[..] else {
        panic!("{:?}", r.report.dropped);
    };
    assert_near(piece.volume, 0.001, 1e-9);
    assert_near(piece.center.x, 9.0, 1e-9);
    assert_eq!(piece.triangles, 12);
    assert_near(r.solid.volume(), 64.0, 1e-9);
    let kept = mended(&m);
    assert!(kept.report.dropped.is_empty());
    assert_eq!(kept.solid.bodies().unwrap().len(), 2);
}

#[test]
fn bodies_that_run_into_each_other_become_one_and_those_that_touch_stay_apart() {
    let a = cube(2.0, 0.0, 0.0, 0.0);
    let r = mended(&heap(&[&a, &cube(2.0, 1.0, 0.5, 0.25)]));
    assert_eq!(r.report.joined, 1);
    assert_near(r.solid.volume(), 16.0 - 1.0 * 1.5 * 1.75, 1e-9);
    assert_near(r.report.volume_before, 16.0, 1e-9);
    // one that lies whole in the other ran into nothing, and it can be a hollow that is inside out
    let heaped = heap(&[&cube(6.0, 0.0, 0.0, 0.0), &a]);
    let refused = heaped.repair(&RepairOptions::default()).unwrap_err();
    assert!(matches!(
        refused.kind,
        RepairErrorKind::UncertainVolume { .. }
    ));
    let anyway = RepairOptions {
        largest_doubt: 0.04,
        ..RepairOptions::default()
    };
    let swallowed = mended_with(&heaped, &anyway);
    assert_eq!(
        (swallowed.report.joined, swallowed.report.inner.len()),
        (0, 1)
    );
    assert_near(swallowed.report.volume_doubt, 8.0, 1e-9);
    assert_near(swallowed.solid.volume(), 216.0, 1e-9);
    // two cubes on one edge, with common point numbers there
    let pair = soup(&[&a, &cube(2.0, 2.0, 2.0, 0.0)], &[]);
    assert_eq!(pair.faults().crowded_edges, 1);
    let two = mended(&pair);
    assert_eq!(two.solid.bodies().unwrap().len(), 2);
    assert_near(two.solid.volume(), 16.0, 1e-9);
}

#[test]
fn only_bodies_that_overlap_are_joined() {
    let places = [
        (0.0, 0.0, 0.0),
        (50.0, 0.0, 0.0),
        (2.0, 0.0, 0.0),
        (51.0, 0.5, 0.25),
    ];
    let four = places.map(|(x, y, z)| cube(2.0, x, y, z));
    let r = mended(&heap(&four.each_ref()));
    assert_eq!(r.report.joined, 1);
    assert_near(r.solid.volume(), 32.0 - 1.0 * 1.5 * 1.75, 1e-9);
    let bodies = r.solid.bodies().unwrap();
    assert_eq!(bodies.len(), 3);
    assert_near(bodies[0].volume(), 8.0, 1e-9);
}

/// A band with one twist, which has one side only
pub(super) fn twisted(far: f64, z: f64) -> Vec<[V3; 3]> {
    let ends = |i: usize| {
        let (s, c) = sin_cos_degrees(30.0 * i as f64);
        let (t, d) = sin_cos_degrees(15.0 * i as f64);
        let end = |w: f64| v3((far + w * d) * c, (far + w * d) * s, z + w * t);
        if i == 12 {
            // the same places as at the start, the other way around
            let start = |w: f64| v3(far + w, 0.0, z);
            [start(1.0), start(-1.0)]
        } else {
            [end(-1.0), end(1.0)]
        }
    };
    let cells = (0..12).map(|i| (ends(i), ends(i + 1)));
    cells
        .flat_map(|([a, b], [c, d])| [[a, c, b], [b, c, d]])
        .collect()
}

#[test]
fn what_cannot_be_repaired_fails_with_a_reason() {
    let empty = Mesh::new(Vec::new(), Vec::new()).unwrap();
    assert!(empty.is_empty() && !cube(1.0, 0.0, 0.0, 0.0).to_mesh().is_empty());
    let standard = RepairOptions::default();
    assert_eq!(refusal(&empty, &standard), RepairErrorKind::Empty);

    let wide = RepairOptions {
        largest_hole: 100.0,
        ..standard
    };
    let band = Mesh::from_places(&twisted(10.0, 0.0)).unwrap();
    assert_eq!(refusal(&band, &wide), RepairErrorKind::OneSided);

    // three triangles that run the same way along one edge
    let tips = [v3(0.0, 2.0, 0.0), v3(0.0, 0.0, 2.0), v3(0.0, -2.0, 0.0)];
    let fan = tips.map(|tip| [v3(2.0, 0.0, 0.0), ORIGIN, tip]);
    assert!(soup(&[], &fan).repair(&standard).is_err());

    // one body that passes through itself
    let ring = cube(6.0, 0.0, 0.0, 0.0).cut(&cube(4.0, 0.0, 0.0, 0.0));
    let ring = ring.unwrap();
    let pushed = ring
        .places()
        .map(|t| t.map(|p| if p.x > 2.5 { v3(1.0, p.y, p.z) } else { p }));
    let pushed = Mesh::from_places(&pushed.collect::<Vec<_>>()).unwrap();
    let error = pushed.repair(&standard).unwrap_err();
    assert_eq!(error.kind, RepairErrorKind::CrossesItself);
    assert!(error.place.is_some());

    let sheet = [[ORIGIN, v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)]];
    assert_eq!(
        refusal(&soup(&[], &sheet), &standard),
        RepairErrorKind::Nothing
    );
}

#[test]
fn numbers_that_mean_nothing_are_refused() {
    let m = stood(2.0, 2.0, 2.0).to_mesh();
    let standard = RepairOptions::default();
    let mut cases = vec![RepairOptions {
        weld: 1.01,
        ..standard
    }];
    for bad in [-1.0, f64::NAN] {
        cases.extend([
            RepairOptions {
                weld: bad,
                ..standard
            },
            RepairOptions {
                largest_hole: bad,
                ..standard
            },
            RepairOptions {
                smallest_piece: bad,
                ..standard
            },
            RepairOptions {
                largest_doubt: bad,
                ..standard
            },
        ]);
    }
    for options in cases {
        assert_eq!(refusal(&m, &options), RepairErrorKind::BadNumber);
    }
}

#[test]
fn simplifying_merges_the_triangles_of_flat_faces() {
    // every triangle of a cube cut in three around its middle
    let cube = cube(4.0, 1.0, 2.0, 3.0);
    let places = cube.places().flat_map(|[a, b, c]| {
        let m = (a + b + c) * (1.0 / 3.0);
        [[a, b, m], [b, c, m], [c, a, m]]
    });
    let fine = Mesh::from_places(&places.collect::<Vec<_>>()).unwrap();
    let fine = fine.to_solid().unwrap();
    let plain = fine.simplified().unwrap();
    assert_eq!((fine.triangle_count(), plain.triangle_count()), (36, 12));
    assert_near(plain.volume(), 64.0, 1e-9);
    let flat = |f| matches!(plain.surface(f), Some(Surface::Flat { .. }));
    assert!(plain.face_numbers().iter().all(|&f| flat(f)));
}

#[test]
fn two_holes_that_share_a_corner_are_closed_one_by_one() {
    let s = cube(4.0, 0.0, 0.0, 0.0);
    let all: Vec<[V3; 3]> = s.places().collect();
    // two triangles that meet in one point only
    let shared = |t: &[V3; 3]| t.iter().filter(|p| all[0].contains(p)).count();
    let other = (1..12).find(|&t| shared(&all[t]) == 1).unwrap();
    let left: Vec<[V3; 3]> = (1..12).filter(|&t| t != other).map(|t| all[t]).collect();
    let r = mended(&soup(&[], &left));
    assert_eq!(r.report.holes.len(), 2);
    assert_eq!(r.solid.triangle_count(), 12);
    assert_near(r.solid.volume(), 64.0, 1e-9);
}

#[test]
fn a_triangle_doubled_back_to_back_keeps_one_side() {
    // no two triangles share a point, as when each was rounded on its own
    let mut places = Vec::new();
    for (t, corners) in cube(4.0, 0.0, 0.0, 0.0).places().enumerate() {
        let moved = corners.map(|p| p + v3(t as f64 * 1e-5, 0.0, 0.0));
        places.push(moved);
        if t == 5 {
            places.push(turned(moved));
        }
    }
    let r = mended(&soup(&[], &places));
    assert_eq!(r.report.copies, 1);
    assert!(r.report.holes.is_empty() && r.report.dropped.is_empty());
    assert_eq!(r.solid.triangle_count(), 12);
    assert_near(r.solid.volume(), 64.0, 1e-2);
}

#[test]
fn a_patch_doubled_back_to_back_keeps_one_side() {
    let s = stood(4.0, 6.0, 8.0);
    for doubled in [1, 2, 6] {
        let backs: Vec<[V3; 3]> = s.places().take(doubled).map(turned).collect();
        let r = mended(&soup(&[&s], &backs));
        assert_eq!(r.report.copies, doubled);
        assert!(r.report.holes.is_empty());
        assert_eq!(r.solid.triangle_count(), 12);
        assert_near(r.solid.volume(), 192.0, 1e-9);
    }
}

/// The mirror image beyond x = 4, whose common face has the same triangles
fn mirrored(t: [V3; 3]) -> [V3; 3] {
    turned(t.map(|p| v3(8.0 - p.x, p.y, p.z)))
}

#[test]
fn bodies_that_share_a_face_keep_both_sides_of_it() {
    let a = stood(4.0, 4.0, 4.0);
    let other: Vec<[V3; 3]> = a.places().map(mirrored).collect();
    let r = mended(&soup(&[&a], &other));
    assert_eq!(r.report.copies, 0);
    assert_eq!(r.solid.bodies().unwrap().len(), 2);
    assert_near(r.solid.volume(), 128.0, 1e-9);
}

#[test]
fn touching_bodies_with_a_hole_beside_the_contact_are_in_doubt() {
    let a = stood(4.0, 4.0, 4.0);
    let mut places: Vec<[V3; 3]> = a.places().collect();
    // one triangle that has an edge on the contact at x = 4, but does not lie in it
    let at_rim = |t: &[V3; 3]| t.iter().filter(|p| p.x == 4.0).count() == 2;
    places.remove(places.iter().position(at_rim).unwrap());
    places.extend(a.places().map(mirrored));
    assert_doubted(&soup(&[], &places));
}

#[test]
fn touching_bodies_on_common_points_need_no_repair() {
    let m = soup(&[&cube(2.0, 0.0, 0.0, 0.0), &cube(2.0, 2.0, 0.0, 0.0)], &[]);
    assert!(m.faults().crowded_edges > 0);
    let r = mended(&m);
    assert!(r.report.was_closed && r.report.is_unchanged());
    assert_eq!(r.solid.bodies().unwrap().len(), 2);
}

#[test]
fn the_cover_of_a_hole_stays_off_an_edge_between_two_of_its_corners() {
    // two pockets with a ridge from a to c between them, open above. The smallest cover would lie
    // on that ridge
    let [a, b, c, d] = [
        ORIGIN,
        v3(1.0, 3.0, 1.0),
        v3(2.0, 0.0, 0.0),
        v3(1.0, -3.0, 1.0),
    ];
    let (q, r) = (v3(1.0, 1.5, -2.0), v3(1.0, -1.5, -2.0));
    let open = [
        [a, c, q],
        [c, b, q],
        [b, a, q],
        [c, a, r],
        [a, d, r],
        [d, c, r],
    ];
    let one = mended_with(&soup(&[], &open), &doubted(f64::INFINITY));
    // three tetrahedra: one in each pocket, and one above the ridge
    assert_eq!(one.solid.bodies().unwrap().len(), 1);
    assert_near(one.solid.volume(), 7.0, 1e-9);
}

#[test]
fn rims_within_rims_get_a_ring_each_and_the_bore_stays_open() {
    // two walls around a bore, on one floor
    let up = v3(0.0, 0.0, 0.5);
    let moat = around(8.0, 8.0, 5.0, up).cut(&around(6.0, 6.0, 9.0, ORIGIN));
    let cup = around(10.0, 10.0, 6.0, ORIGIN).cut(&moat.unwrap()).unwrap();
    let cup = cup.cut(&around(4.0, 4.0, 5.0, up)).unwrap();
    let high = cup.bounds().high.z;
    let top = those(&cup, |t| t.iter().all(|p| (p.z - high).abs() <= 1e-9));
    let wide = RepairOptions {
        largest_hole: 100.0,
        ..RepairOptions::default()
    };
    let r = mended_with(&loose(&cup, &top, &[]), &wide);
    assert_near(r.solid.volume(), cup.volume(), 1e-9);
    assert_near(r.solid.area(), cup.area(), 1e-9);
    let areas: Vec<f64> = r.report.holes.iter().map(|h| h.area).collect();
    assert_eq!(areas.len(), 2);
    assert_near(areas[0], 36.0, 1e-9);
    assert_near(areas[1], 20.0, 1e-9);
}

#[test]
fn a_patch_missing_from_a_drum_is_covered_without_flat_triangles() {
    let mut points = vec![ORIGIN, v3(0.0, 0.0, 12.0)];
    for row in 0..7 {
        for i in 0..16 {
            let (s, c) = sin_cos_degrees(22.5 * f64::from(i));
            points.push(v3(8.0 * c, 8.0 * s, 2.0 * f64::from(row)));
        }
    }
    for wide in 2..5 {
        let mut triangles = Vec::new();
        for i in 0..16 {
            let k = (i + 1) % 16;
            triangles.extend([[0, 2 + k, 2 + i], [1, 98 + i, 98 + k]]);
            for row in 0..6 {
                if i < wide && (1..5).contains(&row) {
                    continue;
                }
                let (a, b) = (2 + 16 * row + i, 2 + 16 * row + k);
                triangles.extend([[a, b, b + 16], [a, b + 16, a + 16]]);
            }
        }
        let options = RepairOptions {
            largest_hole: 30.0,
            largest_doubt: 0.2,
            ..RepairOptions::default()
        };
        let r = mended_with(&Mesh::new(points.clone(), triangles).unwrap(), &options);
        assert_eq!(r.report.holes.len(), 1);
        // a flat cover from rim to rim is the least that can be, and the drum is the most
        let drum = 16.0 * 32.0 * sin_cos_degrees(22.5).0 * 12.0;
        assert!(r.solid.volume() < drum && r.solid.volume() > drum * 0.8);
        // and a file can hold it
        let short = |x: f64| f64::from(x as f32);
        let stored = r.solid.places();
        let stored = stored.map(|t| t.map(|p| v3(short(p.x), short(p.y), short(p.z))));
        let stored = soup(&[], &stored.collect::<Vec<_>>()).to_solid().unwrap();
        assert_eq!(stored.self_crossing(), Ok(None));
    }
}

#[test]
fn a_cavity_that_touches_the_outside_from_within_stays_a_cavity() {
    let block = cube(6.0, 0.0, 0.0, 0.0);
    let axis = Axis {
        through: ORIGIN,
        direction: Direction::new(v3(3.0, 1.0, 2.0)).unwrap(),
    };
    let places = [Affine::IDENTITY, Affine::turn(28.0, axis)];
    // with the tip at an edge, at a corner and on a face
    for tip in [v3(3.0, 3.0, 0.4), v3(3.0, 3.0, 3.0), v3(3.0, 0.3, 0.4)] {
        let p = [
            tip,
            v3(1.0, 1.0, 0.0),
            v3(1.0, 0.0, 1.0),
            v3(0.0, 0.5, -0.5),
        ];
        let six = (p[1] - tip).dot((p[2] - tip).cross(p[3] - tip));
        // the four sides, first the one across from the tip, then those at the tip
        let mut sides = [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]];
        for _ in 0..4 {
            let inner = sides.map(|c| c.map(|i| p[i]));
            // facing into the cavity
            let inner = if six > 0.0 { inner.map(turned) } else { inner };
            for m in places {
                let all = block.places().chain(inner).map(|t| t.map(|p| m.point(p)));
                let r = mended(&soup(&[], &all.collect::<Vec<_>>()));
                assert_near(r.solid.volume(), 216.0 - six.abs() / 6.0, 1e-9);
                assert!(r.report.is_unchanged());
                assert_eq!(r.solid.bodies().unwrap().len(), 1);
            }
            sides.rotate_left(1);
        }
    }
}

#[test]
fn the_report_counts_each_turned_triangle_once() {
    let s = cube(4.0, 0.0, 0.0, 0.0);
    let r = mended(&loose(&s, &[], &[0, 1, 2, 3, 4, 5, 6, 7]));
    assert_eq!(r.report.flipped, 8);
    // a large cube inside out beside a small one that is right
    let small = cube(1.0, 9.0, 0.0, 0.0);
    let inward: Vec<[V3; 3]> = s.places().map(turned).chain(small.places()).collect();
    let two = mended(&soup(&[], &inward));
    assert_eq!(two.report.flipped, 12);
    assert_near(two.solid.volume(), 65.0, 1e-9);
}

/// The volume that a mesh without a solid would hide in a debug build
#[test]
fn a_repair_gives_the_same_twice() {
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    let gap = those(&ball, |t| (t[0] - v3(5.0, 0.0, 0.0)).len() < 1.5);
    let m = loose(&ball, &gap, &[3, 7]);
    let once: Solid = mended(&m).solid;
    let again = mended(&once.to_mesh());
    assert!(again.report.is_unchanged());
    assert_eq!(again.solid.points(), once.points());
    assert_eq!(again.solid.corners(), mended(&m).solid.corners());
}

#[test]
fn a_cavity_that_reaches_into_another_body_stays_a_cavity() {
    // the cavity of the first cube lies partly in the second one, or as a whole
    for (cavity, left) in [(0.0, 6.0), (2.5, 0.0)] {
        let hollow = cube(8.0, 0.0, 0.0, 0.0).cut(&cube(2.0, cavity, 0.0, 0.0));
        let hollow = hollow.unwrap();
        // it starts at x = 0.5, so it holds less than half of the first one
        let other = cube(10.0, 5.5, 0.5, 0.25);
        let volume = 512.0 + 1000.0 - 3.5 * 64.0 - left;
        assert_near(hollow.union(&other).unwrap().volume(), volume, 1e-9);
        for is_over in [false, true] {
            let all = hollow.places().map(|t| if is_over { turned(t) } else { t });
            let r = mended(&soup(&[&other], &all.collect::<Vec<_>>()));
            assert_near(r.solid.volume(), volume, 1e-9);
            assert_eq!(r.report.joined, 1);
            assert_eq!(r.report.flipped, if is_over { 24 } else { 0 });
        }
    }
}

#[test]
fn an_inward_surface_that_sticks_out_of_a_body_is_refused() {
    let big = cube(10.0, 0.0, 0.0, 0.0);
    let inward =
        |x: f64| -> Vec<[V3; 3]> { cube(4.0, x, 0.5, 0.25).places().map(turned).collect() };
    // most of it lies in the other cube, so it can be a broken cavity or a body that is inside out
    let e = soup(&[&big], &inward(4.0))
        .repair(&RepairOptions::default())
        .unwrap_err();
    assert_eq!(e.kind, RepairErrorKind::CrossesItself);
    // where the two pass through each other
    let place = e.place.unwrap();
    assert_near(place.x, 5.0, 1e-9);
    assert!((place.y - 0.5).abs() <= 2.0 && (place.z - 0.25).abs() <= 2.0);

    // little of it lies in the other one, so it is a body
    let r = mended(&soup(&[&big], &inward(6.0)));
    assert_near(r.solid.volume(), 1000.0 + 64.0 - 16.0, 1e-9);
    assert_eq!((r.report.flipped, r.report.joined), (12, 1));
}

#[test]
fn a_part_that_welding_folds_is_mended_with_less_of_it() {
    // the front has a bend of 0.0006 mm, so the top has a triangle that is as thin
    let front = [v2(0.0, 0.0), v2(5.0, -0.0006), v2(10.0, 0.0)];
    let outline = front.into_iter().chain([v2(10.0, 8.0), v2(0.0, 8.0)]);
    let outline = Loop::polygon(&outline.collect::<Vec<_>>()).unwrap();
    let outline = Profile::new(outline).unwrap();
    let s = extrude(&outline, 4.0, Tolerance::STANDARD).unwrap();
    let is_on = |t: &[V3; 3], a: V3, b: V3| (0..3).find(|&k| t[k] == a && t[(k + 1) % 3] == b);
    let mut split = Vec::new();
    // a point on the long side of the thin triangle, and one on a short side, in one neighbor each
    let cuts = [
        (v3(0.0, 0.0, 4.0), v3(10.0, 0.0, 4.0), 0.495),
        (v3(10.0, 0.0, 4.0), v3(5.0, -0.0006, 4.0), 0.8),
    ];
    let mut found = 0;
    for t in s.places() {
        let cut = cuts
            .iter()
            .find_map(|&(a, b, x)| Some((is_on(&t, a, b)?, a + (b - a) * x)));
        match cut {
            Some((k, p)) => {
                found += 1;
                let [a, b, c] = [t[k], t[(k + 1) % 3], t[(k + 2) % 3]];
                split.extend([[a, p, c], [p, b, c]]);
            }
            None => split.push(t),
        }
    }
    assert_eq!(found, 2);
    let r = mended(&soup(&[], &split));
    assert_near(r.solid.volume(), s.volume(), 1e-6);
    assert!(r.report.farthest_move < 0.01);
}

#[test]
fn a_speck_that_faces_inward_is_dropped_with_the_volume_that_it_takes_away() {
    let s = cube(4.0, 0.0, 0.0, 0.0);
    let hollow = cube(0.1, 0.0, 0.0, 0.0);
    let mut places: Vec<[V3; 3]> = s.places().collect();
    places.extend(hollow.places().map(|[a, b, c]| [a, c, b]));
    let m = Mesh::from_places(&places).unwrap();
    let kept = mended(&m);
    assert_near(kept.solid.volume(), 64.0 - 0.001, 1e-9);
    let coarse = RepairOptions {
        smallest_piece: 0.01,
        ..RepairOptions::default()
    };
    let r = mended_with(&m, &coarse);
    let [piece] = r.report.dropped[..] else {
        panic!("{:?}", r.report.dropped);
    };
    assert_near(piece.volume, 0.001, 1e-9);
    assert_near(r.solid.volume(), 64.0, 1e-9);
}

#[test]
fn a_mesh_is_not_mended_again_with_another_weld_once_the_budget_is_used_up() {
    // a small mesh is done before anybody looks at the budget
    let ball = sphere(4.0, RingOptions::default()).unwrap();
    let m = heap(&[&ball]);
    assert!(m.triangles().len() > 1024);
    let stopped = Budget {
        stop: Some(Arc::new(AtomicBool::new(true))),
        ..Budget::default()
    };
    let mut seen = None;
    let ran = stopped.run(|| seen = m.repair(&RepairOptions::default()).err());
    assert_eq!(ran, Err(Limit::Stopped));
    let e = seen.unwrap();
    let kind = RepairErrorKind::Shape(ShapeErrorKind::OverBudget(Limit::Stopped));
    assert_eq!((e.kind, e.place), (kind, None));
}

#[test]
fn a_surface_in_the_material_is_a_hollow_only_if_its_triangles_say_so() {
    let whole = cube(20.0, 0.0, 0.0, 0.0);
    let ball = sphere(3.0, RingOptions::default()).unwrap();
    let (all, inside) = (ball.triangle_count(), ball.volume());
    // the first `many` triangles of the ball face outward, and the others line a hollow
    let soup_with = |many: usize, is_inside_out: bool| {
        let lining = ball.places().enumerate();
        let lining = lining.map(|(i, t)| if i < many { t } else { turned(t) });
        let places: Vec<[V3; 3]> = whole
            .places()
            .chain(lining)
            .map(|t| if is_inside_out { turned(t) } else { t })
            .collect();
        Mesh::from_places(&places).unwrap()
    };
    let anyway = RepairOptions {
        largest_doubt: f64::INFINITY,
        ..RepairOptions::default()
    };
    for is_inside_out in [false, true] {
        for many in [0, all / 10] {
            let r = mended(&soup_with(many, is_inside_out));
            assert_near(r.solid.volume(), 8000.0 - inside, 1e-6);
            assert_eq!((r.report.inner.len(), r.report.volume_doubt), (0, 0.0));
        }
        // a program that writes a hollow inside out writes a body in a body
        for many in [all - all / 10, all] {
            let m = soup_with(many, is_inside_out);
            let e = m.repair(&RepairOptions::default()).unwrap_err();
            assert!(matches!(e.kind, RepairErrorKind::UncertainVolume { .. }));
            assert!(e.place.unwrap().len() < 0.1);
            let r = mended_with(&m, &anyway);
            assert_near(r.solid.volume(), 8000.0, 1e-6);
            let [inner] = r.report.inner[..] else {
                panic!("{:?}", r.report.inner);
            };
            assert_eq!(inner.facing, InnerFacing::Outward);
            assert_near(inner.volume, inside, 1e-6);
            assert_near(r.report.volume_doubt, inside, 1e-6);
            assert_eq!(r.report.joined, 0);
        }
        for many in [4 * all / 10, 6 * all / 10] {
            let m = soup_with(many, is_inside_out);
            let e = m.repair(&RepairOptions::default()).unwrap_err();
            let RepairErrorKind::UncertainVolume { share, most } = e.kind else {
                panic!("{e:?}");
            };
            assert!(share > most, "{share}");
            // the facets are not even on all sides of the ball
            assert!(e.place.unwrap().len() < 0.1);
            let r = mended_with(&m, &anyway);
            assert_near(r.report.volume_doubt, inside, 1e-6);
            assert_eq!(r.report.inner[0].facing, InnerFacing::Unclear);
        }
    }
}
