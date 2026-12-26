//! Fills flat faces again whose triangles lie on top of each other

use std::collections::{HashMap, HashSet};
use std::iter::repeat_n;
use std::ops::Range;

use super::borders::Borders;
use super::merge::Slide;
use super::old_faces::{Named, OldFaces};
use super::outline::{Corner, Outline, Piece, Spot, Strand, reconnect};
use super::rings::{Part, Rings};
use super::{Looks, Workshop};
use crate::boolean::cutout::ROUNDING;
use crate::budget::{Limit, step};
use crate::clip::{Clipper, SCANNED, Seam, Weave, settle_joins};
use crate::faces::FaceNumber;
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::vector::{V2, V3, v2};

/// What came of the search for folds in flat faces
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Folds {
    None,
    /// Some fold stayed, or a place was too close to tell
    Kept,
    Filled,
}

/// How two triangles lie at the edge that they share
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Crease {
    Open,
    /// Open by so little that rounding could answer the other way for the same two triangles, when
    /// they start at another corner in a copy. That happens where a strip as narrow as a speck
    /// stands at a right angle, and at a triangle whose corners lie on one line, because its
    /// direction is nothing but rounding
    Close,
    Folded,
}

/// The triangles of one flat patch
pub(super) struct Patch<'a> {
    pub(super) members: &'a [Triangle],
    /// The number of the last patch that each triangle was in
    marks: &'a Table<Triangle, u32>,
    number: u32,
    normal: V3,
    /// How far the plane lies from the origin along the normal
    height: f64,
}

impl Patch<'_> {
    pub(super) fn holds(&self, t: Triangle) -> bool {
        self.marks[t] == self.number
    }

    /// The place in the plane closest to a point
    fn beneath(&self, p: V3) -> V3 {
        p + self.normal * (self.height - p.dot(self.normal))
    }
}

/// The new triangles of a patch
struct Filling {
    /// Their sides count from the first free number on
    weave: Weave,
    /// Those of each part, in order
    triangles: Vec<Range<usize>>,
    overlap: Overlap,
}

#[derive(Default)]
struct Overlap {
    turns: Turns,
    /// Twice the area
    area: f64,
}

#[derive(Default)]
enum Turns {
    #[default]
    None,
    Thin,
    /// Only corners on folds higher than a speck need their borders repaired
    Folded(HashSet<PointId>),
}

#[derive(Debug, PartialEq, Eq)]
enum BorderFit<'a> {
    Ready,
    Repair(&'a HashSet<PointId>),
    Stalled,
}

impl Overlap {
    fn border_fit(&self, area: f64) -> BorderFit<'_> {
        match &self.turns {
            Turns::Folded(points) => BorderFit::Repair(points),
            _ if self.overlaps_like(area) => BorderFit::Stalled,
            _ => BorderFit::Ready,
        }
    }

    fn record(&mut self, t: [PointId; 3], [a, b, c]: [V3; 3], normal: V3, is_up: bool, speck: f64) {
        let n = (b - a).cross(c - a);
        let area = n.len();
        self.area += area;
        let facing = n.dot(normal);
        let agrees = if is_up { facing > 0.0 } else { facing < 0.0 };
        if agrees || area <= speck * speck {
            return;
        }
        let long = (b - a).len().max((c - b).len()).max((a - c).len());
        if area > speck * long {
            match &mut self.turns {
                Turns::Folded(points) => points.extend(t),
                _ => self.turns = Turns::Folded(t.into()),
            }
        } else if matches!(self.turns, Turns::None) {
            self.turns = Turns::Thin;
        }
    }

    /// Whether the triangles overlap as much as others with this area did
    fn overlaps_like(&self, area: f64) -> bool {
        !matches!(self.turns, Turns::None) && self.area >= area * (1.0 - 1e-9)
    }
}

/// The sides of a patch that border on other triangles
struct Rim {
    sides: Vec<Side>,
    /// The side that comes after each one
    follower: Vec<usize>,
}

/// What takes the place of the triangles of a patch
struct Refill {
    /// Those of the outline come first
    pieces: Vec<Piece>,
    /// The pieces of each side of the outline
    rows: Vec<Range<usize>>,
    weave: Weave,
    named: Named,
}

impl Workshop<'_> {
    /// Fills flat faces again whose triangles lie on top of each other
    ///
    /// When two faces agree only up to rounding, the line where they cut each other has no true
    /// place. It wanders over the common plane, and the pieces between can overlap. The outline of
    /// the whole flat face is still right, so this keeps the outline and drops what is inside, but
    /// for the borders between faces
    pub(super) fn flatten(&mut self) -> Result<Folds, Limit> {
        let mut found = Folds::None;
        let mut marks: Table<Triangle, u32> = Table::new();
        let mut number = 0;
        let old = self.gone.len();
        let mut looks = Looks::default();
        while let Some(h) = looks.next_side(&self.beside) {
            let mine = h.triangle();
            if mine.row() >= old {
                break;
            }
            if self.gone[mine] {
                continue;
            }
            let other = self.pair[h].triangle();
            if !self.changed[mine] && !self.changed[other] {
                continue;
            }
            let crease = self.crease(h);
            if crease == Crease::Open {
                continue;
            }
            if found == Folds::None {
                found = Folds::Kept;
            }
            if crease == Crease::Close {
                continue;
            }
            marks.extend(repeat_n(0, self.gone.len() - marks.len()));
            // the larger triangle gives the more reliable plane
            let seeds = if self.area_vector(mine).len() >= self.area_vector(other).len() {
                [mine, other]
            } else {
                [other, mine]
            };
            for seed in seeds {
                number += 1;
                let normal = self.area_vector(seed).unit();
                let members = self.spread(seed, normal, &mut marks, number)?;
                let patch = Patch {
                    members: &members,
                    marks: &marks,
                    number,
                    normal,
                    height: self.at(seed.side(0)).dot(normal),
                };
                if self.refill(&patch)? {
                    found = Folds::Filled;
                    break;
                }
            }
        }
        Ok(found)
    }

    /// Whether the triangles at side `h` lie on each other and face opposite ways
    fn crease(&self, h: Side) -> Crease {
        let (t, u) = (h.triangle(), self.pair[h].triangle());
        let (n, m) = (self.area_vector(t), self.area_vector(u));
        let (large_n, large_m) = (n.len(), m.len());
        // how far rounding can move the tip of an area vector
        let (stray_n, stray_m) = (ROUNDING * self.reach2(t), ROUNDING * self.reach2(u));
        let turn = n.dot(m);
        if turn > 1e-9 * large_n * large_m + stray_n * large_m + stray_m * large_n {
            return Crease::Open;
        }
        let a = self.at(h);
        let over = self.at(self.pair[h].before()) - a;
        let back = self.at(h.before()) - a;
        let (far, own) = (over.dot(n).abs(), back.dot(m).abs());
        if turn < 0.0 && (far <= self.speck * large_n || own <= self.speck * large_m) {
            return Crease::Folded;
        }
        let loose = (1.0 + 1e-6) * self.speck;
        if far <= loose * large_n + stray_n * over.len()
            || own <= loose * large_m + stray_m * back.len()
        {
            Crease::Close
        } else {
            Crease::Open
        }
    }

    fn places(&self, t: Triangle) -> [V3; 3] {
        t.sides().map(|h| self.at(h))
    }

    fn area_vector(&self, t: Triangle) -> V3 {
        let [a, b, c] = self.places(t);
        (b - a).cross(c - a)
    }

    /// Twice the area of all triangles of a patch
    fn area_of(&self, patch: &Patch<'_>) -> f64 {
        (patch.members.iter()).fold(0.0, |sum, &t| sum + self.area_vector(t).len())
    }

    /// The square of the longest side of a triangle
    fn reach2(&self, t: Triangle) -> f64 {
        let [a, b, c] = self.places(t);
        let (ab, bc, ca) = (b - a, c - b, a - c);
        ab.dot(ab).max(bc.dot(bc)).max(ca.dot(ca))
    }

    /// All triangles around `seed` that lie in its plane, marked with `number`
    fn spread(
        &self,
        seed: Triangle,
        normal: V3,
        marks: &mut Table<Triangle, u32>,
        number: u32,
    ) -> Result<Vec<Triangle>, Limit> {
        let height = self.at(seed.side(0)).dot(normal);
        let mut members = vec![seed];
        marks[seed] = number;
        let mut at = 0;
        while let Some(&t) = members.get(at) {
            at += 1;
            step(1)?;
            for other in t.sides().map(|h| self.pair[h].triangle()) {
                if marks[other] == number {
                    continue;
                }
                let is_flat = self
                    .places(other)
                    .iter()
                    .all(|p| (p.dot(normal) - height).abs() <= self.speck);
                if is_flat {
                    marks[other] = number;
                    members.push(other);
                }
            }
        }
        Ok(members)
    }

    /// Replaces the triangles of one flat patch, unless the new ones overlap as much as before
    ///
    /// An outline can cross itself where a face that looks up meets one that looks down. It is cut
    /// there, so each part gets filled in its own direction and they share only a point
    ///
    /// The borders between the faces of the patch stay where they were, so that no triangle covers
    /// two of them. Only where they are so tangled that a triangle would turn over, the outline goes
    /// without them
    fn refill(&mut self, patch: &Patch<'_>) -> Result<bool, Limit> {
        let Some(rim) = self.rim_of(patch) else {
            return Ok(false);
        };
        let Rim { sides, .. } = &rim;
        let point_count = self.points.len();
        let old = OldFaces::new(
            (patch.members.iter())
                .map(|&t| {
                    let at = self.places(t).map(|p| p.without_axis_of(patch.normal));
                    (self.face[t], at)
                })
                .collect(),
            self.speck,
        );
        let made = if old.only().is_some() {
            self.filled_whole(patch, &rim, &old)?
        } else {
            self.filled_between(patch, &rim, &old)?
        };
        let Some(Refill {
            pieces,
            rows,
            weave,
            named,
        }) = made
        else {
            self.points.truncate(point_count);
            return Ok(false);
        };
        self.smudged |= named.is_smudged;

        // the new triangles go behind the old ones, so their sides already have their final numbers
        let Weave {
            corners, mut joins, ..
        } = weave;
        let refill_move = sides
            .iter()
            .zip(&rows)
            .map(|(&h, range)| {
                let (a, b) = (self.at(h), self.at(h.after()));
                let corner = (self.points[pieces[range.start].vertex] - a).len();
                let notch = pieces[range.start + 1..range.end]
                    .iter()
                    .map(|p| off_segment(self.points[p.vertex], a, b))
                    .fold(0.0_f64, f64::max);
                corner.max(notch)
            })
            .fold(0.0_f64, f64::max);
        let strayed = patch
            .members
            .iter()
            .map(|&t| self.strayed[t])
            .fold(0.0, f64::max)
            + refill_move;
        for (triangle, name) in corners.into_iter().zip(named.faces) {
            self.push_triangle(triangle, name, strayed);
        }
        for &t in patch.members {
            self.gone[t] = true;
        }

        let mut outside_move: HashMap<Triangle, f64> = HashMap::new();
        let outside = self.cut_outside(sides, &rows, &pieces, &mut outside_move);
        for o in &outside {
            joins.push((Seam::Side(o.side), Seam::edge(o.piece, true)));
        }
        for (one, other) in settle_joins(&joins) {
            self.link(one, other);
        }
        self.settle_points(&outside, &pieces, &mut outside_move);
        for (t, step) in outside_move {
            self.strayed[t] += step;
        }
        // everything that borders on the new triangles needs another look
        for o in &outside {
            let h = o.side;
            self.mark(h);
            for k in [h, h.after(), h.before()] {
                self.rouse(k);
            }
        }
        // a triangle outside can have been cut right at its own corner, which leaves nothing of it
        for o in &outside {
            let h = o.side;
            for k in [h, h.after(), h.before()] {
                if !self.gone[k.triangle()] && self.corners[k] == self.corners[k.after()] {
                    self.merge(k, Slide::Speck)?;
                }
            }
        }
        Ok(true)
    }

    /// The outline of a patch. None when a side starts and ends in one point, as it then has no
    /// triangle to go on
    fn rim_of(&self, patch: &Patch<'_>) -> Option<Rim> {
        let mut sides: Vec<Side> = patch
            .members
            .iter()
            .flat_map(|t| t.sides())
            .filter(|&h| !patch.holds(self.pair[h].triangle()))
            .collect();
        sides.sort_unstable();
        let follower: Vec<usize> = sides
            .iter()
            .map(|&h| {
                // turning around the end of the side inside the patch leads to the next side of the
                // outline
                let mut k = h.after();
                while patch.holds(self.pair[k].triangle()) {
                    k = self.pair[k].after();
                }
                sides.binary_search(&k).expect("an outline goes around")
            })
            .collect();
        let is_open = follower.iter().enumerate().all(|(i, &next)| next != i);
        is_open.then_some(Rim { sides, follower })
    }

    /// Fills an outline without a look at the borders inside of it. None when the new triangles
    /// overlap as much as the old ones
    fn filled_whole(
        &mut self,
        patch: &Patch<'_>,
        rim: &Rim,
        old: &OldFaces,
    ) -> Result<Option<Refill>, Limit> {
        let normal = patch.normal;
        let Rim { sides, follower } = rim;
        let corners: Vec<PointId> = sides.iter().map(|&h| self.corners[h]).collect();
        let at: Vec<V2> = self.seen_from(&corners, normal);
        let outline = Outline::new(&at, follower, &[], self.speck)?;
        let along = self.corners_along(&corners, &outline, normal);
        let (mut pieces, rows) = rim_pieces(&along, follower);
        reconnect(outline.spots, &mut pieces);
        let parts = Rings::new(&pieces)?.by_way();
        let filling = self.filling(&pieces, &parts, normal)?;
        if filling.overlap.overlaps_like(self.area_of(patch)) {
            return Ok(None);
        }
        let named = if let Some(face) = old.only() {
            Named {
                faces: vec![face; filling.weave.corners.len()],
                is_smudged: false,
            }
        } else {
            let new = filling.weave.corners.iter();
            old.named(new.map(|t| (t.map(|p| self.points[p].without_axis_of(normal)), None)))?
        };
        Ok(Some(Refill {
            pieces,
            rows,
            weave: filling.weave,
            named,
        }))
    }

    /// Fills an outline with several face names. If a folded border must move or go away,
    /// only keep a replacement that still respects the old faces
    fn filled_between(
        &mut self,
        patch: &Patch<'_>,
        rim: &Rim,
        old: &OldFaces,
    ) -> Result<Option<Refill>, Limit> {
        let normal = patch.normal;
        let Rim { sides, follower } = rim;
        let point_count = self.points.len();
        let mut corners: Vec<PointId> = sides.iter().map(|&h| self.corners[h]).collect();
        let mut number_of: HashMap<PointId, usize> = HashMap::new();
        for (i, &p) in corners.iter().enumerate() {
            number_of.entry(p).or_insert(i);
        }
        let mut ends: Vec<[usize; 2]> = Vec::new();
        for h in self.borders_in(patch) {
            ends.push([h, h.after()].map(|k| {
                let p = self.corners[k];
                *number_of.entry(p).or_insert_with(|| {
                    // a corner beside the plane could turn a narrow triangle over
                    corners.push(self.points.push(patch.beneath(self.points[p])));
                    corners.len() - 1
                })
            }));
        }
        let at: Vec<V2> = self.seen_from(&corners, normal);
        let outline = Outline::new(&at, follower, &ends, self.speck)?;
        let along = self.corners_along(&corners, &outline, normal);
        let (along_rim, along_borders) = along.split_at(sides.len());
        let (pieces, _) = rim_pieces(along_rim, follower);
        let mut borders = Borders::inside(&pieces, along_borders, &outline, self.speck)?;
        let old_area = self.area_of(patch);
        let mut had_fold = false;
        // each time takes at least one border away, or moves one that did not move before
        while !borders.is_empty() {
            let (mut pieces, rows) = rim_pieces(&borders.without_loose_ends(along_rim), follower);
            borders.add_to(&mut pieces);
            reconnect(outline.spots, &mut pieces);
            let parts = Rings::new(&pieces)?.by_part()?;
            let filling = self.filling(&pieces, &parts, normal)?;
            let new: Vec<[V2; 3]> = (filling.weave.corners.iter())
                .map(|t| t.map(|p| self.points[p].without_axis_of(normal)))
                .collect();
            let mut faces = Vec::with_capacity(parts.len());
            for range in &filling.triangles {
                faces.push(old.of_largest(&new[range.clone()])?);
            }
            let fit = filling.overlap.border_fit(old_area);
            had_fold |= fit != BorderFit::Ready;
            if let BorderFit::Repair(points) = fit
                && borders.move_from(points, &pieces)?
            {
                continue;
            }
            if borders.move_open(&pieces, &parts)? {
                continue;
            }
            if let BorderFit::Repair(points) = fit
                && borders.drop_at(points)
            {
                continue;
            }
            if borders.drop_needless(&pieces, &parts, &faces, self.speck) {
                continue;
            }
            if fit != BorderFit::Ready {
                break;
            }
            let wanted = (filling.triangles.iter().zip(faces))
                .flat_map(|(range, face)| repeat_n(face, range.len()));
            let named = old.named(new.iter().copied().zip(wanted))?;
            if had_fold && named.is_smudged {
                return Ok(None);
            }
            return Ok(Some(Refill {
                pieces,
                rows,
                weave: filling.weave,
                named,
            }));
        }
        // dropping the last border can hide a fold by putting two faces into one triangle.
        // In that case keep the old patch and let the other seed try
        self.points.truncate(point_count);
        let whole = self.filled_whole(patch, rim, old)?;
        Ok(whole.filter(|r| !had_fold || !r.named.is_smudged))
    }

    /// Points in the plane of a patch
    fn seen_from(&self, points: &[PointId], normal: V3) -> Vec<V2> {
        (points.iter())
            .map(|&p| self.points[p].without_axis_of(normal))
            .collect()
    }

    /// The corners along each line of an outline, with those at both ends. `corners` are the points
    /// that it was made of
    fn corners_along(
        &mut self,
        corners: &[PointId],
        outline: &Outline,
        normal: V3,
    ) -> Vec<Vec<Corner>> {
        let mut vertex: Table<Spot, Option<PointId>> = Table::filled(outline.spots, None);
        for (&p, &spot) in corners.iter().zip(&outline.spot) {
            vertex[spot].get_or_insert(p);
        }
        let mut notches = outline.notches.iter().peekable();
        let mut along = Vec::with_capacity(outline.lines.len());
        for (i, ends) in outline.lines.iter().enumerate() {
            let [start, end] = ends.map(|k| outline.spot[k]);
            let [from, to] = ends.map(|k| self.points[corners[k]]);
            let mut spots = vec![start];
            while let Some(notch) = notches.next_if(|n| n.side == i) {
                vertex[notch.spot]
                    .get_or_insert_with(|| self.points.push(from + (to - from) * notch.along));
                spots.push(notch.spot);
            }
            spots.push(end);
            let corner = |spot: Spot| {
                let vertex = vertex[spot].expect("a place on a line has a point");
                Corner {
                    at: self.points[vertex].without_axis_of(normal),
                    vertex,
                    spot,
                }
            };
            along.push(spots.into_iter().map(corner).collect());
        }
        along
    }

    /// New triangles for the parts of an outline
    fn filling(&self, pieces: &[Piece], parts: &[Part], normal: V3) -> Result<Filling, Limit> {
        let mut made = Filling {
            weave: Weave {
                first: self.gone.len(),
                ..Weave::default()
            },
            triangles: Vec::with_capacity(parts.len()),
            overlap: Overlap::default(),
        };
        let mut clipper = Clipper::new();
        clipper.next_edge = pieces.len();
        // the number of each piece among those of its part
        let mut place = vec![0; pieces.len()];
        for part in parts {
            for (i, &piece) in part.pieces.iter().enumerate() {
                place[piece] = i;
            }
            clipper.clear();
            let follower: Vec<usize> = (part.pieces.iter())
                .map(|&i| place[pieces[i].next])
                .collect();
            for (&i, &next) in part.pieces.iter().zip(&follower) {
                let p = pieces[i];
                // swapping the axes looks at the plane from behind
                let at = if part.is_up { p.at } else { v2(p.at.y, p.at.x) };
                clipper.add(at, p.vertex, p.across, next);
            }
            clipper.close_loops(&follower, |_| true);
            let from = made.weave.corners.len();
            clipper.clip(&mut made.weave, SCANNED)?;
            for t in &made.weave.corners[from..] {
                made.overlap.record(
                    *t,
                    t.map(|p| self.points[p]),
                    normal,
                    part.is_up,
                    self.speck,
                );
            }
            made.triangles.push(from..made.weave.corners.len());
        }
        Ok(made)
    }

    /// Adds a new triangle, whose neighbors are still open
    fn push_triangle(&mut self, corners: [PointId; 3], name: FaceNumber, strayed: f64) -> Triangle {
        for p in corners {
            self.loosen(p);
        }
        self.corners.extend(corners);
        self.pair.extend([Side::new(0); 3]);
        self.gone.push(false);
        self.awake.push(true);
        self.changed.push(true);
        self.beside.push(true);
        self.strayed.push(strayed);
        self.face.push(name)
    }

    /// Cuts the triangles outside of an outline at its crossings too. Gives their sides along the
    /// outline, and records each cut triangle's largest boundary move in `outside_move`
    fn cut_outside(
        &mut self,
        sides: &[Side],
        rows: &[Range<usize>],
        pieces: &[Piece],
        outside_move: &mut HashMap<Triangle, f64>,
    ) -> Vec<Outside> {
        let mut moved: HashMap<Side, Side> = HashMap::new();
        let mut outside = Vec::with_capacity(pieces.len());
        for (&h, row) in sides.iter().zip(rows) {
            let mut h = resolve(&moved, self.pair[h]);
            let (base_a, base_b) = (self.at(h), self.at(h.after()));
            // seen from outside the side runs backwards
            for piece in (row.start + 1..row.end).rev() {
                outside.push(Outside { side: h, piece });
                let vertex = pieces[piece].vertex;
                let step = off_segment(self.points[vertex], base_a, base_b);
                h = self.notch(h, vertex, step, &mut moved, outside_move);
            }
            outside.push(Outside {
                side: h,
                piece: row.start,
            });
        }
        for o in &mut outside {
            o.side = resolve(&moved, o.side);
        }
        outside
    }

    /// Cuts the triangle at side `h` from a new point on that side to the opposite corner
    ///
    /// Gives back the second part of the side. `moved` collects sides that got a new number, and
    /// `notched` keeps the largest boundary move on each cut triangle
    fn notch(
        &mut self,
        h: Side,
        vertex: PointId,
        step: f64,
        moved: &mut HashMap<Side, Side>,
        notched: &mut HashMap<Triangle, f64>,
    ) -> Side {
        let h1 = h.after();
        let parent = h.triangle();
        let (b, c) = (self.corners[h1], self.corners[h.before()]);
        let fresh = self.push_triangle([vertex, b, c], self.face[parent], self.strayed[parent]);
        let most = notched.get(&parent).copied().unwrap_or(0.0).max(step);
        if most > 0.0 {
            notched.insert(parent, most);
            notched.insert(fresh, most);
        }
        let [first, second, third] = fresh.sides();
        self.set_corner(h1, vertex);
        self.link(second, self.pair[h1]);
        self.link(h1, third);
        moved.insert(h1, second);
        first
    }

    /// Sides that now meet in one point have to agree on its number, and separate fans need their
    /// own. Records each settled triangle's largest corner move in `outside_move`
    fn settle_points(
        &mut self,
        outside: &[Outside],
        pieces: &[Piece],
        outside_move: &mut HashMap<Triangle, f64>,
    ) {
        let mut done: HashSet<Side> = HashSet::new();
        let mut used: HashSet<PointId> = HashSet::new();
        for o in outside {
            let h = o.side.after();
            if done.contains(&h) {
                continue;
            }
            let mut id = pieces[o.piece].vertex;
            if !used.insert(id) {
                id = self.points.push(self.points[id]);
            }
            let to = self.points[id];
            let fan = self.fan(h);
            for &k in &fan {
                done.insert(k);
                let step = (to - self.at(k)).len();
                if step > 0.0 {
                    let entry = outside_move.entry(k.triangle()).or_insert(0.0);
                    *entry = entry.max(step);
                }
                self.set_corner(k, id);
            }
            // the point can have moved to a place beside it
            self.rouse_around(&fan);
        }
    }
}

/// The pieces of an outline from the corners along each of its sides, in order along it. Also gives
/// the pieces of each side
fn rim_pieces(along: &[Vec<Corner>], follower: &[usize]) -> (Vec<Piece>, Vec<Range<usize>>) {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut rows = Vec::with_capacity(along.len());
    for line in along {
        let first = pieces.len();
        // the last corner is the first one of the side that follows
        for c in &line[..line.len() - 1] {
            pieces.push(Piece {
                at: c.at,
                vertex: c.vertex,
                spot: c.spot,
                next: pieces.len() + 1,
                across: Seam::edge(pieces.len(), false),
                strand: Strand::Rim,
            });
        }
        rows.push(first..pieces.len());
    }
    for (row, &next) in rows.iter().zip(follower) {
        pieces[row.end - 1].next = rows[next].start;
    }
    (pieces, rows)
}

/// A side of a triangle outside of an outline, along one of its pieces
#[derive(Clone, Copy, Debug)]
struct Outside {
    side: Side,
    piece: usize,
}

/// Number of a side now
fn resolve(moved: &HashMap<Side, Side>, h: Side) -> Side {
    let mut k = h;
    while let Some(&next) = moved.get(&k) {
        k = next;
    }
    k
}

/// Distance from `p` to the 3D line segment between `a` and `b`
fn off_segment(p: V3, a: V3, b: V3) -> f64 {
    let edge = b - a;
    let len_sq = edge.dot(edge);
    let on_edge = if len_sq > 0.0 {
        a + edge * ((p - a).dot(edge) / len_sq).clamp(0.0, 1.0)
    } else {
        a
    };
    (p - on_edge).len()
}

#[cfg(test)]
mod tests {
    use super::{BorderFit, Overlap};
    use crate::ids::{Id, PointId};
    use crate::vector::{ORIGIN, v3};

    fn turned(height: f64) -> Overlap {
        let mut filling = Overlap::default();
        filling.record(
            [0, 1, 2].map(PointId::new),
            [ORIGIN, v3(10.0, 0.0, 0.0), v3(0.0, -height, 0.0)],
            v3(0.0, 0.0, 1.0),
            true,
            0.1,
        );
        filling
    }

    #[test]
    fn a_perpendicular_triangle_needs_repair_on_either_side() {
        let corners = [0, 1, 2].map(PointId::new);
        let points = corners.into();
        let triangle = [v3(0.0, 0.0, -0.1), v3(10.0, 0.0, -0.1), v3(5.0, 0.0, 0.1)];
        for is_up in [true, false] {
            let mut filling = Overlap::default();
            filling.record(corners, triangle, v3(0.0, 0.0, 1.0), is_up, 0.1);
            assert_eq!(filling.border_fit(2.0), BorderFit::Repair(&points));
        }
    }

    #[test]
    fn a_large_fold_needs_repair_even_when_the_total_area_decreases() {
        let points = [0, 1, 2].map(PointId::new).into();
        assert_eq!(turned(1.0).border_fit(20.0), BorderFit::Repair(&points));
    }

    #[test]
    fn a_thin_fold_must_reduce_the_overlap() {
        let thin = turned(0.05);
        assert_eq!(thin.border_fit(0.5), BorderFit::Stalled);
        assert_eq!(thin.border_fit(1.0), BorderFit::Ready);
    }
}
