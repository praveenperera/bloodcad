//! Faces that go all the way around a line and leave it free, as the shoulder of a bottle does
//!
//! Their directions cancel out but for the share along the line. So the mean of the shoulder points
//! straight up, although no part of it does, and a search for what looks up must not take it

use std::collections::HashSet;

use super::edges::next_along;
use super::faces::Face;
use crate::ids::{Side, Table};
use crate::plane::{Axis, Direction};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::vector::V3;

/// What has to go around a line on a border of a ring
#[derive(Clone, Copy)]
enum Around {
    /// The border itself. The line of a turned surface is known, and so is that of a cap or belt of
    /// a ball, which is turned around its mean direction
    Line(Axis),
    /// The direction of the face there, since nobody knows where the line lies
    Way(Direction),
}

impl Around {
    fn of(f: &Face) -> Option<Self> {
        let mean = Direction::new(f.mean()).ok();
        match f.surface() {
            Surface::Flat { .. } | Surface::Unknown { flat: true, .. } => None,
            Surface::Cylinder { axis, .. }
            | Surface::Cone { axis, .. }
            | Surface::Torus { axis, .. }
            | Surface::Turned { axis, .. } => Some(Self::Line(axis)),
            Surface::Sphere { center, .. } => mean.map(|direction| {
                Self::Line(Axis {
                    through: center,
                    direction,
                })
            }),
            Surface::Free | Surface::Unknown { flat: false, .. } => mean.map(Self::Way),
        }
    }

    /// How often it goes around on a closed walk, counterclockwise and less clockwise
    fn turns(self, s: &Solid, walk: &[Side]) -> i32 {
        let (Self::Line(Axis { direction, .. }) | Self::Way(direction)) = self;
        let (u, v) = direction.sides();
        let arm = |h: Side| -> V3 {
            match self {
                Self::Line(axis) => s.corner(h) - axis.through,
                Self::Way(_) => s.normal(h.triangle()),
            }
        };
        let flat = |h: &Side| {
            let arm = arm(*h);
            (arm.dot(u), arm.dot(v))
        };
        let next = walk.iter().cycle().skip(1).map(flat);
        // each way over the half line along `u` counts
        walk.iter().map(flat).zip(next).fold(0, |sum, (a, b)| {
            let is_left = a.0 * b.1 - a.1 * b.0;
            let (from, to) = (a.1 >= 0.0, b.1 >= 0.0);
            sum + i32::from(!from && to && is_left > 0.0) - i32::from(from && !to && is_left < 0.0)
        })
    }
}

impl Face {
    /// Whether the face goes all the way around a line and leaves it free. `on` tells which sides
    /// lie on the border of a face
    ///
    /// Two borders then go around the line, one on each side of the face. A cap, such as a dome or
    /// the tip of a cone, has one, and a hole beside the line has none
    pub(super) fn goes_around(&self, s: &Solid, on: &Table<Side, bool>) -> bool {
        let Some(around) = Around::of(self) else {
            return false;
        };
        let mut seen: HashSet<Side> = HashSet::new();
        let mut borders = 0;
        for h in self.triangles().iter().flat_map(|t| t.sides()) {
            if !on[h] || !seen.insert(h) {
                continue;
            }
            let mut walk = vec![h];
            let mut at = next_along(s, on, h);
            while at != h {
                walk.push(at);
                at = next_along(s, on, at);
            }
            borders += usize::from(around.turns(s, &walk) != 0);
            if borders == 2 {
                return true;
            }
            seen.extend(walk);
        }
        false
    }
}
