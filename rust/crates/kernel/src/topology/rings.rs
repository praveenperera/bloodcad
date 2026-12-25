//! Faces that go all the way around a line and leave it free, as the shoulder of a bottle does
//!
//! Their directions cancel out but for the share along the line. So the mean of the shoulder points
//! straight up, although no part of it does, and a search for what looks up must not take it

use std::collections::HashSet;
use std::f64::consts::TAU;

use super::edges::next_along;
use super::faces::Face;
use crate::ids::{Side, Table};
use crate::plane::{Axis, Direction};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::SPECK;
use crate::trig::atan2;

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
    /// Ways a face can close around a line: around its known axis, and for a torus or turned
    /// surface also around its own tube, as in a pipe bend
    fn of(f: &Face) -> (Option<Self>, Option<Self>) {
        let mean = Direction::new(f.mean()).ok();
        match f.surface() {
            Surface::Flat { .. } | Surface::Unknown { flat: true, .. } => (None, None),
            Surface::Cylinder { axis, .. } | Surface::Cone { axis, .. } => {
                (Some(Self::Line(axis)), None)
            }
            Surface::Torus { axis, .. } | Surface::Turned { axis, .. } => {
                (Some(Self::Line(axis)), mean.map(Self::Way))
            }
            Surface::Sphere { center, .. } => (
                mean.map(|direction| {
                    Self::Line(Axis {
                        through: center,
                        direction,
                    })
                }),
                None,
            ),
            Surface::Free | Surface::Unknown { flat: false, .. } => (mean.map(Self::Way), None),
        }
    }

    /// How often it goes around on a closed walk, counterclockwise and less clockwise
    ///
    /// Returns 0 when the walk touches the origin or steps nearly straight across it, where
    /// rounding would decide which way it went
    fn turns(self, s: &Solid, walk: &[Side]) -> i32 {
        let (Self::Line(Axis { direction, .. }) | Self::Way(direction)) = self;
        let (u, v) = direction.sides();
        let flat: Vec<(f64, f64)> = walk
            .iter()
            .map(|&h| {
                let arm = match self {
                    Self::Line(axis) => s.corner(h) - axis.through,
                    Self::Way(_) => s.normal(h.triangle()).unit(),
                };
                (arm.dot(u), arm.dot(v))
            })
            .collect();
        let len = |(x, y): (f64, f64)| (x * x + y * y).sqrt();
        let max_r = flat.iter().copied().map(len).fold(0.0_f64, f64::max);
        let least = match self {
            Self::Line(_) => (1e-4 * max_r).max(SPECK),
            Self::Way(_) => 1e-4,
        };
        if max_r <= least {
            return 0;
        }
        let mut angle = 0.0;
        for (&a, &b) in flat.iter().zip(flat.iter().cycle().skip(1)) {
            let (la, lb) = (len(a), len(b));
            if la <= least || lb <= least {
                return 0;
            }
            let dot = a.0 * b.0 + a.1 * b.1;
            let cross = a.0 * b.1 - a.1 * b.0;
            // a step within ~6 degrees of 180 crosses the origin without a reliable side
            if dot < 0.0 && cross.abs() <= 0.1 * la * lb {
                return 0;
            }
            angle += atan2(cross, dot);
        }
        (angle / TAU).round() as i32
    }
}

impl Face {
    /// Whether the face goes all the way around a line and leaves it free. `on` tells which sides
    /// lie on the border of a face
    ///
    /// Two borders then go around the line, one on each side of the face. A cap, such as a dome or
    /// the tip of a cone, has one, and a hole beside the line has none
    pub(super) fn goes_around(&self, s: &Solid, on: &Table<Side, bool>) -> bool {
        let (first, second) = Around::of(self);
        if first.is_none() && second.is_none() {
            return false;
        }
        let mut seen: HashSet<Side> = HashSet::new();
        let mut walks: Vec<Vec<Side>> = Vec::new();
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
            seen.extend(&walk);
            walks.push(walk);
        }
        if walks.len() < 2 {
            return false;
        }
        let winds = |around: Around| walks.iter().filter(|w| around.turns(s, w) != 0).count() >= 2;
        first.is_some_and(winds) || second.is_some_and(winds)
    }
}
