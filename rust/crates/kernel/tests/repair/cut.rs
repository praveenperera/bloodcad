//! Meshes that are cut flat before their holes are closed

use std::collections::HashSet;

use feruscad_kernel::{
    Affine, CutFace, Mesh, ORIGIN, RepairErrorKind, RepairOptions, Repaired, RoundOptions, Solid,
    Tolerance, V3, cylinder, ellipsoid, trig, v3,
};

use super::mending::twisted;
use super::soups::{above, cut_at, heap, level, loose, mended_with, refusal, soup, torn, turned};
use crate::support::{around, assert_near, stood};

fn dome() -> Solid {
    ellipsoid(v3(20.0, 16.0, 30.0), ORIGIN, Tolerance::STANDARD).unwrap()
}

/// A dome like a scan of a figure, whose open bottom goes up and down between 1 and 4 mm
fn scanned(dome: &Solid) -> Mesh {
    torn(dome, |p| {
        p.z < 2.5 + 1.5 * trig::sin(9.0 * trig::atan2(p.y, p.x))
    })
}

#[track_caller]
fn cut_face(r: &Repaired) -> CutFace {
    r.report.cut.unwrap()
}

#[test]
fn a_scan_with_a_ragged_bottom_gets_a_flat_one_and_keeps_its_surface() {
    let dome = dome();
    let open = scanned(&dome);
    // as it is, the bottom is too wide
    assert!(matches!(
        refusal(&open, &RepairOptions::default()),
        RepairErrorKind::HoleTooWide { .. }
    ));
    let r = mended_with(&open, &cut_at(level(6.0)));
    let face = cut_face(&r);
    assert_eq!(r.solid.shell_count(), 1);
    assert_near(r.solid.bounds().low.z, 6.0, 1e-12);
    assert!(!r.report.is_unchanged());
    assert_near(r.solid.volume(), above(&dome, 6.0).volume(), 1e-6);
    assert_near(face.area, dome.section_area(6.0).unwrap(), 1e-6);
    assert_eq!((face.open_holes, r.report.holes.len()), (0, 0));
    assert_eq!(r.report.volume_doubt, 0.0);
    // every corner above the cut is one of the scan
    let key = |p: &V3| [p.x, p.y, p.z].map(|x| (x * 1e6).round() as i64);
    let known: HashSet<[i64; 3]> = dome.points().iter().map(key).collect();
    let is_known = |p: &V3| p.z == 6.0 || known.contains(&key(p));
    assert!(r.solid.points().iter().all(is_known));
}

#[test]
fn a_hole_across_the_cut_closes_above_it_and_counts() {
    let dome = dome();
    // about 7 mm wide, on the side of the dome
    let hurt = torn(&dome, |p| p.z < 3.0 || (p - v3(19.6, 0.0, 6.0)).len() < 3.0);
    let r = mended_with(&hurt, &cut_at(level(6.0)));
    assert_eq!((cut_face(&r).open_holes, r.report.holes.len()), (1, 1));
    assert_near(r.solid.bounds().low.z, 6.0, 1e-12);
    // the covers are flat, so a little of the round wall is missing
    let wanted = above(&dome, 6.0).volume();
    assert!(r.solid.volume() < wanted && r.solid.volume() > 0.998 * wanted);
    // a wide one still needs leave
    let narrow = RepairOptions {
        largest_hole: 1.0,
        ..cut_at(level(6.0))
    };
    assert!(matches!(
        refusal(&hurt, &narrow),
        RepairErrorKind::HoleTooWide { .. }
    ));
}

#[test]
fn a_sound_solid_is_cut_like_a_boolean_does_it() {
    // also through a tunnel
    let tunnel = around(4.0, 40.0, 4.0, v3(10.0, 10.0, 14.0));
    let block = stood(20.0, 20.0, 20.0).cut(&tunnel).unwrap();
    for z in [5.0, 14.0] {
        let r = mended_with(&block.to_mesh(), &cut_at(level(z)));
        let same = above(&block, z);
        assert_near(r.solid.volume(), same.volume(), 1e-9);
        assert_near(r.solid.area(), same.area(), 1e-9);
        assert_eq!(
            r.solid.bodies().unwrap().len(),
            same.bodies().unwrap().len()
        );
    }
}

#[test]
fn walls_around_a_hollow_and_walls_inside_of_those_get_their_own_faces() {
    // three pipes in each other, whose feet are torn off at different heights
    let pipe = |out: f64, foot: f64| {
        let at = |z: f64| RoundOptions {
            at: v3(0.0, 0.0, z),
            ..RoundOptions::default()
        };
        let bore = cylinder(out - 3.0, 50.0, at(-10.0)).unwrap();
        cylinder(out, 20.0, at(foot)).unwrap().cut(&bore).unwrap()
    };
    let pipes = [pipe(20.0, 0.0), pipe(12.0, 0.5), pipe(4.0, 1.0)];
    let all = pipes[0].union(&pipes[1]).unwrap().union(&pipes[2]).unwrap();
    let r = mended_with(&torn(&all, |p| p.z < 1.5), &cut_at(level(5.0)));
    assert_eq!(r.solid.bodies().unwrap().len(), 3);
    assert_near(r.solid.volume(), above(&all, 5.0).volume(), 1e-6);
    assert_near(cut_face(&r).area, all.section_area(5.0).unwrap(), 1e-6);
}

#[test]
fn surfaces_that_are_inside_out_are_cut_like_any_other() {
    let block = stood(20.0, 20.0, 20.0);
    // a wall with a hollow, a block beside it, and one in the hollow
    let ring = block.cut(&around(16.0, 16.0, 30.0, v3(10.0, 10.0, 10.0)));
    let ring = ring.unwrap();
    let beside = around(4.0, 4.0, 20.0, v3(32.0, 2.0, 10.0));
    let inside = around(4.0, 4.0, 20.0, v3(10.0, 10.0, 10.0));
    let inward = |s: &Solid| -> Vec<[V3; 3]> { s.places().map(turned).collect() };
    let all = inward(&heap_solid(&[&ring, &beside, &inside]));
    let cases = [
        (soup(&[], &inward(&block)), 400.0),
        (soup(&[], &all), 176.0),
        (soup(&[&ring, &inside], &inward(&beside)), 176.0),
        (soup(&[&ring, &beside], &inward(&inside)), 176.0),
    ];
    for (m, area) in cases {
        let r = mended_with(&m, &cut_at(level(10.0)));
        assert_near(r.solid.volume(), 10.0 * area, 1e-9);
        assert_near(cut_face(&r).area, area, 1e-9);
        assert!(r.report.flipped > 0);
    }
}

fn heap_solid(parts: &[&Solid]) -> Solid {
    heap(parts).to_solid().unwrap()
}

#[test]
fn the_cut_face_of_bodies_that_overlap_counts_once() {
    let two = around(3.0, 3.0, 4.0, v3(3.5, 2.5, 2.0));
    let m = soup(&[&stood(4.0, 4.0, 4.0), &two], &[]);
    let r = mended_with(&m, &cut_at(level(2.0)));
    // 16 and 9 mm2 share 6
    assert_near(r.solid.volume(), 38.0, 1e-9);
    assert_near(cut_face(&r).area, 19.0, 1e-9);
    assert_eq!(cut_face(&r).open_holes, 0);
}

#[test]
fn a_cut_turns_nothing_over_that_it_does_not_touch() {
    let good = stood(10.0, 10.0, 20.0);
    let plate = around(20.0, 20.0, 2.0, v3(40.0, 0.0, 1.0));
    let at = v3(80.0, 0.0, 9.0);
    let hollow = around(6.0, 6.0, 6.0, at).cut(&around(4.0, 4.0, 4.0, at));
    let hollow = hollow.unwrap();
    for over in [false, true] {
        let mut more: Vec<[V3; 3]> = plate.places().map(turned).collect();
        more.extend(hollow.places().map(|t| if over { turned(t) } else { t }));
        let r = mended_with(&soup(&[&good], &more), &cut_at(level(1.0)));
        assert_near(r.solid.volume(), 1900.0 + 400.0 + 152.0, 1e-9);
        assert_near(cut_face(&r).area, 500.0, 1e-9);
    }
}

#[test]
fn many_walls_around_hollows_are_cut_in_one_go() {
    let pipe = stood(4.0, 4.0, 6.0).cut(&stood(2.0, 2.0, 9.0)).unwrap();
    let mut places = Vec::new();
    for i in 0..400 {
        let by = v3(5.0 * f64::from(i % 20), 5.0 * f64::from(i / 20), 0.0);
        places.extend(pipe.places().map(|t| t.map(|p| p + by)));
    }
    let r = mended_with(&soup(&[], &places), &cut_at(level(1.0)));
    assert_eq!(r.solid.bodies().unwrap().len(), 400);
    assert_near(cut_face(&r).area, 4800.0, 1e-6);
}

#[test]
fn what_lies_below_the_cut_as_a_whole_stops_nothing() {
    let s = around(10.0, 10.0, 10.0, v3(0.0, 0.0, 5.0));
    let m = soup(&[&s], &twisted(4.0, -5.0));
    let standard = RepairOptions::default();
    assert_eq!(refusal(&m, &standard), RepairErrorKind::OneSided);
    let r = mended_with(&m, &cut_at(level(1.0)));
    assert_near(r.solid.volume(), 900.0, 1e-9);
}

#[test]
fn a_cut_can_run_along_a_face_and_has_to_meet_the_mesh() {
    let s = stood(10.0, 10.0, 10.0);
    let step = s.union(&around(4.0, 4.0, 6.0, v3(5.0, 5.0, -3.0)));
    let step = step.unwrap().to_mesh();
    // the underside of the block lies in the plane, with the foot below it
    let r = mended_with(&step, &cut_at(level(0.0)));
    assert_near(r.solid.volume(), 1000.0, 1e-9);
    assert_near(r.solid.area(), 600.0, 1e-9);
    // points a hair beside the plane move onto it instead of leaving slivers
    let r = mended_with(&step, &cut_at(level(5e-4)));
    assert_near(r.solid.volume(), 999.95, 1e-6);
    let kind = |m: &Mesh, z: f64| refusal(m, &cut_at(level(z)));
    assert_eq!(kind(&s.to_mesh(), 0.0), RepairErrorKind::Missed);
    assert_eq!(kind(&step, -7.0), RepairErrorKind::Missed);
    assert_eq!(kind(&step, 10.0), RepairErrorKind::Nothing);
    assert_eq!(kind(&step, 11.0), RepairErrorKind::Nothing);
}

#[test]
fn a_cut_can_have_any_direction() {
    // turned triangles face alike before the cut
    let by = Affine::turn_x(33.0)
        .then(Affine::turn_z(12.0))
        .then(Affine::shift(v3(3.0, -40.0, 7.0)));
    let open = scanned(&dome());
    let straight = mended_with(&open, &cut_at(level(6.0))).solid;
    let mut places: Vec<[V3; 3]> = open.places().map(|t| t.map(|p| by.point(p))).collect();
    for t in [0, 5, 90] {
        places[t] = turned(places[t]);
    }
    let slanted = level(6.0).moved(by).unwrap();
    let r = mended_with(&soup(&[], &places), &cut_at(slanted));
    assert_near(r.solid.volume(), straight.volume(), 1e-6);
}

#[test]
fn random_triangles_become_a_solid_or_fail() {
    let ball = around(3.0, 2.4, 2.8, ORIGIN);
    let mut seed: u64 = 7;
    let mut below = |n: u64| {
        seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648;
        seed / 65536 % n
    };
    let corners: Vec<V3> = ball.points().iter().copied().collect();
    let mut made = 0;
    for _ in 0..200 {
        // some triangles are lost, and some are turned over
        let mut places = Vec::new();
        for t in ball.places() {
            match below(12) {
                0 => {}
                1 => places.push(turned(t)),
                _ => places.push(t),
            }
        }
        // and others go anywhere
        for _ in 0..below(6) {
            places.push([0; 3].map(|_| corners[below(8) as usize]));
        }
        let m = loose_places(&places);
        for cut in [None, Some(level(0.3 * below(4) as f64))] {
            let options = RepairOptions {
                cut,
                largest_doubt: f64::INFINITY,
                ..RepairOptions::default()
            };
            if let Ok(r) = m.repair(&options) {
                assert!(r.solid.volume() > 0.0);
                assert_eq!(r.solid.self_crossing(), Ok(None));
                assert!(r.report.cut.is_none_or(|face| face.area > 0.0));
                made += 1;
            }
        }
    }
    assert!(made > 100, "{made}");
}

/// Equal places are one point, and a triangle may use one twice
fn loose_places(places: &[[V3; 3]]) -> Mesh {
    let points: Vec<V3> = places.iter().flatten().copied().collect();
    let first = |p: V3| points.iter().position(|&q| q == p).unwrap() as u32;
    let triangles = places.iter().map(|t| t.map(first)).collect();
    Mesh::new(points.clone(), triangles).unwrap()
}

#[test]
fn a_cut_of_a_clean_mesh_leaves_the_rest_alone() {
    let s = stood(4.0, 5.0, 6.0);
    let r = mended_with(&loose(&s, &[], &[]), &cut_at(level(2.0)));
    assert_near(r.solid.volume(), 80.0, 1e-9);
    assert_near(cut_face(&r).area, 20.0, 1e-9);
    assert_eq!(r.solid.triangle_count(), 20);
}
