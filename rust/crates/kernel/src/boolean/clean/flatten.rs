//! Fills flat faces again whose triangles lie on top of each other

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::merge::Slide;
use super::outline::{Outline, Piece, Spot, facing_up, uncross};
use super::{Looks, Workshop};
use crate::boolean::cutout::ROUNDING;
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::clip::{Clipper, SCANNED, Seam, Weave, settle_joins};
use crate::faces::FaceNumber;
use crate::facet::part_above;
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::region::{line_box, segment_gap};
use crate::tolerance::SPECK;
use crate::tree::BoxTree;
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
struct Patch<'a> {
    members: &'a [Triangle],
    /// The number of the last patch that each triangle was in
    marks: &'a Table<Triangle, u32>,
    number: u32,
    normal: V3,
}

impl Patch<'_> {
    fn holds(&self, t: Triangle) -> bool {
        self.marks[t] == self.number
    }
}

/// The new triangles of a patch
struct Filling {
    /// Their sides count from the first free number on
    weave: Weave,
    /// Whether some of them look the wrong way
    has_turned: bool,
    /// Twice the area
    area: f64,
}

impl Workshop<'_> {
    /// Fills flat faces again whose triangles lie on top of each other
    ///
    /// When two faces agree only up to rounding, the line where they cut each other has no true
    /// place. It wanders over the common plane, and the pieces between can overlap. The outline of
    /// the whole flat face is still right, so this keeps the outline and drops what is inside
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
            marks.extend(std::iter::repeat_n(0, self.gone.len() - marks.len()));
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
    fn refill(&mut self, patch: &Patch<'_>) -> Result<bool, Limit> {
        let normal = patch.normal;
        let old_area = patch
            .members
            .iter()
            .fold(0.0, |sum, &t| sum + self.area_vector(t).len());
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
        // a side that starts and ends in one point has no triangle to go on
        if follower.iter().enumerate().any(|(i, &next)| next == i) {
            return Ok(false);
        }
        let at: Vec<V2> = sides
            .iter()
            .map(|&h| self.at(h).without_axis_of(normal))
            .collect();
        let outline = Outline::new(&at, &follower, self.speck)?;
        let point_count = self.points.len();
        let (mut pieces, rows) = self.outline_pieces(&sides, &follower, &outline, normal);

        reconnect(&outline, &rows, &mut pieces);
        let filling = self.filling(&pieces, normal)?;
        if filling.has_turned && filling.area >= old_area * (1.0 - 1e-9) {
            self.points.truncate(point_count);
            return Ok(false);
        }

        // the new triangles go behind the old ones, so their sides already have their final numbers
        let Weave {
            corners, mut joins, ..
        } = filling.weave;
        let names = self.numbers_of(patch, &corners)?;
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
        for (triangle, name) in corners.into_iter().zip(names) {
            self.push_triangle(triangle, name, strayed);
        }
        for &t in patch.members {
            self.gone[t] = true;
        }

        let mut outside_move: HashMap<Triangle, f64> = HashMap::new();
        let outside = self.cut_outside(&sides, &rows, &pieces, &mut outside_move);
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

    /// Cuts the sides of an outline into pieces, in order along the outline. Also gives the
    /// pieces of each side
    fn outline_pieces(
        &mut self,
        sides: &[Side],
        follower: &[usize],
        outline: &Outline,
        normal: V3,
    ) -> (Vec<Piece>, Vec<Range<usize>>) {
        let mut vertex: Table<Spot, Option<PointId>> = Table::filled(outline.spots, None);
        for (&h, &spot) in sides.iter().zip(&outline.spot) {
            vertex[spot].get_or_insert(self.corners[h]);
        }
        let mut pieces: Vec<Piece> = Vec::new();
        let mut rows = Vec::with_capacity(sides.len());
        let mut notches = outline.notches.iter().peekable();
        for (i, &h) in sides.iter().enumerate() {
            let start = vertex[outline.spot[i]].expect("the place of a corner has a point");
            let mut points = vec![start];
            while let Some(notch) = notches.next_if(|n| n.side == i) {
                let id = *vertex[notch.spot].get_or_insert_with(|| {
                    self.points.push(self.at(h) + self.edge(h) * notch.along)
                });
                points.push(id);
            }
            let first = pieces.len();
            for id in points {
                pieces.push(Piece {
                    at: self.points[id].without_axis_of(normal),
                    vertex: id,
                    next: pieces.len() + 1,
                });
            }
            rows.push(first..pieces.len());
        }
        for (row, &next) in rows.iter().zip(follower) {
            pieces[row.end - 1].next = rows[next].start;
        }
        (pieces, rows)
    }

    /// New triangles for the parts of an outline that look up and those that look down
    fn filling(&self, pieces: &[Piece], normal: V3) -> Result<Filling, Limit> {
        let up = facing_up(pieces)?;
        let follower: Vec<usize> = pieces.iter().map(|p| p.next).collect();
        let mut made = Filling {
            weave: Weave {
                first: self.gone.len(),
                ..Weave::default()
            },
            has_turned: false,
            area: 0.0,
        };
        let mut edges = pieces.len();
        for is_up in [true, false] {
            let mut clipper = Clipper::new();
            clipper.next_edge = edges;
            for (i, p) in pieces.iter().enumerate() {
                // swapping the axes looks at the plane from behind
                let at = if is_up { p.at } else { v2(p.at.y, p.at.x) };
                clipper.add(at, p.vertex, Seam::edge(i, false), p.next);
            }
            clipper.close_loops(&follower, |i| up[i] == is_up);
            let from = made.weave.corners.len();
            clipper.clip(&mut made.weave, SCANNED)?;
            edges = clipper.next_edge;
            for t in &made.weave.corners[from..] {
                let [a, b, c] = t.map(|p| self.points[p]);
                let n = (b - a).cross(c - a);
                made.area += n.len();
                made.has_turned |=
                    (n.dot(normal) > 0.0) != is_up && n.len() > self.speck * self.speck;
            }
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

    /// Face numbers for new triangles that cover the same patch as its members
    ///
    /// Where the patch had several numbers, each triangle takes the one that covered its middle.
    /// Notes when that one did not cover all of it
    fn numbers_of(
        &mut self,
        patch: &Patch<'_>,
        triangles: &[[PointId; 3]],
    ) -> Result<Vec<FaceNumber>, Limit> {
        let members = patch.members;
        let area = |t: Triangle| self.area_vector(t).len();
        let largest = members.iter().fold(members[0], |largest, &t| {
            if area(t) > area(largest) { t } else { largest }
        });
        if members.iter().all(|&t| self.face[t] == self.face[largest]) {
            return Ok(vec![self.face[largest]; triangles.len()]);
        }
        let flat = |places: [V3; 3]| places.map(|p| p.without_axis_of(patch.normal));
        let old = OldFaces::new(
            members
                .iter()
                .map(|&t| (self.face[t], flat(self.places(t))))
                .collect(),
        );
        let new = triangles.iter().map(|t| flat(t.map(|p| self.points[p])));
        let mut out = Vec::with_capacity(triangles.len());
        let mut is_smudged = self.smudged;
        for at in new {
            let best = old.face_at(at)?;
            out.push(best);
            is_smudged = is_smudged || old.leaves_bare(at, best)?;
        }
        self.smudged = is_smudged;
        Ok(out)
    }
}

/// Connects the pieces that meet at the places where an outline touches or crosses itself
fn reconnect(outline: &Outline, rows: &[Range<usize>], pieces: &mut [Piece]) {
    let mut visits: Table<Spot, Vec<usize>> = Table::filled(outline.spots, Vec::new());
    let mut notches = outline.notches.iter().peekable();
    for (i, row) in rows.iter().enumerate() {
        let mut piece = row.start;
        visits[outline.spot[i]].push(piece);
        while let Some(notch) = notches.next_if(|n| n.side == i) {
            piece += 1;
            visits[notch.spot].push(piece);
        }
    }
    let before = pieces.to_vec();
    let mut leader = vec![0; before.len()];
    for (i, p) in before.iter().enumerate() {
        leader[p.next] = i;
    }
    for v in visits.iter().filter(|v| v.len() > 1) {
        uncross(&before, &leader, v, pieces);
    }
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

/// The steps that it takes to find out what two triangles share
const SHARED: usize = 16;

/// The triangles that covered a flat patch, with their faces
struct OldFaces {
    faces: Vec<(FaceNumber, [V2; 3])>,
    boxes: BoxTree,
}

/// How a face covers a spot: once forward for every time back, when its pieces are folded
struct Layer {
    face: FaceNumber,
    times: i32,
    /// Twice the area of its largest triangle there
    largest: f64,
}

impl OldFaces {
    fn new(faces: Vec<(FaceNumber, [V2; 3])>) -> Self {
        let boxes = BoxTree::new(
            faces
                .iter()
                .map(|(_, at)| around(*at).grown(SPECK))
                .collect(),
        );
        Self { faces, boxes }
    }

    fn near(&self, room: Bounds) -> Result<impl Iterator<Item = (FaceNumber, [V2; 3])>, Limit> {
        let mut found = Vec::new();
        self.boxes.neighbors(room, &mut Vec::new(), &mut found);
        step(1 + SHARED * found.len())?;
        Ok(found.into_iter().map(|i| self.faces[i as usize]))
    }

    /// The face that covered the middle of a triangle
    fn face_at(&self, at: [V2; 3]) -> Result<FaceNumber, Limit> {
        let middle = (at[0] + at[1] + at[2]) * (1.0 / 3.0);
        let turns_left = triangle_turn(at) > 0.0;
        let mut layers: Vec<Layer> = Vec::new();
        for (face, flat) in self.near(line_box(middle, middle))? {
            if triangle_gap(middle, flat) > 0.0 {
                continue;
            }
            let turn = triangle_turn(flat);
            let step = if (turn > 0.0) == turns_left { 1 } else { -1 };
            match layers.iter_mut().find(|l| l.face == face) {
                Some(l) => {
                    l.times += step;
                    l.largest = l.largest.max(turn.abs());
                }
                None => layers.push(Layer {
                    face,
                    times: step,
                    largest: turn.abs(),
                }),
            }
        }
        // a middle that nothing covers lies on a border, and the closest face will do
        let Some(first) = layers.first() else {
            step(self.faces.len())?;
            return Ok(self.nearest(middle));
        };
        // slivers of a neighbor can lie in the plane too, so of two faces the one with the larger
        // triangle counts
        let (best, _) =
            layers
                .iter()
                .filter(|l| l.times > 0)
                .fold((first.face, 0.0), |(best, most), l| {
                    if l.largest > most {
                        (l.face, l.largest)
                    } else {
                        (best, most)
                    }
                });
        Ok(best)
    }

    /// The first of the faces closest to a point
    fn nearest(&self, p: V2) -> FaceNumber {
        let (_, face) = self.faces.iter().fold(
            (f64::INFINITY, self.faces[0].0),
            |(least, nearest), &(face, flat)| {
                let gap = triangle_gap(p, flat);
                if gap < least {
                    (gap, face)
                } else {
                    (least, nearest)
                }
            },
        );
        face
    }

    /// Whether `face` did not cover all of a triangle
    fn leaves_bare(&self, at: [V2; 3], face: FaceNumber) -> Result<bool, Limit> {
        let turns_left = triangle_turn(at) > 0.0;
        let own = self.near(around(at))?.filter(|&(f, _)| f == face);
        let covered = own.fold(0.0, |sum, (_, flat)| {
            let shared = shared_area(at, flat);
            sum + if (triangle_turn(flat) > 0.0) == turns_left {
                shared
            } else {
                -shared
            }
        });
        // a border can wander by a speck, and each member adds its rounding
        let long = (at[1] - at[0])
            .len()
            .max((at[2] - at[1]).len())
            .max((at[0] - at[2]).len());
        Ok(triangle_turn(at).abs() / 2.0 - covered > 8.0 * SPECK * long)
    }
}

fn around(at: [V2; 3]) -> Bounds {
    line_box(at[0], at[1]).join(line_box(at[1], at[2]))
}

/// The area that two triangles of a plane share, whichever way they turn
fn shared_area(a: [V2; 3], b: [V2; 3]) -> f64 {
    let turn = if triangle_turn(b) < 0.0 { -1.0 } else { 1.0 };
    let whole = a.map(|p| p.at_height(0.0)).to_vec();
    let shared = (0..3).fold(whole, |p, k| {
        let side = b[(k + 1) % 3] - b[k];
        part_above(&p, |x| turn * side.cross(v2(x.x, x.y) - b[k]))
    });
    let doubled = shared.windows(2).skip(1).fold(0.0, |sum, w| {
        sum + (w[0] - shared[0]).cross(w[1] - shared[0]).z
    });
    doubled.abs() / 2.0
}

/// Twice the area, negative when the corners run clockwise
fn triangle_turn(at: [V2; 3]) -> f64 {
    (at[1] - at[0]).cross(at[2] - at[0])
}

/// Distance from a point of the plane to a triangle that turns either way. Zero inside
fn triangle_gap(p: V2, at: [V2; 3]) -> f64 {
    let turns = [0, 1, 2].map(|k| triangle_turn([at[k], at[(k + 1) % 3], p]));
    if turns.iter().all(|&t| t >= 0.0) || turns.iter().all(|&t| t <= 0.0) {
        return 0.0;
    }
    segment_gap(p, at[0], at[1])
        .min(segment_gap(p, at[1], at[2]))
        .min(segment_gap(p, at[2], at[0]))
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
