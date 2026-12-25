//! How much of a volume the covers of holes leave open

use feruscad_kernel::{
    Affine, Axis, Direction, Id, Mesh, ORIGIN, RepairErrorKind, RepairOptions, RingOptions,
    RoundOptions, Solid, V3, cone, cylinder, sphere, torus, trig::sin_cos_degrees, v3,
};

use super::soups::{
    assert_doubted, cube, doubted, loose, mended, mended_with, refusal, soup, those,
};
use crate::support::{around, assert_near, rod, stood};

fn normal([a, b, c]: [V3; 3]) -> V3 {
    (b - a).cross(c - a).unit()
}

fn is_square(t: [V3; 3]) -> bool {
    let n = normal(t);
    [n.x, n.y, n.z].iter().any(|v| v.abs() > 1.0 - 1e-6)
}

/// A place on a circle around the z axis
fn on_circle(n: usize, r: f64, z: f64, i: usize) -> V3 {
    let (y, x) = sin_cos_degrees(360.0 * i as f64 / n as f64);
    v3(r * x, r * y, z)
}

#[test]
fn a_box_without_two_triangles_over_an_edge_is_refused_or_repaired_with_its_doubt() {
    let s = stood(4.0, 5.0, 6.0);
    let wide = RepairOptions {
        largest_hole: 100.0,
        ..RepairOptions::default()
    };
    let any = RepairOptions {
        largest_doubt: f64::INFINITY,
        ..wide
    };
    let mut refused = 0;
    for a in 0..12 {
        for b in 0..a {
            let m = loose(&s, &[a, b], &[]);
            if let Err(e) = m.repair(&any) {
                // a cover that uses the wrong diagonal can run into the rest of the box
                assert_eq!(e.kind, RepairErrorKind::CrossesItself);
                continue;
            }
            let r = mended_with(&m, &any);
            let off = (r.solid.volume() - 120.0).abs();
            assert!(off <= r.report.volume_doubt + 1e-9);
            if r.report.volume_doubt < 1e-9 {
                assert!(off < 1e-9);
                mended_with(&m, &wide);
            } else {
                // the two covers of four corners differ by a sixth of the box
                assert_near(r.report.volume_doubt, 20.0, 1e-9);
                let RepairErrorKind::UncertainVolume { share, most } = refusal(&m, &wide) else {
                    panic!("another reason");
                };
                assert_near(share, 20.0 / r.solid.volume(), 1e-9);
                assert_eq!(most, 0.01);
                refused += 1;
            }
        }
    }
    assert!(refused > 0);
}

#[test]
fn a_lost_corner_is_told_from_a_lost_face() {
    let s = cube(4.0, 0.0, 0.0, 0.0);
    let axis = Axis {
        through: ORIGIN,
        direction: Direction::new(v3(3.0, 1.0, 2.0)).unwrap(),
    };
    let turn = Affine::turn(28.0, axis).then(Affine::shift(v3(200.0, 90.0, 7.0)));
    let corner = turn.point(v3(2.0, 2.0, 2.0));
    let moved = s.moved(turn).unwrap();
    let gone = those(&moved, |t| t.iter().any(|&p| (p - corner).len() < 1e-9));
    let m = loose(&moved, &gone, &[]);
    let r = mended_with(&m, &doubted(1.0));
    // nothing beyond the corner is missing, so the doubt holds the whole error
    assert!(r.report.volume_doubt >= 64.0 - r.solid.volume() - 1e-6);
    assert!(r.solid.volume() < 60.0);
    assert_doubted(&m);
    // a whole face between parallel walls, and one triangle of a face, leave no doubt
    for skip in [[0, 1], [4, 5]] {
        let r = mended(&loose(&s, &skip, &[]));
        assert_near(r.solid.volume(), 64.0, 1e-9);
        assert!(r.report.volume_doubt < 1e-9);
    }
    // neither does one face of a tetrahedron, whose other faces meet behind it
    let [x, y, z] = [v3(3.0, 0.0, 0.0), v3(0.0, 3.0, 0.0), v3(0.0, 0.0, 3.0)];
    let sharp = [[ORIGIN, y, x], [ORIGIN, x, z], [ORIGIN, z, y]];
    let sharp = mended(&soup(&[], &sharp));
    assert_near(sharp.solid.volume(), 4.5, 1e-9);
    assert!(sharp.report.volume_doubt < 1e-9);
}

#[test]
fn the_doubt_of_a_hole_in_a_round_wall_holds_what_is_missing() {
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    for reach in [0.8, 1.5, 2.5] {
        let gap = those(&ball, |t| (t[0] - v3(5.0, 0.0, 0.0)).len() < reach);
        let m = loose(&ball, &gap, &[]);
        let r = mended_with(&m, &doubted(1.0));
        let missing = ball.volume() - r.solid.volume();
        let doubt = r.report.volume_doubt;
        assert!(missing > 0.0 && missing <= doubt && doubt < 0.1 * ball.volume());
        // doubt in proportion: a small hole passes, and a wide one does not
        if doubt > 0.01 * r.solid.volume() {
            assert_doubted(&m);
        } else {
            mended(&m);
        }
    }
}

#[test]
fn the_wall_of_a_lost_bore_is_not_covered_in_silence() {
    let bore = rod(1.5, 9.0, ORIGIN, Direction::Z);
    let plate = around(8.0, 8.0, 3.0, ORIGIN).cut(&bore).unwrap();
    let m = loose(&plate, &those(&plate, |t| !on_outside(t, 4.0, 1.5)), &[]);
    assert_doubted(&m);
    let r = mended_with(&m, &doubted(1.0));
    // the bore is a prism of 3 mm between two equal holes
    assert_near(r.solid.volume(), 192.0, 1e-9);
    assert_near(r.report.volume_doubt, 192.0 - plate.volume(), 1e-6);
    let [a, b] = r.report.holes[..] else {
        panic!("{:?}", r.report.holes);
    };
    assert_near(a.volume_doubt, b.volume_doubt, 1e-9);
}

/// Whether a triangle lies on the outside of a box around the origin
fn on_outside(t: [V3; 3], side: f64, top: f64) -> bool {
    let all = |f: &dyn Fn(V3) -> f64| t.iter().all(|&p| f(p).abs() < 1e-9);
    [-1.0, 1.0].iter().any(|&way| {
        all(&|p| p.x - way * side) || all(&|p| p.y - way * side) || all(&|p| p.z - way * top)
    })
}

#[test]
fn a_gap_in_a_ring_is_refused_and_an_open_box_is_closed() {
    let ring = torus(5.0, 1.0, RingOptions::default()).unwrap();
    let gap = those(&ring, |t| t.iter().all(|p| p.x > 0.0 && p.y.abs() < 1.6));
    assert_doubted(&loose(&ring, &gap, &[]));
    // an open box without top and bottom has no room for a tube, which would lie on its walls
    let s = stood(4.0, 4.0, 5.0);
    let ends = those(&s, |t| normal(t).z.abs() > 0.5);
    let closed = mended(&loose(&s, &ends, &[]));
    assert_near(closed.solid.volume(), 80.0, 1e-9);
    assert!(closed.report.volume_doubt < 1e-9);
}

#[test]
fn a_tapered_or_leaning_bore_without_its_wall_is_refused() {
    let block = around(8.0, 8.0, 3.0, ORIGIN);
    for (narrow, lean) in [(0.5, 0.0), (0.2, 0.0), (1.4, 25.0)] {
        let centered = RoundOptions {
            centered: true,
            ..RoundOptions::default()
        };
        let tool = cone(narrow, 1.5, 6.0, centered).unwrap();
        let tool = tool.moved(Affine::turn_x(lean)).unwrap();
        let plate = block.cut(&tool).unwrap();
        // the faces of the block are square to the axes, and the wall is not where it is round or
        // leans
        let m = loose(&plate, &those(&plate, |t| !is_square(t)), &[]);
        assert_doubted(&m);
        let r = mended_with(&m, &doubted(1.0));
        // the doubt holds the whole bore
        assert_near(r.solid.volume(), 192.0, 1e-9);
        assert!(r.report.volume_doubt >= 192.0 - plate.volume() - 1e-6);
    }
}

#[test]
fn a_cone_without_its_tip_is_refused_however_far_away_the_tip_is() {
    for height in [4.0, 8.0, 20.0, 100.0] {
        let whole = cone(2.0, 0.0, height, RoundOptions::default()).unwrap();
        let tip = v3(0.0, 0.0, height);
        let mut places = Vec::new();
        for p in whole.places() {
            let Some(k) = (0..3).find(|&k| (p[k] - tip).len() < 1e-9) else {
                places.push(p);
                continue;
            };
            // the lower half of the wall stays
            let (a, z) = (p[(k + 1) % 3], p[(k + 2) % 3]);
            let (up, down) = ((a + tip) * 0.5, (z + tip) * 0.5);
            places.extend([[a, z, down], [a, down, up]]);
        }
        let m = soup(&[], &places);
        assert_doubted(&m);
        let r = mended_with(&m, &doubted(1.0));
        // the upper half of a cone holds an eighth of its volume
        let volume = whole.volume();
        assert_near(r.solid.volume(), 0.875 * volume, 1e-6 * volume);
        assert_near(r.report.volume_doubt, 0.125 * volume, 1e-6 * volume);
    }
}

#[test]
fn a_bore_through_a_lip_is_refused_without_its_wall_whichever_way_the_lip_slopes() {
    let n = 48;
    // the lip runs around part of the bore or all of it
    for (part, lift) in [(16, 1.2), (48, 1.2), (48, 6.0), (48, -4.0)] {
        let mut kept = Vec::new();
        let mut wall = Vec::new();
        for i in 0..n {
            let k = (i + 1) % n;
            let height = |i: usize| if i < part { 10.0 + lift } else { 10.0 };
            let [low, next_low] = [i, k].map(|i| on_circle(n, 1.0, 0.0, i));
            let [top, next_top] = [i, k].map(|i| on_circle(n, 1.0, height(i), i));
            let [out_low, out_next] = [i, k].map(|i| on_circle(n, 3.0, 0.0, i));
            let [out_top, out_next_top] = [i, k].map(|i| on_circle(n, 3.0, 10.0, i));
            kept.extend([
                [out_top, out_next_top, next_top],
                [out_top, next_top, top],
                [out_low, next_low, out_next],
                [out_low, low, next_low],
                [out_low, out_next, out_next_top],
                [out_low, out_next_top, out_top],
            ]);
            wall.extend([[low, top, next_top], [low, next_top, next_low]]);
        }
        let all: Vec<[V3; 3]> = kept.iter().chain(&wall).copied().collect();
        let sound = soup(&[], &all).to_solid().unwrap();
        let m = soup(&[], &kept);
        assert_doubted(&m);
        let r = mended_with(&m, &doubted(1.0));
        let bore = r.solid.volume() - sound.volume();
        // about 10 mm of a bore with a radius of 1 mm
        assert!(bore > 15.0 && r.report.volume_doubt >= bore - 1e-6);
    }
}

#[test]
fn a_ring_is_not_closed_as_a_bar_in_silence() {
    let ring = torus(5.0, 1.0, RingOptions::default()).unwrap();
    // a gap of 90 degrees, and one of about 270
    for quarter in [true, false] {
        let is_there = |t: [V3; 3]| t.iter().all(|p| p.x > -1e-9 && p.y > -1e-9);
        let gap = those(&ring, |t| is_there(t) == quarter);
        let m = loose(&ring, &gap, &[]);
        assert_doubted(&m);
        let r = mended_with(&m, &doubted(10.0));
        assert!(r.solid.volume() < 0.8 * ring.volume());
    }
}

/// A place as a binary STL file holds it
fn as_single(p: V3) -> V3 {
    let short = |x: f64| f64::from(x as f32);
    v3(short(p.x), short(p.y), short(p.z))
}

/// A cone of 48 sides without its upper half. With `is_ragged` one triangle hangs over the hole where
/// three beside it are gone
fn blunt_cone(is_ragged: bool) -> Vec<[V3; 3]> {
    let n = 48;
    let at = |up: f64, i: usize| on_circle(n, 2.0 * (1.0 - up), 8.0 * up, i);
    let mut places = Vec::new();
    for i in 0..n {
        places.push([
            ORIGIN,
            on_circle(n, 2.0, 0.0, i + 1),
            on_circle(n, 2.0, 0.0, i),
        ]);
        for (k, low, high) in [(0, 0.0, 0.48), (1, 0.48, 0.5)] {
            let (a, z) = (at(low, i), at(low, i + 1));
            let (up, next_up) = (at(high, i), at(high, i + 1));
            if !(is_ragged && k == 1 && i < 2) {
                places.push([a, z, next_up]);
            }
            if !(is_ragged && k == 1 && i == 1) {
                places.push([a, next_up, up]);
            }
        }
    }
    places
}

#[test]
fn a_cone_without_its_tip_is_refused_with_a_ragged_rim_and_as_a_file_rounds_it() {
    let far = Affine::turn_x(33.0).then(Affine::shift(v3(100.0, 70.0, 30.0)));
    for is_ragged in [false, true] {
        let places = blunt_cone(is_ragged);
        let in_file = places.iter().map(|t| t.map(|p| as_single(far.point(p))));
        for places in [places.clone(), in_file.collect()] {
            // the ends of a full turn differ by rounding, which welding takes care of
            let m = Mesh::from_places(&places).unwrap();
            assert_doubted(&m);
            let r = mended_with(&m, &doubted(1.0));
            // the whole cone has 33.4147 mm3, and the tip an eighth of it
            assert_near(r.solid.volume(), 29.2379, 0.01);
            assert!(r.report.volume_doubt > 4.17 && r.report.volume_doubt < 4.6);
        }
    }
}

#[test]
fn the_doubt_of_a_lost_ridge_is_the_whole_roof_above_the_cut() {
    // a house of 10 x 9 mm with walls of 10 mm and a roof of 45 degrees, cut where the roof is
    // 2.6 mm wide
    let outline = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 10.0),
        (6.3, 13.7),
        (3.7, 13.7),
        (0.0, 10.0),
    ];
    let mut places = Vec::new();
    for i in 0..6 {
        let ends = [outline[i], outline[(i + 1) % 6]];
        let [front, next_front] = ends.map(|(x, z)| v3(x, 0.0, z));
        let [back, next_back] = ends.map(|(x, z)| v3(x, 9.0, z));
        if i > 0 && i < 5 {
            places.push([ORIGIN, front, next_front]);
            places.push([v3(0.0, 9.0, 0.0), next_back, back]);
        }
        if i != 3 {
            places.push([front, back, next_back]);
            places.push([front, next_back, next_front]);
        }
    }
    let m = soup(&[], &places);
    assert_doubted(&m);
    let r = mended_with(&m, &doubted(0.02));
    // 2.6 x 1.3 / 2 x 9
    assert_near(r.solid.volume(), 1109.79, 1e-6);
    assert_near(r.report.volume_doubt, 15.21, 1e-6);
}

#[test]
fn a_stepped_bore_counts_in_full() {
    let bore = |radius: f64, height: f64, z: f64| -> Solid {
        let options = RoundOptions {
            at: v3(0.0, 0.0, z),
            ..RoundOptions::default()
        };
        cylinder(radius, height, options).unwrap()
    };
    let block = around(25.0, 25.0, 20.0, ORIGIN);
    let stepped = block.cut(&bore(2.0, 19.0, -8.0)).unwrap();
    let stepped = stepped.cut(&bore(0.5, 40.0, -20.0)).unwrap();
    let is_end = |t: [V3; 3]| t.iter().any(|p| p.z.abs() > 9.9999) && is_square(t);
    let ends = those(&stepped, is_end);
    let left: Vec<[V3; 3]> = ends
        .iter()
        .map(|&t| stepped.triangle(feruscad_kernel::Triangle::new(t)))
        .collect();
    let m = soup(&[], &left);
    assert_doubted(&m);
    let r = mended_with(&m, &doubted(1.0));
    assert_near(r.solid.volume(), 12500.0, 1e-6);
    assert!(r.report.volume_doubt > 12500.0 - stepped.volume());
}

#[test]
fn a_bent_bore_counts_in_full() {
    // a square bore of 1.5 mm that comes in from the top, turns once and leaves at the side
    let down = around(1.5, 1.5, 9.0, v3(0.0, 0.0, 3.75));
    let along = around(9.0, 1.5, 1.5, v3(3.75, 0.0, 0.0));
    let block = around(9.0, 34.0, 9.0, v3(3.5, 0.0, 3.5));
    let bent = block.cut(&down).unwrap().cut(&along).unwrap();
    let is_near = |x: f64, y: f64| (x - y).abs() <= 1e-7;
    let is_outside = |t: &[V3; 3]| {
        t.iter().all(|p| is_near(p.y.abs(), 17.0))
            || [-1.0, 8.0]
                .iter()
                .any(|&g| t.iter().all(|p| is_near(p.x, g)) || t.iter().all(|p| is_near(p.z, g)))
    };
    let kept: Vec<[V3; 3]> = bent.places().filter(is_outside).collect();
    let m = soup(&[], &kept);
    let r = mended_with(&m, &doubted(1.0));
    assert_near(r.solid.volume(), 2754.0, 1e-6);
    assert_near(r.report.volume_doubt, 2754.0 - bent.volume(), 1e-6);
    assert_doubted(&m);
}

#[test]
fn a_flat_hole_passes_when_no_doubt_is_allowed() {
    let by = Affine::turn_x(33.0).then(Affine::turn_z(21.0));
    let s = stood(4.0, 5.0, 6.0).moved(by).unwrap();
    for skip in 0..12 {
        let r = mended_with(&loose(&s, &[skip], &[]), &doubted(0.0));
        assert_near(r.solid.volume(), 120.0, 1e-9);
    }
}
