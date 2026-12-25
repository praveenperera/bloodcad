//! The places where a part hangs

use std::collections::HashMap;

use super::grid::{Facing, SupportGrid};
use super::sets::{Sets, by_key};
use super::{ON_BED, OverhangAngle};
use crate::bounds::Bounds;
use crate::budget::ToTheEnd;
use crate::ids::{PointId, Table, Triangle};
use crate::solid::Solid;
use crate::vector::V3;

/// An overhang up to this area is a speck, in mm². Slicers leave out supports for those
pub const SMALL_OVERHANG: f64 = 1.0;

/// Faces that hang and share corners, on a part that stands on the bed
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverhangPlace {
    /// In mm²
    pub area: f64,
    /// Where it is
    pub bounds: Bounds,
}

/// The places where faces hang, by the corners of those faces
pub(super) struct Overhangs {
    places: Sets<PointId>,
    /// By the name of each place
    areas: Table<PointId, f64>,
}

impl Overhangs {
    pub(super) fn new(s: &Solid, hanging: &[Triangle]) -> Self {
        let mut places = s.joined_corners(hanging);
        let mut areas = Table::filled(s.points().len(), 0.0);
        for &t in hanging {
            areas[s.place_of(t, &mut places)] += s.normal(t).len() / 2.0;
        }
        Self { places, areas }
    }

    /// The name of the place that a corner belongs to
    pub(super) fn place(&mut self, c: PointId) -> PointId {
        self.places.root(c)
    }

    /// The area of the place that a corner belongs to, in mm². 0 for one of no face that hangs
    pub(super) fn area_around(&mut self, c: PointId) -> f64 {
        self.areas[self.places.root(c)]
    }
}

/// The places with the largest first. Equal ones keep their order
pub(super) fn largest_first(places: Vec<OverhangPlace>) -> Vec<OverhangPlace> {
    let mut order: Vec<(f64, usize)> = places
        .iter()
        .enumerate()
        .map(|(i, p)| (-p.area, i))
        .collect();
    order.sort_by(by_key);
    order.into_iter().map(|(_, i)| places[i]).collect()
}

/// A corner of a piece of an overhang that a support from the bed holds
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldPoint {
    /// The face that hangs
    pub triangle: Triangle,
    /// Where the support holds it
    pub at: V3,
}

impl Solid {
    /// The places whose faces [`overhang`](Self::overhang) counts, the largest first. Empty when
    /// nothing hangs
    pub fn overhang_places(&self, angle: OverhangAngle) -> Vec<OverhangPlace> {
        self.places_of(&self.hanging(angle))
    }

    /// The places where these faces hang together, the largest first
    pub(super) fn places_of(&self, hanging: &[Triangle]) -> Vec<OverhangPlace> {
        let mut sets = self.joined_corners(hanging);
        let mut number: HashMap<PointId, usize> = HashMap::new();
        let mut out: Vec<OverhangPlace> = Vec::new();
        for &t in hanging {
            let area = self.normal(t).len() / 2.0;
            let bounds = Bounds::of(&self.triangle(t));
            let i = *number
                .entry(self.place_of(t, &mut sets))
                .or_insert(out.len());
            if let Some(place) = out.get_mut(i) {
                place.area += area;
                place.bounds = place.bounds.join(bounds);
            } else {
                out.push(OverhangPlace { area, bounds });
            }
        }
        largest_first(out)
    }

    /// The corners of the faces in sets, one set for each place
    pub(super) fn joined_corners(&self, hanging: &[Triangle]) -> Sets<PointId> {
        let mut sets = Sets::new(self.points().len());
        for t in hanging {
            let [a, b, c] = t.sides().map(|h| self.corners()[h]);
            sets.join(a, b);
            sets.join(b, c);
        }
        sets
    }

    /// The name of the place that a hanging face belongs to
    pub(super) fn place_of(&self, t: Triangle, sets: &mut Sets<PointId>) -> PointId {
        sets.root(self.corners()[t.side(0)])
    }

    /// Volume of the room straight below the faces that [`overhang`](Self::overhang) counts, down to
    /// the bed or to the part itself, in mm³
    ///
    /// A slicer fills this room with a sparse pattern, or goes around it with a tree, so it uses
    /// less material. The room is exact below a flat face with one level below all of it, and
    /// otherwise an estimate from pieces of the face, about 160 along the part
    pub fn support_volume(&self, angle: OverhangAngle) -> f64 {
        let grid = SupportGrid::new(self, Facing::Up);
        let Ok(volume) = grid.room_below::<ToTheEnd>(&self.hanging(angle), f64::INFINITY);
        volume
    }

    /// Area that hangs with the part itself straight below in place of the bed, in mm²
    ///
    /// It is the part of [`overhang`](Self::overhang) that a support from the bed cannot reach. It
    /// is exact where the edge of what lies below does not cut through a face, and otherwise an
    /// estimate from pieces of the face, about 160 along the part
    pub fn overhang_above_itself(&self, angle: OverhangAngle) -> f64 {
        let grid = SupportGrid::new(self, Facing::Up);
        self.hanging(angle).into_iter().fold(0.0, |sum, t| {
            sum + grid.share_above_itself(self.triangle(t)) * self.normal(t).len() / 2.0
        })
    }

    /// Points where supports from the bed hold the part
    ///
    /// They are the corners of those pieces of the hanging faces that have nothing below them but
    /// the bed, so an outline around the points is what the supports carry. A place with up to
    /// [`SMALL_OVERHANG`] of such area does not count. The pieces are about 160 along the part
    pub fn held_from_bed(&self, angle: OverhangAngle) -> Vec<HeldPoint> {
        let grid = SupportGrid::new(self, Facing::Up);
        let hanging = self.hanging(angle);
        let mut sets = self.joined_corners(&hanging);
        let mut areas: HashMap<PointId, f64> = HashMap::new();
        let mut points: Vec<HeldPoint> = Vec::new();
        for &t in &hanging {
            let whole = self.normal(t).len() / 2.0;
            let set = self.place_of(t, &mut sets);
            for piece in grid.pieces(self.triangle(t)) {
                let middle = piece.middle();
                if middle.z - grid.room_at(middle) > ON_BED {
                    continue;
                }
                *areas.entry(set).or_insert(0.0) += piece.share * whole;
                points.extend(piece.at.map(|at| HeldPoint { triangle: t, at }));
            }
        }
        points.retain(|p| areas[&self.place_of(p.triangle, &mut sets)] > SMALL_OVERHANG);
        points
    }
}
