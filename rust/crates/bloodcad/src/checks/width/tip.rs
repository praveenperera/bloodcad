//! Wedges, of which only the tip is too thin

use bloodcad_kernel::{Plane, Solid, V2, V3, WidthAt, v2};

use super::HALF_LAYER;

/// How finely a stroke is followed away from its cut, in mm
const TIP_STEP: f64 = 0.01;

/// A wedge loses at least this much width per mm on its way to its end, which are 8 degrees between
/// its sides. A wall that loses less is too thin over several mm
const TIP_CLOSES: f64 = 0.14;

/// More than this from one step to the next is something else beside the stroke, in mm
const TIP_JUMP: f64 = 0.1;

/// Where a face passes through an upright picture of a stroke. There, x is across the stroke and y
/// away from the cut
#[derive(Clone, Copy)]
struct Side {
    a: V2,
    b: V2,
    /// Whether the material ends there towards +x
    leaves: bool,
}

/// The material between two sides at one height
#[derive(Clone, Copy)]
struct Room {
    from: f64,
    to: f64,
}

impl Room {
    fn width(self) -> f64 {
        self.to - self.from
    }

    fn middle(self) -> f64 {
        (self.from + self.to) / 2.0
    }
}

/// Where a stroke ends or is wide enough, by the way from its cut, and its width there
#[derive(Clone, Copy)]
struct Followed {
    far: f64,
    width: f64,
}

/// Whether a stroke in a cut is part of a wedge, as the one that is left between two strokes of a
/// letter in a wall
///
/// Such a wedge is as wide as a stroke has to be a little farther on, and closes quickly the other
/// way, so only its tip is too thin. The steps of `goes_on` cannot tell, as they find the wall
/// behind the letter. A foot on the bed is no tip, since the part stands on it
pub(super) fn runs_out(solid: &Solid, plane: Plane, stroke: WidthAt, least: f64) -> bool {
    let at = plane.to_world(stroke.at);
    let up = plane.normal().vector();
    let reach = least / TIP_CLOSES;
    let near = faces_near(solid, at, reach + least);
    // the circle in the stroke can touch the front of the wall too, and the place can lie on the
    // border to what is behind. Across a stroke there is as much material as it is wide
    ways_across(&near, at, up, stroke.width)
        .into_iter()
        .any(|across| {
            let along = up.cross(across);
            [0.0, 0.25, -0.25].into_iter().any(|aside| {
                let place = at + along * (aside * stroke.width);
                let sides = sides_in(&near, place, across, up, along);
                let Some(room) = room_at(&sides, 0.0, 0.0) else {
                    return false;
                };
                let wedge = Wedge {
                    sides: &sides,
                    room,
                    least,
                    reach,
                };
                (room.width() - stroke.width).abs() <= 0.1 * stroke.width
                    && [1.0, -1.0]
                        .into_iter()
                        .any(|way| wedge.is_tip(way, at.z, up.z))
            })
        })
}

/// What may be a wedge, cut where it is too thin
struct Wedge<'a> {
    sides: &'a [Side],
    /// The stroke in the cut
    room: Room,
    /// How wide a stroke has to be
    least: f64,
    /// How far to follow it
    reach: f64,
}

impl Wedge<'_> {
    /// Whether the stroke is wide enough soon on one side of its cut, and closes quickly on the
    /// other, which `way` points to
    fn is_tip(&self, way: f64, height: f64, rise: f64) -> bool {
        let (Some(opens), Some(ends)) = (self.follow(-way), self.follow(way)) else {
            return false;
        };
        opens.width >= self.least
            && ends.width <= 1.01 * self.room.width()
            && height + way * ends.far * rise >= HALF_LAYER
            && self.least - ends.width >= TIP_CLOSES * (opens.far + ends.far)
    }

    /// Follows the stroke up for a `way` of 1 and down for -1, until it is wide enough or nothing
    /// is left. None if it goes on beyond `reach`
    fn follow(&self, way: f64) -> Option<Followed> {
        let mut last = Followed {
            far: 0.0,
            width: self.room.width(),
        };
        let mut before = self.room.middle();
        let mut middle = before;
        while last.far < self.reach {
            let far = last.far + TIP_STEP;
            // a wedge may lean to one side
            let Some(room) = room_at(self.sides, 2.0 * middle - before, way * far) else {
                return Some(last);
            };
            let width = room.width();
            if width > last.width + TIP_JUMP {
                return Some(last);
            }
            last = Followed { far, width };
            if width >= self.least {
                return Some(last);
            }
            before = middle;
            middle = room.middle();
        }
        None
    }
}

/// The material around a place in the picture. None when that is in the air or has no side close by
fn room_at(sides: &[Side], x: f64, y: f64) -> Option<Room> {
    // the nearest side each way, with whether the material ends there towards +x
    let mut left: Option<(f64, bool)> = None;
    let mut right: Option<(f64, bool)> = None;
    for s in sides {
        if (s.a.y > y) == (s.b.y > y) {
            continue;
        }
        let here = s.a.x + (s.b.x - s.a.x) * (y - s.a.y) / (s.b.y - s.a.y);
        if here > x {
            if right.is_none_or(|r| here < r.0) {
                right = Some((here, s.leaves));
            }
        } else if left.is_none_or(|l| here > l.0) {
            left = Some((here, s.leaves));
        }
    }
    match (left, right) {
        (Some((from, false)), Some((to, true))) => Some(Room { from, to }),
        _ => None,
    }
}

/// The corners of the faces that come this close to a place
fn faces_near(solid: &Solid, at: V3, reach: f64) -> Vec<[V3; 3]> {
    let misses = |[a, b, c]: [f64; 3], middle: f64| {
        a.min(b).min(c) > middle + reach || a.max(b).max(c) < middle - reach
    };
    let is_near = |face: &[V3; 3]| {
        !(misses(face.map(|p| p.x), at.x)
            || misses(face.map(|p| p.y), at.y)
            || misses(face.map(|p| p.z), at.z))
    };
    solid.places().filter(is_near).collect()
}

/// The ways within a cut from the middle of a stroke to the sides that its circle touches
fn ways_across(faces: &[[V3; 3]], at: V3, up: V3, width: f64) -> Vec<V3> {
    let mut out: Vec<V3> = Vec::new();
    for &f in faces {
        let Some([a, b]) = crossing(f, at, up) else {
            continue;
        };
        let line = b - a;
        let t = if line.dot(line) > 0.0 {
            (-a.dot(line) / line.dot(line)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let way = a + line * t;
        let far = way.len();
        if far == 0.0 || far > 0.51 * width {
            continue;
        }
        let unit = way * (1.0 / far);
        // both sides of a stroke give the same way, but for its sign
        if !out.iter().any(|w| w.dot(unit).abs() > 0.999) {
            out.push(unit);
        }
    }
    out
}

/// Where a face passes through the plane at a place, seen from that place
fn crossing(face: [V3; 3], at: V3, normal: V3) -> Option<[V3; 2]> {
    let [a, b, c] = face;
    let mut ends = [(a, b), (b, c), (c, a)].into_iter().filter_map(|(a, b)| {
        let (h, i) = ((a - at).dot(normal), (b - at).dot(normal));
        ((h > 0.0) != (i > 0.0)).then(|| a + (b - a) * (h / (h - i)) - at)
    });
    Some([ends.next()?, ends.next()?])
}

fn sides_in(faces: &[[V3; 3]], at: V3, across: V3, up: V3, along: V3) -> Vec<Side> {
    let sides = faces.iter().filter_map(|&f| {
        let [a, b] = crossing(f, at, along)?.map(|p| v2(p.dot(across), p.dot(up)));
        let leaves = (f[1] - f[0]).cross(f[2] - f[0]).dot(across) > 0.0;
        Some(Side { a, b, leaves })
    });
    sides.collect()
}
