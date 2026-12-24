use std::f64::consts::PI;

use super::{Clipper, SCANNED, Seam, Weave, settle_joins};
use crate::ids::{Id, PointId, Side};
use crate::region::{Region, polygon_area};
use crate::trig::sin_cos;
use crate::vector::{V2, v2};

/// Whether a loop goes around material or around a hole, which runs clockwise
#[derive(Clone, Copy, PartialEq, Eq)]
enum Around {
    Plate,
    Hole,
}

/// Twice the area of a triangle, below zero if it is turned over
fn twice(points: &[V2], t: [PointId; 3]) -> f64 {
    let [a, b, c] = t.map(|p| points[p.row()]);
    (b - a).cross(c - a)
}

#[test]
fn a_hole_level_with_corners_of_the_outline_leaves_no_flat_triangle() {
    // the right side of the hole looks along the bottom of a notch, and rounding tilts that by
    // almost nothing
    for tilt in [0.0, 3e-14, -3e-14] {
        let outline = vec![
            v2(0.0, 0.0),
            v2(20.0, 0.0),
            v2(20.0, 5.0 + tilt),
            v2(10.0, 5.0),
            v2(9.0, 9.0),
            v2(0.0, 9.0),
        ];
        let hole = vec![v2(8.0, 5.0), v2(8.0, 2.0), v2(2.0, 2.0), v2(2.0, 5.0)];
        let r = Region::new(vec![outline, hole]).unwrap();
        let points = r.loops().concat();
        let triangles = r.triangles().unwrap();
        assert_eq!(triangles.len(), 10);
        for t in triangles {
            assert!(twice(&points, t) > 1.0);
        }
    }
}

/// The triangles fill the region once: as many as there have to be, none flat or turned over, and
/// with the area of the region together
#[track_caller]
fn assert_filled(loops: Vec<Vec<V2>>) {
    let r = Region::new(loops).unwrap();
    let points = r.loops().concat();
    let area: f64 = r.loops().iter().map(|l| polygon_area(l)).sum();
    let triangles = r.triangles().unwrap();
    let sizes: Vec<f64> = triangles.iter().map(|&t| twice(&points, t)).collect();
    assert!(sizes.iter().all(|&s| s > 1e-9));
    assert_eq!(triangles.len(), points.len() + 2 * r.loops().len() - 4);
    let sum = sizes.iter().sum::<f64>() / 2.0;
    assert!((sum - area).abs() <= 1e-9 * area, "{sum} instead of {area}");
}

/// A round outline whose radius swings by `swing` with every corner
fn cog(at: V2, radius: f64, corners: usize, swing: f64, around: Around) -> Vec<V2> {
    (0..corners)
        .map(|i| {
            let (s, c) = sin_cos(2.0 * PI * i as f64 / corners as f64);
            let r = radius + if i % 2 == 0 { swing } else { -swing };
            let up = if around == Around::Hole { -r } else { r };
            at + v2(r * c, up * s)
        })
        .collect()
}

#[test]
fn grids_of_holes_are_filled_around_each_hole() {
    for (rows, columns, shift) in [(1, 30, 0.0), (12, 12, 0.0), (12, 12, 5.0), (20, 9, 0.013)] {
        for corners in [4, 7, 48] {
            let (w, h) = (10.0 * f64::from(columns) + 10.0, 10.0 * f64::from(rows));
            let mut loops = vec![vec![v2(0.0, 0.0), v2(w, 0.0), v2(w, h), v2(0.0, h)]];
            for i in 0..rows {
                for j in 0..columns {
                    // rows that are level, staggered or almost level
                    let aside = if i % 2 == 0 { 0.0 } else { shift };
                    let at = v2(
                        10.0 * f64::from(j) + 5.0 + aside,
                        10.0 * f64::from(i)
                            + 5.0
                            + shift * 0.01 * f64::from(j) / f64::from(columns),
                    );
                    loops.push(cog(at, 4.0, corners, 0.0, Around::Hole));
                }
            }
            assert_filled(loops);
        }
    }
}

#[test]
fn long_outlines_with_teeth_and_toothed_holes_are_filled() {
    for (corners, swing) in [(200, 0.0), (2000, 0.0), (400, 3.0), (2000, 0.7)] {
        let mut loops = vec![cog(v2(3.0, -2.0), 50.0, corners, swing, Around::Plate)];
        for k in 0..6 {
            let (s, c) = sin_cos(PI * f64::from(k) / 3.0);
            let at = v2(3.0 + 28.0 * c, -2.0 + 28.0 * s);
            loops.push(cog(at, 10.0, 300, swing, Around::Hole));
        }
        assert_filled(loops);
    }
}

/// Adds corners that lead around a loop, and returns the first of them
fn add_loop(clipper: &mut Clipper, l: &[V2]) -> usize {
    let start = clipper.len();
    for (i, &p) in l.iter().enumerate() {
        clipper.add(
            p,
            PointId::new(start + i),
            Seam::edge(start + i, false),
            start + (i + 1) % l.len(),
        );
    }
    clipper.next_edge = clipper.len();
    start
}

/// A clipper with these loops
fn clipper_of(loops: &[Vec<V2>]) -> Clipper {
    let mut clipper = Clipper::new();
    for l in loops {
        let start = add_loop(&mut clipper, l);
        clipper.close_loop(start);
    }
    clipper
}

#[test]
fn islands_in_holes_keep_their_own_holes() {
    // three plates in each other, each with a ring of small holes, in an order that mixes them up
    let mut loops = Vec::new();
    let mut holes = 0;
    for (radius, wide) in [(20.0, 25.0), (80.0, 85.0), (50.0, 55.0)] {
        for k in 0..12 {
            let (s, c) = sin_cos(PI * (f64::from(k) + 0.5) / 6.0);
            loops.push(cog(v2(radius * c, radius * s), 2.0, 30, 0.0, Around::Hole));
        }
        loops.push(cog(v2(0.0, 0.0), wide, 240, 0.0, Around::Plate));
        holes += 12;
        // the hole that the next smaller plate lies in
        if radius > 20.0 {
            loops.push(cog(v2(0.0, 0.0), radius - 10.0, 240, 0.0, Around::Hole));
            holes += 1;
        }
    }
    let points = loops.concat();
    let area: f64 = loops.iter().map(|l| polygon_area(l)).sum();
    let mut weave = Weave::default();
    clipper_of(&loops).clip(&mut weave, SCANNED).unwrap();
    assert_eq!(weave.corners.len(), points.len() + 2 * holes - 2 * 3);
    let sizes: Vec<f64> = weave.corners.iter().map(|&t| twice(&points, t)).collect();
    assert!(sizes.iter().all(|&s| s > 1e-9));
    assert!((sizes.iter().sum::<f64>() / 2.0 - area).abs() < 1e-6);
}

#[test]
fn loops_that_are_left_out_change_nothing() {
    // a plate with a long lower edge and a hole, and a loop beside the hole that the clipper is not
    // told about
    let mut outline: Vec<V2> = (0..=200).map(|i| v2(0.05 * f64::from(i), 0.0)).collect();
    outline.extend([v2(10.0, 10.0), v2(0.0, 10.0)]);
    let hole = vec![v2(4.0, 4.0), v2(4.0, 5.0), v2(5.0, 5.0), v2(5.0, 4.0)];
    let secret = vec![v2(7.0, 3.0), v2(7.0, 6.0), v2(8.0, 6.0), v2(8.0, 3.0)];
    let mut clipper = clipper_of(&[outline.clone(), hole.clone()]);
    add_loop(&mut clipper, &secret);
    let points = [outline, hole, secret].concat();
    let mut weave = Weave::default();
    clipper.clip(&mut weave, SCANNED).unwrap();
    let sum: f64 = weave.corners.iter().map(|&t| twice(&points, t) / 2.0).sum();
    assert!((sum - 99.0).abs() < 1e-9, "{sum}");
}

#[test]
fn an_end_that_is_filled_wrongly_is_noticed() {
    let r = Region::new(vec![
        cog(v2(0.0, 0.0), 9.0, 40, 1.0, Around::Plate),
        cog(v2(1.0, 0.0), 3.0, 30, 0.0, Around::Hole),
    ])
    .unwrap();
    let t = r.triangles().unwrap();
    assert!(r.is_covered(&t));
    let mut turned = t.clone();
    turned[1].swap(1, 2);
    assert!(!r.is_covered(&turned));
    assert!(!r.is_covered(&t[..t.len() - 1]));
}

#[test]
fn an_end_far_from_zero_is_still_seen_as_filled() {
    let far = v2(100_000.0, 100_000.0);
    let plate = square(v2(0.0, 0.0), 48.0, 1, Around::Plate);
    let mut loops = vec![plate.into_iter().map(|p| p + far).collect()];
    for i in 0..12 {
        for j in 0..12 {
            let at = far + v2(4.0 * f64::from(i) + 2.0, 4.0 * f64::from(j) + 2.0);
            loops.push(cog(at, 1.5, 48, 0.0, Around::Hole));
        }
    }
    let r = Region::new(loops).unwrap();
    assert!(r.is_covered(&r.triangles().unwrap()));
}

/// The sides of a square, each in `pieces` parts
fn square(low: V2, size: f64, pieces: u32, around: Around) -> Vec<V2> {
    let mut ends = [
        low,
        low + v2(size, 0.0),
        low + v2(size, size),
        low + v2(0.0, size),
    ];
    if around == Around::Hole {
        ends = [ends[0], ends[3], ends[2], ends[1]];
    }
    (0..4)
        .flat_map(|k| {
            let (a, b) = (ends[k], ends[(k + 1) % 4]);
            (0..pieces).map(move |i| a + (b - a) * (f64::from(i) / f64::from(pieces)))
        })
        .collect()
}

/// How loops lie in the cells of a board
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fit {
    Apart,
    /// Holes fill their cells, so they meet each other and the rim at corners and along sides, and
    /// plates fill their holes
    Touching,
}

/// Loops in random cells of a board: holes, plates in holes and their own holes
fn board(seed: u32, turn: f64, fit: Fit) -> Vec<Vec<V2>> {
    let mut loops = vec![square(v2(0.0, 0.0), 8.0, 8, Around::Plate)];
    let mut state = u64::from(seed);
    let gap = if fit == Fit::Touching { 0.0 } else { 0.0625 };
    for i in 0..8 {
        for j in 0..8 {
            state = (state * 1_103_515_245 + 12_345) % 2_147_483_648;
            let kind = (state / 65_536 % 6) as u32;
            let at = v2(f64::from(i) + gap, f64::from(j) + gap);
            if kind < 4 {
                loops.push(square(at, 1.0 - 2.0 * gap, 1 + kind, Around::Hole));
            }
            if kind < 2 {
                let inner = at + v2(gap, gap);
                loops.push(square(inner, 1.0 - 4.0 * gap, 1 + kind, Around::Plate));
                loops.push(square(at + v2(0.25, 2.0 * gap), 0.5, 1, Around::Hole));
            }
        }
    }
    let (s, c) = sin_cos(turn);
    let turned = |p: V2| v2(c * p.x - s * p.y, s * p.x + c * p.y);
    loops
        .into_iter()
        .map(|l| l.into_iter().map(turned).collect())
        .collect()
}

/// More corners than any loop of these tests has
const ALL: usize = 1_000_000;

#[test]
fn an_index_of_corners_and_holes_changes_no_triangle() {
    for seed in 1..6 {
        for turn in [0.0, 0.3] {
            let loops = board(seed, turn, Fit::Apart);
            let (mut looked, mut indexed) = (Weave::default(), Weave::default());
            let mut one = clipper_of(&loops);
            let count = one.len();
            one.clip(&mut looked, ALL).unwrap();
            clipper_of(&loops).clip(&mut indexed, 0).unwrap();
            assert!(count > 200 && indexed.corners.len() > count);
            assert_eq!(indexed.corners, looked.corners);
        }
    }
}

#[test]
fn an_index_finds_the_same_outlines_and_ears_where_loops_touch() {
    for seed in 1..6 {
        for turn in [0.0, 0.3] {
            let loops = board(seed, turn, Fit::Touching);
            // of several corners in one place, either can be the end of a bridge. So the ears start
            // from the same bridges
            let (mut one, mut two) = (clipper_of(&loops), clipper_of(&loops));
            let outer = one.absorb_holes(0).unwrap();
            assert!(outer.len() > 1);
            assert_eq!(clipper_of(&loops).absorb_holes(ALL).unwrap(), outer);
            assert_eq!(two.absorb_holes(0).unwrap(), outer);
            let (mut looked, mut indexed) = (Weave::default(), Weave::default());
            for head in outer {
                one.clip_loop(head, ALL, &mut looked).unwrap();
                two.clip_loop(head, 0, &mut indexed).unwrap();
            }
            assert!(indexed.corners.len() > 200);
            assert_eq!(indexed.corners, looked.corners);
        }
    }
}

/// The model that Verus proves something about
#[path = "../../../../proofs/code/verus/joins.rs"]
mod model;

/// Links the joins and compares them with those of the model
fn settled(joins: &[(Seam, Seam)]) -> Vec<(Side, Side)> {
    let for_model = |s: Seam| match s {
        Seam::Edge(e) => model::Seam::Edge(e.row()),
        Seam::Side(h) => model::Seam::Side(h.row()),
    };
    let copy: Vec<_> = joins
        .iter()
        .map(|&(a, b)| (for_model(a), for_model(b)))
        .collect();
    let links = settle_joins(joins);
    let found: Vec<_> = links.iter().map(|&(a, b)| (a.row(), b.row())).collect();
    assert_eq!(found, model::settle_joins(&copy));
    links
}

/// Calls `look` with every order of the first `count` numbers
fn every_order(count: usize, look: &mut impl FnMut(&[usize])) {
    fn from(at: usize, order: &mut Vec<usize>, look: &mut impl FnMut(&[usize])) {
        if at == order.len() {
            look(order);
            return;
        }
        for k in at..order.len() {
            order.swap(at, k);
            from(at + 1, order, look);
            order.swap(at, k);
        }
    }
    from(0, &mut (0..count).collect(), look);
}

/// Every way to join both sides of some edges and the sides of triangles in pairs, with up to 8 of
/// them in all
#[test]
fn each_side_gets_one_partner_that_leads_back_whatever_lies_between_them() {
    let mut looked = 0;
    for (edges, sides) in [
        (0, 2),
        (0, 4),
        (0, 6),
        (0, 8),
        (1, 2),
        (1, 4),
        (1, 6),
        (2, 2),
        (2, 4),
        (3, 2),
    ] {
        let seam = |k: usize| {
            if k < 2 * edges {
                Seam::edge(k / 2, k % 2 == 1)
            } else {
                Seam::Side(Side::new(k - 2 * edges))
            }
        };
        every_order(2 * edges + sides, &mut |order| {
            let joins: Vec<(Seam, Seam)> = order
                .chunks(2)
                .map(|two| (seam(two[0]), seam(two[1])))
                .collect();
            let mut partner = vec![None; sides];
            for (one, other) in settled(&joins) {
                assert_eq!(partner[one.row()].replace(other), None);
            }
            for h in (0..sides).map(Side::new) {
                let other = partner[h.row()].expect("every side has a partner");
                assert_ne!(other, h);
                assert_eq!(partner[other.row()], Some(h));
            }
            looked += 1;
        });
    }
    assert_eq!(looked, 2 + 2 * 24 + 3 * 720 + 4 * 40320);
}

#[test]
fn long_chains_of_joins_lead_to_the_partners_of_the_model_for_verus() {
    let mut state = 17u64;
    for round in 0..500 {
        let (edges, sides) = (round % 60, 2 + 2 * (round % 4));
        let mut seams: Vec<Seam> = (0..sides).map(|h| Seam::Side(Side::new(h))).collect();
        seams.extend((0..2 * edges).map(|k| Seam::edge(k / 2, k % 2 == 1)));
        for i in (1..seams.len()).rev() {
            state = state * 48271 % 2_147_483_647;
            seams.swap(i, state as usize % (i + 1));
        }
        let joins: Vec<(Seam, Seam)> = seams.chunks(2).map(|two| (two[0], two[1])).collect();
        assert_eq!(settled(&joins).len(), sides);
    }
}
