//! What a stack measures on the solids of two parts

use feruscad_kernel::{self as kernel, Limit, Meeting, Solid, V3, v3};

use super::facets::Facets;
use crate::part::{Make, Part, Stock};

/// Surfaces that come this close count as meeting, in mm
pub(super) const MEETING: f64 = 1e-5;

/// The part of a vector at right angles to a direction
pub(super) fn beside(v: V3, way: V3) -> V3 {
    v - way * way.dot(v)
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

impl Support {
    /// The same after everything moved on along the direction
    pub(super) fn farther(self, by: f64) -> Self {
        Self {
            at: self.at,
            reach: self.reach + by,
            least: self.least + by,
            most: self.most + by,
        }
    }

    /// How far two solids reach together
    pub(super) fn or_farther(self, other: Self) -> Self {
        let farther = if other.reach > self.reach {
            other
        } else {
            self
        };
        Self {
            least: self.least.max(other.least),
            most: self.most.max(other.most),
            ..farther
        }
    }
}

pub(super) fn support(solid: &Solid, facets: &Facets, way: V3) -> Support {
    let mut found = Support {
        at: v3(0.0, 0.0, 0.0),
        reach: f64::NEG_INFINITY,
        least: f64::NEG_INFINITY,
        most: facets.most_along(solid, way),
    };
    for (&p, off) in solid.points().iter().zip(facets.off()) {
        let reach = p.dot(way);
        if reach > found.reach {
            found.reach = reach;
            found.at = p;
        }
        found.least = found.least.max(reach - off);
    }
    found
}

/// How two solids lie to each other
#[derive(Clone, Copy, Debug)]
pub(super) enum Apart {
    /// Proven apart, with the nearest points
    Gap { first: V3, second: V3 },
    /// Their facets meet to within MEETING
    Meet(V3),
    /// Their facets enclose some shared material
    Overlap(V3),
    /// Nothing can tell
    Unclear,
}

pub(super) fn apart(a: &Solid, b: &Solid) -> Result<Apart, Limit> {
    let near = a.closest_points(b)?;
    if near.distance > 0.0 && near.distance <= MEETING {
        return Ok(Apart::Meet(near.first));
    }
    if near.distance > MEETING && a.gap_to(b)?.is_some() {
        return Ok(Apart::Gap {
            first: near.first,
            second: near.second,
        });
    }
    // surfaces that do not meet can still lie inside of the other solid
    Ok(match a.meeting(b)? {
        Meeting::Overlaps { .. } => Apart::Overlap(near.first),
        _ if near.distance <= MEETING => Apart::Meet(near.first),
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

/// The print direction in the assembly, absent for reference parts and separately printed pieces
pub(super) fn up_of(part: &Part) -> Option<V3> {
    let Stock::Printed(printed) = part.stock() else {
        return None;
    };
    if matches!(printed.make, Make::Split { .. }) {
        return None;
    }
    let options = &printed.options;
    // a turn that keeps lengths is undone by the rows of its matrix
    let [x, y, z, _] = options.print.0.columns();
    let modeled = v3(x.z, y.z, z.z);
    Some(options.place.0.vector(modeled).unit())
}
