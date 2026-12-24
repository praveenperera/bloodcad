//! Rounds and flats in place of edges

mod apply;
mod ball;
mod blend;
mod build;
mod corner;
mod crossing;
mod cut;
mod error;
mod fit;
mod ground;
mod meeting;
mod miter;
mod narrow;
mod order;
mod pieces;
mod remake;
mod roll;
mod round;
mod row;
mod search;
mod tool;
mod walk;
mod ways;
mod wish;
mod work;

use error::Flaw;
use search::{EdgeSearch, Found};
use wish::EdgeWish;

use crate::chosen::{ChosenEdges, ChosenFaces};
use crate::ids::{Side, Table};
use crate::solid::Solid;
use crate::tolerance::{REACH, SPECK, Tolerance, is_off};
use crate::vector::V3;

pub(crate) use cut::swing;
pub(crate) use tool::{CornerBall, tube_through};
pub(crate) use walk::{FLAT_EDGE, SAME_FACE, midway};
pub(crate) use work::edge_rows;

pub use error::{EdgeError, EdgeTrouble, LargestEdge, NoEdgeRoom};
pub use wish::ChamferSize;
pub use work::FilletStop;

/// Some edges and the radius of the round that they get
#[derive(Clone, Debug)]
pub struct EdgeRound {
    /// The edges, on the solid that gets the rounds
    pub edges: ChosenEdges,
    /// The radius in mm
    pub radius: f64,
}

/// How large a round can be on some edges
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FilletRoom {
    /// The whole size that was asked about fits
    Enough,
    /// A fillet works with `radius` and not with one that is 1% larger, or 0.01 mm for small ones
    Limited {
        /// The radius that works, in mm
        radius: f64,
        /// A place on an edge that stops it, or in the corner where edges stop each other
        at: V3,
    },
}

/// The smallest round that [`Solid::fillet_room`] tries, in mm
const LEAST_ROOM: f64 = 0.01;

fn is_radius(r: f64) -> bool {
    r > SPECK && r <= REACH
}

impl Solid {
    /// Rounds the chosen edges with a ball of the given radius
    ///
    /// Outer edges lose material and inner edges gain some. An edge that goes on smoothly is rounded
    /// as a whole, also around the rim of a hole. Where three or more chosen edges meet, the ball
    /// rounds the corner between them, or a smooth patch does where two inner edges meet two outer
    /// ones. Fails with [`EdgeError::NoRoom`] when the round does not fit on its faces, and with
    /// [`EdgeError::BadEdge`] at corners that it cannot follow
    ///
    /// A radius of 0 changes nothing
    pub fn fillet(
        &self,
        edges: &ChosenEdges,
        radius: f64,
        tolerance: Tolerance,
    ) -> Result<Self, EdgeError> {
        let sides = edges.sides_on(self)?;
        if is_off(radius) {
            return Ok(self.clone());
        }
        if !is_radius(radius) {
            return Err(EdgeError::BadSize);
        }
        self.wished(sides, &EdgeWish::Round(radius), tolerance)
    }

    /// Rounds edges with a radius that changes evenly from stop to stop along each of them
    ///
    /// The stops have to rise from 0 to 1. They count towards greater x along each edge, or towards
    /// greater y or z where both ends are level. Every edge has to end without meeting two other
    /// chosen ones, so the rim of a hole is refused. Nothing changes when every radius is 0
    pub fn fillet_varying(
        &self,
        edges: &ChosenEdges,
        stops: &[FilletStop],
        tolerance: Tolerance,
    ) -> Result<Self, EdgeError> {
        let sides = edges.sides_on(self)?;
        let [first, .., last] = stops else {
            return Err(EdgeError::Mismatch);
        };
        if first.share != 0.0 || last.share != 1.0 {
            return Err(EdgeError::Mismatch);
        }
        let is_none = stops.iter().all(|x| is_off(x.radius));
        if !is_none && !stops.iter().all(|x| is_radius(x.radius)) {
            return Err(EdgeError::BadSize);
        }
        if stops.iter().any(|x| x.share.is_nan())
            || stops.windows(2).any(|w| w[1].share <= w[0].share)
        {
            return Err(EdgeError::Mismatch);
        }
        if is_none {
            return Ok(self.clone());
        }
        self.wished(sides, &EdgeWish::Stops(stops.to_vec()), tolerance)
    }

    /// Rounds edges with radii of their own, all at once
    ///
    /// Works like [`Solid::fillet`]. Where rounds of different radii meet at a corner, each stops
    /// where the others need room, and a smooth patch joins them. Where only two of them meet,
    /// beside a sharp edge, their rounds cross in a line. An edge that goes on smoothly around a bend
    /// is one edge, and it is refused with two radii. A radius of 0 leaves its edges sharp
    pub fn fillet_each(
        &self,
        rounds: &[EdgeRound],
        tolerance: Tolerance,
    ) -> Result<Self, EdgeError> {
        let mut radii: Table<Side, Option<f64>> = Table::filled(self.corners().len(), None);
        let mut is_sharp = Table::filled(self.corners().len(), false);
        let mut sides = Vec::new();
        for round in rounds {
            let own = round.edges.sides_on(self)?;
            if is_off(round.radius) {
                for &h in own {
                    is_sharp[h] = true;
                }
                continue;
            }
            if !is_radius(round.radius) {
                return Err(EdgeError::BadSize);
            }
            for &h in own {
                match radii[h] {
                    None => sides.push(h),
                    Some(r) if r != round.radius => return Err(EdgeError::BadEdge),
                    Some(_) => {}
                }
                radii[h] = Some(round.radius);
                radii[self.pair()[h]] = Some(round.radius);
            }
        }
        if sides.is_empty() {
            return Ok(self.clone());
        }
        let is_kept = |&h: &Side| is_sharp[h] || is_sharp[self.pair()[h]];
        if self.whole_edges(&sides).iter().any(is_kept) {
            return Err(EdgeError::BadEdge);
        }
        self.wished(&sides, &EdgeWish::Each(radii), tolerance)
    }

    /// Replaces the chosen edges by flats
    ///
    /// Works where [`Solid::fillet`] does. Sizes that differ need `reference`, a face beside every
    /// edge, and are refused at corners where three chosen edges meet. Sizes of 0 change nothing
    pub fn chamfer(
        &self,
        edges: &ChosenEdges,
        size: ChamferSize,
        reference: Option<&ChosenFaces>,
    ) -> Result<Self, EdgeError> {
        let edges = edges.sides_on(self)?;
        let is_none = match size {
            ChamferSize::Even(d) => is_off(d),
            ChamferSize::Uneven { on, across } => is_off(on) && is_off(across),
            ChamferSize::Angled { on, degrees } => is_off(on) && degrees > 0.0 && degrees < 90.0,
        };
        if is_none {
            return Ok(self.clone());
        }
        let sides = if let ChamferSize::Even(_) = size {
            edges.to_vec()
        } else {
            self.sides_with_left(edges, reference.ok_or(EdgeError::Mismatch)?)?
        };
        self.wished(&sides, &EdgeWish::Flat(size), Tolerance::default())
    }

    /// Finds the largest radius up to `most` that [`Solid::fillet`] takes on these edges, and the
    /// place that limits it
    ///
    /// Tries the fillet many times, so it takes about ten times as long. The refusal of a fillet
    /// that is too large says the same. Fails with the error of the fillet when even a radius of
    /// 0.01 mm does not work
    pub fn fillet_room(
        &self,
        edges: &ChosenEdges,
        most: f64,
        tolerance: Tolerance,
    ) -> Result<FilletRoom, EdgeError> {
        if !(most > LEAST_ROOM && most <= REACH) {
            return Err(EdgeError::BadSize);
        }
        let sides = edges.sides_on(self)?;
        let wish = EdgeWish::Round(most);
        // whoever asks for the room waits for it
        let mut search = EdgeSearch::new(self, sides, &wish, tolerance).patient();
        if search.works(sides, &wish) == Some(true) {
            return Ok(FilletRoom::Enough);
        }
        let Found { spot, largest } = search.limit();
        let radius = if let LargestEdge::Radius { radius, .. } = largest {
            radius
        } else {
            self.wished(sides, &EdgeWish::Round(LEAST_ROOM), tolerance)?;
            LEAST_ROOM
        };
        Ok(FilletRoom::Limited {
            radius,
            at: spot.at,
        })
    }

    /// The side of each edge that has one of the faces on its left
    fn sides_with_left(&self, edges: &[Side], faces: &ChosenFaces) -> Result<Vec<Side>, EdgeError> {
        let mut is_face = Table::filled(self.triangle_count(), false);
        for &t in faces.triangles_on(self)? {
            is_face[t] = true;
        }
        edges
            .iter()
            .map(|&h| {
                let other = self.pair()[h];
                match (is_face[h.triangle()], is_face[other.triangle()]) {
                    (true, false) => Ok(h),
                    (false, true) => Ok(other),
                    _ => Err(EdgeError::Mismatch),
                }
            })
            .collect()
    }

    /// The same solid with a round on these edges, which are at least one, or nothing where the round
    /// does not fit or cannot follow them. Unlike [`Solid::fillet`], this looks for no other size
    pub(crate) fn rounded_if_room(
        &self,
        sides: &[Side],
        radius: f64,
        tolerance: Tolerance,
    ) -> Option<Self> {
        let form = EdgeWish::Round(radius).form(self, sides).ok()?;
        form.built(self, sides, tolerance).ok()
    }

    /// Works on some edges, at least one. A refusal for their size says where, what is in the way and which size
    /// works
    fn wished(
        &self,
        sides: &[Side],
        wish: &EdgeWish,
        tolerance: Tolerance,
    ) -> Result<Self, EdgeError> {
        let form = wish.form(self, sides)?;
        let flaw = match form.built(self, sides, tolerance) {
            Ok(made) => return Ok(made),
            Err(flaw) => flaw,
        };
        match flaw {
            Flaw::BadEdge => return Err(EdgeError::BadEdge),
            Flaw::Shape(e) => return Err(EdgeError::Shape(e)),
            Flaw::TooLarge | Flaw::Tangled => {}
        }
        let room = EdgeSearch::new(self, sides, wish, tolerance).refusal();
        // a surface that meets itself may have another cause than the size
        let is_known = !matches!(room.largest, LargestEdge::NotFound | LargestEdge::Unsure);
        Err(if flaw == Flaw::Tangled && !is_known {
            EdgeError::Tangled
        } else {
            EdgeError::NoRoom(room)
        })
    }
}
