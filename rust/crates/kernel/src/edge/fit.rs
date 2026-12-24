//! Fits the circle of a round, or the width of a flat, to the cut of a plane through two faces

use crate::vector::V2;

/// The two places where a cross-section of an edge starts and ends, and the middle of the ball
#[derive(Clone, Copy, Debug)]
pub(super) struct Touch {
    pub(super) a: V2,
    pub(super) b: V2,
    pub(super) center: V2,
}

/// One straight piece of a trail in the cross-section
#[derive(Clone, Copy, Debug)]
struct Stride {
    from: V2,
    along: V2,
    length: f64,
    is_first: bool,
    is_last: bool,
}

impl Stride {
    fn at(self, distance: f64) -> V2 {
        self.from + self.along * distance
    }

    /// How far a place along the piece lies past one of its ends
    fn past(self, place: f64) -> f64 {
        (0.0 - place).max(place - self.length).max(0.0)
    }

    /// Whether a place lies past an end where no other piece goes on
    fn is_off(self, place: f64, room: f64) -> bool {
        place < -room && self.is_first || place > self.length + room && self.is_last
    }
}

/// The straight pieces of a trail. A flat face is one piece, however its triangles divide it
fn strides(points: &[V2]) -> Vec<Stride> {
    let mut out: Vec<Stride> = Vec::new();
    for (i, pair) in points.windows(2).enumerate() {
        let is_last = i + 2 == points.len();
        let step = pair[1] - pair[0];
        let along = step * (1.0 / step.len());
        match out.last_mut() {
            Some(own) if (own.along - along).len() < 1e-9 => {
                own.length += step.len();
                own.is_last = is_last;
            }
            _ => out.push(Stride {
                from: pair[0],
                along,
                length: step.len(),
                is_first: i == 0,
                is_last,
            }),
        }
    }
    out
}

/// Fits a circle between two lines of straight pieces that leave the same corner
///
/// Nothing comes back when it does not fit on them
pub(super) fn rolling_ball(a: &[V2], b: &[V2], radius: f64) -> Option<Touch> {
    let (row, other) = (strides(a), strides(b));
    let side = if row.first()?.along.cross(other.first()?.along) > 0.0 {
        1.0
    } else {
        -1.0
    };
    let room = 1e-7 * (1.0 + radius);
    let mut best = None;
    let mut least = f64::INFINITY;
    for &p in &row {
        for &q in &other {
            let from = p.from + p.along.left() * (radius * side);
            let to = q.from + q.along.left() * (-radius * side);
            let turn = p.along.cross(q.along);
            if turn * side < 1e-9 {
                continue;
            }
            let gap = to - from;
            let u = gap.cross(q.along) / turn;
            let v = gap.cross(p.along) / turn;
            if p.is_off(u, room) || q.is_off(v, room) {
                continue;
            }
            // a little beyond a piece is fine where the next one goes on, as the ball then sits on
            // the bend
            let past = p.past(u) + q.past(v);
            if past < least - 1e-12 {
                least = past;
                best = Some(Touch {
                    a: p.at(u.clamp(0.0, p.length)),
                    b: q.at(v.clamp(0.0, q.length)),
                    center: from + p.along * u,
                });
            }
        }
    }
    best.filter(|_| least <= 0.2 * radius)
}

/// The point at a distance along a line of straight pieces
pub(super) fn walk_along(points: &[V2], distance: f64) -> Option<V2> {
    let mut rest = distance;
    for p in strides(points) {
        if rest <= p.length + 1e-7 {
            return Some(p.at(rest.min(p.length)));
        }
        rest -= p.length;
    }
    None
}
