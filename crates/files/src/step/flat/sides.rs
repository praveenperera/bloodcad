//! Whether the sides of a face keep apart from each other

use feruscad_kernel::{PointId, V2};

use super::{APART, Walk, steps_of};

/// A side of a face in its plane, with its corners
#[derive(Clone, Copy)]
struct FaceSide {
    a: V2,
    b: V2,
    from: PointId,
    to: PointId,
}

fn gap_to_side(p: V2, a: V2, b: V2) -> f64 {
    let d = b - a;
    let n = d.dot(d);
    let t = if n > 0.0 {
        ((p - a).dot(d) / n).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance_to(a + d * t)
}

impl FaceSide {
    fn low(&self) -> f64 {
        self.a.x.min(self.b.x)
    }

    fn high(&self) -> f64 {
        self.a.x.max(self.b.x)
    }

    fn is_near(&self, p: V2) -> bool {
        gap_to_side(p, self.a, self.b) < APART
    }

    /// Whether two sides cross, or come closer than [`APART`] anywhere but at a corner that both
    /// have
    fn touches(&self, o: &Self) -> bool {
        let (low, high) = (self.a.y.min(self.b.y), self.a.y.max(self.b.y));
        if low > o.a.y.max(o.b.y) + APART || o.a.y.min(o.b.y) > high + APART {
            return false;
        }
        let has = |p: PointId| p == o.from || p == o.to;
        let mine = match (has(self.from), has(self.to)) {
            (true, true) => return true,
            (true, false) => self.b,
            (false, true) => self.a,
            (false, false) => return self.crosses(o),
        };
        let theirs = if o.from == self.from || o.from == self.to {
            o.b
        } else {
            o.a
        };
        o.is_near(mine) || self.is_near(theirs)
    }

    /// The same for sides without a common corner
    fn crosses(&self, o: &Self) -> bool {
        let (d, e) = (self.b - self.a, o.b - o.a);
        let parts =
            |d: V2, from: V2, p: V2, q: V2| (d.cross(p - from) > 0.0) != (d.cross(q - from) > 0.0);
        parts(d, self.a, o.a, o.b) && parts(e, o.a, self.a, self.b)
            || o.is_near(self.a)
            || o.is_near(self.b)
            || self.is_near(o.a)
            || self.is_near(o.b)
    }
}

/// A corner beside the first two sides of a face that touch each other. Each walk comes with the
/// places of its corners
pub(super) fn touching<'a>(walks: impl Iterator<Item = (&'a Walk, &'a [V2])>) -> Option<PointId> {
    let mut sides: Vec<FaceSide> = Vec::new();
    for (walk, places) in walks {
        let ends = places.iter().zip(places.iter().cycle().skip(1));
        for ((from, to), (&a, &b)) in steps_of(walk).zip(ends) {
            if a.distance_to(b) < APART {
                return Some(from);
            }
            sides.push(FaceSide { a, b, from, to });
        }
    }
    sides.sort_by(|a, b| a.low().total_cmp(&b.low()));
    // from left to right, a side can only touch those that begin before it ends
    let mut open: Vec<FaceSide> = Vec::new();
    for s in sides {
        let left = s.low() - APART;
        open.retain(|o| o.high() >= left);
        if open.iter().any(|o| s.touches(o)) {
            return Some(s.from);
        }
        open.push(s);
    }
    None
}
