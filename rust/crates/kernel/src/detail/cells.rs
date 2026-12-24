//! Drawings cut into cells that each bend to a flat piece, and the solid between two heights over
//! them

use std::collections::HashMap;

use crate::clip::{Clipper, SCANNED, Seam, Weave};
use crate::curve::by_place;
use crate::error::ShapeError;
use crate::error::ShapeErrorKind::{Open, TooFine};
use crate::ids::{Id, PointId, Table};
use crate::skin::Span;
use crate::skin::turned::space_blend;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::Soup;
use crate::tolerance::MOST_TRIANGLES;
use crate::vector::{V2, V3};

use super::error::DetailErrorKind;

/// Cuts between the points of a drawing keep this distance from each of them, in mm
pub(super) const CLEARANCE: f64 = 0.0002;

/// A side of a cell from one point to the next, with the drawing on its left
pub(super) type CellSide = [PointId; 2];

/// Places within a span where a drawing is cut, away from all its points and at most a step apart
///
/// The points are at `places`
pub(super) fn cuts_between(
    places: &[f64],
    all: Span,
    step: f64,
    clearance: f64,
) -> Result<Vec<f64>, DetailErrorKind> {
    let mut sorted = places.to_vec();
    sorted.sort_by(by_place);
    // cuts move by up to a fifth of a strip to each side
    let count = (1.4 * all.length() / step).ceil() as usize;
    let width = all.length() / count as f64;
    let mut cuts = Vec::with_capacity(count);
    let mut i = 0;
    for k in 1..count {
        let wanted = all.low + width * k as f64;
        let (from, to) = (wanted - 0.2 * width, wanted + 0.2 * width);
        while i < sorted.len() && sorted[i] <= from {
            i += 1;
        }
        let (mut best, mut room, mut last) = (wanted, 0.0, from);
        let stops = sorted[i..].iter().copied().chain([f64::INFINITY]);
        for next in stops.map(|stop| stop.min(to)) {
            if next - last > room {
                room = next - last;
                best = wanted.clamp(last + 0.25 * room, next - 0.25 * room);
            }
            if next >= to {
                break;
            }
            last = next;
        }
        if room < 4.0 * clearance {
            return Err(DetailErrorKind::TooFine);
        }
        cuts.push(best);
    }
    Ok(cuts)
}

/// How many cuts lie before a place
pub(super) fn strip_at(cuts: &[f64], place: f64) -> usize {
    cuts.partition_point(|&cut| cut < place)
}

/// Where the edges of a drawing cross a cut, in the order in which the cut meets them
#[derive(Clone, Debug, Default)]
pub(super) struct Crossed(Vec<(f64, PointId)>);

impl Crossed {
    pub(super) fn push(&mut self, along: f64, id: PointId) {
        self.0.push((along, id));
    }

    /// The pieces of the cut inside of the drawing, as it starts and ends in turn along a line
    pub(super) fn into_pieces(mut self) -> impl Iterator<Item = CellSide> {
        self.0
            .sort_by(|a, b| by_place(&a.0, &b.0).then(a.1.cmp(&b.1)));
        (0..self.0.len() / 2).map(move |m| [self.0[2 * m].1, self.0[2 * m + 1].1])
    }
}

/// Cuts cells into triangles, one after the other
#[derive(Default)]
pub(super) struct CellCutter {
    clipper: Clipper,
    weave: Weave,
}

impl CellCutter {
    /// Cuts the cell inside of some sides, whose points lie at `at` in the plane of the cell
    pub(super) fn cut(
        &mut self,
        sides: &[CellSide],
        at: impl Fn(PointId) -> V2,
    ) -> Result<(), ShapeError> {
        let mut leaving: HashMap<PointId, usize> = HashMap::with_capacity(sides.len());
        for (i, side) in sides.iter().enumerate() {
            leaving.insert(side[0], i);
        }
        let clipper = &mut self.clipper;
        clipper.clear();
        let mut used = vec![false; sides.len()];
        for first in 0..sides.len() {
            if used[first] {
                continue;
            }
            let head = clipper.len();
            let mut i = first;
            loop {
                used[i] = true;
                let id = clipper.len();
                let next = *leaving.get(&sides[i][1]).ok_or(Open)?;
                let corner = sides[i][0];
                let after = if next == first { head } else { id + 1 };
                clipper.add(at(corner), corner, Seam::edge(id, false), after);
                if next == first {
                    break;
                }
                if used[next] {
                    return Err(Open.into());
                }
                i = next;
            }
            clipper.close_loop(head);
        }
        clipper.next_edge = clipper.len();
        clipper.clip(&mut self.weave, SCANNED)?;
        Ok(())
    }

    pub(super) fn into_triangles(self) -> Vec<[PointId; 3]> {
        self.weave.corners
    }
}

/// One side of a bent drawing: its points at a height, and the triangles between them as seen from
/// outside
pub(super) struct Sheet {
    pub(super) points: Vec<V3>,
    pub(super) triangles: Vec<[PointId; 3]>,
    pub(super) surface: Surface,
}

/// How many rows the sides of a solid between two heights need to stay within `chord`
///
/// A side that crosses a round wall at a slant is twisted like a propeller, and two triangles miss
/// it by more the deeper it goes. All sides get the same rows, so the two sides of a narrow notch
/// bend the same way and do not run into each other
fn rows_for(low: &[V3], high: &[V3], walls: &[Vec<CellSide>], chord: f64) -> usize {
    let most = walls.iter().flatten().fold(0.0_f64, |most, &[a, b]| {
        let [a, b] = [a.row(), b.row()];
        most.max(twist([low[a], low[b], high[b], high[a]]))
    });
    ((most / chord).ceil() as usize).max(1)
}

/// How far two triangles miss the twisted side between the corners `a b c d`, at its middle
fn twist([a, b, c, d]: [V3; 4]) -> f64 {
    let normal = (c - a).cross(d - b);
    let bend = (c - d) - (b - a);
    if normal.len() > 0.0 {
        bend.dot(normal.unit()).abs() / 4.0
    } else {
        0.0
    }
}

/// The solid between a drawing at two heights
///
/// `walls` has the sides along each edge of the drawing, and `across` where each point lies around
/// the part. The sides stay within `chord` of the surface that goes straight up from the drawing
pub(super) fn stand_up(
    low: Sheet,
    high: Sheet,
    walls: &[Vec<CellSide>],
    across: impl Fn(PointId) -> f64,
    chord: f64,
) -> Result<Solid, ShapeError> {
    let count = low.points.len();
    let rows = rows_for(&low.points, &high.points, walls, chord);
    // each point of an edge starts one side. Points inside of the drawing start none
    let edge: Vec<PointId> = walls.iter().flatten().map(|side| side[0]).collect();
    if 2 * rows * edge.len() > MOST_TRIANGLES {
        return Err(TooFine.into());
    }
    let mut on_edge = vec![0; count];
    for (i, p) in edge.iter().enumerate() {
        on_edge[p.row()] = i;
    }
    // the points below and above come first, and then those of the rows between them. These lie on
    // the straight way from the low point to the high one, so nothing else moves
    let mut points = [low.points, high.points].concat();
    for row in 1..rows {
        let share = row as f64 / rows as f64;
        for p in &edge {
            points.push(space_blend(points[p.row()], points[count + p.row()], share));
        }
    }
    let above = |p: PointId| PointId::new(count + p.row());
    let at = |p: PointId, row: usize| match row {
        0 => p,
        r if r == rows => above(p),
        r => PointId::new(2 * count + (r - 1) * edge.len() + on_edge[p.row()]),
    };
    let mut soup = Soup::default();
    soup.points = Table::from(points);
    soup.begin(low.surface);
    for [a, b, c] in low.triangles {
        soup.triangle([c, b, a]);
    }
    soup.begin(high.surface);
    for t in high.triangles {
        soup.triangle(t.map(above));
    }
    for wall in walls {
        soup.begin(Surface::Free);
        for &[a, b] in wall {
            // walls that leave a sharp notch side by side bend the same way when their diagonals
            // agree
            let is_forward = across(a) < across(b);
            for row in 0..rows {
                let [c, d] = [b, a].map(|p| at(p, row + 1));
                let [a, b] = [a, b].map(|p| at(p, row));
                if is_forward {
                    soup.triangle([a, b, c]);
                    soup.triangle([a, c, d]);
                } else {
                    soup.triangle([a, b, d]);
                    soup.triangle([b, c, d]);
                }
            }
        }
    }
    soup.into_solid()
}
