//! Drawings on planes in space, and what they sweep

mod drafted;
mod lofts;
mod nest;
mod punch;
mod until;
mod wires;

use crate::affine::{Affine, Affine2};
use crate::budget::check_triangles;
use crate::drawing::Drawing;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{CrossesAxis, Degenerate, OutOfReach, TooFine},
};
use crate::faces::Faces;
use crate::faces::blur::Blur;
use crate::faces::chords::Chords;
use crate::ids::{Id, PointId, Side, Table};
use crate::plane::{Axis, Plane};
use crate::profile::Faceted;
use crate::solid::{Solid, Weaving};
use crate::sweep::{Section, loft_with, revolve_with, turn_steps};
use crate::tolerance::{JOIN, MOST_TRIANGLES, REACH, Tolerance};
use crate::vector::{ORIGIN, V3, v2};

pub use punch::PunchOptions;

/// A drawing on a plane in space: flat faces that can become solids
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    drawing: Drawing,
    plane: Plane,
}

impl Drawing {
    /// Puts the drawing on a plane, with the sketch origin at the origin of the plane
    pub fn on(self, plane: Plane) -> Sheet {
        Sheet {
            drawing: self,
            plane,
        }
    }
}

/// Refuses what is too large together, although each part alone may be within the budget
fn check_together(triangles: impl Iterator<Item = usize>) -> Result<(), ShapeError> {
    let count = triangles.sum();
    check_triangles(count)?;
    if count > MOST_TRIANGLES {
        return Err(TooFine.into());
    }
    Ok(())
}

impl Solid {
    /// Puts solids next to each other that neither touch nor overlap. Their faces follow each other
    pub(crate) fn side_by_side(parts: &[Self]) -> Result<Self, ShapeError> {
        check_together(parts.iter().map(Self::triangle_count))?;
        Ok(Self::gathered(parts))
    }

    /// The same for parts of one solid, however many triangles that has
    pub(crate) fn gathered(parts: &[Self]) -> Self {
        let mut points: Table<PointId, V3> = Table::new();
        let mut corners: Table<Side, PointId> = Table::new();
        let mut pair: Table<Side, Side> = Table::new();
        let mut of = Table::new();
        let mut geometries = Vec::new();
        let mut names = Vec::new();
        let mut blur = Blur::default();
        let mut chords = Chords::default();
        for p in parts {
            let (first_point, first_side, first_face) =
                (points.len(), corners.len(), geometries.len());
            for &at in p.points() {
                points.push(at);
            }
            for c in p.corners() {
                corners.push(PointId::new(first_point + c.row()));
            }
            for h in p.pair() {
                pair.push(Side::new(first_side + h.row()));
            }
            for f in &p.faces().of {
                of.push(Id::new(first_face + f.row()));
            }
            geometries.extend(p.faces().geometries.iter().cloned());
            names.extend(p.faces().names_behind(first_face));
            blur = blur.followed_by(first_face, &p.faces().blur);
            chords = chords.followed_by(first_face, p.faces().chords());
        }
        let sides = if let [only] = parts {
            only.faces().sides
        } else {
            None
        };
        Self::from_sides(
            &points,
            Weaving { corners, pair },
            Some(
                Faces::with_geometries(of, geometries.into())
                    .with_names(names)
                    .with_sides(sides)
                    .with_blur(blur)
                    .with_chords(chords),
            ),
        )
    }
}

impl Sheet {
    /// The drawing, in the coordinates of its plane
    pub fn drawing(&self) -> &Drawing {
        &self.drawing
    }

    /// The plane
    pub fn plane(&self) -> Plane {
        self.plane
    }

    /// Straight prism along the normal of the plane, or against it when `distance` is negative
    ///
    /// Every profile becomes a body with its own faces, one profile after the other:
    /// [`START_FACE`](crate::START_FACE), [`END_FACE`](crate::END_FACE) and one wall for each side
    pub fn extrude(&self, distance: f64, tolerance: Tolerance) -> Result<Solid, ShapeError> {
        let is_in_reach = distance.abs() <= REACH;
        if !is_in_reach {
            return Err(OutOfReach.into());
        }
        self.extrude_by(self.plane.normal().vector() * distance, tolerance)
    }

    /// Prism along any way that leaves the plane, such as a slanted one
    pub fn extrude_by(&self, way: V3, tolerance: Tolerance) -> Result<Solid, ShapeError> {
        if !way.is_in_reach() {
            return Err(OutOfReach.into());
        }
        let leaves = way.dot(self.plane.normal().vector()).abs() > JOIN;
        if !leaves {
            return Err(Degenerate.into());
        }
        // different profiles share no point with these facets, so their prisms do not either
        let faceted = self.drawing.faceted(tolerance)?;
        // the walls alone, before any is built
        check_together(faceted.iter().map(|f| 2 * f.shape.point_count()))?;
        let place = Affine::onto(self.plane);
        let far = Affine {
            origin: place.origin + way,
            ..place
        };
        let prism = |(p, own): (&crate::Profile, &Faceted)| {
            loft_with(
                &[
                    Section {
                        profile: p.clone(),
                        place,
                    },
                    Section {
                        profile: p.clone(),
                        place: far,
                    },
                ],
                &own.facets,
                tolerance,
            )
        };
        Solid::side_by_side(
            &self
                .drawing
                .profiles()
                .iter()
                .zip(&faceted)
                .map(prism)
                .collect::<Result<Vec<_>, _>>()?,
        )
    }

    /// Turns the drawing around an axis that lies in its plane. Angles are in degrees, up to 360
    ///
    /// The drawing has to lie on one side of the axis. It may touch the axis with an edge
    pub fn revolve(
        &self,
        axis: Axis,
        degrees: f64,
        tolerance: Tolerance,
    ) -> Result<Solid, ShapeError> {
        let up = axis.direction.vector();
        let n = self.plane.normal().vector();
        if !axis.through.is_in_reach() {
            return Err(OutOfReach.into());
        }
        // a tilted or lifted axis would make every point of the drawing sweep a different surface
        let lift = (axis.through - self.plane.origin()).dot(n);
        if up.dot(n).abs() > 1e-9 || lift.abs() > 1e-6 {
            return Err(CrossesAxis.into());
        }
        let right = up.cross(n);
        let middle = self.plane.to_world(self.drawing.bounds().center());
        let out = if (middle - axis.through).dot(right) < 0.0 {
            ORIGIN - right
        } else {
            right
        };
        // sketch x becomes the distance from the axis and sketch y the way along it
        let flat = |v: V3| v2(v.dot(out), v.dot(up));
        let map = Affine2 {
            x: flat(self.plane.x().vector()),
            y: flat(self.plane.y().vector()),
            origin: flat(self.plane.origin() - axis.through),
        };
        self.drawing.regions(tolerance)?;
        // a move may turn the outlines around, so their facets are counted again
        let flat = self.drawing.moved(map)?;
        let faceted = flat.faceted(tolerance)?;
        let steps = turn_steps(&faceted.iter().collect::<Vec<_>>(), degrees, tolerance)?;
        let walls = |f: &Faceted| 2 * steps * f.shape.point_count_off_axis();
        check_together(faceted.iter().map(walls))?;
        let turned = flat
            .profiles()
            .iter()
            .zip(&faceted)
            .map(|(p, own)| revolve_with(p, own, degrees, steps, tolerance));
        Solid::side_by_side(&turned.collect::<Result<Vec<_>, _>>()?)?.moved(Affine {
            x: out,
            y: up.cross(out),
            z: up,
            origin: axis.through,
        })
    }
}

#[cfg(test)]
mod tests;
