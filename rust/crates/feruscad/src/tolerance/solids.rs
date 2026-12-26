//! What a stack measures on the solids of two parts

use std::collections::HashMap;

use feruscad_kernel::trig::tan;
use feruscad_kernel::{
    self as kernel, FaceNumber, Id, Limit, Meeting, Side, Solid, Triangle, V3, closest_on_triangle,
    v3,
};

use crate::part::Part;

/// How far the facets of a shape that curves both ways can lie off it, in mm, by what the shapes of
/// the kernel promise
const CURVED: f64 = 0.02;

/// Surfaces that come this close count as meeting, in mm
const MEETING: f64 = 1e-5;

/// How far a face may lie from the shape that it stands for
#[derive(Clone, Copy, Debug)]
struct FaceError {
    /// How far its facets cut into a curve or stand out of it
    chord: f64,
    /// How far its points are off, from a grid or the digits of a file
    points: f64,
    /// The way in which its facets are exact, which a cylinder has along its axis
    exact_along: Option<V3>,
}

/// The faces of a solid with their errors
pub(super) struct Facets(HashMap<usize, FaceError>);

impl Facets {
    pub(super) fn of(solid: &Solid) -> Self {
        let mut found: HashMap<usize, FaceError> = HashMap::new();
        for (row, (corners, &face)) in solid.places().zip(solid.face_numbers()).enumerate() {
            let surface = solid.surface(face);
            let chord = chord_error(solid, surface, corners, Triangle::new(row));
            let points = solid.grid_error(face)
                + match surface {
                    Some(kernel::Surface::Unknown { within, .. }) => within,
                    _ => 0.0,
                };
            let exact_along = match surface {
                Some(kernel::Surface::Cylinder { axis, .. }) => Some(axis.direction.vector()),
                _ => None,
            };
            found
                .entry(face.index())
                .and_modify(|own| own.chord = own.chord.max(chord))
                .or_insert(FaceError {
                    chord,
                    points,
                    exact_along,
                });
        }
        Self(found)
    }

    fn at(&self, face: FaceNumber) -> FaceError {
        self.0[&face.index()]
    }

    /// The most that any face is off, in any direction
    pub(super) fn most(&self) -> f64 {
        let each = self.0.values().map(|own| own.chord + own.points);
        each.fold(0.0, f64::max)
    }
}

/// How far a facet lies from the surface that it follows
fn chord_error(
    solid: &Solid,
    surface: Option<kernel::Surface>,
    corners: [V3; 3],
    triangle: Triangle,
) -> f64 {
    match surface {
        Some(kernel::Surface::Flat { .. } | kernel::Surface::Unknown { .. }) => 0.0,
        Some(kernel::Surface::Cylinder { axis, radius, .. }) => {
            let way = axis.direction.vector();
            let seen = corners.map(|p| beside(p - axis.through, way));
            let nearest = (0..3)
                .map(|i| to_segment(seen[i], seen[(i + 1) % 3]))
                .fold(f64::INFINITY, f64::min);
            let farthest = seen.map(V3::len).into_iter().fold(0.0, f64::max);
            (radius - nearest).abs().max((farthest - radius).abs())
        }
        Some(kernel::Surface::Sphere { center, radius, .. }) => {
            let nearest = closest_on_triangle(center, corners).distance_to(center);
            let farthest = corners.map(|p| p.distance_to(center));
            let farthest = farthest.into_iter().fold(0.0, f64::max);
            (radius - nearest).abs().max((farthest - radius).abs())
        }
        _ => CURVED.max(turn_error(solid, triangle)),
    }
}

/// How far a curve can rise over a facet, from how much its neighbors on the same face turn away
///
/// A stretch can leave facets that are coarser than those that the kernel makes
fn turn_error(solid: &Solid, triangle: Triangle) -> f64 {
    let faces = solid.face_numbers();
    let each = triangle.sides().into_iter().filter_map(|side: Side| {
        let other = solid.pair()[side].triangle();
        if faces[other] != faces[triangle] {
            return None;
        }
        let (own, next) = (solid.normal(triangle), solid.normal(other));
        let turn = feruscad_kernel::trig::atan2(own.cross(next).len(), own.dot(next));
        let points = solid.points();
        let at = |s: Side| points[solid.corners()[s]];
        let (start, end) = (at(side), at(side.after()));
        let tip = at(side.after().after());
        let along = (end - start).unit();
        let across = beside(tip - start, along).len();
        Some(across / 2.0 * tan((turn / 2.0).min(1.5)))
    });
    each.fold(0.0, f64::max)
}

/// The part of a vector at right angles to a direction
pub(super) fn beside(v: V3, way: V3) -> V3 {
    v - way * way.dot(v)
}

/// The distance from the origin to a segment, which may be a point
fn to_segment(a: V3, b: V3) -> f64 {
    let along = b - a;
    let long = along.dot(along);
    if long == 0.0 {
        return a.len();
    }
    let share = (-a.dot(along) / long).clamp(0.0, 1.0);
    (a + along * share).len()
}

/// How far a solid reaches along a direction
#[derive(Clone, Copy, Debug)]
pub(super) struct Support {
    /// The place on its facets that reaches farthest
    pub(super) at: V3,
    /// How far that is
    pub(super) reach: f64,
    /// The shape behind the facets reaches at least this far
    pub(super) least: f64,
    /// It reaches no farther than this
    pub(super) most: f64,
}

pub(super) fn support(solid: &Solid, facets: &Facets, way: V3) -> Support {
    let mut found = Support {
        at: v3(0.0, 0.0, 0.0),
        reach: f64::NEG_INFINITY,
        least: f64::NEG_INFINITY,
        most: f64::NEG_INFINITY,
    };
    for (corners, &face) in solid.places().zip(solid.face_numbers()) {
        let error = facets.at(face);
        let chord = match error.exact_along {
            Some(along) => error.chord * beside(way, along).len(),
            None => error.chord,
        };
        for p in corners {
            let reach = p.dot(way);
            if reach > found.reach {
                found.reach = reach;
                found.at = p;
            }
            found.least = found.least.max(reach - error.points);
            found.most = found.most.max(reach + error.points + chord);
        }
    }
    found
}

/// How two solids lie to each other
#[derive(Clone, Copy, Debug)]
pub(super) enum Apart {
    /// Proven apart, with the nearest points
    Gap { first: V3, second: V3 },
    /// They touch or share material
    Meet(V3),
    /// Nothing can tell
    Unclear,
}

pub(super) fn apart(a: &Solid, b: &Solid) -> Result<Apart, Limit> {
    let near = a.closest_points(b)?;
    if near.distance <= MEETING {
        return Ok(Apart::Meet(near.first));
    }
    if a.gap_to(b)?.is_some() {
        return Ok(Apart::Gap {
            first: near.first,
            second: near.second,
        });
    }
    // surfaces that do not meet can still lie inside of the other solid
    Ok(match a.meeting(b)? {
        Meeting::Overlaps { .. } => Apart::Meet(near.first),
        Meeting::Apart { .. } | Meeting::Unclear => Apart::Unclear,
    })
}

/// The two ends of the round faces around an axis, or none where the solid has no such face
pub(super) fn round_ends(solid: &Solid, axis: kernel::Axis) -> Option<[V3; 2]> {
    let way = axis.direction.vector();
    let is_around = |own: kernel::Axis| {
        own.direction.vector().cross(way).len() <= 1e-6
            && beside(own.through - axis.through, way).len() <= 1e-4
    };
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for (corners, &face) in solid.places().zip(solid.face_numbers()) {
        let own = match solid.surface(face) {
            Some(kernel::Surface::Cylinder { axis, .. } | kernel::Surface::Cone { axis, .. }) => {
                axis
            }
            _ => continue,
        };
        if is_around(own) {
            for p in corners {
                let at = (p - axis.through).dot(way);
                low = low.min(at);
                high = high.max(at);
            }
        }
    }
    (low <= high).then(|| [low, high].map(|at| axis.through + way * at))
}

/// Which way is up for a part in the finished object while it prints, or none for one that is cut
/// into pieces
pub(super) fn up_of(part: &Part) -> Option<V3> {
    if part.cut().is_some() {
        return None;
    }
    let options = part.options();
    // a turn that keeps lengths is undone by the rows of its matrix
    let [x, y, z, _] = options.print.0.columns();
    let modeled = v3(x.z, y.z, z.z);
    Some(options.place.0.vector(modeled).unit())
}
