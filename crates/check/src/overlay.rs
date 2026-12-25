//! Lays two versions of a part over each other, when they were saved in different places or ways up

use std::cmp::Ordering;
use std::fmt;

use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::deviation::{Deviation, TooFine};
use crate::mesh::{Mesh, Triangle};
use crate::point::{Point, axis};
use crate::text::spot_fixed;
use crate::tree::Tree;

/// Surfaces closer than this are the same for [`Overlay::shares`], in mm
pub const SAME: f64 = 0.05;

/// How many points spread over each surface choose among all placements, and among the best of them
const FEW: usize = 64;
const MANY: usize = 1500;

/// As many corners as this decide too between placements that are alike
const CORNERS: usize = 750;

/// How many placements of each turn get the second look
const FINALISTS: usize = 4;

/// A point this far from the other surface counts half, in mm, and one that is farther soon counts all. A plate that got
/// thicker is laid flush at one side then, and not halfway
const HALF_LOST: f64 = 0.05;

/// Placements are alike when no more than this share of the points tells them apart. Then the one wins whose largest
/// distance is the least, so a small hole has a say in which way up a large plate lies
const ALIKE: f64 = 0.01;

/// Farther than this share of the size counts no more, so that a changed corner does not pull the rest out of place
const CAPPED: f64 = 0.02;

/// Flat faces beyond so many say little
const MOST_FLATS: usize = 12;

/// Flat faces this close count as one, in mm
const FLAT_STEP: f64 = 0.005;

/// A quarter turn and a move, as the images of the axes and of the origin. Its words are for a person
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lay {
    x: Point,
    y: Point,
    z: Point,
    shift: Point,
}

impl Lay {
    const UNTURNED: Self = Self {
        x: Point::new(1.0, 0.0, 0.0),
        y: Point::new(0.0, 1.0, 0.0),
        z: Point::new(0.0, 0.0, 1.0),
        shift: Point::ORIGIN,
    };

    /// Where a point goes
    pub fn place(&self, p: Point) -> Point {
        self.shift
            .along(self.x, p.x)
            .along(self.y, p.y)
            .along(self.z, p.z)
    }

    /// The point that goes to this one
    fn source(&self, p: Point) -> Point {
        let q = p - self.shift;
        Point::new(q.dot(self.x), q.dot(self.y), q.dot(self.z))
    }

    fn is_turned(&self) -> bool {
        !(self.x.x == 1.0 && self.y.y == 1.0)
    }
}

impl fmt::Display for Lay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_turned() {
            let (x, y, z) = (way_told(self.x), way_told(self.y), way_told(self.z));
            write!(
                f,
                "turned so that its x, y and z point along {x}, {y} and {z}, then "
            )?;
        } else {
            write!(f, "not turned, ")?;
        }
        write!(f, "moved by {} mm", spot_fixed(self.shift, 3))
    }
}

/// The name of the axis along which a quarter turn sends another one
fn way_told(p: Point) -> &'static str {
    [("+x", "-x", p.x), ("+y", "-y", p.y), ("+z", "-z", p.z)]
        .into_iter()
        .find_map(|(up, down, size)| {
            if size > 0.5 {
                Some(up)
            } else {
                (size < -0.5).then_some(down)
            }
        })
        .unwrap_or("nowhere")
}

/// How a part was laid over another one, and how far their surfaces are apart then
#[derive(Clone, Copy, Debug)]
pub struct Overlay {
    /// What moves the first part over the second one
    pub lay: Lay,
    /// From the first part to the second one, with places as the second file has them
    pub there: Deviation,
    /// From the second part to the first one
    pub back: Deviation,
    /// The share of each surface that is closer than [`SAME`] to the other one, from 0 to 1
    pub shares: (f64, f64),
}

impl Mesh {
    /// Lays the mesh over another one so that most of their surfaces coincide, and measures both ways
    ///
    /// It tries all quarter turns, and moves that bring together their boxes, middles or large flat faces, so it finds two
    /// versions of a part that were saved in another place or way up. It does not find a turn by another angle, and does
    /// not mirror. `spacing` is the one of [`Mesh::deviation`]
    pub fn laid_over(&self, other: &Self, spacing: f64) -> Result<Overlay, TooFine> {
        let trees = Trees {
            own: Tree::new(self),
            its: Tree::new(other),
            cap: CAPPED * other.bounds().size().len().max(1e-6),
        };
        let goal = Marks::of(other.triangles(), &Lay::UNTURNED);
        let few = (spread(self, FEW), spread(other, FEW));
        let found: Vec<Lay> = quarter_turns()
            .into_par_iter()
            .flat_map_iter(|turn| best_of(tried(self.triangles(), turn, &goal, &few, &trees)))
            .collect();

        let many = (spread(self, MANY), spread(other, MANY));
        let close: Vec<(f64, Lay)> = found
            .into_par_iter()
            .map(|l| (trees.share_apart(&l, &many), l))
            .collect();
        let least = close.iter().map(|c| c.0).fold(f64::INFINITY, f64::min);
        let marks = (marked(self), marked(other));
        let alike: Vec<(f64, Lay)> = close
            .into_par_iter()
            .filter(|c| c.0 <= least + ALIKE)
            .map(|(_, l)| (trees.farthest(&l, &marks), l))
            .collect();
        let nearest = alike.iter().map(|a| a.0).fold(f64::INFINITY, f64::min);
        // a part that looks the same after a turn stays as it is
        let first = alike
            .iter()
            .find(|a| a.0 <= 1.02 * nearest + 0.001)
            .or(alike.first());
        let lay = trees.settled_in(first.map_or(Lay::UNTURNED, |a| a.1), &many);

        let laid = self.moved(|p| lay.place(p));
        let ours: Vec<Point> = many.0.iter().map(|&p| lay.place(p)).collect();
        let theirs: Vec<Point> = many.1.iter().map(|&p| lay.source(p)).collect();
        Ok(Overlay {
            lay,
            there: laid.deviation_from(&trees.its, spacing)?,
            back: other.deviation(&laid, spacing)?,
            shares: (shared(&ours, &trees.its), shared(&theirs, &trees.own)),
        })
    }
}

/// All 24 ways to put a cube into its place, the one that leaves it alone first
fn quarter_turns() -> Vec<Lay> {
    let ways: Vec<Point> = (0..3)
        .flat_map(|k| [axis(k), Point::ORIGIN.along(axis(k), -1.0)])
        .collect();
    let mut out = vec![Lay::UNTURNED];
    for &x in &ways {
        for &y in &ways {
            let lay = Lay {
                x,
                y,
                z: x.cross(y),
                shift: Point::ORIGIN,
            };
            if x.dot(y) == 0.0 && lay.is_turned() {
                out.push(lay);
            }
        }
    }
    out
}

/// Flat faces square to an axis at one height
#[derive(Clone, Copy)]
struct Flat {
    at: f64,
    is_up: bool,
    area: f64,
}

/// What the placements of a part go by along one axis
struct Mark {
    low: f64,
    high: f64,
    middle: f64,
    /// The largest come first
    flats: Vec<Flat>,
}

struct Marks([Mark; 3]);

impl Marks {
    fn of(triangles: &[Triangle], lay: &Lay) -> Self {
        let mut all = 0.0f64;
        let mut marks: [Mark; 3] = std::array::from_fn(|_| Mark {
            low: f64::INFINITY,
            high: f64::NEG_INFINITY,
            middle: 0.0,
            flats: Vec::new(),
        });
        let mut numbers: [FxHashMap<(i64, bool), usize>; 3] = Default::default();
        for t in triangles {
            let q = t.at.map(|p| lay.place(p));
            let normal = (q[1] - q[0]).cross(q[2] - q[0]);
            let area = normal.len() / 2.0;
            all += area;
            for (k, mark) in marks.iter_mut().enumerate() {
                let n = q.map(|p| p.part(k));
                mark.low = mark.low.min(n[0]).min(n[1]).min(n[2]);
                mark.high = mark.high.max(n[0]).max(n[1]).max(n[2]);
                mark.middle += area * (n[0] + n[1] + n[2]) / 3.0;
                let way = normal.part(k);
                if way.abs() < 2.0 * area * 0.999999 || area == 0.0 {
                    continue;
                }
                let key = ((n[0] / FLAT_STEP).round() as i64, way > 0.0);
                let next = mark.flats.len();
                let i = *numbers[k].entry(key).or_insert(next);
                if i == next {
                    mark.flats.push(Flat {
                        at: key.0 as f64 * FLAT_STEP,
                        is_up: key.1,
                        area: 0.0,
                    });
                }
                mark.flats[i].area += area;
            }
        }
        for mark in &mut marks {
            mark.middle /= all.max(1e-300);
            mark.flats
                .sort_by(|a, b| b.area.total_cmp(&a.area).then(a.at.total_cmp(&b.at)));
            mark.flats.truncate(MOST_FLATS);
        }
        Self(marks)
    }
}

/// The moves along one axis that are worth a try, without those that are nearly the same
fn moves(from: &Mark, to: &Mark) -> Vec<f64> {
    // the two moves that bring the most of the flat faces together
    let mut scored: Vec<(f64, f64)> = Vec::new();
    for a in &from.flats {
        for b in to.flats.iter().filter(|b| b.is_up == a.is_up) {
            let by = b.at - a.at;
            if scored.iter().any(|s| (s.1 - by).abs() < 2.0 * FLAT_STEP) {
                continue;
            }
            let mut fit = 0.0;
            for c in &from.flats {
                for d in &to.flats {
                    if c.is_up == d.is_up && (d.at - c.at - by).abs() < 1.5 * FLAT_STEP {
                        fit += c.area.min(d.area);
                    }
                }
            }
            scored.push((fit, by));
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.truncate(2);
    let boxes = [
        to.low - from.low,
        to.high - from.high,
        (to.low + to.high - from.low - from.high) / 2.0,
        to.middle - from.middle,
    ];
    let mut out: Vec<f64> = Vec::new();
    for x in boxes.into_iter().chain(scored.into_iter().map(|s| s.1)) {
        if !out.iter().any(|y| (x - y).abs() < 1e-4) {
            out.push(x);
        }
    }
    out
}

/// Points of the first and of the second surface
type Spread = (Vec<Point>, Vec<Point>);

fn tried(
    triangles: &[Triangle],
    turn: Lay,
    goal: &Marks,
    few: &Spread,
    trees: &Trees,
) -> Vec<(f64, Lay)> {
    let marks = Marks::of(triangles, &turn);
    let [across, along, up]: [Vec<f64>; 3] =
        std::array::from_fn(|k| moves(&marks.0[k], &goal.0[k]));
    let mut out = Vec::new();
    for &x in &across {
        for &y in &along {
            for &z in &up {
                let lay = Lay {
                    shift: Point::new(x, y, z),
                    ..turn
                };
                out.push((trees.share_apart(&lay, few), lay));
            }
        }
    }
    out
}

/// The best placements, in the order in which they were tried
fn best_of(found: Vec<(f64, Lay)>) -> Vec<Lay> {
    let mut order: Vec<usize> = (0..found.len()).collect();
    order.sort_by(|&a, &b| {
        found[a]
            .0
            .partial_cmp(&found[b].0)
            .unwrap_or(Ordering::Equal)
            .then(a.cmp(&b))
    });
    order.truncate(FINALISTS);
    order.sort_unstable();
    order.into_iter().map(|i| found[i].1).collect()
}

/// Both surfaces, and the distance beyond which a point counts no more
struct Trees {
    own: Tree,
    its: Tree,
    cap: f64,
}

impl Trees {
    /// The share of the points of both surfaces that are away from the other one, where one that is closer than `cap`
    /// counts less
    fn share_apart(&self, lay: &Lay, points: &Spread) -> f64 {
        let lost = |far: f64| far / (far + HALF_LOST);
        let limit = self.cap * self.cap;
        let mut sum = 0.0;
        for &p in &points.0 {
            sum += lost(self.its.distance2(lay.place(p), limit).sqrt());
        }
        for &p in &points.1 {
            sum += lost(self.own.distance2(lay.source(p), limit).sqrt());
        }
        sum / (points.0.len() + points.1.len()) as f64
    }

    /// The largest distance from points of one surface to the other one
    fn farthest(&self, lay: &Lay, points: &Spread) -> f64 {
        let there = points
            .0
            .iter()
            .map(|&p| self.its.distance2(lay.place(p), f64::INFINITY));
        let back = points
            .1
            .iter()
            .map(|&p| self.own.distance2(lay.source(p), f64::INFINITY));
        there.chain(back).fold(0.0, f64::max).sqrt()
    }

    /// Moves by smaller and smaller steps as long as that brings the surfaces together, for parts without flat faces
    fn settled_in(&self, lay: Lay, points: &Spread) -> Lay {
        let (mut best, mut at) = (self.share_apart(&lay, points), lay);
        let mut step = self.cap / 4.0;
        while step > 0.002 && best > 1e-5 {
            let mut is_better = false;
            for way in [at.x, at.y, at.z] {
                for s in [step, -step] {
                    let next = Lay {
                        shift: at.shift + way * s,
                        ..at
                    };
                    let far = self.share_apart(&next, points);
                    if far < 0.999 * best {
                        (best, at, is_better) = (far, next, true);
                    }
                }
            }
            if !is_better {
                step /= 2.0;
            }
        }
        at
    }
}

fn shared(points: &[Point], tree: &Tree) -> f64 {
    let near = points
        .iter()
        .filter(|&&p| tree.distance2(p, SAME * SAME) < SAME * SAME)
        .count();
    near as f64 / points.len() as f64
}

/// Points spread over the surface, and corners
fn marked(mesh: &Mesh) -> Vec<Point> {
    let mut out = spread(mesh, MANY);
    let all = 3 * mesh.count();
    let some = CORNERS.min(all);
    out.extend(
        (0..some)
            .map(|i| i * all / some)
            .map(|h| mesh.triangles()[h / 3].at[h % 3]),
    );
    out
}

/// Points spread evenly over the surface, the same ones each time
fn spread(mesh: &Mesh, count: usize) -> Vec<Point> {
    let whole = mesh.area();
    let mut out: Vec<Point> = Vec::with_capacity(count);
    let mut passed = 0.0;
    for t in mesh.triangles() {
        passed += t.cross().len() / 2.0;
        let (a, b) = t.sides();
        while out.len() < count && (out.len() as f64 + 0.5) * whole <= passed * count as f64 {
            // steps that fill a square evenly, folded into the triangle
            let n = out.len() as f64 + 1.0;
            let (mut u, mut v) = (n * 0.7548776662466927 % 1.0, n * 0.5698402909980532 % 1.0);
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            out.push(t.at[0].along(a, u).along(b, v));
        }
    }
    // rounding, or a mesh of flat triangles only
    if out.is_empty() {
        out.push(mesh.triangles()[0].at[0]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{brick, mesh};

    /// A plate with a wall at one end and a block, which looks different from every side
    fn odd_part(long: f64, block_top: f64) -> Mesh {
        let mut all = brick([0.0, 0.0, 0.0], [long, 20.0, 5.0]);
        all.extend(brick([0.0, 0.0, 5.0], [4.0, 20.0, 30.0]));
        all.extend(brick([12.0, 3.0, 5.0], [22.0, 9.0, block_top]));
        mesh(&all)
    }

    /// A square plate that only a small pin through it tells from its turns
    fn pinned(thick: f64, pin: f64) -> Mesh {
        let half = pin / 2.0;
        let mut all = brick([0.0, 0.0, 0.0], [100.0, 100.0, thick]);
        all.extend(brick(
            [85.0 - half, 70.0 - half, -2.0],
            [85.0 + half, 70.0 + half, thick],
        ));
        mesh(&all)
    }

    fn away(turn: usize, shift: [f64; 3]) -> Lay {
        Lay {
            shift: Point::new(shift[0], shift[1], shift[2]),
            ..quarter_turns()[turn]
        }
    }

    #[test]
    fn a_part_is_laid_over_itself_from_another_way_up() {
        let part = odd_part(40.0, 17.0);
        for i in [0, 7, 13, 22] {
            let away = away(i, [131.7, -20.3, 4.45]);
            let found = part.moved(|p| away.place(p)).laid_over(&part, 2.0).unwrap();
            assert!(
                found.there.largest < 1e-6 && found.back.largest < 1e-6,
                "{found:?}"
            );
            assert_eq!(found.shares, (1.0, 1.0));
            // the way back brings a point to where it came from
            let p = Point::new(3.0, 5.0, 7.0);
            assert!((found.lay.place(away.place(p)) - p).len() < 1e-6);
        }
    }

    #[test]
    fn a_plate_that_got_thicker_lies_flush_and_a_small_pin_tells_which_way_up() {
        let old = pinned(5.0, 6.0);
        let p = Point::new(3.0, 5.0, 0.0);
        for i in [1, 6] {
            let away = away(i, [11.0, -70.0, 3.3]);
            let found = pinned(6.0, 6.0)
                .moved(|p| away.place(p))
                .laid_over(&old, 10.0)
                .unwrap();
            assert!((found.lay.place(away.place(p)) - p).len() < 1e-6);
            assert!(
                (found.there.largest - 1.0).abs() < 1e-6 && (found.back.largest - 1.0).abs() < 1e-6
            );
            assert!(found.shares.0 > 0.45);
        }
        // a thinner pin has no side in common with the old one, and flush above is as good as flush below
        let away = away(6, [11.0, -70.0, 3.3]);
        let found = pinned(6.0, 3.0)
            .moved(|p| away.place(p))
            .laid_over(&old, 10.0)
            .unwrap();
        let back = found.lay.place(away.place(p)) - p;
        assert!(
            back.x.abs() < 1e-6
                && back.y.abs() < 1e-6
                && (back.z.abs() < 1e-6 || (back.z + 1.0).abs() < 1e-6)
        );
    }

    #[test]
    fn what_stayed_the_same_is_laid_over_itself_and_the_rest_is_measured() {
        // the new one is 3 mm longer, its block 4 mm lower, and it was saved elsewhere on its side
        let away = away(9, [-50.0, 7.0, 90.0]);
        let (new, old) = (
            odd_part(43.0, 13.0).moved(|p| away.place(p)),
            odd_part(40.0, 17.0),
        );
        let found = new.laid_over(&old, 0.5).unwrap();
        assert!((found.there.largest - 3.0).abs() < 1e-6 && (found.there.at.x - 43.0).abs() < 1e-6);
        assert!((found.back.largest - 4.0).abs() < 1e-6 && (found.back.at.z - 17.0).abs() < 1e-6);
        assert!(found.shares.0 > 0.8 && found.shares.0 < 1.0 && found.shares.1 > 0.8);
        // laid the other way round, the two distances change places
        let other = old.laid_over(&new, 0.5).unwrap();
        assert!(
            (other.there.largest - 4.0).abs() < 1e-6 && (other.back.largest - 3.0).abs() < 1e-6
        );
    }

    #[test]
    fn all_quarter_turns_are_there_once_and_none_mirrors() {
        let all = quarter_turns();
        assert_eq!(all.len(), 24);
        for (i, a) in all.iter().enumerate() {
            assert_eq!(a.x.cross(a.y), a.z);
            assert!(all[..i].iter().all(|b| (a.x, a.y) != (b.x, b.y)));
        }
    }
}
