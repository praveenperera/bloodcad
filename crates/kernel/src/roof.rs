//! Roofs over drawings, whose sides all rise alike

use std::f64::consts::PI;

use crate::drawing::Drawing;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{BadAngle, Nothing},
};
use crate::ids::{PointId, Table};
use crate::region::Region;
use crate::solid::Draft;
use crate::solid::Solid;
use crate::sweep::Soup;
use crate::tolerance::{SPECK, Tolerance};
use crate::trig;
use crate::vector::{V3, v3};

mod shrink;

use shrink::shrink_away;

/// Slopes of a roof, in degrees from level. Beyond them a roof is a sheet or a tower
const SLOPES: std::ops::RangeInclusive<f64> = 1.0..=89.0;

/// A stretch where sides of an outline met while all of them moved in at the same speed
///
/// The height of a point is its distance from the sides that met there
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkeletonLine {
    /// Where it begins
    pub from: V3,
    /// Where it ends, at the same height or above
    pub to: V3,
}

impl Drawing {
    /// A roof over every profile, with one slope per side that rises by `degrees` from level
    ///
    /// Holes work as well, and get slopes that rise away from them. The eaves lie at height 0.
    /// Fails with `BadAngle` for a slope outside of 1 to 89 degrees
    pub fn roof(&self, degrees: f64, tolerance: Tolerance) -> Result<Solid, ShapeError> {
        if !SLOPES.contains(&degrees) {
            return Err(BadAngle.into());
        }
        let slope = trig::tan(degrees * PI / 180.0);
        let roofs = self
            .regions(tolerance)?
            .iter()
            .map(|flat| roof_over(flat, slope))
            .collect::<Result<Vec<_>, _>>()?;
        if let [only] = roofs.as_slice() {
            return Ok(only.clone());
        }
        Solid::side_by_side(&roofs)
    }

    /// The lines that the corners of every profile draw while all sides move in at the same speed.
    /// brepjs calls this `computeStraightSkeleton`
    pub fn straight_skeleton(
        &self,
        tolerance: Tolerance,
    ) -> Result<Vec<Vec<SkeletonLine>>, ShapeError> {
        self.regions(tolerance)?
            .iter()
            .map(|flat| Ok(shrink_away(flat)?.lines))
            .collect()
    }
}

fn roof_over(flat: &Region, slope: f64) -> Result<Solid, ShapeError> {
    let swept = shrink_away(flat)?;
    let points: Table<PointId, V3> = swept.places.map(|p| v3(p.x, p.y, p.z * slope));
    let mut soup = Soup::of(points);
    for strip in swept.strips {
        soup.triangle(strip);
    }
    for [a, b, c] in flat.triangles()? {
        soup.triangle([c, b, a]);
    }
    let raw = soup.into_unnamed_solid()?;
    // every slope comes in strips, one per meeting of corners on the way up
    let all = Table::filled(raw.triangle_count(), true);
    let tidy = Draft::from(raw).cleaned(&all, SPECK)?.ok_or(Nothing)?;
    tidy.solid.proven()
}
