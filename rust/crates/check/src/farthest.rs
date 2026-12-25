//! The largest distance of one surface from another one, proven and not sampled
//!
//! The distance from one triangle never has its maximum inside of a flat piece, since a triangle has no dents. So a piece is
//! nowhere farther from the other surface than its corners are from any one triangle of that. Pieces for which this bound
//! says enough are done. The others are cut along the sides of the nearest triangle, which soon leaves pieces that lie
//! over one triangle each

use std::sync::atomic::{AtomicU64, Ordering};

use rayon::prelude::*;

use crate::mesh::{Mesh, Triangle};
use crate::point::Point;
use crate::tree::Tree;

/// The largest distance of a surface from another one, between two bounds
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Farthest {
    /// A place of the surface is this far away, in mm
    pub at_least: f64,
    /// That place
    pub at: Point,
    /// No place of the surface is farther away, in mm
    pub at_most: f64,
    /// At how many places the distance was measured
    pub places: u64,
}

/// The two surfaces need too many pieces for an answer that is this exact
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the largest distance takes more than {MOST_LOOKS} places to be this exact")]
pub struct Endless;

/// The most places at which a distance is measured, which take some minutes
const MOST_LOOKS: u64 = 1_000_000_000;

/// Triangles beside each other in a file are mostly beside each other in space, so one gives the next a bound to start from
const RUN: usize = 512;

/// A cut that leaves less than this on one side, in mm, is no cut. Bounds are taken from the real corners, so they stay true
const HAIR: f64 = 1e-9;

impl Mesh {
    /// The largest distance from a place of this surface to the nearest one of another surface
    ///
    /// The two bounds are at most `precision` mm apart, or the upper one is at most `enough`: how far apart the surfaces are
    /// below that is not looked into, which is much faster. `precision` is above zero. Where the largest distance is all
    /// along a line, such as over the middle of a slot, ten times as exact takes ten times as long
    pub fn farthest_from(
        &self,
        other: &Self,
        enough: f64,
        precision: f64,
    ) -> Result<Farthest, Endless> {
        let search = Search {
            tree: Tree::new(other),
            enough,
            precision,
            looks: AtomicU64::new(0),
        };
        search.run(self)
    }
}

/// A flat piece of the surface, and a triangle of the other one that is near it
type Piece = ([Point; 3], u32);

struct Search {
    tree: Tree,
    enough: f64,
    precision: f64,
    looks: AtomicU64,
}

/// What is known so far. The place is there once one was measured
#[derive(Clone, Copy)]
struct Known {
    least: f64,
    at: Option<Point>,
    most: f64,
}

impl Search {
    fn run(&self, mesh: &Mesh) -> Result<Farthest, Endless> {
        let mut corners = vec![Point::ORIGIN; mesh.corners()];
        for t in mesh.triangles() {
            for (id, p) in t.ids.iter().zip(t.at) {
                corners[*id as usize] = p;
            }
        }
        let near: Vec<(f64, u32)> = corners
            .par_chunks(RUN)
            .flat_map_iter(|run| {
                let mut last = 0;
                run.iter().map(move |&p| {
                    let found = self.tree.nearest(p, last);
                    last = found.1;
                    found
                })
            })
            .collect();
        let nothing = Known {
            least: -1.0,
            at: None,
            most: 0.0,
        };
        // of places that are equally far the first one is told, so that the answer is the same each time
        let farther = |a: Known, b: Known| Known {
            most: a.most.max(b.most),
            ..if b.least > a.least { b } else { a }
        };
        let mut all = nothing;
        for (&p, &(d, _)) in corners.iter().zip(&near) {
            if d > all.least {
                (all.least, all.at) = (d, Some(p));
            }
        }
        let runs: Vec<Known> = mesh
            .triangles()
            .par_chunks(RUN)
            .map(|run| {
                let mut pieces = Vec::new();
                run.iter().try_fold(all, |known, t| {
                    self.triangle(t, t.ids.map(|i| near[i as usize].1), known, &mut pieces)
                })
            })
            .collect::<Result<_, Endless>>()?;
        let all = runs.into_iter().fold(all, farther);
        Ok(Farthest {
            at_least: all.least,
            at: all.at.unwrap_or(corners[0]),
            at_most: all.most.max(all.least),
            places: corners.len() as u64 + self.looks.load(Ordering::Relaxed),
        })
    }

    fn triangle(
        &self,
        t: &Triangle,
        near: [u32; 3],
        mut known: Known,
        pieces: &mut Vec<Piece>,
    ) -> Result<Known, Endless> {
        let bound = |at: &[Point; 3], id: u32| {
            let f = &self.tree.triangles[id as usize];
            // a triangle that is a line can give no number, and says nothing then
            let far = at.map(|p| f.distance2(p));
            if far.iter().any(|d| d.is_nan()) {
                return f64::INFINITY;
            }
            far[0].max(far[1]).max(far[2]).sqrt()
        };
        let is_enough =
            |most: f64, least: f64| most <= self.enough || most <= least + self.precision;
        let first = near.map(|id| (bound(&t.at, id), id));
        let first = first
            .iter()
            .fold(first[0], |a, &b| if b.0 < a.0 { b } else { a });
        pieces.push((t.at, first.1));
        let mut looks = 0;
        while let Some((at, id)) = pieces.pop() {
            let most = bound(&at, id);
            if is_enough(most, known.least) {
                known.most = known.most.max(most);
                continue;
            }
            looks += 1;
            if looks % 4096 == 0 {
                self.count(4096)?;
            }
            let middle = (at[0] + at[1] + at[2]) * (1.0 / 3.0);
            let (far, id) = self.tree.nearest(middle, id);
            if far > known.least {
                (known.least, known.at) = (far, Some(middle));
            }
            // no place of the piece is farther from the middle than a corner
            let round = at.iter().fold(0.0, |r, &p| f64::max(r, (p - middle).len()));
            let most = bound(&at, id).min(far + round);
            if is_enough(most, known.least) {
                known.most = known.most.max(most);
                continue;
            }
            cut(&at, id, &self.tree.triangles[id as usize], pieces);
        }
        self.count(looks % 4096)?;
        Ok(known)
    }

    fn count(&self, looks: u64) -> Result<(), Endless> {
        let before = self.looks.fetch_add(looks, Ordering::Relaxed);
        if before + looks > MOST_LOOKS {
            Err(Endless)
        } else {
            Ok(())
        }
    }
}

/// A flat shape without dents. A triangle that is cut three times has six corners at most
#[derive(Clone, Copy)]
struct Outline {
    at: [Point; 8],
    len: usize,
}

impl Outline {
    const NOTHING: Self = Self {
        at: [Point::ORIGIN; 8],
        len: 0,
    };

    fn push(&mut self, p: Point) {
        self.at[self.len] = p;
        self.len += 1;
    }

    /// The parts above and below zero of a height, which is even along straight lines
    fn halves(&self, height: impl Fn(Point) -> f64) -> [Self; 2] {
        let (mut above, mut below) = (Self::NOTHING, Self::NOTHING);
        for i in 0..self.len {
            let (p, q) = (self.at[i], self.at[(i + 1) % self.len]);
            let (h, k) = (height(p), height(q));
            if h >= 0.0 {
                above.push(p);
            }
            if h <= 0.0 {
                below.push(p);
            }
            if h > 0.0 && k < 0.0 || h < 0.0 && k > 0.0 {
                let on = p.along(q - p, h / (h - k));
                above.push(on);
                below.push(on);
            }
        }
        [above, below]
    }

    fn fan(&self, near: u32, pieces: &mut Vec<Piece>) {
        for i in 1..self.len.saturating_sub(1) {
            pieces.push(([self.at[0], self.at[i], self.at[i + 1]], near));
        }
    }
}

/// Cuts a piece by the walls that stand on the sides of a triangle, or in two halves when none of them goes through it
fn cut(at: &[Point; 3], id: u32, f: &Triangle, pieces: &mut Vec<Piece>) {
    let up = f.cross();
    let mut rest = Outline::NOTHING;
    at.iter().for_each(|&p| rest.push(p));
    let mut is_cut = false;
    for k in 0..3 {
        let from = f.at[k];
        let out = (f.at[(k + 1) % 3] - from).cross(up);
        let size = out.len();
        if size == 0.0 {
            continue;
        }
        let height = |p: Point| {
            let h = (p - from).dot(out) / size;
            if h.abs() < HAIR { 0.0 } else { h }
        };
        let own = &rest.at[..rest.len];
        if own.iter().all(|&p| height(p) <= 0.0) || own.iter().all(|&p| height(p) >= 0.0) {
            continue;
        }
        let [outside, inside] = rest.halves(height);
        outside.fan(id, pieces);
        rest = inside;
        is_cut = true;
    }
    if is_cut {
        rest.fan(id, pieces);
        return;
    }
    let side = |k: usize| (at[(k + 1) % 3] - at[k]).len();
    let k = (1..3).fold(0, |best, k| if side(k) > side(best) { k } else { best });
    let [a, b, c] = [at[k], at[(k + 1) % 3], at[(k + 2) % 3]];
    let middle = (a + b) * 0.5;
    pieces.extend([([a, middle, c], id), ([middle, b, c], id)]);
}

#[cfg(test)]
#[expect(clippy::disallowed_methods, reason = "a test needs no last bit")]
mod tests {
    use super::*;
    use crate::test_support::{brick, mesh};

    /// A sheet of `n` x `n` fields over 10 x 10 mm, as high as `up` says
    fn sheet(n: u32, up: impl Fn(f64, f64) -> f64) -> Mesh {
        let at = |i: u32, j: u32| {
            let (x, y) = (
                10.0 * f64::from(i) / f64::from(n),
                10.0 * f64::from(j) / f64::from(n),
            );
            Point::new(x, y, up(x, y))
        };
        let fields = (0..n).flat_map(|i| (0..n).map(move |j| (i, j)));
        let faces: Vec<[Point; 3]> = fields
            .flat_map(|(i, j)| {
                let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                [[a, b, c], [a, c, d]]
            })
            .collect();
        mesh(&faces)
    }

    #[test]
    fn a_dent_between_the_corners_is_found_exactly() {
        let flat = mesh(&brick([0.0; 3], [100.0, 100.0, 10.0]));
        // the top is far from all of its own corners where the other one has a groove in it
        let mut dented = brick([0.0; 3], [37.0, 100.0, 10.0]);
        dented.extend(brick([37.0, 0.0, 0.0], [37.4, 100.0, 7.0]));
        dented.extend(brick([37.4, 0.0, 0.0], [100.0, 100.0, 10.0]));
        let far = flat
            .farthest_from(&mesh(&dented), 0.0, 1e-4)
            .expect("a few places tell");
        assert!((far.at_least - 0.2).abs() < 1e-4, "{far:?}");
        assert!((far.at.x - 37.2).abs() < 1e-3, "{far:?}");
        assert!(far.at_most >= 0.2 - 1e-12 && far.at_most <= far.at_least + 1e-4);
    }

    #[test]
    fn nothing_is_farther_than_the_proven_distance() {
        let wave = |x: f64, y: f64| (0.7 * x).sin() * (0.9 * y).cos();
        let flat = |_: f64, _: f64| 0.4;
        let cases = [
            (sheet(7, wave), sheet(11, wave)),
            (sheet(11, wave), sheet(7, wave)),
            (sheet(5, wave), sheet(9, flat)),
            (sheet(2, flat), sheet(23, wave)),
        ];
        for (k, (a, b)) in cases.iter().enumerate() {
            let sampled = a.deviation(b, 0.02).expect("few places").largest;
            for precision in [0.1, 0.01, 1e-4] {
                let far = a.farthest_from(b, 0.0, precision).expect("few places");
                assert!(far.at_most >= sampled - 1e-12, "{k}: {far:?} {sampled}");
                assert!(
                    far.at_least >= sampled - precision,
                    "{k}: {far:?} {sampled}"
                );
                assert!(far.at_most <= far.at_least + precision, "{k}: {far:?}");
                let there = b.distances(&[far.at])[0];
                assert!((there - far.at_least).abs() < 1e-12, "{k}: {far:?} {there}");
            }
            // a distance that is allowed is not looked into, and still nothing is above what is said
            let far = a.farthest_from(b, 2.0 * sampled, 1e-6).expect("few places");
            assert!(far.at_most >= sampled - 1e-12 && far.at_most <= 2.0 * sampled);
        }
    }

    #[test]
    fn other_triangles_of_the_same_surface_are_no_distance() {
        let flat = |x: f64, y: f64| 0.3 * x - 0.2 * y;
        let far = sheet(13, flat)
            .farthest_from(&sheet(31, flat), 0.0, 1e-9)
            .expect("the triangles are cut along each other");
        assert!(far.at_most < 1e-9, "{far:?}");
        assert!(far.places < 100_000, "{far:?}");
    }
}
