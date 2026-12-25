//! Whether the pieces of each cut triangle cover it once, asked with whole numbers of any length
//!
//! The pieces are those of the production code, before anything is cleaned. All triangles are looked
//! at here, while the operations leave out those that are far from the other solid

use std::cmp::Ordering;

use super::cross::{Nudge, Pairing};
use super::seams::{Cutting, Edges, Kept, ResultPoints, Sources};
use super::which::{Both, Which};
use super::{Counting, Look, NUDGES, Operation, fill_all, near_parts};
use crate::affine::Affine;
use crate::budget::Limit;
use crate::error::ShapeError;
use crate::ids::Table;
use crate::primitive::{RoundOptions, cylinder};
use crate::solid::Solid;
use crate::test_support::stood;
use crate::trig::sin_cos;
use crate::vector::{V2, V3, v2, v3};
use whole::Whole;

#[path = "../../../stress/src/hostile/whole.rs"]
mod whole;

/// Twice the area of a triangle without rounding
fn twice([a, b, c]: [V2; 3]) -> Whole {
    let less = |x: f64, y: f64| Whole::of(x).minus(&Whole::of(y));
    let (u, v) = (
        [less(b.x, a.x), less(b.y, a.y)],
        [less(c.x, a.x), less(c.y, a.y)],
    );
    u[0].times(&v[1]).minus(&u[1].times(&v[0]))
}

/// What the pieces of one pair are like
#[derive(Debug, Default)]
struct Pieces {
    /// Triangles that something was left of
    faces: usize,
    pieces: usize,
    /// Those that rounding left without area
    flat: usize,
    /// Those that lie the wrong way round, so that some place of their face is covered twice
    turned: usize,
    /// The largest height of a turned one, in mm
    deep: f64,
    /// Triangles whose pieces go around some place another time than their outline does
    uncovered: usize,
    /// Triangles that were cut into another number of pieces than their outline asks for
    miscounted: usize,
    /// Holes in outlines, each cut open by a bridge
    holes: usize,
    /// Solids that could not be made, and pairs that could not be cut
    refused: usize,
}

fn height(t: [V2; 3]) -> f64 {
    let long = (0..3)
        .map(|k| (t[(k + 1) % 3] - t[k]).len())
        .fold(0.0, f64::max);
    ((t[1] - t[0]).cross(t[2] - t[0])).abs() / long
}

/// Cuts two solids as `combine_moved` does, and looks at the pieces where the clipper worked
fn pieces_of(p: &Solid, q: &Solid, op: Operation, nudge: Nudge) -> Result<Pieces, Limit> {
    let whole = Both {
        first: p,
        second: q,
    };
    let near = near_parts(p, q, Look::All, nudge.hair, 1e-9);
    let k = Pairing::new(whole, near, op, nudge);
    let trees = Both::from(|w| k.near[w].tree(1e-8 + 4.0 * nudge.hair.length()));
    let hits = Both::try_from(|w| k.hits(w, &trees[w.other()]))?;
    let count = Counting::of(op);
    let mut points = ResultPoints::default();
    let kept = Both::try_from(|w| {
        let around = k.winding(w, &trees[w.other()], &hits[w])?;
        let times = around.map(|&n| count.base[w] + count.sign * n);
        Ok::<_, Limit>(Kept::new(times, (&k.near[w].at, k.places(w)), &mut points))
    })?;
    // the crossings of an edge are the difference between its two ends, as `along_balances` takes it
    for w in Which::BOTH {
        let near = &k.near[w];
        for h in near
            .corners
            .ids()
            .filter(|&h| near.leads(h) && near.pair[h].is_some())
        {
            let change: i32 = (hits[w].iter().filter(|hit| hit.edge == h))
                .map(|hit| count.sign * hit.change)
                .sum();
            let [from, to] = [h, h.after()].map(|h| kept[w].times[near.corners[h]]);
            assert_eq!(change, from - to, "{w:?} {h:?}");
        }
    }
    let hit_points = Both::from(|w| points.add_hits(&hits[w]));
    let sources = Sources::new(&k.near.first, &k.near.second);
    let mut edges = Edges::default();
    for which in Which::BOTH {
        Cutting {
            which,
            near: &k.near[which],
            whole: whole[which],
            at: k.places(which),
            kept: &kept[which],
            hits: &hits[which],
            hit_points: &hit_points[which],
            sign: count.sign,
            sources,
            points: &points,
        }
        .run(&mut edges);
    }
    assert!(edges.has_even_lines());
    edges.trace(sources, &points);
    // `crossing_has_two` and `corner_has_two`. With nothing left out, no edge lies on a rim
    assert!(edges.has_each_point_once());
    let woven = fill_all(&k, op, &edges, sources, &points).expect("no budget is set");

    let mut found = Pieces::default();
    // `pieces_go_around` and `bridge_goes_around` in `covers`, and `piece_count` in `count_fits`
    for face in edges.covered_by(&woven) {
        found.uncovered += usize::from(!face.covers);
        found.miscounted += usize::from(!face.count_fits);
        found.holes += face.holes;
    }
    let mut normals = Table::<super::seams::Source, V3>::new();
    for which in Which::BOTH {
        let turns = op == Operation::Cut && which == Which::Second;
        for t in k.near[which].triangles.ids() {
            let normal = k.near[which].normal(t, k.places(which));
            normals.push(if turns { normal * -1.0 } else { normal });
        }
    }
    assert_eq!(woven.weave.corners.len(), woven.from.len());
    let mut last = None;
    for (corners, &source) in woven.weave.corners.iter().zip(&woven.from) {
        found.faces += usize::from(last != Some(source));
        last = Some(source);
        found.pieces += 1;
        let at = corners.map(|p| points.nudged[p].without_axis_of(normals[source]));
        match twice(at).sign() {
            Ordering::Greater => {}
            Ordering::Equal => found.flat += 1,
            Ordering::Less => {
                found.turned += 1;
                found.deep = found.deep.max(height(at));
            }
        }
    }
    Ok(found)
}

/// Random numbers that depend on nothing but the seed
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }

    fn pick(&mut self, n: u64) -> u64 {
        self.roll() % n
    }

    fn part(&mut self) -> f64 {
        (self.roll() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn place(&mut self) -> Affine {
        let turn = Affine::turn_x(360.0 * self.part())
            .then(Affine::turn_y(360.0 * self.part()))
            .then(Affine::turn_z(360.0 * self.part()));
        turn.then(Affine::shift(v3(
            20.0 * self.part(),
            20.0 * self.part(),
            20.0 * self.part(),
        )))
    }
}

/// Fins that all go through one line of a plate, or nearly so, as one solid
fn star(d: &mut Dice) -> Result<Solid, ShapeError> {
    let count = 2 + d.pick(4);
    let fins: Vec<Solid> = (0..count)
        .map(|i| {
            let (s, c) = sin_cos(std::f64::consts::PI * i as f64 / count as f64);
            let wide = 0.01 + 0.3 * d.part();
            let long = 1.0 + 3.0 * d.part();
            let off = if d.pick(2) == 0 { 0.0 } else { 1e-6 * d.part() };
            stood(2.0 * long, wide, 6.0, v3(-long, -wide / 2.0 + off, -3.0))
                .moved(
                    Affine::from_columns(
                        v3(c, s, 0.0),
                        v3(-s, c, 0.0),
                        v3(0.0, 0.0, 1.0),
                        v3(0.0, 0.0, 0.0),
                    )
                    .unwrap(),
                )
                .unwrap()
        })
        .collect();
    Solid::join_all(&fins.iter().collect::<Vec<_>>())
}

/// Up to four thin pins, clear of the diagonals of a plate and of each other
fn pins(d: &mut Dice) -> Result<Solid, ShapeError> {
    let count = 1 + d.pick(4) as usize;
    let pins: Vec<Solid> = [v2(2.5, 0.0), v2(-2.5, 0.0), v2(3.5, 0.8), v2(3.5, -0.8)][..count]
        .iter()
        .map(|at| {
            let pin = cylinder(0.1 + 0.3 * d.part(), 6.0, RoundOptions::default()).unwrap();
            pin.moved(Affine::shift(v3(at.x, at.y, -3.0))).unwrap()
        })
        .collect();
    Solid::join_all(&pins.iter().collect::<Vec<_>>())
}

fn grid_block(d: &mut Dice) -> Solid {
    let mut one = |least: u64| (least + d.pick(4)) as f64;
    let (size, low) = (v3(one(1), one(1), one(1)), v3(one(0), one(0), one(0)));
    stood(size.x, size.y, size.z, low)
}

fn pair(seed: u64) -> Result<(Solid, Solid), ShapeError> {
    let mut d = Dice(seed);
    let plate = || stood(9.0, 9.0, 1.0, v3(-4.5, -4.5, -0.5));
    let (p, q) = match seed % 5 {
        // holes inside of one triangle
        0 => (plate(), pins(&mut d)?),
        // blocks that share faces, edges and corners
        1 => (grid_block(&mut d), grid_block(&mut d)),
        // lines that meet in one place of a triangle
        2 => (plate(), star(&mut d)?),
        3 => {
            let radius = 0.5 + 2.0 * d.part();
            let bar = |r: f64| cylinder(r, 4.0, RoundOptions::default()).unwrap();
            let by = Affine::shift(v3(radius, 0.0, 1.0));
            (bar(radius), bar(1.0 + d.part()).moved(by).unwrap())
        }
        _ => (star(&mut d)?, star(&mut d)?),
    };
    if d.pick(2) == 0 {
        return Ok((p, q));
    }
    let by = d.place();
    Ok((p.moved(by).unwrap(), q.moved(by).unwrap()))
}

fn sum_of(seeds: std::ops::Range<u64>) -> Pieces {
    let mut all = Pieces::default();
    for seed in seeds {
        // a refusal does not end the count, so that the pieces of all others are still judged
        let Ok((p, q)) = pair(seed) else {
            all.refused += 1;
            continue;
        };
        for (k, op) in [Operation::Union, Operation::Cut, Operation::Intersect]
            .into_iter()
            .enumerate()
        {
            let nudge = NUDGES[(seed as usize / 5 + k) % NUDGES.len()];
            let Ok(one) = pieces_of(&p, &q, op, nudge) else {
                all.refused += 1;
                continue;
            };
            // at once, as a surface with a piece too many can lead later steps around for hours
            assert_eq!(
                one.miscounted, 0,
                "too many or too few pieces: seed {seed}, {op:?}, {one:?}"
            );
            // a piece is turned only where rounding moved a point over a side, by less than a hair
            assert!(
                one.deep < 1e-8,
                "a piece is turned: seed {seed}, {op:?}, {one:?}"
            );
            assert_eq!(
                one.uncovered, 0,
                "pieces miss their outline: seed {seed}, {op:?}, {one:?}"
            );
            all.faces += one.faces;
            all.pieces += one.pieces;
            all.flat += one.flat;
            all.turned += one.turned;
            all.deep = all.deep.max(one.deep);
            all.holes += one.holes;
        }
    }
    all
}

#[test]
fn pieces_cover_a_cut_triangle_as_often_as_its_outline_does() {
    assert_eq!(
        twice([v2(0.0, 0.0), v2(1.0, 0.0), v2(0.0, 1.0)]).sign(),
        Ordering::Greater
    );
    let count = std::env::var("PIECES").map_or(75, |n| n.parse().unwrap());
    let all = sum_of(0..count);
    assert_eq!(all.refused, 0, "{all:?}");
    assert!(
        all.pieces > 1000 && all.faces > 500 && all.holes > 20,
        "{all:?}"
    );
}
