//! What is straight below or above a place of a part, from the faces by the cells of a grid

use super::{ON_BED, flat_length};
use crate::bounds::{Bounds, Bounds2};
use crate::budget::{Pace, ToTheEnd};
use crate::ids::{Id, PointId, Table, Triangle, id};
use crate::solid::Solid;
use crate::tree::rank_of;
use crate::vector::{V2, V3, v2};

/// Cells along the longer side of a part. Overhangs are measured in pieces no longer than a cell
pub(super) const SUPPORT_CELLS: f64 = 160.0;
/// The same for a look that only has to tell which of two ways to print is clearly better. It
/// takes a sixteenth of the pieces
pub(super) const FEWER_CELLS: f64 = 40.0;

/// A place this close to the border of a face lies on it, in mm, so that none falls between two
/// faces
pub(super) const ON_BORDER: f64 = 1e-7;

/// A piece whose box takes up more cells is cut before anybody looks what is below it
const MOST_CELLS: usize = 64;

/// The steps of a look at what is below or above a place, for the budget
pub(super) const LOOK: usize = 32;

/// A face that looks up by less than this, as a sine, is a wall that rounding has tilted, and
/// nothing stands on it
pub(super) const WALL_TILT: f64 = 1e-5;

id! {
    /// A cell of the grid, row by row
    Cell
}

/// The faces that a grid holds
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Facing {
    /// Those that look up, on which something can stand
    Up,
    /// Those that look down
    Down,
}

/// A face in the list of a cell, with the heights that it lies between and a box around all places
/// that it covers
#[derive(Clone, Copy)]
pub(super) struct Landing {
    pub(super) triangle: Triangle,
    low: f64,
    high: f64,
    pub(super) around: Bounds2,
}

/// A piece of a face, with its share of the area
#[derive(Clone, Copy)]
pub(super) struct FacePiece {
    pub(super) at: [V3; 3],
    pub(super) share: f64,
}

impl FacePiece {
    pub(super) fn middle(&self) -> V3 {
        let [a, b, c] = self.at;
        (a + b + c) * (1.0 / 3.0)
    }
}

/// A piece of a face that may have to be cut further, with the lengths of its sides seen from above
struct Splitting {
    piece: FacePiece,
    lengths: [f64; 3],
}

impl Splitting {
    fn new(at: [V3; 3]) -> Self {
        let lengths = [
            flat_length(at[0], at[1]),
            flat_length(at[1], at[2]),
            flat_length(at[2], at[0]),
        ];
        let piece = FacePiece { at, share: 1.0 };
        Self { piece, lengths }
    }

    fn longest(&self) -> f64 {
        self.lengths[0].max(self.lengths[1]).max(self.lengths[2])
    }

    /// Both halves of a cut through the middle of its longest side
    fn halves(&self) -> [Self; 2] {
        let FacePiece { at: q, share } = self.piece;
        let (mut longest, mut side) = (0.0, 0);
        for (k, &length) in self.lengths.iter().enumerate() {
            if length > longest {
                (longest, side) = (length, k);
            }
        }
        let (a, b, c) = (q[side], q[(side + 1) % 3], q[(side + 2) % 3]);
        // each half keeps one side as it is, and both share the cut
        let half = (a + b) * 0.5;
        let across = flat_length(half, c);
        let part = |at, lengths| Self {
            piece: FacePiece {
                at,
                share: share / 2.0,
            },
            lengths,
        };
        [
            part(
                [a, half, c],
                [flat_length(a, half), across, self.lengths[(side + 2) % 3]],
            ),
            part(
                [half, b, c],
                [flat_length(half, b), self.lengths[(side + 1) % 3], across],
            ),
        ]
    }
}

/// A box around all places that a face with this box covers, seen from above. `turn` is twice its
/// area from there
///
/// At a tip, [`ON_BORDER`] reaches farther than along the sides, and the more so the smaller the
/// angle is
fn covered_box(around: Bounds, turn: f64) -> Bounds2 {
    let Bounds { low, high } = around;
    // where two sides meet that both moved out: no farther than the way that one moved, times the
    // length of the other, over the area between them
    let long = high.x - low.x + high.y - low.y;
    let room = 2.0 * ON_BORDER * long * long / turn.abs() + ON_BORDER;
    Bounds2::around(v2(low.x - room, low.y - room)).with(v2(high.x + room, high.y + room))
}

/// Whether a face covers a place seen from above. `slack` says for each side how far beyond it a
/// place may be, times the length of the side
fn covers(p: [V3; 3], at: V2, slack: impl Fn(V2) -> f64) -> bool {
    let [a, b, c] = p.map(super::from_above);
    let (ab, bc, ca) = (b - a, c - b, a - c);
    let turn = ab.cross(bc);
    if turn == 0.0 {
        return false;
    }
    let way = if turn > 0.0 { 1.0 } else { -1.0 };
    way * ab.cross(at - a) >= -slack(ab)
        && way * bc.cross(at - b) >= -slack(bc)
        && way * ca.cross(at - c) >= -slack(ca)
}

/// How far beyond a side a place may be to lie on its border, times the length of the side
fn border(along: V2) -> f64 {
    // the lengths of the sides added up are never less than their length
    (along.x.abs() + along.y.abs()) * ON_BORDER
}

/// The height of a face at a place that it covers
pub(super) fn height_on(p: [V3; 3], turn: V3, at: V2) -> f64 {
    let around = Bounds::of(&p);
    // rounding takes a steep face far off
    (p[0].z - (turn.x * (at.x - p[0].x) + turn.y * (at.y - p[0].y)) / turn.z)
        .max(around.low.z)
        .min(around.high.z)
}

/// The faces that look up, or those that look down, by the cells of a grid seen from above
pub(super) struct SupportGrid<'a> {
    s: &'a Solid,
    low: V3,
    step: f64,
    wide: usize,
    deep: usize,
    /// Cell `c` has `landings[first[c]..first[c + 1]]`, from the highest top of a face to the
    /// lowest one
    first: Vec<usize>,
    landings: Vec<Landing>,
    /// No face of a cell is taller than this, so those around a height are found without a look at
    /// the others
    tallest: Table<Cell, f64>,
    /// No face reaches lower than this
    lowest: f64,
}

impl<'a> SupportGrid<'a> {
    pub(super) fn new(s: &'a Solid, facing: Facing) -> Self {
        let Ok(grid) = Self::at_pace::<ToTheEnd>(s, facing, SUPPORT_CELLS);
        grid
    }

    pub(super) fn at_pace<P: Pace>(
        s: &'a Solid,
        facing: Facing,
        cells: f64,
    ) -> Result<Self, P::End> {
        let around = s.bounds();
        let size = around.size();
        let step = size.x.max(size.y) / cells;
        let (wide, deep) = (
            (size.x / step).ceil() as usize + 1,
            (size.y / step).ceil() as usize + 1,
        );
        let mut g = Self {
            s,
            low: around.low,
            step,
            wide,
            deep,
            first: vec![0; wide * deep + 1],
            landings: Vec::new(),
            tallest: Table::filled(wide * deep, 0.0),
            lowest: f64::INFINITY,
        };
        let way = match facing {
            Facing::Up => 1.0,
            Facing::Down => -1.0,
        };
        let mut faces: Vec<(u64, Triangle)> = s
            .triangles()
            .filter(|&t| {
                let n = s.normal(t);
                way * n.z > WALL_TILT * n.len()
            })
            .map(|t| (rank_of(Bounds::of(&s.triangle(t)).high.z), t))
            .collect();
        P::step(faces.len())?;
        faces.sort_unstable();
        // a long face reaches into many cells, so what is found of it is kept once until the lists
        // have their lengths
        let mut found: Vec<(Cell, u32)> = Vec::new();
        let mut tops: Vec<Landing> = Vec::with_capacity(faces.len());
        for (i, &(_, triangle)) in (0u32..).zip(faces.iter().rev()) {
            let face = s.triangle(triangle);
            let around = Bounds::of(&face);
            let (low, high) = (around.low.z, around.high.z);
            g.lowest = g.lowest.min(low);
            tops.push(Landing {
                triangle,
                low,
                high,
                around: covered_box(around, s.normal(triangle).z),
            });
            for c in g.cells_under::<P>(face, around)? {
                found.push((c, i));
                g.first[c.row() + 1] += 1;
                g.tallest[c] = g.tallest[c].max(high - low);
            }
        }
        for c in 0..wide * deep {
            g.first[c + 1] += g.first[c];
        }
        P::step(found.len())?;
        // each goes to the next free place of its cell, which keeps the order from the highest top
        // down
        g.landings = found.iter().map(|&(_, i)| tops[i as usize]).collect();
        let mut next = g.first.clone();
        for &(c, i) in &found {
            g.landings[next[c.row()]] = tops[i as usize];
            next[c.row()] += 1;
        }
        Ok(g)
    }

    /// The faces in the list of a cell, from the highest top to the lowest one
    pub(super) fn landings_in(&self, cell: Cell) -> &[Landing] {
        &self.landings[self.first[cell.row()]..self.first[cell.row() + 1]]
    }

    /// The cells between two others, with both in the corners of the block
    fn block(&self, first: Cell, last: Cell) -> impl Iterator<Item = Cell> + use<> {
        let wide = self.wide;
        let (left, right) = (first.row() % wide, last.row() % wide);
        (first.row() / wide..=last.row() / wide)
            .flat_map(move |iy| (left..=right).map(move |ix| Cell::new(iy * wide + ix)))
    }

    /// The cells that a face with this box reaches into
    fn cells_under<P: Pace>(&self, p: [V3; 3], around: Bounds) -> Result<Vec<Cell>, P::End> {
        // a little more than half a cell, as rounding must not lose a cell at the border
        let reach = 0.5001 * self.step;
        let first = self.cell_at(super::from_above(around.low));
        let last = self.cell_at(super::from_above(around.high));
        if first == last {
            P::step(1)?;
            return Ok(vec![first]);
        }
        let mut out = Vec::new();
        for c in self.block(first, last) {
            P::step(1)?;
            let slack = |along: V2| (along.x.abs() + along.y.abs()) * reach;
            if covers(p, self.middle_of(c), slack) {
                out.push(c);
            }
        }
        Ok(out)
    }

    /// The cells that the way between two places runs through
    pub(super) fn cells_along(&self, a: V3, b: V3) -> impl Iterator<Item = Cell> + '_ {
        let first = self.cell_at(v2(a.x.min(b.x), a.y.min(b.y)));
        let last = self.cell_at(v2(a.x.max(b.x), a.y.max(b.y)));
        let along = v2(b.x - a.x, b.y - a.y);
        let reach = (along.x.abs() + along.y.abs()) * 0.5001 * self.step;
        self.block(first, last)
            .filter(move |&c| along.cross(self.middle_of(c) - v2(a.x, a.y)).abs() <= reach)
    }

    fn cell_at(&self, p: V2) -> Cell {
        let column = (((p.x - self.low.x) / self.step).max(0.0) as usize).min(self.wide - 1);
        let row = (((p.y - self.low.y) / self.step).max(0.0) as usize).min(self.deep - 1);
        Cell::new(row * self.wide + column)
    }

    fn middle_of(&self, cell: Cell) -> V2 {
        let (column, row) = (cell.row() % self.wide, cell.row() / self.wide);
        v2(
            self.low.x + (column as f64 + 0.5) * self.step,
            self.low.y + (row as f64 + 0.5) * self.step,
        )
    }

    /// A face in pieces that are no longer than a cell
    pub(super) fn pieces(&self, p: [V3; 3]) -> Vec<FacePiece> {
        let whole = Splitting::new(p);
        if whole.longest() <= self.step {
            return vec![whole.piece];
        }
        let mut out = Vec::new();
        let mut open = vec![whole];
        while let Some(next) = open.pop() {
            if next.longest() <= self.step {
                out.push(next.piece);
            } else {
                open.extend(next.halves());
            }
        }
        out
    }

    /// The share of a face with the part itself below it, and not the bed. Looks at pieces that are
    /// no longer than a cell
    pub(super) fn share_above_itself(&self, p: [V3; 3]) -> f64 {
        self.pieces(p)
            .iter()
            .filter(|piece| {
                let middle = piece.middle();
                middle.z - self.room_at(middle) > ON_BED
            })
            .fold(0.0, |sum, piece| sum + piece.share)
    }

    /// Volume of the room straight below some faces, down to the part or to the bed, in mm³. A
    /// result above `most` only says that it is more, as nothing is added up from there on
    pub(super) fn room_below<P: Pace>(&self, faces: &[Triangle], most: f64) -> Result<f64, P::End> {
        let mut sum = 0.0;
        for &t in faces {
            // the middle of a piece has the mean height of the piece, so a slope over level ground
            // is exact too
            let mut gap = 0.0;
            let mut open = vec![Splitting::new(self.s.triangle(t))];
            while let Some(next) = open.pop() {
                let FacePiece { at, share } = next.piece;
                let room = if next.longest() <= self.step {
                    P::step(LOOK)?;
                    Some(self.room_at(next.piece.middle()))
                } else {
                    self.even_room_below::<P>(at)?
                };
                match room {
                    Some(room) => gap += share * room,
                    None => open.extend(next.halves()),
                }
            }
            sum += gap * self.s.normal(t).z.abs() / 2.0;
            if sum > most {
                break;
            }
        }
        Ok(sum)
    }

    /// The mean height of the room below a piece with the bed alone below it, or a single face
    /// below all of it. `None` where more than that may be there, so that smaller pieces have to
    /// tell
    fn even_room_below<P: Pace>(&self, p: [V3; 3]) -> Result<Option<f64>, P::End> {
        let around = Bounds::of(&p);
        let middle = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
        if self.lowest > around.high.z + ON_BED {
            return Ok(Some(middle.z));
        }
        let (low, high) = (
            super::from_above(around.low),
            super::from_above(around.high),
        );
        let near = Bounds2::around(low).with(high);
        let (first, last) = (self.cell_at(low), self.cell_at(high));
        let across = last.row() % self.wide - first.row() % self.wide + 1;
        let up = last.row() / self.wide - first.row() / self.wide + 1;
        // a long and narrow piece covers few cells of the box around it, and its halves fewer
        if across * up > MOST_CELLS {
            P::step(1)?;
            return Ok(None);
        }
        // smaller pieces cost less than a longer look
        let mut looks = 2 * across * up;
        let mut only: Option<Triangle> = None;
        for c in self.block(first, last) {
            let all = self.landings_in(c);
            let top = around.high.z + 2.0 * ON_BED + self.tallest[c];
            for l in &all[all.partition_point(|l| l.high > top)..] {
                P::step(1)?;
                if looks == 0 {
                    return Ok(None);
                }
                looks -= 1;
                let is_apart = l.low > around.high.z + ON_BED || !l.around.meets(near);
                if is_apart || only == Some(l.triangle) {
                    continue;
                }
                if only.is_some() {
                    return Ok(None);
                }
                only = Some(l.triangle);
            }
            P::step(1)?;
        }
        let Some(floor) = only else {
            return Ok(Some(middle.z));
        };
        let (face, turn) = (self.s.triangle(floor), self.s.normal(floor));
        let is_floor = p.iter().all(|&corner| {
            let at = super::from_above(corner);
            covers(face, at, border) && height_on(face, turn, at) <= corner.z
        });
        let room = || middle.z - height_on(face, turn, super::from_above(middle));
        Ok(is_floor.then(room))
    }

    /// The height of the next face above a place at height `z`, and infinity without one
    pub(super) fn next_above(&self, at: V2, z: f64) -> f64 {
        let mut lowest = f64::INFINITY;
        let cell = self.cell_at(at);
        let all = self.landings_in(cell);
        let higher = all.partition_point(|l| l.high > z);
        for l in all[..higher].iter().rev() {
            // neither this face nor those above it reach down to the lowest one
            if l.high - self.tallest[cell] > lowest + ON_BED {
                break;
            }
            // most faces cannot be the next one at any place, which is cheaper to see than whether
            // they cover this one
            if l.low >= lowest || !l.around.holds(at) {
                continue;
            }
            let face = self.s.triangle(l.triangle);
            if !covers(face, at, border) {
                continue;
            }
            let high = height_on(face, self.s.normal(l.triangle), at);
            if high > z {
                lowest = lowest.min(high);
            }
        }
        lowest
    }

    /// The room straight below a place, down to the part or to the bed
    pub(super) fn room_at(&self, p: V3) -> f64 {
        self.room_beside(p, &[])
    }

    /// The room straight below a place on edges between the points `own`. A face that rises from
    /// them does not hold them
    pub(super) fn room_beside(&self, p: V3, own: &[PointId]) -> f64 {
        let (at, z) = (super::from_above(p), p.z);
        let mut highest: f64 = 0.0;
        let cell = self.cell_at(at);
        let all = self.landings_in(cell);
        // all faces before the first one begin above the place. Rounding in the height of a face is
        // far below the slack
        let top = z + 2.0 * ON_BED + self.tallest[cell];
        for l in &all[all.partition_point(|l| l.high > top)..] {
            // neither this face nor those after it reach above the floor
            if l.high <= highest {
                break;
            }
            if l.low > z + ON_BED || !l.around.holds(at) {
                continue;
            }
            let face = self.s.triangle(l.triangle);
            if !covers(face, at, border) {
                continue;
            }
            let floor = height_on(face, self.s.normal(l.triangle), at);
            let grows = (floor - z).abs() <= ON_BED
                && l.triangle
                    .sides()
                    .iter()
                    .any(|&h| own.contains(&self.s.corners()[h]));
            if floor <= z + ON_BED && !grows {
                highest = highest.max(floor);
            }
        }
        z - highest.min(z)
    }

    /// Whether a place is inside, from this grid of the faces that look up and one of those that
    /// look down
    pub(super) fn is_inside(&self, down: &Self, at: V2, z: f64) -> bool {
        self.next_above(at, z) < down.next_above(at, z)
    }
}

#[cfg(test)]
mod tests;
