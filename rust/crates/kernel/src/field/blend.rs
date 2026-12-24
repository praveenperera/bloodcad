//! Solids joined with a smooth blend
//!
//! A ball rolls along the seam, and the places that it cannot reach fill up. Only that filling
//! comes from a grid. Away from the seam it lies a little below the surface of the solids, so an
//! exact Boolean joins it to them without touching their other faces

mod contour;
mod lid;
pub(super) mod nearest;
mod seam;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::f64::consts::PI;

use crate::bounds::Bounds;
use crate::chosen::ChosenFaces;
use crate::field::error::{
    CellLimit, FieldError,
    FieldErrorKind::{Apart, BadSampling, BadSize, Nothing, TooManySamples},
};
use crate::field::grid::{Grid, MOST_SAMPLES, Sampling};
use crate::field::{CELLS_OFF, is_size};
use crate::gap::triangle_gap2;
use crate::ids::{Id, Table, Triangle};
use crate::solid::{Shell, Shells, Solid};
use crate::tolerance::HAIR;
use crate::trig::pow;
use crate::vector::{ORIGIN, V3};
use crate::winding::Surrounding;
use lid::{Lid, LidHold, LidPlane, SAME_LID, free_lids, shared_lids};
use nearest::BallPlace;
use seam::{Look, MOST_AROUND_SEAM, SeamGrid, SeamReach, SeamRun, SeamSide, SeamSurfaces};

/// How far below the surface the filling lies away from the blend, in cells. It has to be more
/// than the grid is off by
const DEPTH: f64 = 0.05;

/// How far the filling goes on beyond the blend and into the solids, in cells
const ROOT: f64 = 3.0;

/// How much farther out the distances are sampled than the filling can reach, in cells. A slope is
/// read a cell away from a place, and a lid from a little above it
const SEAM_MARGIN: f64 = 3.0;

/// Surfaces at a smaller angle count as this one, so that a step of the search stays finite. The
/// cosine of about one degree
const LEAST_WEDGE: f64 = 0.9998;

/// How far above a shared face the grid is read, in cells
const LID_PROBE: f64 = 2.0;

/// How far off the nearest spots may be there, in cells
const LID_MISS: f64 = 0.25;

/// Beyond two radii, the place above a shared face from which it is seen is less than this many
/// cells farther from it
const LID_REACH: f64 = 10.0;

/// A seam that is flatter than this below a shared face counts as upright
const LEAST_SLOPE: f64 = 0.3;

/// Steps of the search for the center of the ball
const STEPS: usize = 8;

/// How far a ball may be from touching, in cells
const MISS: f64 = 0.02;

/// A place that is this many cells inside of a ball has no neighbor outside of it, so its level
/// does not have to be exact
const SURE_REACH: f64 = 2.0;

/// Least number of cells for the radius. Fewer do not show the shape of the ball
const LEAST_CELLS: f64 = 4.0;

/// Cells for the radius unless someone asks for another size
const STANDARD_CELLS: f64 = 10.0;

/// A cell that is said to fit is this much larger than the smallest that should
const FIT_MARGIN: f64 = 1.03;

/// The filling lies at most this many cells off the shape that the ball leaves
///
/// One diagonal is that of [`CELLS_OFF`]. The other one is for the distances to the solids, which
/// are mixed from the samples around a place and so belong to a place within the same cell
const FILLING_OFF: f64 = 2.0 * CELLS_OFF;

/// How a seam is filled
#[derive(Clone, Copy, Debug)]
pub struct Blend<'a> {
    /// The radius of the ball in mm
    pub radius: f64,
    /// The size of the cells in mm, at most a quarter of the radius. A tenth of it if this is
    /// `None`
    pub cell: Option<f64>,
    /// Flat faces of one of the solids that stay free, such as the top of a post beside a wall.
    /// Beside each of them the filling ends in its plane, so the corner above it stays sharp
    pub flat: Option<&'a ChosenFaces>,
}

impl Blend<'_> {
    /// A ball of this radius, with cells of a tenth of it and no face that stays free
    pub fn of(radius: f64) -> Self {
        Self {
            radius,
            cell: None,
            flat: None,
        }
    }
}

impl Solid {
    /// Joins two solids and fills the seam between them, as if a ball had been pressed along it
    ///
    /// It works where a round refuses, also for solids from fields. Only the filling comes from a
    /// grid. All other faces, edges and sizes stay exact. Edges and inner corners that belong to
    /// one solid alone are not rounded. Gaps between the two solids that are too narrow for the
    /// ball fill up, so cut holes after this
    ///
    /// Fails when the surfaces do not meet, for sizes that make no sense, for a face that has to
    /// stay flat and is not, and for seams that need too many cells
    pub fn blend(&self, other: &Self, how: Blend<'_>) -> Result<Self, FieldError> {
        let Blend { radius, cell, flat } = how;
        if !is_size(radius) {
            return Err(BadSize.into());
        }
        let cell = cell.unwrap_or(radius / STANDARD_CELLS);
        let is_fine_enough = cell <= radius / LEAST_CELLS;
        if !is_fine_enough {
            return Err(BadSampling.into());
        }
        let mut lids = shared_lids(self, other);
        if let Some(faces) = flat {
            let reach = 2.0 * radius + LID_REACH * cell;
            lids.extend(free_lids([self, other], faces, reach)?);
        }
        if !self.meets(other) {
            return Err(Apart.into());
        }
        let whole = self.union(other)?;
        let filler = Filler::new([self, other], &whole, lids, radius, cell);
        match filler.and_then(|filler| filler.filling()) {
            Ok(filling) => {
                let filling = filling.with_blur(FILLING_OFF * cell);
                Ok(whole.union(&filling)?.without_pockets(&whole, radius))
            }
            // surfaces that go on into each other leave no seam
            Err(FieldError { kind: Nothing, .. }) => Ok(whole),
            Err(mut e) => {
                if let TooManySamples(limit) = &mut e.kind {
                    limit.fits = self.cell_that_fits(other, &whole, radius, MOST_SAMPLES);
                }
                Err(e)
            }
        }
    }

    /// Whether the surfaces of two solids touch or cross
    fn meets(&self, other: &Self) -> bool {
        let tree = other.tree(HAIR);
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        self.places().any(|t| {
            found.clear();
            tree.collect(Bounds::of(&t), &mut stack, &mut found);
            found.iter().any(|&f| {
                let near = other.triangle(Triangle::new(f as usize));
                triangle_gap2(t, near).sqrt() <= HAIR
            })
        })
    }

    /// Finds a size of cell for which a seam has at most `most` places, not far above the
    /// smallest one
    ///
    /// The places near a seam fill the same room or less with smaller cells, so their number grows
    /// at most with the third power of the detail. That tells from a few coarse grids what a fine
    /// one needs, which would take a long time to build
    fn cell_that_fits(&self, other: &Self, whole: &Self, radius: f64, most: usize) -> Option<f64> {
        let coarsest = radius / LEAST_CELLS;
        let mut cell = coarsest;
        let mut best = None;
        for part in [1.0 / 64.0, 1.0 / 16.0] {
            let Around { seam, .. } = Around::new([self, other], whole, radius, cell).ok()?;
            let with = |most: f64| cell * pow(seam.count as f64 / most, 1.0 / 3.0);
            let fits = FIT_MARGIN * with(most as f64);
            // the box around the seam has a limit too
            let fits = match Around::grid([self, other], radius, fits).map_err(|e| e.kind) {
                Ok(_) => fits,
                Err(TooManySamples(CellLimit { fits, .. })) => fits?,
                Err(_) => return best,
            };
            if fits <= coarsest && best.is_none_or(|known| fits < known) {
                best = Some(fits);
            }
            cell = cell.min(with(part * most as f64));
        }
        best
    }

    /// Fills the cavities that closed between the filling and the solids and are too small for the
    /// ball, and drops loose bits of the filling. What was in `whole` before stays, unless it is
    /// loose in a cavity that fills up
    fn without_pockets(&self, whole: &Self, radius: f64) -> Self {
        let Shells { of: shell, count } = self.shells();
        if count == 1 {
            return self.clone();
        }
        let before: HashSet<[u64; 3]> = whole.points().iter().map(|p| p.key()).collect();
        /// What is known of one surface
        #[derive(Clone, Copy)]
        struct Side {
            corners: usize,
            /// How many of the corners were there before
            old: usize,
            volume: f64,
            /// A corner of it
            spot: V3,
        }
        let mut sides: Table<Shell, Option<Side>> = Table::filled(count, None);
        let o = self.bounds().center();
        for (t, &k) in shell.numbered() {
            let corners = self.triangle(t);
            let side = sides[k].get_or_insert(Side {
                corners: 0,
                old: 0,
                volume: 0.0,
                spot: corners[0],
            });
            side.corners += 3;
            side.old += corners.iter().filter(|p| before.contains(&p.key())).count();
            let [a, b, c] = corners.map(|p| p - o);
            side.volume += a.dot(b.cross(c)) / 6.0;
        }
        let sides = sides.map(|side| side.expect("every surface has a triangle"));
        let ball = 4.0 / 3.0 * PI * radius * radius * radius;
        let stays = sides.map(|side| {
            side.volume.abs() >= ball
                || if side.volume < 0.0 {
                    side.old == side.corners
                } else {
                    side.old > 0
                }
        });
        // how much more often each surface was surrounded before
        let mut less: Table<Shell, f64> = Table::filled(count, 0.0);
        for (k, _) in stays.numbered().filter(|&(_, &stays)| !stays) {
            let gone = self.without(&shell.map(|&g| g != k));
            let around = gone.bounds();
            for (j, side) in sides.numbered() {
                if stays[j] && around.touches(Bounds::point(side.spot)) {
                    less[j] += gone.winding_at(side.spot);
                }
            }
        }
        // a surface does not fit any more where material came or went around it
        let goes: Table<Triangle, bool> = shell.map(|&k| !stays[k] || less[k].abs() >= 0.5);
        self.without(&goes)
    }
}

/// The places near the seam of two solids, and the distances there
struct Around {
    seam: SeamGrid,
    facets: [Surrounding; 2],
}

impl Around {
    /// The grid in which the seam lies
    fn grid([p, q]: [&Solid; 2], radius: f64, cell: f64) -> Result<Grid, FieldError> {
        // the ball touches both solids, so the filling is within two radii of each
        let [a, b] = [p, q].map(|s| s.bounds().grown(2.0 * radius));
        let zone = Bounds {
            low: a.low.high(b.low),
            high: a.high.low(b.high),
        };
        Grid::sized(zone, Sampling::cell(cell)?, MOST_AROUND_SEAM)
    }

    fn new([p, q]: [&Solid; 2], whole: &Solid, radius: f64, cell: f64) -> Result<Self, FieldError> {
        let grid = Self::grid([p, q], radius, cell)?;
        let facets = [p.facets(), q.facets()];
        let surfaces = SeamSurfaces {
            p: &facets[0],
            q: &facets[1],
            whole: &whole.facets(),
        };
        let reach = SeamReach {
            out: 2.0 * radius + SEAM_MARGIN * grid.cell,
            root: (ROOT + SEAM_MARGIN) * grid.cell,
        };
        let seam = SeamGrid::near(grid, surfaces, reach)?;
        Ok(Self { seam, facets })
    }
}

/// The filling between two solids as a field. It has the distances to both near their seam, and
/// the nearest place where the ball fits
struct Filler {
    seam: SeamGrid,
    nearest: Vec<BallPlace>,
    to_p: SeamSide,
    to_q: SeamSide,
    lids: Vec<Lid>,
    /// Around both solids. A blend never sticks out of it
    whole: Bounds,
    radius: f64,
}

/// The lid near a place
#[derive(Clone, Copy)]
struct LidHere {
    plane: LidPlane,
    /// Whether both solids end in its plane
    is_shared: bool,
}

/// A step of Newton's method for the center of a ball
#[derive(Clone, Copy)]
struct Step {
    /// How far the ball is from touching
    miss: f64,
    /// The shortest way to a place where it would touch both surfaces if they were flat
    to_touch: V3,
    /// The direction of the seam
    along: V3,
}

impl Filler {
    fn new(
        solids: [&Solid; 2],
        whole: &Solid,
        lids: Vec<Lid>,
        radius: f64,
        cell: f64,
    ) -> Result<Self, FieldError> {
        let Around { seam, facets } = Around::new(solids, whole, radius, cell)?;
        let [p, q] = solids;
        let [of_p, of_q] = facets;
        let (to_p, to_q) = (seam.side(p, of_p)?, seam.side(q, of_q)?);
        let most = (2.0 * radius / seam.grid.cell).ceil() as usize;
        let nearest = seam.nearest_ball([&to_p, &to_q], radius, most)?;
        Ok(Self {
            seam,
            nearest,
            to_p,
            to_q,
            lids,
            whole: p.bounds().join(q.bounds()),
            radius,
        })
    }

    fn filling(&self) -> Result<Solid, FieldError> {
        let values = self.seam.each_run(|run| {
            run.places()
                .map(|x| self.value(run, x) as f32)
                .collect::<Vec<f32>>()
        })?;
        self.seam.to_solid(&values)
    }

    /// Below zero in the filling, for place `x` of a run
    fn value(&self, run: SeamRun, x: usize) -> f64 {
        let grid = self.seam.grid;
        let cell = grid.cell;
        let at = [x, run.y, run.z];
        if !grid.is_within(at) {
            return cell;
        }
        let i = run.numbers().start + x - run.places().start;
        let a = f64::from(self.to_p.values[i]);
        let b = f64::from(self.to_q.values[i]);
        // far from both surfaces nothing has to be right but the sign
        if a.min(b) < -ROOT * cell || a > 2.0 * self.radius || b > 2.0 * self.radius {
            return cell;
        }
        let p = grid.place(at);
        // the grid must not add to the bounds of both solids
        let (low, high) = (self.whole.low - p, p - self.whole.high);
        let outside = low
            .x
            .max(low.y)
            .max(low.z)
            .max(high.x)
            .max(high.y)
            .max(high.z);
        let lid = self.lid_at(p);
        let shared = lid.filter(|lid| lid.is_shared);
        let top = lid.map_or(outside, |lid| lid.plane.height(p).max(outside)) + DEPTH * cell;
        // most places near the seam are so far from the ball that no slope has to be known. Moved
        // to where the ball touches one solid, a place gets no nearer to the other one than this
        let least = (b - (self.radius - a).abs()).max(a - (self.radius - b).abs()) - self.radius;
        if shared.is_none() && (least > (ROOT + SEAM_MARGIN) * cell || top > SURE_REACH * cell) {
            return cell;
        }
        let level = if let Some(lid) = shared {
            let q = self.under_lid(p, lid.plane);
            self.level(q, [self.look_p(q), self.look_q(q)])
        } else {
            let look = |side: &SeamSide, gap: f64| Look {
                gap,
                away: self.seam.slope_at(side, at),
            };
            self.level(p, [look(&self.to_p, a), look(&self.to_q, b)])
        };
        let value = level.max(top);
        if value < 0.0 && self.seam.is_last(at) {
            cell
        } else {
            value
        }
    }

    fn look_p(&self, p: V3) -> Look {
        self.seam.look(&self.to_p, p)
    }

    fn look_q(&self, p: V3) -> Look {
        self.seam.look(&self.to_q, p)
    }

    /// The value at a place without the lids, from what it sees of both solids
    fn level(&self, p: V3, [to_p, to_q]: [Look; 2]) -> f64 {
        let cell = self.seam.grid.cell;
        let root = ROOT * cell;
        let near = to_p.gap.min(to_q.gap);
        // the ball reaches a place if it can touch the nearest spot of one solid and stay clear of
        // the other
        let center = |to: Look| p + to.away * (self.radius - to.gap);
        let over_p = self.seam.between(&self.to_q, center(to_p)) - self.radius;
        let over_q = self.seam.between(&self.to_p, center(to_q)) - self.radius;
        let beyond = over_p.max(over_q);
        // a cell below a surface the filling is hidden, and its exact level does not show
        let level = if beyond >= 0.0 || near < -cell {
            near
        } else {
            near.min(self.reached(p).max(beyond))
        };
        // it dives below each surface where the ball leaves it, and gets its full size a little
        // above
        let depth = (DEPTH * cell - near.max(0.0) / 4.0).max(0.0) + beyond.max(0.0) / 4.0;
        (level + depth).max(beyond - root).max(-near - root)
    }

    /// The face near a place that the blend has to end flush with there
    fn lid_at(&self, p: V3) -> Option<LidHere> {
        let cell = self.seam.grid.cell;
        let mut found: Option<LidHere> = None;
        let mut highest = -LID_PROBE * cell;
        for Lid { plane, hold } in &self.lids {
            let height = plane.height(p);
            if height < highest || hold.is_far(p) {
                continue;
            }
            // where both solids end in the plane of a face that stays free, the seam runs on up to
            // it
            if found.is_some_and(|lid| lid.is_shared) && height < highest + SAME_LID {
                continue;
            }
            // the lid holds only where the nearest spots of its solids are on it, seen from a
            // little above
            let top = height.max(LID_PROBE * cell);
            let above = p + plane.normal * (top - height);
            let (to_p, to_q) = (self.look_p(above), self.look_q(above));
            let spot = |to: Look| top - to.away.dot(plane.normal) * to.gap;
            let (low, high) = (spot(to_p), spot(to_q));
            let miss = LID_MISS * cell;
            let is_over = match hold {
                LidHold::Both => low.abs().max(high.abs()) < miss,
                LidHold::First(side) => {
                    low.abs() < miss && side.face.is_within(above, to_p.gap + miss)
                }
                LidHold::Second(side) => {
                    high.abs() < miss && side.face.is_within(above, to_q.gap + miss)
                }
            };
            if is_over {
                highest = height;
                found = Some(LidHere {
                    plane: *plane,
                    is_shared: matches!(hold, LidHold::Both),
                });
            }
        }
        found
    }

    /// Where the seam that runs through a place is a cell below the lid. The distances are not bent
    /// there by the open space above
    fn under_lid(&self, p: V3, lid: LidPlane) -> V3 {
        let drop = lid.height(p) + self.seam.grid.cell;
        if drop <= 0.0 {
            return p;
        }
        let below = p - lid.normal * drop;
        let along = self.touch_from(below).along;
        let slope = along.dot(lid.normal);
        if slope.abs() < LEAST_SLOPE {
            below
        } else {
            p - along * (drop / slope)
        }
    }

    /// How far a place lies inside of the nearest ball that fits, below zero where no ball reaches
    /// it. That is minus infinity where none fits near it, as in a narrow gap
    fn reached(&self, p: V3) -> f64 {
        let grid = self.seam.grid;
        let near = self.seam.number(self.seam.nearest_sample(p));
        let Some(ball) = near.and_then(|here| self.nearest[here].get()) else {
            return f64::NEG_INFINITY;
        };
        let at = self.seam.numbered(ball);
        let [u, v, w] = at;
        // a larger ball that fits holds a ball of the right size at every place in it
        let mut most = f64::NEG_INFINITY;
        for k in w - 1..w + 2 {
            for j in v - 1..v + 2 {
                for i in u - 1..u + 2 {
                    let room = self
                        .seam
                        .at(&self.to_p, [i, j, k])
                        .min(self.seam.at(&self.to_q, [i, j, k]));
                    if room >= self.radius {
                        most = most.max(room - (p - grid.place([i, j, k])).len());
                    }
                }
            }
        }
        // the nearest place where the ball fits is at most a diagonal of a cell farther away than
        // the nearest ball
        let least = self.radius - (p - grid.place(at)).len();
        if most.max(least) > SURE_REACH * grid.cell {
            return most.max(least);
        }
        match self.touching_near(p, grid.place(at)) {
            Some(c) => most.max(self.radius - (p - c).len()),
            None => most,
        }
    }

    /// The center of a ball that touches both solids, as near to `p` as it can get from `from`
    fn touching_near(&self, p: V3, from: V3) -> Option<V3> {
        let miss = MISS * self.seam.grid.cell;
        let mut c = self.settled(from)?;
        let mut part = 1.0;
        while part > 0.02 {
            // the nearest center lies at a right angle to the seam, unless an inner corner is in
            // the way
            let along = self.touch_from(c).along;
            let back = (p - c).dot(along);
            if back.abs() < miss {
                break;
            }
            match self.settled(c + self.shortened(along * (part * back))) {
                Some(d) if (p - d).len() < (p - c).len() - 0.1 * miss => c = d,
                _ => part /= 2.0,
            }
        }
        Some(c)
    }

    /// A place nearby where the ball touches both solids
    fn settled(&self, from: V3) -> Option<V3> {
        let mut c = from;
        for _ in 0..STEPS {
            let step = self.touch_from(c);
            if step.miss < MISS * self.seam.grid.cell {
                return Some(c);
            }
            c = c + self.shortened(step.to_touch);
        }
        None
    }

    fn touch_from(&self, c: V3) -> Step {
        let (to_p, to_q) = (self.look_p(c), self.look_q(c));
        let turn = to_p.away.dot(to_q.away).clamp(-LEAST_WEDGE, LEAST_WEDGE);
        let (u, v) = (self.radius - to_p.gap, self.radius - to_q.gap);
        let w = 1.0 - turn * turn;
        let along = to_p.away.cross(to_q.away);
        Step {
            miss: u.abs().max(v.abs()),
            to_touch: to_p.away * ((u - turn * v) / w) + to_q.away * ((v - turn * u) / w),
            along: if along.len() > 0.1 {
                along.unit()
            } else {
                ORIGIN
            },
        }
    }

    /// A step of at most one radius. The surfaces curve away, so a longer one would lead far off
    fn shortened(&self, step: V3) -> V3 {
        if step.len() > self.radius {
            step * (self.radius / step.len())
        } else {
            step
        }
    }
}
