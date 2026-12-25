//! Drawings on a cylinder or a cone, cut along its straight lines

use std::f64::consts::TAU;

use super::cells::{
    CLEARANCE, CellCutter, CellSide, Crossed, Sheet, cuts_between, stand_up, strip_at,
};
use super::error::{DetailError, DetailErrorKind, Room};
use super::{LEAST_GAP, most_turn};
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::ids::{PointId, Table};
use crate::profile::Profile;
use crate::skin::{LEAST_RADIUS, Span, Spot, Unrolled, segment_near};
use crate::solid::Solid;
use crate::sweep::extrude;
use crate::tolerance::{MOST_POINTS, MOST_TRIANGLES, Tolerance};
use crate::trig::acos;
use crate::vector::{V2, V3, v3};

/// A point of the drawing on the unrolled surface
#[derive(Clone, Copy, Debug)]
struct StripPoint {
    at: V2,
    /// A strip that it belongs to
    strip: usize,
    /// The cut that it lies on
    line: Option<usize>,
}

/// A drawing cut into strips between straight lines of the surface, so that each strip bends to a
/// flat piece
pub(super) struct Strips<'a> {
    shape: &'a Unrolled,
    points: Table<PointId, StripPoint>,
    /// The turns where the drawing is cut
    cuts: Vec<f64>,
    /// The turns where it starts and ends
    ends: Span,
    /// The sides around the drawing in each strip
    cells: Vec<Vec<CellSide>>,
    /// The sides along each edge of the drawing
    walls: Vec<Vec<CellSide>>,
}

/// How far a drawing goes around a surface at two heights
struct Around {
    turns: Span,
    sweeps: Vec<f64>,
    /// The least and the largest distance from the axis
    radii: Span,
}

impl Around {
    /// Refuses a drawing that meets itself or the axis
    fn of(shape: &Unrolled, loops: &[Vec<V2>], heights: Span) -> Result<Self, DetailError> {
        let mut turns = Span::EMPTY;
        let mut sweeps = Vec::new();
        let (mut thinnest, mut widest) = (f64::INFINITY, 0.0_f64);
        let (mut first, mut last, mut deepest) = (loops[0][0], loops[0][0], loops[0][0]);
        for l in loops {
            for (i, &p) in l.iter().enumerate() {
                let q = l[(i + 1) % l.len()];
                if shape.jumps(p, q) {
                    return Err(DetailErrorKind::OverlapsItself.at(shape.lifted(p)));
                }
                let sweep = shape.sweep(p);
                sweeps.push(sweep);
                if sweep < turns.low {
                    first = p;
                }
                if sweep > turns.high {
                    last = p;
                }
                turns = turns.with(sweep);
                // a side that passes the tip of a cone comes nearest to it between its ends
                let inner = segment_near(p, q);
                for h in heights.ends() {
                    let radius = shape.radius_at(inner, h);
                    if radius < thinnest {
                        deepest = inner;
                    }
                    thinnest = thinnest.min(radius);
                    widest = widest.max(shape.radius_at(p, h));
                }
            }
        }
        let has_room = thinnest > LEAST_RADIUS;
        if !has_room {
            return Err(DetailErrorKind::TooDeep.at(shape.lifted(deepest)));
        }
        let leaves_gap = (TAU - turns.length()) * thinnest > LEAST_GAP;
        if !leaves_gap {
            // both ends reach the far side, so either tells the place
            let end = if turns.low + turns.high > 0.0 {
                last
            } else {
                first
            };
            let e = DetailErrorKind::OverlapsItself.at(shape.lifted(end));
            // an angle on a cone is no length, as each height has its own
            return Err(match shape {
                Unrolled::Cylinder { radius, .. } => e.with_room(Room::Length {
                    found: turns.length() * radius,
                    most: most_turn(thinnest) * radius,
                }),
                Unrolled::Flat(_) | Unrolled::Cone { .. } => e,
            });
        }
        Ok(Self {
            turns,
            sweeps,
            radii: Span {
                low: thinnest,
                high: widest,
            },
        })
    }
}

impl<'a> Strips<'a> {
    pub(super) fn new(
        shape: &'a Unrolled,
        drawing: &Profile,
        heights: Span,
        tolerance: Tolerance,
    ) -> Result<Self, DetailError> {
        let facets = drawing.facets(tolerance);
        let flat = drawing.region_with(&facets)?;
        let loops: Vec<Vec<V2>> = flat
            .loops()
            .iter()
            .map(|l| l.iter().map(|&p| shape.unrolled(p)).collect())
            .collect();
        let around = Around::of(shape, &loops, heights)?;
        let by_chord = 2.0 * acos((1.0 - tolerance.chord / around.radii.high).max(-1.0));
        let step = by_chord.min(tolerance.step);
        let is_coarse = around.turns.length() / step <= MOST_POINTS as f64;
        if !is_coarse {
            return Err(DetailErrorKind::TooFine.into());
        }
        let cuts = cuts_between(
            &around.sweeps,
            around.turns,
            step,
            CLEARANCE / around.radii.low,
        )?;
        let mut strips = Self {
            shape,
            points: Table::new(),
            cells: vec![Vec::new(); cuts.len() + 1],
            cuts,
            ends: around.turns,
            walls: Vec::new(),
        };
        strips.fill(&loops, &facets);
        Ok(strips)
    }

    /// Cuts the edges of the drawing, and closes each strip along the cuts
    fn fill(&mut self, loops: &[Vec<V2>], facets: &[Vec<usize>]) {
        let mut crossed = vec![Crossed::default(); self.cuts.len()];
        for (l, facets) in loops.iter().zip(facets) {
            let ids: Vec<PointId> = l
                .iter()
                .map(|&at| {
                    self.points.push(StripPoint {
                        at,
                        strip: strip_at(&self.cuts, self.shape.sweep(at)),
                        line: None,
                    })
                })
                .collect();
            let mut sides = ids.iter().zip(ids.iter().cycle().skip(1));
            for &count in facets {
                let mut wall = Vec::new();
                for (&from, &to) in sides.by_ref().take(count) {
                    self.cut_side(from, to, &mut wall, &mut crossed);
                }
                self.walls.push(wall);
            }
        }
        for (c, crossed) in crossed.into_iter().enumerate() {
            for [a, b] in crossed.into_pieces() {
                self.cells[c].push([a, b]);
                self.cells[c + 1].push([b, a]);
            }
        }
    }

    fn cut_side(
        &mut self,
        from: PointId,
        to: PointId,
        wall: &mut Vec<CellSide>,
        crossed: &mut [Crossed],
    ) {
        let (p, q) = (self.points[from], self.points[to]);
        let mut at = from;
        let mut strip = p.strip;
        while strip != q.strip {
            let forward = q.strip > strip;
            let line = if forward { strip } else { strip - 1 };
            let hit = self.shape.crossing(p.at, q.at, self.cuts[line]);
            let id = self.points.push(StripPoint {
                at: hit,
                strip,
                line: Some(line),
            });
            crossed[line].push(self.shape.along(hit), id);
            self.cells[strip].push([at, id]);
            wall.push([at, id]);
            at = id;
            strip = if forward { strip + 1 } else { strip - 1 };
        }
        self.cells[strip].push([at, to]);
        wall.push([at, to]);
    }

    /// The turns at the two ends of a strip
    fn ends_of(&self, strip: usize) -> Span {
        Span {
            low: if strip == 0 {
                self.ends.low
            } else {
                self.cuts[strip - 1]
            },
            high: self.cuts.get(strip).copied().unwrap_or(self.ends.high),
        }
    }

    /// Where a point lies in space at a height, on the flat piece of its strip
    fn place(&self, p: StripPoint, height: f64) -> V3 {
        let at = |sweep: f64, along: f64| self.shape.place(Spot { sweep, along }, height);
        if let Some(c) = p.line {
            return at(self.cuts[c], self.shape.along(p.at));
        }
        let ends = self.ends_of(p.strip);
        let b = self.shape.between(p.at, ends);
        at(ends.low, b.along) * (1.0 - b.share) + at(ends.high, b.along) * b.share
    }

    /// The place of a point in its strip at a height, in the unrolled surface
    ///
    /// A strip of a cone gets longer from its tip on as it rises, so three points in a row may bend
    /// to the other side. The triangles of each height have to fit the points as they lie there
    fn spread(&self, p: StripPoint, height: f64) -> V2 {
        let Unrolled::Cone { sin, cos, side, .. } = *self.shape else {
            return p.at;
        };
        let along = if p.line.is_some() {
            p.at.len()
        } else {
            self.shape.between(p.at, self.ends_of(p.strip)).along
        };
        p.at * (1.0 + side * height * cos / (sin * along))
    }

    fn sheet(&self, height: f64, above: bool) -> Result<Sheet, ShapeError> {
        let mut cutter = CellCutter::default();
        for sides in &self.cells {
            cutter.cut(sides, |id| self.spread(self.points[id], height))?;
        }
        Ok(Sheet {
            points: self.points.iter().map(|&p| self.place(p, height)).collect(),
            triangles: cutter.into_triangles(),
            surface: self.shape.surface_at(height, above),
        })
    }
}

/// One drawing as a solid between two heights over the surface
pub(super) fn wrap(
    shape: &Unrolled,
    drawing: &Profile,
    heights: Span,
    tolerance: Tolerance,
) -> Result<Solid, DetailError> {
    if let Unrolled::Flat(plane) = shape {
        let up = Affine::shift(v3(0.0, 0.0, heights.low)).then(Affine::onto(*plane));
        return Ok(extrude(drawing, heights.length(), tolerance)?.moved(up)?);
    }
    let strips = Strips::new(shape, drawing, heights, tolerance)?;
    if 8 * strips.points.len() > MOST_TRIANGLES {
        return Err(DetailErrorKind::TooFine.into());
    }
    let low = strips.sheet(heights.low, true)?;
    let high = strips.sheet(heights.high, false)?;
    let across = |p: PointId| shape.sweep(strips.points[p].at);
    Ok(stand_up(low, high, &strips.walls, across, tolerance.chord)?)
}
