//! The part of a wall that a tongue takes, and where it cannot follow the wall

use super::{Lap, LapError, LapSpec, height};
use crate::bounds::Bounds;
use crate::error::{ShapeError, ShapeErrorKind::OverBudget};
use crate::ids::Triangle;
use crate::offset::OffsetError;
use crate::solid::Solid;
use crate::tolerance::{REACH, Tolerance};
use crate::vector::{V3, v3};

/// The search for a place that cannot be followed ends at this many triangles
const FEW: usize = 8;

impl Lap<'_> {
    /// The part of the wall up to `depth` below the faces of the tongue
    pub(super) fn layer(&self, depth: f64) -> Result<Solid, LapError> {
        layer_below(self.wall, &self.faces, depth, self.spec.tolerance)
    }
}

/// The chosen triangles near the tongue and its room. The wall may do what it likes farther away
pub(super) fn faces_near(wall: &Solid, spec: &LapSpec<'_>) -> Result<Vec<Triangle>, LapError> {
    let depth = spec.room();
    let margin = 2.0 * depth + 1.0;
    // the room goes on for a whole gap behind the tongue, however wide that is
    let behind = margin.max(spec.gaps.tip + depth);
    let is_near = |t: &Triangle| {
        let corners = wall.triangle(*t);
        let ahead = corners.map(|p| height(spec.at, p));
        let before = corners.map(|p| height(spec.end, p));
        ahead.into_iter().fold(-REACH, f64::max) > -margin
            && before.into_iter().fold(REACH, f64::min) < behind
    };
    let chosen = spec.faces.triangles_on(wall)?.iter().copied();
    let near: Vec<Triangle> = chosen.filter(is_near).collect();
    if near.is_empty() {
        return Err(LapError::FacesMissed);
    }
    Ok(near)
}

/// The part of the wall that lies up to `depth` below its faces
pub(super) fn layer_below(
    wall: &Solid,
    faces: &[Triangle],
    depth: f64,
    tolerance: Tolerance,
) -> Result<Solid, LapError> {
    if let Some(layer) = layer_of(wall, faces, depth, tolerance)? {
        return Ok(layer);
    }
    // half of the faces after the other, until few are left that cannot be followed
    let mut left = faces.to_vec();
    while left.len() > FEW {
        let around = around(wall, &left);
        let way = longest_way(around.size());
        let half = around.center().dot(way);
        let parts: (Vec<Triangle>, Vec<Triangle>) =
            left.iter().partition(|&&t| middle(wall, t).dot(way) < half);
        let mut trouble = None;
        for part in [parts.0, parts.1] {
            let is_part = !part.is_empty() && part.len() < left.len();
            if is_part && layer_of(wall, &part, depth, tolerance)?.is_none() {
                trouble = Some(part);
                break;
            }
        }
        // where both halves work alone, the trouble is where they meet
        let Some(part) = trouble else {
            break;
        };
        left = part;
    }
    let center = around(wall, &left).center();
    let far = |t: Triangle| (middle(wall, t) - center).len();
    let best = left
        .iter()
        .copied()
        .reduce(|best, t| if far(t) < far(best) { t } else { best });
    Err(LapError::CannotFollow {
        at: best.map_or(center, |t| middle(wall, t)),
    })
}

/// The layer, or none where it cannot follow the faces
fn layer_of(
    wall: &Solid,
    faces: &[Triangle],
    depth: f64,
    tolerance: Tolerance,
) -> Result<Option<Solid>, ShapeError> {
    match wall.layer_below(&wall.choose_faces(faces)?, depth, tolerance) {
        Ok(layer) => Ok(Some(layer)),
        // out of time says nothing about the wall
        Err(OffsetError::Shape(e)) if matches!(e.kind, OverBudget(_)) => Err(e),
        Err(_) => Ok(None),
    }
}

fn longest_way(size: V3) -> V3 {
    if size.x >= size.y && size.x >= size.z {
        v3(1.0, 0.0, 0.0)
    } else if size.y >= size.z {
        v3(0.0, 1.0, 0.0)
    } else {
        v3(0.0, 0.0, 1.0)
    }
}

fn around(s: &Solid, triangles: &[Triangle]) -> Bounds {
    let middles: Vec<V3> = triangles.iter().map(|&t| middle(s, t)).collect();
    Bounds::of(&middles)
}

/// The middle of the box around a triangle
pub(super) fn middle(s: &Solid, t: Triangle) -> V3 {
    Bounds::of(&s.triangle(t)).center()
}
