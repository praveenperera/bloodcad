//! The sides that a part can be laid on

use crate::budget::{Limit, check_budget, step};
use crate::error::ShapeErrorKind::Degenerate;
use crate::hull::{HullError, hull_turns};
use crate::inspect_error::{InspectError, InspectErrorKind};
use crate::order::by_key;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::vector::{ORIGIN, V3, v3};

/// How many flat faces and how many faces of the hull a solid is laid on at most
const FACES_TRIED: usize = 8;

/// Directions this close to the present one are the present one, as a cosine. Rounding in a file
/// turns a face by less
const SAME_WAY: f64 = 1.0 - 1e-10;

/// Faces within about 0.1 degrees of each other lie on the bed the same way
const LIKE_WAY: f64 = 1.0 - 1.5e-6;

/// Faces of the hull within 10 degrees are the facets of one round side, and the largest stands for
/// them
const NEAR_WAY: f64 = 0.985;

/// How many sides are put together from the largest triangles of the hull, or from the largest faces
const SIDES_ADDED: usize = 256;

/// A way that something looks, with the area that does
#[derive(Clone, Copy)]
struct Side {
    outward: V3,
    area: f64,
}

/// The sides with the largest first. Equal ones keep their order
fn largest_first(sides: &[Side]) -> Vec<Side> {
    let mut order: Vec<(f64, usize)> = sides
        .iter()
        .enumerate()
        .map(|(i, side)| (-side.area, i))
        .collect();
    order.sort_by(by_key);
    order.into_iter().map(|(_, i)| sides[i]).collect()
}

/// Puts together what looks the same way, the largest side first
///
/// A scan has as many ways as triangles, so only so many are told apart. The largest pieces come
/// first, and the ones that find no room are small
fn put_together(pieces: &[Side]) -> Result<Vec<Side>, Limit> {
    let mut sides: Vec<Side> = Vec::new();
    for piece in largest_first(pieces) {
        step(sides.len())?;
        let same = sides
            .iter_mut()
            .find(|side| side.outward.dot(piece.outward) > LIKE_WAY);
        if let Some(side) = same {
            side.area += piece.area;
        } else if sides.len() < SIDES_ADDED {
            sides.push(piece);
        }
    }
    Ok(largest_first(&sides))
}

impl Solid {
    /// The directions to compare, the present one first
    pub(super) fn upward_choices(&self) -> Result<Vec<Direction>, InspectError> {
        let mut downward = vec![v3(0.0, 0.0, -1.0)];
        for n in self.hull_sides()? {
            if !downward.iter().any(|d| d.dot(n) > SAME_WAY) {
                downward.push(n);
            }
        }
        check_budget()?;
        let flat: Vec<Side> = self
            .topology()?
            .faces()
            .iter()
            .filter_map(|f| match f.surface() {
                Surface::Flat { outward, .. } => Some(Side {
                    outward: outward.vector(),
                    area: f.area(),
                }),
                _ => None,
            })
            .collect();
        for side in put_together(&flat)?.into_iter().take(FACES_TRIED) {
            // the same way over a face of the hull is measured more exactly there
            if !downward.iter().any(|d| d.dot(side.outward) > LIKE_WAY) {
                downward.push(side.outward);
            }
        }
        downward
            .into_iter()
            .map(|d| Ok(Direction::new(ORIGIN - d)?))
            .collect()
    }

    /// The ways that the largest sides of the convex hull look, the largest first
    fn hull_sides(&self) -> Result<Vec<V3>, InspectError> {
        let turns = hull_turns(self.points().as_slice()).map_err(|e| match e {
            HullError::Shape(e) => InspectError::from(e),
            HullError::Empty | HullError::Flat | HullError::NotConvex => {
                InspectErrorKind::Shape(Degenerate).into()
            }
        })?;
        let pieces: Vec<Side> = turns
            .into_iter()
            // corners on one straight line make a triangle that looks nowhere
            .filter(|turn| turn.len() > 0.0)
            .map(|turn| Side {
                outward: turn.unit(),
                area: turn.len(),
            })
            .collect();
        let mut out: Vec<V3> = Vec::new();
        for side in put_together(&pieces)? {
            if out.len() == FACES_TRIED {
                break;
            }
            if !out.iter().any(|n| n.dot(side.outward) > NEAR_WAY) {
                out.push(side.outward);
            }
        }
        Ok(out)
    }
}
