//! Drawings on a turned face, cut along circles around the axis and along its curve

use std::collections::HashMap;

use super::cells::{
    CLEARANCE, CellCutter, CellSide, Crossed, Sheet, cuts_between, stand_up, strip_at,
};
use super::error::{DetailError, DetailErrorKind};
use super::stretch::{chord_turn, half_chord};
use crate::error::ShapeError;
use crate::ids::{Id, PointId, Table};
use crate::profile::Profile;
use crate::skin::Span;
use crate::skin::turned::{Turned, space_blend};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{MOST_POINTS, MOST_TRIANGLES, Tolerance};
use crate::trig::{cos, hypot, sin};
use crate::vector::{V2, V3, v2};

/// The two ways to cut a drawing
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CutWay {
    /// Along the curve, so the cuts lie side by side around the axis
    Upright,
    /// Along circles around the axis, on top of each other
    Level,
}

impl CutWay {
    /// The place of a point across the cuts
    fn across(self, p: V2) -> f64 {
        match self {
            Self::Upright => p.x,
            Self::Level => p.y,
        }
    }

    /// The place of a point along a cut
    fn along(self, p: V2) -> f64 {
        match self {
            Self::Upright => p.y,
            Self::Level => p.x,
        }
    }

    /// Where the side from `p` to `q` crosses the cut at a place
    fn crossing(self, p: V2, q: V2, at: f64) -> V2 {
        match self {
            Self::Upright => v2(at, p.y + (q.y - p.y) * ((at - p.x) / (q.x - p.x))),
            Self::Level => v2(p.x + (q.x - p.x) * ((at - p.y) / (q.y - p.y)), at),
        }
    }
}

/// A drawing cut into cells between circles around the axis and curves through it, so that each cell
/// bends to a flat piece
struct Net {
    points: Table<PointId, V2>,
    /// The cuts around the axis with both ends, as lengths at the place
    across: Vec<f64>,
    /// The cuts on the curve with both ends
    along: Vec<f64>,
    /// The sides around the drawing in each cell, with all rows of the first column first
    cells: Vec<Vec<CellSide>>,
    /// The sides along each edge of the drawing
    walls: Vec<Vec<CellSide>>,
}

/// The cuts that leave only what lies between them
fn inner(cuts: &[f64]) -> &[f64] {
    &cuts[1..cuts.len() - 1]
}

/// The cuts with the lowest and the highest place of all
fn net_cuts(places: &[f64], step: f64) -> Result<Vec<f64>, DetailErrorKind> {
    let all = Span::of(places.iter().copied());
    let is_coarse = all.length() / step <= MOST_POINTS as f64;
    if !is_coarse {
        return Err(DetailErrorKind::TooFine);
    }
    let mut out = vec![all.low];
    out.extend(cuts_between(places, all, step, CLEARANCE)?);
    out.push(all.high);
    Ok(out)
}

/// Cuts the sides of a drawing where they cross some lines. Two cells can share a side, which gets
/// the same points in both
struct SideCutter<'a> {
    points: &'a mut Table<PointId, V2>,
    lines: &'a [f64],
    way: CutWay,
    /// How many lines lie before each point of the drawing
    strips: Vec<usize>,
    /// The new points of each side from its lower to its higher number
    known: HashMap<CellSide, Vec<PointId>>,
}

impl SideCutter<'_> {
    fn strip(&self, p: PointId) -> usize {
        self.strips[p.row()]
    }

    /// The points where a side crosses the lines between its strips, from its start on
    fn crossings(&mut self, [a, b]: CellSide) -> Vec<PointId> {
        if self.strip(a) == self.strip(b) {
            return Vec::new();
        }
        let forward = a < b;
        let key = if forward { [a, b] } else { [b, a] };
        let (from, to) = (self.strip(key[0]), self.strip(key[1]));
        let (p, q) = (self.points[key[0]], self.points[key[1]]);
        let mut ids = self
            .known
            .entry(key)
            .or_insert_with(|| {
                let mut add = |line: usize| {
                    let hit = self.way.crossing(p, q, self.lines[line]);
                    self.points.push(hit)
                };
                if to > from {
                    (from..to).map(&mut add).collect()
                } else {
                    (to..from).rev().map(&mut add).collect()
                }
            })
            .clone();
        if !forward {
            ids.reverse();
        }
        ids
    }
}

impl Net {
    /// The drawing as a single cell
    fn new(shape: &Turned, drawing: &Profile, tolerance: Tolerance) -> Result<Self, DetailError> {
        let facets = drawing.facets(tolerance);
        let flat = drawing.region_with(&facets)?;
        let mut points = Table::new();
        let mut cell = Vec::new();
        let mut walls = Vec::new();
        for (l, facets) in flat.loops().iter().zip(&facets) {
            let ids: Vec<PointId> = l
                .iter()
                .map(|&p| points.push(shape.turn.vector(p)))
                .collect();
            let mut sides = ids
                .iter()
                .zip(ids.iter().cycle().skip(1))
                .map(|(&a, &b)| [a, b]);
            for &count in facets {
                let wall: Vec<CellSide> = sides.by_ref().take(count).collect();
                cell.extend(&wall);
                walls.push(wall);
            }
        }
        Ok(Self {
            points,
            across: Vec::new(),
            along: Vec::new(),
            cells: vec![cell],
            walls,
        })
    }

    /// Cuts every cell along the inner lines of `cuts`
    fn cut(&mut self, cuts: &[f64], way: CutWay) {
        let lines = inner(cuts);
        let strips = self
            .points
            .iter()
            .map(|&p| strip_at(lines, way.across(p)))
            .collect();
        let mut cutter = SideCutter {
            points: &mut self.points,
            lines,
            way,
            strips,
            known: HashMap::new(),
        };
        let mut cells = Vec::with_capacity(self.cells.len() * (lines.len() + 1));
        for sides in &self.cells {
            let first = cells.len();
            cells.resize(first + lines.len() + 1, Vec::new());
            let row = &mut cells[first..];
            let used = sides.iter().flatten().map(|&p| cutter.strip(p));
            let (low, high) = used.fold((lines.len(), 0), |(low, high), strip| {
                (low.min(strip), high.max(strip))
            });
            let mut crossed = vec![Crossed::default(); high.saturating_sub(low)];
            for &[a, b] in sides {
                let (start, end) = (cutter.strip(a), cutter.strip(b));
                let mut from = a;
                for (i, id) in cutter.crossings([a, b]).into_iter().enumerate() {
                    let (strip, line) = if end > start {
                        (start + i, start + i)
                    } else {
                        (start - i, start - i - 1)
                    };
                    row[strip].push([from, id]);
                    crossed[line - low].push(way.along(cutter.points[id]), id);
                    from = id;
                }
                row[end].push([from, b]);
            }
            for (c, crossed) in crossed.into_iter().enumerate() {
                for [a, b] in crossed.into_pieces() {
                    // a line upwards has the lower strip on its left, and one to the right the
                    // higher one
                    let (before, after) = match way {
                        CutWay::Upright => ([a, b], [b, a]),
                        CutWay::Level => ([b, a], [a, b]),
                    };
                    row[low + c].push(before);
                    row[low + c + 1].push(after);
                }
            }
        }
        for wall in &mut self.walls {
            let mut pieces = Vec::with_capacity(wall.len());
            for &[a, b] in wall.iter() {
                let mut from = a;
                for id in cutter.crossings([a, b]) {
                    pieces.push([from, id]);
                    from = id;
                }
                pieces.push([from, b]);
            }
            *wall = pieces;
        }
        self.cells = cells;
    }

    /// The places of the points at a height, each on the flat piece of its cell
    fn places(&self, shape: &Turned, height: f64) -> Vec<V3> {
        let corners: Vec<Vec<V3>> = self
            .across
            .iter()
            .map(|x| {
                let place = |y: &f64| shape.place(x / shape.radius, *y, height);
                self.along.iter().map(place).collect()
            })
            .collect();
        let place = |p: &V2| {
            let (i, j) = (
                strip_at(inner(&self.across), p.x),
                strip_at(inner(&self.along), p.y),
            );
            let share = |cuts: &[f64], i: usize, x: f64| (x - cuts[i]) / (cuts[i + 1] - cuts[i]);
            let (a, b) = (share(&self.across, i, p.x), share(&self.along, j, p.y));
            space_blend(
                space_blend(corners[i][j], corners[i + 1][j], a),
                space_blend(corners[i][j + 1], corners[i + 1][j + 1], a),
                b,
            )
        };
        self.points.iter().map(place).collect()
    }

    /// Cuts the cells into triangles. Each cell lies flat, and is a little wider at one end
    fn triangles(&self, shape: &Turned, height: f64) -> Result<Vec<[PointId; 3]>, ShapeError> {
        let mut cutter = CellCutter::default();
        let rows = self.along.len() - 1;
        for (c, sides) in self.cells.iter().enumerate() {
            if sides.is_empty() {
                continue;
            }
            let (i, j) = (c / rows, c % rows);
            let (left, right) = (self.across[i], self.across[i + 1]);
            let (from, to) = (self.along[j], self.along[j + 1]);
            let half = (right - left) / shape.radius / 2.0;
            let (low, high) = (shape.place(0.0, from, height), shape.place(0.0, to, height));
            let wide = shape.radius_at(from, height) * sin(half);
            let narrow = shape.radius_at(to, height) * sin(half);
            // the middle of the cell sags towards the axis
            let away = (shape.radius_at(to, height) - shape.radius_at(from, height)) * cos(half);
            let tall = hypot(away, (high - low).dot(shape.up));
            cutter.cut(sides, |id| {
                let p = self.points[id];
                let a = 2.0 * (p.x - left) / (right - left) - 1.0;
                let b = (p.y - from) / (to - from);
                v2(a * (wide + (narrow - wide) * b), tall * b)
            })?;
        }
        Ok(cutter.into_triangles())
    }
}

/// One drawing as a solid between two heights over the surface
pub(super) fn wrap(
    shape: &Turned,
    drawing: &Profile,
    heights: Span,
    tolerance: Tolerance,
) -> Result<Solid, DetailError> {
    let mut net = Net::new(shape, drawing, tolerance)?;
    shape.check_reach(net.points.as_slice())?;
    let first = net.points.as_slice()[0];
    let (mut left, mut right, mut along) = (first, first, Span::at(first.y));
    for &p in &net.points {
        if p.x < left.x {
            left = p;
        }
        if p.x > right.x {
            right = p;
        }
        along = along.with(p.y);
    }
    let reach = shape.stretch(along, heights)?;
    shape.check_ends(left, right, along, reach.radii.low)?;
    let chord = half_chord(tolerance);
    let turn = chord_turn(reach.radii.high, chord, tolerance.step);
    let places = |net: &Net, way: CutWay| {
        net.points
            .iter()
            .map(|&p| way.across(p))
            .collect::<Vec<_>>()
    };
    net.across = net_cuts(&places(&net, CutWay::Upright), turn * shape.radius)?;
    let cuts = net.across.clone();
    net.cut(&cuts, CutWay::Upright);
    let row = reach.row_step(heights.reach(), chord, tolerance.step);
    net.along = net_cuts(&places(&net, CutWay::Level), row)?;
    let cuts = net.along.clone();
    net.cut(&cuts, CutWay::Level);
    if 8 * net.points.len() > MOST_TRIANGLES {
        return Err(DetailErrorKind::TooFine.into());
    }
    let sheet = |height: f64, above: bool| -> Result<Sheet, ShapeError> {
        Ok(Sheet {
            points: net.places(shape, height),
            triangles: net.triangles(shape, height)?,
            surface: if shape.holds(along) {
                shape.surface_at(height, above)
            } else {
                Surface::Free
            },
        })
    };
    let (low, high) = (sheet(heights.low, true)?, sheet(heights.high, false)?);
    Ok(stand_up(
        low,
        high,
        &net.walls,
        |p| net.points[p].x,
        tolerance.chord,
    )?)
}
