//! How a hole or a shaft ends, and what stands in it

use std::f64::consts::PI;

use bloodcad_kernel::trig::{atan2, tan};
use bloodcad_kernel::{Axis, Face, RoundRow, Surface, Topology, V3};

use super::sight::{ASIDE, Frame, Passes, Sight, across};
use super::words::SAME;

/// How a hole ends
#[derive(Clone, Copy)]
pub(super) enum Mouth {
    /// On material. A shaft is shut where the body goes on
    Shut,
    /// With room behind it
    Open {
        /// Whether only a smaller opening goes on
        narrow: bool,
        /// How far, where `None` means out of the body
        free: Option<f64>,
    },
}

impl Mouth {
    /// The end that a hole is told from has the most
    pub(super) fn points(self) -> u8 {
        match self {
            Self::Shut => 0,
            Self::Open { narrow, free } => (if narrow { 1 } else { 3 }) + u8::from(free.is_none()),
        }
    }

    /// `free` counts from a place that lies `beyond` the end on the axis
    fn after(free: Option<f64>, beyond: f64, narrow: bool) -> Self {
        match free {
            Some(0.0) => Self::Shut,
            _ => Self::Open {
                narrow,
                free: free.map(|d| d + beyond),
            },
        }
    }
}

/// What stands in a hole without touching its wall
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Inside {
    /// Nothing
    Empty,
    /// Something from one end to the other, so the hole is a groove around it
    Core,
    /// Something shorter
    Post,
}

/// What is at both ends of a row and in it
#[derive(Clone, Copy)]
pub(super) struct Seen {
    pub(super) low: Mouth,
    pub(super) high: Mouth,
    pub(super) inside: Inside,
}

/// One round wall of a row
struct Wall {
    /// Where it lies along the axis
    low: f64,
    high: f64,
    /// The angles of each triangle as seen from the axis, where it starts and how far it goes on
    arcs: Vec<(f64, f64)>,
}

impl Wall {
    /// Whether it is there at an angle
    fn covers(&self, angle: f64) -> bool {
        let is_in = |&(start, long): &(f64, f64)| (angle - start).rem_euclid(2.0 * PI) <= long;
        self.arcs.iter().any(is_in)
    }

    /// The wall, if it is one of the row
    fn of(t: &Topology<'_>, row: &RoundRow, frame: Frame, face: &Face) -> Option<Self> {
        let line = |axis: Axis| {
            let (way, own) = (row.axis.vector(), axis.direction.vector());
            let gap = axis.through - row.at;
            way.cross(own).len() < 1e-4 && (gap - way * gap.dot(way)).len() < 10.0 * SAME
        };
        let (axis, radius_at): (Axis, Box<dyn Fn(f64) -> f64>) = match face.surface() {
            Surface::Cylinder {
                axis,
                radius,
                hollow,
            } if hollow == row.hollow => (axis, Box::new(move |_| radius)),
            Surface::Cone {
                axis,
                degrees,
                hollow,
            } if hollow == row.hollow => {
                let tip = frame.view(axis.through).z;
                let slope = tan(degrees * PI / 180.0);
                (axis, Box::new(move |z| slope * (z - tip).abs()))
            }
            _ => return None,
        };
        // the two ends of a slot are beside its axis
        if row.long.is_none() && !line(axis) {
            return None;
        }
        let seen = face
            .triangles()
            .iter()
            .map(|&t_| t.solid().triangle(t_).map(|p| frame.view(p)));
        let seen: Vec<[V3; 3]> = seen.collect();
        let along = || seen.iter().flatten().map(|p| p.z);
        let low = along().fold(f64::INFINITY, f64::min);
        let high = along().fold(f64::NEG_INFINITY, f64::max);
        let middle = (low + high) / 2.0;
        let is_there = middle > 0.0 && middle < row.length();
        if !is_there || (radius_at(middle) - row.radius_at(middle)).abs() > 10.0 * SAME {
            return None;
        }
        Some(Self {
            low,
            high,
            arcs: seen.iter().filter_map(arc_of).collect(),
        })
    }
}

/// The angles that a triangle covers around the axis
fn arc_of(t: &[V3; 3]) -> Option<(f64, f64)> {
    // the tip of a cone is at no angle
    let turns: Vec<f64> = t
        .iter()
        .filter(|p| p.x.abs().max(p.y.abs()) > 1e-6)
        .map(|p| atan2(p.y, p.x))
        .collect();
    let from = |&a: &f64| {
        let ahead = turns.iter().map(|b| (b - a).rem_euclid(2.0 * PI));
        (a, ahead.fold(0.0, f64::max))
    };
    // from one of them, all others lie ahead by less than half of a turn
    turns.iter().map(from).min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Sees how a row ends and whether something stands in it
pub(super) fn look(t: &Topology<'_>, row: &RoundRow) -> Seen {
    let axis = Axis {
        through: row.at,
        direction: row.axis,
    };
    let frame = Frame::around(axis);
    let long = row.length();
    let walls: Vec<Wall> = t
        .faces()
        .iter()
        .filter_map(|f| Wall::of(t, row, frame, f))
        .collect();
    // a wall on a slope starts before the place where the axis meets it
    let low = walls.iter().fold(0.0_f64, |z, w| z.min(w.low));
    let high = walls.iter().fold(long, |z, w| z.max(w.high));
    let radii = || row.steps.iter().flat_map(|s| [s.from, s.to]);
    let widest = radii().fold(0.0, f64::max);
    let sight = Sight::along(t.solid(), frame, widest);
    let beyond = 0.01_f64.min((high - low) / 4.0);
    let angles: Vec<f64> = (0..8)
        .map(|k| (f64::from(k) + 0.5) * PI / 4.0 + 0.04 - PI)
        .filter(|&a| is_walled(row, &walls, a))
        .collect();
    let (at_low, at_high) = (
        row.steps.first().map_or(0.0, |s| s.from),
        row.steps.last().map_or(0.0, |s| s.to),
    );
    let count = |radius: f64, along: f64| sight.count_at(&angles, 0.9 * radius, along);
    if !row.hollow {
        let end = |radius: f64, along: f64| {
            if 2 * count(radius, along) > angles.len() {
                Mouth::Shut
            } else {
                Mouth::Open {
                    narrow: false,
                    free: None,
                }
            }
        };
        return Seen {
            low: end(at_low, low - beyond),
            high: end(at_high, high + beyond),
            inside: Inside::Empty,
        };
    }
    let inside = match row.long {
        Some(_) => Inside::Empty,
        None => standing(row, &sight, low, high),
    };
    let start = match inside {
        // right beside the wall, as something is in the middle
        Inside::Core => angles.first().map_or(ASIDE, |&a| across(a, 0.97 * widest)),
        // where half of the circle is gone, the axis may run along the wall beside it
        _ if row.around < 0.6 * 360.0 => {
            let middle = angles
                .iter()
                .fold(V3::default(), |sum, &a| sum + across(a, 1.0));
            if middle.len() > 1e-6 {
                middle.unit() * (0.5 * at_low.min(at_high)) + ASIDE
            } else {
                ASIDE
            }
        }
        _ => ASIDE,
    };
    let is_plain = row.long.is_none() && inside == Inside::Empty;
    let end = |line: Passes, from: f64, off: f64, radius: f64, along: f64| {
        let narrow = is_plain && count(radius, along) > 0;
        Mouth::after(line.free_after(from), beyond + off, narrow)
    };
    let (ahead, back) = (sight.ahead(start), sight.ahead(start).backward());
    Seen {
        low: end(back, beyond - low, -low, at_low, low - beyond),
        high: end(ahead, high + beyond, high - long, at_high, high + beyond),
        inside,
    }
}

/// Whether every step of the row has its wall at an angle
fn is_walled(row: &RoundRow, walls: &[Wall], angle: f64) -> bool {
    let mut start = 0.0;
    row.steps.iter().all(|s| {
        let (from, to) = (start, start + s.length);
        start = to;
        let is_own = |w: &&Wall| {
            let middle = (w.low + w.high) / 2.0;
            middle > from && middle < to
        };
        walls.iter().filter(is_own).any(|w| w.covers(angle))
    })
}

/// What stands in a hole, as seen at three heights
fn standing(row: &RoundRow, sight: &Sight, low: f64, high: f64) -> Inside {
    let is_there = |share: &&f64| {
        let along = low + **share * (high - low);
        let radius = row.radius_at(along);
        sight.stands_at(along, radius - (0.02 * radius).max(0.03))
    };
    match [0.1, 0.5, 0.9].iter().filter(is_there).count() {
        0 => Inside::Empty,
        3 => Inside::Core,
        _ => Inside::Post,
    }
}
