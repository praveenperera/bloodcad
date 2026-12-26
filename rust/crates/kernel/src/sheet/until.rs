//! Prisms that go on up to the next surface of another solid

use std::collections::HashMap;
use std::sync::Arc;

use super::Sheet;
use crate::affine::Affine;
use crate::faces::{FaceGeometry, FaceNumber};
use crate::ids::Table;
use crate::plane::Plane;
use crate::section::unless_empty;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::SweepError;
use crate::tolerance::{LEVEL, REACH, SPECK, Tolerance};
use crate::trimmed::SurfaceSpline;
use crate::vector::V3;

/// How steep a face may lean back and still count as a wall along the way, as a sine
const UPRIGHT: f64 = 1e-6;

/// Surfaces closer to each other than this touch, in mm
const TOUCH: f64 = 10.0 * SPECK;

/// How high above the first place that it may touch a prism with a gap is looked at, in mm
const LOOK_ABOVE: f64 = 0.02;

impl Sheet {
    /// Prism along the normal of the plane up to the next surface of a solid, whose shape its end
    /// takes on
    ///
    /// The end goes on for `into` mm in the material, so that a union with the solid makes one
    /// piece, and 0.2 mm do well. With a negative `into`, it stays that far below the surface, for a
    /// part of its own. That gap is measured along the way, so beside a face that leans by 45
    /// degrees it is only 0.7 times as wide. All of the drawing has to start in the open
    ///
    /// Fails with `Missed` if a part of the drawing passes beside the solid, with `Buried` if one
    /// starts in it or where the surface comes down to the drawing, and with `Hidden` if something
    /// stands in the way of only a part of it. `TooLarge` says that `into` goes through the
    /// material, that a gap takes all of the prism, or that it closes beside an upright face
    pub fn extrude_to(
        &self,
        solid: &Solid,
        into: f64,
        tolerance: Tolerance,
    ) -> Result<Solid, SweepError> {
        let is_in_reach = into.abs() <= REACH;
        if !is_in_reach {
            return Err(SweepError::BadSize);
        }
        let way = self.plane.normal().vector();
        let height = |p: V3| (p - self.plane.origin()).dot(way);
        let far = solid
            .points()
            .iter()
            .fold(0.0, |far: f64, &p| far.max(height(p) + 1.0));
        if far <= 1.0 {
            return Err(SweepError::Missed);
        }
        let whole = self.extrude(far, tolerance)?;
        let free = unless_empty(whole.cut(solid))?.ok_or(SweepError::Buried)?;
        let starts_here = |b: &Solid| {
            let low = b
                .points()
                .iter()
                .fold(far, |low: f64, &p| low.min(height(p)));
            low <= LEVEL
        };
        let open: Vec<Solid> = free.bodies()?.into_iter().filter(starts_here).collect();
        if open.is_empty() {
            return Err(SweepError::Buried);
        }
        // a new part has no names yet, and its end is not the surface that stopped it
        let first = Solid::side_by_side(&open)?.with_names(Vec::new());
        let end = PrismEnd::of(&first, height, way, far)?;
        // what is missing at the start lies in the material, and a surface may also come down to
        // the start at its edge
        let is_whole = end.area >= whole.volume() / far * (1.0 - 1e-6);
        if !is_whole || end.least <= SPECK {
            return Err(SweepError::Buried);
        }
        let least = end.least + into.min(0.0);
        if least <= SPECK {
            return Err(SweepError::TooLarge);
        }
        if into == 0.0 {
            return Ok(first);
        }
        let out = end.moved_on(&first, way * into, height);
        if into > 0.0 {
            // all that was added has to lie in the material
            let left = unless_empty(out.cut(solid))?.ok_or(SweepError::TooLarge)?;
            // a volume would hide a thin end behind a long prism, so each corner of the rest has to
            // be one of the way up to there
            let way_up = first.nearby();
            let is_added = |&p: &V3| (way_up.nearest(p) - p).len() > TOUCH;
            if left.points().iter().any(is_added) {
                return Err(SweepError::TooLarge);
            }
        } else {
            // it may stand on the solid, but not touch it anywhere above that
            let above = Plane::new(
                self.plane.origin() + way * (least.min(LOOK_ABOVE) / 2.0),
                self.plane.x(),
                self.plane.normal(),
            )?;
            let rest = unless_empty(out.intersect(&out.half_space(above)?))?;
            let rest = rest.ok_or(SweepError::TooLarge)?;
            if rest.closest_points(solid)?.distance <= TOUCH {
                return Err(SweepError::TooLarge);
            }
        }
        Ok(out)
    }
}

/// The surface where a prism ends, which all lies above its start
struct PrismEnd {
    /// The faces at the start of the prism, which stay where they are
    starts: Table<FaceNumber, bool>,
    /// How large those are
    area: f64,
    /// The lowest place of the end
    least: f64,
}

impl PrismEnd {
    /// Each triangle is a part of the start, of a wall or of the end
    fn of(
        first: &Solid,
        height: impl Fn(V3) -> f64,
        way: V3,
        far: f64,
    ) -> Result<Self, SweepError> {
        let mut end = Self {
            starts: Table::filled(first.face_count(), false),
            area: 0.0,
            least: far,
        };
        for t in first.triangles() {
            let heights = first.triangle(t).map(&height);
            let low = heights.into_iter().fold(far, f64::min);
            let high = heights.into_iter().fold(0.0, f64::max);
            if high > far - 0.5 {
                return Err(SweepError::Missed);
            }
            let normal = first.normal(t);
            let lean = normal.unit().dot(way);
            if lean < -UPRIGHT {
                if high > LEVEL {
                    return Err(SweepError::Hidden);
                }
                end.starts[first.face_numbers()[t]] = true;
                end.area += normal.len() / 2.0;
            } else if lean > UPRIGHT {
                end.least = end.least.min(low);
            }
        }
        Ok(end)
    }

    /// The prism with its end moved on, while the start stays
    fn moved_on(&self, first: &Solid, on: V3, height: impl Fn(V3) -> f64) -> Solid {
        let points = first
            .points()
            .map(|&p| if height(p) <= LEVEL { p } else { p + on });
        let faces = first.faces();
        let mut all_above = Table::filled(faces.face_count(), true);
        for t in first.triangles() {
            let f = faces.of[t];
            if first.triangle(t).into_iter().any(|p| height(p) <= LEVEL) {
                all_above[f] = false;
            }
        }
        let shift = Affine::shift(on);
        let mut cache: HashMap<*const SurfaceSpline, Arc<SurfaceSpline>> = HashMap::new();
        let geometries = faces
            .geometries
            .numbered()
            .map(|(f, g)| {
                if self.starts[f] {
                    g.clone()
                } else {
                    match g {
                        FaceGeometry::Plain(s) => FaceGeometry::Plain(s.moved(shift)),
                        FaceGeometry::Spline(_) if all_above[f] => g
                            .moved(shift, &mut cache)
                            .unwrap_or(FaceGeometry::Plain(Surface::Free)),
                        FaceGeometry::Spline(_) => FaceGeometry::Plain(Surface::Free),
                    }
                }
            })
            .collect();
        Solid::from_sides(
            &points,
            first.weaving(),
            Some(faces.clone().with_geometries_table(geometries)),
        )
    }
}
