//! Sheets out of closed wires and flat faces, and back

use std::collections::{HashMap, HashSet};

use super::Sheet;
use crate::affine::Affine2;
use crate::bounds::Bounds;
use crate::budget::step;
use crate::chosen::ChosenFaces;
use crate::curve::{Curve, MEET};
use crate::drawing::{Drawing, FillRule};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Apart, NotFlat, Touching, Unclear},
};
use crate::ids::{PointId, Side, Triangle};
use crate::path::Loop;
use crate::path::tidy::tidy_curves;
use crate::plane::{Direction, Plane};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::tolerance::LEVEL;
use crate::vector::{ORIGIN, V3, v2};
use crate::wire::{SpaceCurve, Wire};

impl Wire {
    /// The flat area inside of a closed wire, such as a polygon of points in space
    ///
    /// The normal points to where the wire runs counterclockwise from. Fails with `NotFlat` when the
    /// wire leaves its plane by more than 0.00002 mm, and with `Apart` when it is open
    pub fn sheet(&self) -> Result<Sheet, ShapeError> {
        self.check_closed()?;
        let first = self.first_place();
        let mut normal = ORIGIN;
        let mut last = first;
        for c in self.curves() {
            step(8)?;
            // eighths see every bend of a cubic and of a full turn
            for i in 1..=8 {
                let next = c.at(f64::from(i) / 8.0);
                normal = normal + (last - first).cross(next - first);
                last = next;
            }
        }
        let plane = Plane::facing(first, Direction::new(normal)?)?;
        Ok(self.area_on(plane)?.on(plane))
    }

    fn check_closed(&self) -> Result<(), ShapeError> {
        if self.is_closed() {
            Ok(())
        } else {
            Err(Apart.at(self.last_place()))
        }
    }

    /// The area inside of a closed wire that lies in a plane
    fn area_on(&self, plane: Plane) -> Result<Drawing, ShapeError> {
        let curves = self.curves().iter().map(|c| c.flattened(plane));
        let outline = Loop::from_curves(&curves.collect::<Result<Vec<_>, _>>()?)?;
        Ok(Profile::new(outline)?.into())
    }
}

impl SpaceCurve {
    /// The curve in the sketch of a plane that it lies in
    fn flattened(self, plane: Plane) -> Result<Curve, ShapeError> {
        let place = |at: V3| {
            if (at - plane.origin()).dot(plane.normal().vector()).abs() > MEET {
                Err(NotFlat.at(at))
            } else {
                Ok(plane.to_local(at))
            }
        };
        let along = |way: V3| v2(way.dot(plane.x().vector()), way.dot(plane.y().vector()));
        let (from, to) = (place(self.from_point())?, place(self.to_point())?);
        Ok(match self {
            Self::Line { .. } => Curve::Line { from, to },
            Self::Turn {
                center,
                u,
                v,
                rise,
                start,
                sweep,
                ..
            } => {
                if rise.len() * (start.abs() + sweep.abs()) > MEET {
                    return Err(NotFlat.at(self.from_point()));
                }
                place(center + u)?;
                place(center + v)?;
                Curve::Arc {
                    from,
                    to,
                    center: place(center)?,
                    u: along(u),
                    v: along(v),
                    start,
                    sweep,
                }
            }
            Self::Bezier { a, b, .. } => Curve::Bezier {
                from,
                a: place(a)?,
                b: place(b)?,
                to,
            },
        })
    }
}

impl Sheet {
    /// Every outline and hole as a closed wire
    pub fn wires(&self) -> Vec<Wire> {
        self.drawing.loops().map(|l| l.on(self.plane)).collect()
    }

    /// The sheet without the insides of closed wires that lie in the same plane
    pub fn with_holes(&self, holes: &[Wire]) -> Result<Self, ShapeError> {
        let cuts = holes.iter().map(|w| {
            w.check_closed()?;
            w.area_on(self.plane)
        });
        let cuts: Vec<Drawing> = cuts.collect::<Result<_, _>>()?;
        let cuts: Vec<&Drawing> = cuts.iter().collect();
        Ok(self.drawing.cut_all(&cuts)?.on(self.plane))
    }

    /// A drawing on the same plane, stretched so that the square from (0, 0) to (1, 1) covers the box
    /// around this sheet
    ///
    /// This fits a drawing to a face from [`Solid::sheet`], whatever the size of the face
    pub fn fitted(&self, drawing: &Drawing) -> Result<Self, ShapeError> {
        let b = self.drawing.bounds();
        let place = Affine2 {
            x: v2(b.width(), 0.0),
            y: v2(0.0, b.height()),
            origin: b.low(),
        };
        Ok(drawing.moved(place)?.on(self.plane))
    }
}

impl Solid {
    /// The outline of chosen flat faces, as a sheet that looks out of the solid
    ///
    /// The origin of the plane is the middle of the faces. [Offset](Drawing::offset) the drawing to
    /// follow the edge of a face. Fails with `NotFlat` for faces that do not lie in one plane
    pub fn sheet(&self, faces: &ChosenFaces) -> Result<Sheet, ShapeError> {
        let triangles = faces.triangles_on(self)?;
        let corners = || triangles.iter().flat_map(|&t| self.triangle(t));
        let normal = triangles
            .iter()
            .fold(ORIGIN, |sum, &t| sum + self.normal(t));
        // faces all around a body have no common direction at all
        let normal = Direction::new(normal).map_err(|_| NotFlat)?;
        let n = normal.vector();
        let first = self.triangle(triangles[0])[0];
        if let Some(off) = corners().find(|&p| (p - first).dot(n).abs() > LEVEL) {
            return Err(NotFlat.at(off));
        }
        // opposite-facing coplanar faces belong to different sides of the solid
        if let Some(&flipped) = triangles.iter().find(|&&t| self.normal(t).dot(n) <= 0.0) {
            return Err(NotFlat.at(self.triangle(flipped)[0]));
        }
        let middle = Bounds::of(&corners().collect::<Vec<_>>()).center();
        let facing = Plane::facing(middle, normal)?;
        let plane = Plane::new(middle + n * (first - middle).dot(n), facing.x(), normal)?;
        let rims = self.rims_in(triangles, plane)?;
        Ok(Drawing::from_loops(&rims, FillRule::EvenOdd)?.on(plane))
    }

    /// The outlines around flat triangles, in the sketch of their plane
    fn rims_in(&self, triangles: &[Triangle], plane: Plane) -> Result<Vec<Loop>, ShapeError> {
        let place = |p: PointId| plane.to_local(self.points()[p]);
        let chosen: HashSet<Triangle> = triangles.iter().copied().collect();
        // sides without a chosen neighbor form the outline
        let is_rim = |&h: &Side| !chosen.contains(&self.pair()[h].triangle());
        let sides = triangles.iter().flat_map(|&t| t.sides()).filter(is_rim);
        let sides: Vec<Side> = sides.collect();
        let mut leaving: HashMap<PointId, Side> = HashMap::with_capacity(sides.len());
        for &h in &sides {
            let from = self.corners()[h];
            if leaving.insert(from, h).is_some() {
                return Err(Touching.in_sketch(place(from)));
            }
        }
        let mut used: HashSet<Side> = HashSet::with_capacity(sides.len());
        let mut loops = Vec::new();
        for first in sides {
            let mut curves = Vec::new();
            let mut h = first;
            while used.insert(h) {
                step(1)?;
                let to = self.corners()[h.after()];
                curves.push(Curve::Line {
                    from: place(self.corners()[h]),
                    to: place(to),
                });
                let lost = || Unclear.in_sketch(place(to));
                h = *leaving.get(&to).ok_or_else(lost)?;
            }
            if !curves.is_empty() {
                loops.push(Loop::of_curves(tidy_curves(curves)));
            }
        }
        Ok(loops)
    }
}
