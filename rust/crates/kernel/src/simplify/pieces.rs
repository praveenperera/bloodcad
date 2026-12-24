//! The pieces of the old surface that each new triangle stands for

use std::rc::Rc;

use crate::facet::Facet;
use crate::flat_hull::hull_of;
use crate::gap::point_triangle_gap2;
use crate::ids::{Side, Table, Triangle};
use crate::tolerance::JOIN;
use crate::vector::V3;

use super::ground::Ground;
use super::proof::are_alike;

/// The share of the allowed distance that the search may use, so that the proof has room
pub(super) const USED: f64 = 0.98;

/// A convex piece of an old triangle
///
/// All of it is close to one new triangle when its corners are, because the distance to a flat
/// triangle has no peak between them
#[derive(Clone)]
pub(super) struct OldPiece {
    pub(super) from: Triangle,
    outline: Outline,
}

#[derive(Clone)]
enum Outline {
    /// The triangle itself
    Whole,
    /// The corners of a part of it, in order
    Part(Rc<[V3]>),
}

impl OldPiece {
    pub(super) fn whole(from: Triangle) -> Self {
        Self {
            from,
            outline: Outline::Whole,
        }
    }

    fn part(from: Triangle, corners: Vec<V3>) -> Self {
        Self {
            from,
            outline: Outline::Part(corners.into()),
        }
    }

    fn corners<'a>(&'a self, g: &'a Ground) -> &'a [V3] {
        match &self.outline {
            Outline::Whole => &g.old.triangles[self.from],
            Outline::Part(corners) => corners,
        }
    }
}

/// The pieces of the old surface at each triangle of the new one. Together they are the whole old
/// surface at every moment, which shows that no part of it is far from the new one
pub(super) struct Pieces {
    at: Table<Triangle, Vec<OldPiece>>,
    /// How many pieces there are of each old triangle
    count: Table<Triangle, usize>,
}

/// Whether a piece of the old surface is close to one of the new triangles
#[derive(Clone, Copy)]
enum Fitting {
    On(usize),
    /// Every corner is close to some triangle, but no triangle to all of them
    Across,
    TooFar,
}

impl Pieces {
    /// Each triangle stands for itself
    pub(super) fn of(g: &Ground) -> Self {
        let triangles = g.solid.triangles();
        Self {
            count: Table::filled(triangles.len(), 1),
            at: triangles.map(|t| vec![OldPiece::whole(t)]).collect(),
        }
    }

    pub(super) fn on(&self, t: Triangle) -> &[OldPiece] {
        &self.at[t]
    }

    /// Gives the pieces of the triangles of a fan to those of them that are left, which are all but
    /// the first two
    pub(super) fn replace(&mut self, fan: &[Side], placed: Vec<Vec<OldPiece>>) {
        for t in fan.iter().map(|h| h.triangle()) {
            for piece in std::mem::take(&mut self.at[t]) {
                self.count[piece.from] -= 1;
            }
        }
        for (h, list) in fan[2..].iter().zip(placed) {
            for piece in &list {
                self.count[piece.from] += 1;
            }
            self.at[h.triangle()] = list;
        }
    }

    /// Finds a new triangle close to every piece of the old surface around a point. `None` when a
    /// piece is too far from all of them
    ///
    /// `fresh` holds the new shape of each triangle of the fan but for the first two, which go away
    pub(super) fn placed(
        &self,
        g: &Ground,
        fan: &[Side],
        fresh: &[Facet],
    ) -> Option<Vec<Vec<OldPiece>>> {
        let mut out: Vec<Vec<OldPiece>> = vec![Vec::new(); fresh.len()];
        // the pieces of one old triangle, side by side
        let mut all: Vec<(Triangle, usize, usize)> = Vec::new();
        for (n, h) in fan.iter().enumerate() {
            let mine = self.at[h.triangle()].iter().enumerate();
            all.extend(mine.map(|(i, piece)| (piece.from, n, i)));
        }
        all.sort_unstable();
        // each of the triangles that stay mostly keeps what it has
        let guess = |n: usize| n.saturating_sub(2);
        let mut work: Vec<(OldPiece, usize)> = Vec::new();
        for same in all.chunk_by(|a, b| a.0 == b.0) {
            let (from, first, _) = same[0];
            let spot = NewSpot {
                fresh,
                normal: g.old.normals[from],
                room: USED * g.room[from],
            };
            // an old triangle that was cut before often fits as a whole again, and then its pieces
            // are not needed
            let whole = OldPiece::whole(from);
            if same.len() > 1
                && let Fitting::On(on) = spot.fits(whole.corners(g), guess(first))
            {
                out[on].push(whole);
                continue;
            }
            // when all of them are here, the whole triangle takes their place
            let is_whole = same.len() == self.count[from];
            for &(_, n, i) in &same[..if is_whole { 1 } else { same.len() }] {
                let piece = if is_whole {
                    whole.clone()
                } else {
                    self.at[fan[n].triangle()][i].clone()
                };
                work.push((piece, 1));
                while let Some((piece, cut)) = work.pop() {
                    let corners = piece.corners(g);
                    match spot.fits(corners, guess(n)) {
                        Fitting::TooFar => return None,
                        Fitting::On(on) => match out[on].last_mut() {
                            // cutting pieces again and again would leave more of them each time.
                            // The hull of two is as close to the new triangle as both are, and it
                            // is a part of the old triangle too
                            Some(last) if last.from == from => {
                                let points = [last.corners(g), corners].concat();
                                *last = OldPiece::part(from, hull_of(&points, spot.normal));
                            }
                            _ => out[on].push(piece),
                        },
                        Fitting::Across => {
                            let (next, halves) = spot.cut(corners, cut)?;
                            work.extend(halves.map(|half| (OldPiece::part(from, half), next)));
                        }
                    }
                }
            }
        }
        Some(out)
    }

    #[cfg(test)]
    pub(super) fn iter(&self) -> impl Iterator<Item = &[OldPiece]> {
        self.at.iter().map(Vec::as_slice)
    }
}

/// The new triangles around a point, as one old triangle sees them
struct NewSpot<'a> {
    fresh: &'a [Facet],
    /// That of the old triangle
    normal: V3,
    /// How far it may be from the new ones
    room: f64,
}

impl NewSpot<'_> {
    /// Looks at the triangle `guess` first
    fn fits(&self, piece: &[V3], guess: usize) -> Fitting {
        let is_close = |p: V3, f: &Facet| point_triangle_gap2(p, f.at) <= self.room * self.room;
        let count = self.fresh.len();
        let order = (0..count)
            .map(|n| (guess + n) % count)
            .filter(|&i| are_alike(self.normal, self.fresh[i].normal));
        let holds_all = |&i: &usize| piece.iter().all(|&p| is_close(p, &self.fresh[i]));
        if let Some(on) = order.clone().find(holds_all) {
            return Fitting::On(on);
        }
        let has_place = |&p: &V3| order.clone().any(|i| is_close(p, &self.fresh[i]));
        if piece.iter().all(has_place) {
            Fitting::Across
        } else {
            Fitting::TooFar
        }
    }

    /// Cuts a piece at the first edge between two new triangles that passes through it, from number
    /// `cut` on. Gives the number to go on with too
    fn cut(&self, piece: &[V3], cut: usize) -> Option<(usize, [Vec<V3>; 2])> {
        (cut..self.fresh.len()).find_map(|c| {
            let (before, mine) = (&self.fresh[c - 1], &self.fresh[c]);
            let [from, _, to] = mine.at;
            let way = (to - from).cross(mine.normal + before.normal).unit();
            Some((c + 1, cut_outline(piece, from, way)?))
        })
    }
}

/// The parts of a flat outline behind and in front of a plane. `None` when the plane does not cut it
fn cut_outline(outline: &[V3], on: V3, normal: V3) -> Option<[Vec<V3>; 2]> {
    let high: Vec<f64> = outline.iter().map(|&p| (p - on).dot(normal)).collect();
    if !high.iter().any(|&h| h > JOIN) || !high.iter().any(|&h| h < -JOIN) {
        return None;
    }
    let (mut behind, mut front) = (Vec::new(), Vec::new());
    for i in 0..outline.len() {
        let k = (i + 1) % outline.len();
        if high[i] <= 0.0 {
            behind.push(outline[i]);
        }
        if high[i] >= 0.0 {
            front.push(outline[i]);
        }
        if high[i] * high[k] < 0.0 {
            let p = outline[i] + (outline[k] - outline[i]) * (high[i] / (high[i] - high[k]));
            behind.push(p);
            front.push(p);
        }
    }
    Some([behind, front])
}
