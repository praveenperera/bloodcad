//! Lofts from drawing to drawing, and prisms that change on their way

use super::Sheet;
use super::nest::Pairing;
use crate::affine::{Affine, Affine2};
use crate::drawing::Drawing;
use crate::error::ShapeErrorKind::{Folded, Nothing, Tangled};
use crate::plane::Plane;
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::{
    ExtrudeOptions, LoftOptions, Section, SweepError, extrude_beveled, extrude_shaped, loft_paired,
};
use crate::tolerance::{JOIN, Tolerance};
use crate::vector::{V3, v2};

impl Sheet {
    /// Prism along the normal of the plane that may twist, taper and change its size
    ///
    /// All of that is centered on the origin of the plane, so put the drawing there or move the
    /// plane. Bodies that grow into each other become one
    pub fn extrude_shaped(
        &self,
        height: f64,
        options: &ExtrudeOptions,
    ) -> Result<Solid, SweepError> {
        self.drawing.regions(options.tolerance)?;
        let parts = self
            .drawing
            .profiles()
            .iter()
            .map(|p| extrude_shaped(p, height, options))
            .collect::<Result<Vec<Solid>, _>>()?;
        let whole = if options.stays_inside() {
            Solid::side_by_side(&parts)?
        } else {
            // bodies could meet, so a Boolean has to look at them
            let mut parts = parts.into_iter();
            let first = parts.next().ok_or(Nothing)?;
            parts.try_fold(first, |whole, p| whole.union(&p))?
        };
        Ok(whole.moved(Affine::onto(self.plane))?)
    }

    /// Prism along the normal of the plane with a flat bevel of 45 degrees along all edges of both
    /// ends. See [`extrude_beveled`](crate::extrude_beveled)
    pub fn extrude_beveled(
        &self,
        height: f64,
        bevel: f64,
        tolerance: Tolerance,
    ) -> Result<Solid, SweepError> {
        self.drawing.regions(tolerance)?;
        let parts = self
            .drawing
            .profiles()
            .iter()
            .map(|p| extrude_beveled(p, height, bevel, tolerance))
            .collect::<Result<Vec<Solid>, _>>()?;
        // a bevel only takes away, so bodies stay as far apart as their drawings
        Ok(Solid::side_by_side(&parts)?.moved(Affine::onto(self.plane))?)
    }

    /// Solid from this drawing to the next ones, in order, with straight or smooth walls and an
    /// optional tip at either end
    ///
    /// The outlines need not look alike. A square may become a circle, as in an adapter for a hose.
    /// Outlines and holes go to those that lie at the same place in the next drawing, whatever their
    /// order and size. Holes also turn with their outline. Outlines with the same kinds of edges join
    /// edge by edge, turned to where they fit best. Others join by the share of the way around, and
    /// all of their corners stay. So do outlines whose edges fit less than half as well, such as an
    /// arch and one on its head. Where two turns are as good, as from a square to one on its corner,
    /// the walls turn counterclockwise.
    ///
    /// Every drawing needs the same number of outlines, with the same number of holes in each. Fails
    /// with `Mismatch` otherwise, and with `Tangled` when the walls would pass through each other,
    /// also those of two bodies. Smooth walls fail with `Bulges` where they leave the range of the
    /// drawings by more than they may
    pub fn loft(&self, others: &[Self], options: &LoftOptions) -> Result<Solid, SweepError> {
        let is_capped = options.start_point.is_none() && options.end_point.is_none();
        if others.is_empty() && is_capped {
            return Err(SweepError::Mismatch);
        }
        let floors = self.floors(others)?;
        let bodies = 0..self.drawing.profiles().len();
        let parts = bodies
            .map(|i| {
                let sections: Vec<Section> = floors.iter().map(|f| f.section(i)).collect();
                loft_paired(&sections, options)
            })
            .collect::<Result<Vec<Solid>, _>>()?;
        let last = &floors[floors.len() - 1];
        if is_capped && floors.len() > 2 && floors[0].lies_on(last)? {
            return Err(Tangled.into());
        }
        if let [only] = parts.as_slice() {
            return Ok(only.clone());
        }
        let whole = Solid::side_by_side(&parts)?;
        // bodies that change places run through each other on the way
        match whole.self_crossing()? {
            Some(at) => Err(Tangled.at(at).into()),
            None => Ok(whole),
        }
    }

    /// The drawings in the order of the first one, all seen the same way along the loft
    fn floors(&self, others: &[Self]) -> Result<Vec<Floor>, SweepError> {
        let mut floors = vec![Floor {
            profiles: self.drawing.profiles().to_vec(),
            plane: self.plane,
        }];
        // the way at the first sheet, along its normal or against it
        let mut onward = None;
        for o in others {
            let last = &floors[floors.len() - 1];
            let way = o.plane.to_world(o.drawing.bounds().center()) - last.middle();
            let rise = o.plane.normal().vector().dot(way);
            if rise.abs() <= JOIN {
                return Err(Folded.into());
            }
            let is_up = *onward.get_or_insert_with(|| self.plane.normal().vector().dot(way) > 0.0);
            // a drawing on a plane that looks back is seen from behind
            let next = if (rise > 0.0) == is_up {
                Floor {
                    profiles: o.drawing.profiles().to_vec(),
                    plane: o.plane,
                }
            } else {
                Floor::from_behind(o)?
            };
            floors.push(last.lead_to(next)?);
        }
        Ok(floors)
    }
}

/// The outlines of one drawing on the way of a loft, in the order of the first drawing
struct Floor {
    profiles: Vec<Profile>,
    plane: Plane,
}

impl Floor {
    /// The same outlines in space, on a plane that looks the other way
    fn from_behind(s: &Sheet) -> Result<Self, SweepError> {
        let plane = Plane::new(s.plane.origin(), s.plane.x(), s.plane.normal().reversed())?;
        let mirror = Affine2::scale(1.0, -1.0);
        let profiles = s.drawing.profiles().iter().map(|p| p.moved(mirror));
        Ok(Self {
            profiles: profiles.collect::<Result<_, _>>()?,
            plane,
        })
    }

    fn section(&self, i: usize) -> Section {
        Section {
            profile: self.profiles[i].clone(),
            place: Affine::onto(self.plane),
        }
    }

    fn middle(&self) -> V3 {
        let all = self.profiles.iter().map(Profile::bounds);
        let all = all.reduce(|a, b| a.join(b));
        self.plane
            .to_world(all.map_or(v2(0.0, 0.0), |b| b.center()))
    }

    /// Whether outlines of both lie on each other, as when a loft around a ring ends where it began
    fn lies_on(&self, last: &Self) -> Result<bool, SweepError> {
        let (a, b) = (self.plane, last.plane);
        let up = a.normal().vector();
        let turns = up.dot(b.normal().vector()).abs() < 1.0 - 1e-12;
        if turns || up.dot(b.origin() - a.origin()).abs() > JOIN {
            return Ok(false);
        }
        let origin = a.to_local(b.origin());
        let along = |p| a.to_local(b.to_world(p)) - origin;
        let onto = Affine2 {
            x: along(v2(1.0, 0.0)),
            y: along(v2(0.0, 1.0)),
            origin,
        };
        let other = Drawing::of_profiles(last.profiles.clone()).moved(onto)?;
        let own = Drawing::of_profiles(self.profiles.clone());
        Ok(match own.common(&other) {
            Ok(_) => true,
            // whatever else goes wrong, they are not known to be apart
            Err(e) => e.kind != Nothing,
        })
    }

    /// Puts the outlines and holes of the next drawing in the order of this one
    fn lead_to(&self, next: Self) -> Result<Self, SweepError> {
        let pairing = Pairing {
            first: &self.profiles,
            place: Affine::onto(self.plane),
            next: &next.profiles,
            next_place: Affine::onto(next.plane),
        };
        Ok(Self {
            profiles: pairing.paired()?.ok_or(SweepError::Mismatch)?,
            plane: next.plane,
        })
    }
}
