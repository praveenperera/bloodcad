//! Takes specks, slivers, folds and needless points out of a surface

mod crumbs;
mod flatten;
mod merge;
mod outline;
mod untangle;

use std::mem::take;

use crate::budget::{Limit, step};
use crate::faces::{FaceNumber, Faces};
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::mesh::height_and_normal;
use crate::solid::{Draft, Solid, Weaving};
use crate::tolerance::{LEVEL, SPECK};
use crate::vector::V3;
use flatten::Folds;
use merge::Slide;

/// The steps of a look at one side, without those for each triangle around its ends
const SIDE: usize = 4;

/// The farthest that repairs may move any place of a surface in all, in specks. Each repair moves one by
/// a speck at most, but a run of short edges could carry a corner on from point to point
const FARTHEST: f64 = 2.0;

/// A mesh being edited in place. Removed triangles stay in the lists with `gone` set
///
/// A border between two face numbers keeps its corners, so flush faces stay apart
///
/// Whether a repair applies depends on the triangles around the corners of a triangle and of its
/// neighbors. So where none of them changed since the last look, the answer is the same
struct Workshop<'a> {
    points: Table<PointId, V3>,
    corners: Table<Side, PointId>,
    pair: Table<Side, Side>,
    /// The face number of each triangle
    face: Table<Triangle, FaceNumber>,
    gone: Table<Triangle, bool>,
    /// The triangles that need another look
    awake: Table<Triangle, bool>,
    /// The triangles that are new or were changed themselves
    changed: Table<Triangle, bool>,
    /// At least those triangles and their neighbors, so that a look at all of them skips the rest
    beside: Table<Triangle, bool>,
    /// The side that ended the last long walk of `is_corner_beside`
    witness: Side,
    /// Whether a flat face lost the border to another
    smudged: bool,
    speck: f64,
    level: f64,
    /// The faces on which no repair may move a point of a flat facet out of its plane, however
    /// short the edge. Empty when there are none
    stiff: &'a Table<FaceNumber, bool>,
    /// The points whose fan was changed. Those behind the end of the list are new
    loose: Table<PointId, bool>,
    /// How far repairs have moved the surface at most so far. In a triangle that is the greatest of
    /// its three corners
    strayed: Table<PointId, f64>,
    /// Whether a repair did not happen since it would have moved the surface too far
    held_back: bool,
}

/// Goes over the sides of marked triangles in order, while the work there marks more of them
#[derive(Default)]
struct Looks {
    /// The next side that was not looked at
    next: usize,
}

impl Looks {
    fn next_side(&mut self, marks: &Table<Triangle, bool>) -> Option<Side> {
        let row = marks.next_marked(self.next / 3)?;
        let side = self.next.max(3 * row);
        self.next = side + 1;
        Some(Side::new(side))
    }
}

/// A solid after cleaning
pub(crate) struct Cleaned {
    pub(crate) solid: Solid,
    /// The triangles that may be new
    pub(crate) changed: Table<Triangle, bool>,
    /// Whether cleaning again would change nothing
    pub(crate) at_rest: bool,
    /// Whether some triangle covers places of two faces and can name only one
    pub(crate) smudged: bool,
}

impl Draft {
    /// The solid without specks, flat slivers and points that lie inside a flat face or along a
    /// straight edge. Only the triangles marked in `fresh`, and what lies around them, can need it
    ///
    /// Gives nothing back when every surface is thinner than a speck. No place of the surface moves
    /// by more than two specks, however many points go away around it. A repair that would go
    /// farther does not happen, so an edge shorter than a speck can stay. Only a flat face whose
    /// triangles lie on top of each other is filled again as a whole, up to four times, and each time
    /// can move it by another speck to either side
    pub(crate) fn cleaned(
        self,
        fresh: &Table<Triangle, bool>,
        speck: f64,
    ) -> Result<Option<Cleaned>, Limit> {
        self.cleaned_beside(fresh, speck, &Table::new())
    }

    /// The same beside faces whose flat facets have to stay flat, which `stiff` marks
    pub(crate) fn cleaned_beside(
        self,
        fresh: &Table<Triangle, bool>,
        speck: f64,
        stiff: &Table<FaceNumber, bool>,
    ) -> Result<Option<Cleaned>, Limit> {
        let Self {
            points,
            weaving: Weaving { corners, pair },
            mut faces,
        } = self;
        let mut w = Workshop {
            loose: Table::filled(points.len(), false),
            strayed: Table::filled(points.len(), 0.0),
            held_back: false,
            beside: fresh.clone(),
            points,
            corners,
            pair,
            face: take(&mut faces.of),
            gone: Table::filled(fresh.len(), false),
            awake: fresh.clone(),
            changed: fresh.clone(),
            witness: Side::new(0),
            smudged: false,
            speck,
            level: LEVEL.min(speck / 20.0),
            stiff,
        };
        if fresh.iter().any(|&f| !f) {
            let mut known: Table<PointId, bool> = Table::filled(w.points.len(), false);
            for h in fresh.marked().flat_map(Triangle::sides) {
                let p = w.corners[h];
                w.mark(h);
                if !known[p] {
                    known[p] = true;
                    w.rouse(h);
                }
            }
        }
        let mut is_tidy = w.tidy()?;
        // only a last look that finds no fold puts the surface at rest
        let mut at_rest = false;
        // filling a face again can uncover new specks, and removing those another fold
        for _ in 0..4 {
            match w.flatten()? {
                Folds::None => {
                    at_rest = is_tidy;
                    break;
                }
                Folds::Kept => break,
                Folds::Filled => is_tidy = w.tidy()?,
            }
        }
        // the repairs would undo this, so a surface where it helped is not at rest. The next look
        // would count anew how far a place has moved
        if w.open_lines() || w.held_back {
            at_rest = false;
        }
        Ok(w.finish(&faces, at_rest))
    }
}

impl Solid {
    /// The solid of the triangles that are not `gone`. They must be whole surfaces
    pub(crate) fn without(&self, gone: &Table<Triangle, bool>) -> Self {
        Lists::of(self).packed(
            gone,
            self.faces(),
            &Table::filled(self.points().len(), false),
        )
    }
}

impl Solid {
    /// The same faces on triangles with other corners and neighbors, without those that are `gone`
    pub(crate) fn rewoven(
        &self,
        weaving: &Weaving,
        gone: &Table<Triangle, bool>,
        faces: &Faces,
    ) -> Self {
        let lists = Lists {
            points: self.points(),
            corners: &weaving.corners,
            pair: &weaving.pair,
            face: self.face_numbers(),
        };
        lists.packed(gone, faces, &Table::new())
    }
}

/// A surface with triangles that are gone
struct Lists<'a> {
    points: &'a Table<PointId, V3>,
    corners: &'a Table<Side, PointId>,
    pair: &'a Table<Side, Side>,
    face: &'a Table<Triangle, FaceNumber>,
}

impl<'a> Lists<'a> {
    fn of(s: &'a Solid) -> Self {
        Self {
            points: s.points(),
            corners: s.corners(),
            pair: s.pair(),
            face: s.face_numbers(),
        }
    }

    /// The solid of the triangles that are left. `faces` are those of the solid that the work began
    /// with, and `loose` marks the points whose fan was changed
    fn packed(
        &self,
        gone: &Table<Triangle, bool>,
        faces: &Faces,
        loose: &Table<PointId, bool>,
    ) -> Solid {
        let mut count = 0;
        let fresh: Table<Triangle, Triangle> = gone.map(|&is| {
            let t = Triangle::new(count);
            count += usize::from(!is);
            t
        });
        let mut corners = Table::with_capacity(3 * count);
        let mut pair = Table::with_capacity(3 * count);
        let mut of = Table::with_capacity(count);
        for (t, _) in gone.numbered().filter(|&(_, &is)| !is) {
            corners.extend(t.sides().map(|h| self.corners[h]));
            pair.extend(t.sides().map(|h| {
                let other = self.pair[h];
                fresh[other.triangle()].side(other.place())
            }));
            of.push(self.face[t]);
        }
        Solid::from_loose_sides(
            self.points,
            Weaving { corners, pair },
            Some(faces.with_triangles(of)),
            loose,
        )
    }
}

impl Workshop<'_> {
    /// Marks the triangle of side `h` as changed. What depends on it has to be roused as well
    #[inline]
    fn mark(&mut self, h: Side) {
        let t = h.triangle();
        self.changed[t] = true;
        self.beside[t] = true;
        for k in t.sides() {
            self.beside[self.pair[k].triangle()] = true;
        }
    }

    /// Wakes the triangles around the start of side `h`, and those across from it
    fn rouse(&mut self, h: Side) {
        let mut k = h;
        loop {
            self.awake[k.triangle()] = true;
            self.awake[self.pair[k.after()].triangle()] = true;
            k = self.pair[k].after();
            if k == h {
                return;
            }
        }
    }

    /// Marks what is left of the triangles of a fan as changed, and wakes everything that depends
    /// on them
    fn rouse_around(&mut self, fan: &[Side]) {
        let mut is_first = true;
        for &k in fan {
            if self.gone[k.triangle()] {
                continue;
            }
            self.mark(k);
            if is_first {
                self.rouse(k);
            }
            is_first = false;
            self.rouse(k.after());
        }
    }

    /// Repeats the small repairs until none applies. Returns whether it came to that
    fn tidy(&mut self) -> Result<bool, Limit> {
        // every change removes a triangle, a sliver or an overlap, the limits only guard against
        // rounding that lets repairs undo each other
        for _ in 0..10 {
            let mut is_done = false;
            for _ in 0..20 {
                is_done = !self.repair()?;
                if is_done {
                    break;
                }
            }
            // with all specks gone, a doubled edge is a real place where the surface touches itself
            if !self.has_twins() {
                return Ok(is_done);
            }
            let mut has_cut = false;
            for h in self.corners.ids() {
                has_cut |= !self.gone[h.triangle()] && self.untangle(h, f64::INFINITY)?;
            }
            if !has_cut {
                return Ok(false);
            }
        }
        Ok(false)
    }

    /// Goes over the mesh once and removes specks, slivers, overlaps and needless points
    fn repair(&mut self) -> Result<bool, Limit> {
        let mut has_changed = false;
        let mut from = 0;
        while let Some(row) = self.awake.next_marked(from) {
            from = row + 1;
            let t = Triangle::new(row);
            self.awake[t] = false;
            for h in t.sides() {
                has_changed |= !self.gone[t] && self.repair_side(h)?;
            }
        }
        Ok(has_changed)
    }

    fn repair_side(&mut self, h: Side) -> Result<bool, Limit> {
        step(SIDE)?;
        if self.edge(h).len() <= self.speck {
            // a point that lies along an edge goes to the corner next to it, and not the corner to
            // the point
            Ok(self.merge(h, Slide::InPlane)?
                || self.merge(self.pair[h], Slide::InPlane)?
                || self.merge(h, Slide::Speck)?)
        } else if self.is_sliver(h) {
            Ok(self.turn(h))
        } else {
            Ok(self.unfold(h) || self.merge(h, Slide::InPlane)?)
        }
    }

    /// How far the surface has moved at most when a repair moves it by `way` in triangles with these
    /// corners. None when that is too far
    fn moved_on(&mut self, corners: impl IntoIterator<Item = Side>, way: f64) -> Option<f64> {
        let so_far = corners
            .into_iter()
            .map(|h| self.strayed[self.corners[h]])
            .fold(0.0, f64::max);
        let far = so_far + way;
        // finer retries still cap total surface drift at two specks, not a tiny fraction of one
        let is_too_far = far > FARTHEST * self.speck.max(SPECK);
        self.held_back |= is_too_far;
        (!is_too_far).then_some(far)
    }

    /// Adds a point where repairs have moved the surface this far at most
    fn add_point(&mut self, at: V3, strayed: f64) -> PointId {
        self.strayed.push(strayed);
        self.points.push(at)
    }

    #[inline]
    fn at(&self, h: Side) -> V3 {
        self.points[self.corners[h]]
    }

    #[inline]
    fn edge(&self, h: Side) -> V3 {
        self.at(h.after()) - self.at(h)
    }

    /// Smallest height and unit normal of the triangle at side `h`
    fn height_and_normal(&self, h: Side) -> (f64, V3) {
        height_and_normal(self.at(h), self.at(h.after()), self.at(h.before()))
    }

    /// Whether side `h` is the longest side of a flat triangle
    fn is_sliver(&self, h: Side) -> bool {
        let base = self.edge(h);
        let n = base.len();
        let next = self.edge(h.after());
        if next.len() > n || self.edge(h.before()).len() > n {
            return false;
        }
        base.cross(next).len() / n <= self.speck
    }

    /// Sides that leave the start of `h`, in order around the point
    fn fan(&self, h: Side) -> Vec<Side> {
        let mut sides = vec![h];
        let mut k = self.pair[h].after();
        while k != h {
            sides.push(k);
            k = self.pair[k].after();
        }
        sides
    }

    fn link(&mut self, a: Side, b: Side) {
        self.pair_up(a, b);
        self.pair_up(b, a);
    }

    /// Sets the other side of the edge at side `h`
    fn pair_up(&mut self, h: Side, other: Side) {
        self.loosen(self.corners[h]);
        self.pair[h] = other;
        if self.changed[h.triangle()] {
            self.beside[other.triangle()] = true;
        }
    }

    /// Lets side `h` start at another point
    fn set_corner(&mut self, h: Side, p: PointId) {
        self.loosen(self.corners[h]);
        self.loosen(p);
        self.corners[h] = p;
    }

    fn loosen(&mut self, p: PointId) {
        if p.row() < self.loose.len() {
            self.loose[p] = true;
        }
    }

    /// Whether triangle `t` is part of a flat facet on a stiff face, with a neighbor in its plane,
    /// and `goal` lies outside of that plane
    fn bends(&self, t: Triangle, goal: V3) -> bool {
        if !self.stiff.get(self.face[t]).copied().unwrap_or(false) {
            return false;
        }
        let first = self.at(t.side(0));
        let (_, n) = self.height_and_normal(t.side(0));
        if n.dot(goal - first).abs() <= self.level {
            return false;
        }
        t.sides().into_iter().any(|h| {
            let g = self.pair[h];
            let (height, normal) = self.height_and_normal(g);
            height > self.speck
                && normal.dot(n) > 0.0
                && n.dot(self.at(g.before()) - first).abs() <= SPECK
        })
    }

    /// Turns the long side of every triangle whose corners all lie on one line, which no file can
    /// hold. Returns whether there was one
    ///
    /// Such a triangle can stay when the points beside it are off its line by next to nothing in
    /// space. A turn there then does not count as one toward better angles, and only makes two
    /// slivers. A file can hold those, however low they are
    fn open_lines(&mut self) -> bool {
        let line = 0.01 * self.speck;
        let mut found = false;
        let mut looks = Looks::default();
        while let Some(h) = looks.next_side(&self.changed) {
            if self.gone[h.triangle()] || !self.is_sliver(h) {
                continue;
            }
            let [a, b, c] = [h, h.after(), h.before()].map(|k| self.at(k));
            let d = self.at(self.pair[h].before());
            let (height, _) = height_and_normal(a, b, c);
            if height > line {
                continue;
            }
            let (one, two) = (height_and_normal(a, d, c), height_and_normal(d, b, c));
            // below a billionth the height is nothing but rounding
            if one.0.min(two.0) <= (2.0 * height).max(1e-9) || one.1.dot(two.1) <= 0.0 {
                continue;
            }
            let (_, normal) = height_and_normal(b, a, d);
            if one.1.dot(normal) <= 0.0 || two.1.dot(normal) <= 0.0 {
                continue;
            }
            let face = self.face[self.pair[h].triangle()];
            found |= self.swap_edge(h, [face, face]);
        }
        found
    }

    /// Turns the long side of a sliver so it runs from the tip into the neighbor
    fn turn(&mut self, h: Side) -> bool {
        let g = self.pair[h];
        let [a, b, c] = [h, h.after(), h.before()].map(|k| self.at(k));
        let d = self.at(g.before());
        let (height, normal) = height_and_normal(b, a, d);
        // two slivers side by side have no direction to keep, only a shorter edge to gain
        if height <= self.speck {
            return (d - c).len() < 0.9 * (b - a).len() && self.swap_sliver(h, None);
        }
        if self.bends(g.triangle(), c) {
            return false;
        }
        // slivers could also chase each other around a point. That cannot happen while the two
        // angles across the edge add up to more than a half turn, as in a Delaunay flip
        let across = (a - c).cross(b - c).len() * (a - d).dot(b - d)
            + (a - c).dot(b - c) * (a - d).cross(b - d).len();
        if across >= 0.0 {
            return false;
        }
        let (one, two) = (height_and_normal(a, d, c), height_and_normal(d, b, c));
        if one.1.dot(normal) <= 0.0 || two.1.dot(normal) <= 0.0 {
            return false;
        }
        // with two slivers after this, the rule above would turn the edge back, and so on without
        // end
        if one.0 <= self.speck && two.0 <= self.speck && (b - a).len() < 0.9 * (d - c).len() {
            return false;
        }
        self.swap_sliver(h, Some(normal))
    }

    /// Swaps the long side of a sliver. It covers next to nothing, so its place goes to the neighbor
    fn swap_sliver(&mut self, h: Side, neighbor_normal: Option<V3>) -> bool {
        let g = self.pair[h];
        let [a, b, c] = [h, h.after(), h.before()].map(|k| self.at(k));
        let base = b - a;
        let area2 = base.cross(c - a);
        let way = match neighbor_normal {
            // a sliver that is not folded back over its neighbor only moves out of that plane
            Some(normal) if area2.dot(normal) > 0.0 => normal.dot(c - a).abs(),
            _ => area2.len() / base.len(),
        };
        let Some(far) = self.moved_on([h, h.after(), h.before(), g.before()], way) else {
            return false;
        };
        let (tip, face) = (self.corners[h.before()], self.face[g.triangle()]);
        let is_done = self.swap_edge(h, [face, face]);
        if is_done {
            // both new triangles have this corner
            self.strayed[tip] = self.strayed[tip].max(far);
        }
        is_done
    }

    /// Swaps the edge between two triangles that lie on each other, if that takes away overlap
    ///
    /// Faces that agree only up to rounding can cut each other in a zigzag. The pieces then overlap
    /// inside their common plane, with no effect on the volume
    fn unfold(&mut self, h: Side) -> bool {
        let g = self.pair[h];
        let [a, b, c] = [h, h.after(), h.before()].map(|k| self.at(k));
        let d = self.at(g.before());
        let n = (b - a).cross(c - a);
        let m = (a - b).cross(d - b);
        if n.dot(m) >= 0.0 {
            return false;
        }
        let out_d = (d - a).dot(n).abs();
        let out_c = (c - a).dot(m).abs();
        if out_d > self.level * n.len() || out_c > self.level * m.len() {
            return false;
        }
        let first = (d - a).cross(c - a);
        let second = (b - d).cross(c - d);
        if first.len() + second.len() >= (n.len() + m.len()) * (1.0 - 1e-9) {
            return false;
        }
        let way = (out_d / n.len()).max(out_c / m.len());
        let Some(far) = self.moved_on([h, h.after(), h.before(), g.before()], way) else {
            return false;
        };
        // the two layers cancel, and what is left faces the way of the layer it belongs to
        let named = [first, second].map(|up| {
            let side = if up.dot(n) > 0.0 { h } else { g };
            self.face[side.triangle()]
        });
        let tip = self.corners[h.before()];
        let is_done = self.swap_edge(h, named);
        if is_done {
            // both new triangles have this corner
            self.strayed[tip] = self.strayed[tip].max(far);
        }
        is_done
    }

    /// Runs the edge at side `h` between the other two corners of its triangles
    ///
    /// The triangle at the start of the old edge then belongs to the first face, the one at its end
    /// to the second
    fn swap_edge(&mut self, h: Side, faces: [FaceNumber; 2]) -> bool {
        let g = self.pair[h];
        let tip = self.corners[h.before()];
        let far = self.corners[g.before()];
        let mut around = self.fan(h.before()).into_iter();
        if tip == far || around.any(|k| self.corners[k.after()] == far) {
            return false;
        }
        // triangles a b c and b a d become a d c and d b c
        let bc = self.pair[h.after()];
        let ad = self.pair[g.after()];
        let (h1, g1) = (h.after(), g.after());
        // h: a -> d, h1: d -> c, c -> a stays. g: b -> c, g1: c -> d, d -> b stays
        self.set_corner(h1, far);
        self.set_corner(g1, tip);
        self.link(h, ad);
        self.link(g, bc);
        self.link(h1, g1);
        self.face[h.triangle()] = faces[0];
        self.face[g.triangle()] = faces[1];
        self.mark(h);
        self.mark(g);
        for k in [h, h1, h.before(), g] {
            self.rouse(k);
        }
        true
    }

    /// Collects what is left, without surfaces that are thinner than a speck all over, and without
    /// crumbs on the wrong side
    fn finish(self, faces: &Faces, at_rest: bool) -> Option<Cleaned> {
        let left = |gone: &Table<Triangle, bool>, changed: &Table<Triangle, bool>| {
            changed
                .iter()
                .zip(gone)
                .filter(|&(_, &is)| !is)
                .map(|(&c, _)| c)
                .collect::<Table<Triangle, bool>>()
        };
        let lists = Lists {
            points: &self.points,
            corners: &self.corners,
            pair: &self.pair,
            face: &self.face,
        };
        if self.gone.iter().all(|&is| is) {
            return None;
        }
        let s = lists.packed(&self.gone, faces, &self.loose);
        let changed = left(&self.gone, &self.changed);
        let shells = s.shells();
        let mut is_lost = s.thin_shells(&shells, self.speck);
        for i in s.lost_crumbs(&shells, &changed) {
            is_lost[i] = true;
        }
        let gone: Table<Triangle, bool> = shells.of.map(|&i| is_lost[i]);
        if is_lost.iter().all(|&is| is) {
            return None;
        }
        let (solid, changed) = if is_lost.iter().any(|&is| is) {
            (s.without(&gone), left(&gone, &changed))
        } else {
            (s, changed)
        };
        Some(Cleaned {
            solid,
            changed,
            at_rest,
            smudged: self.smudged,
        })
    }
}
