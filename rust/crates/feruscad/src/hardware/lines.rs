//! Where straight lines run through a part, measured around the axis of a fastener

use feruscad_kernel::{self as kernel, V2, V3, v2, v3};

/// The part of a line that lies in material, in mm along it
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stretch {
    pub(super) from: f64,
    pub(super) to: f64,
}

impl Stretch {
    pub(super) fn length(self) -> f64 {
        self.to - self.from
    }

    pub(super) fn holds(self, at: f64) -> bool {
        (self.from..=self.to).contains(&at)
    }

    /// What of it lies between two places
    pub(super) fn within(self, from: f64, to: f64) -> Option<Self> {
        let own = Self {
            from: self.from.max(from),
            to: self.to.min(to),
        };
        (own.to > own.from).then_some(own)
    }
}

/// What a fastener reaches of a part, in its own frame: the axis is z, and its head is up
pub(super) struct Lines {
    /// Every triangle that a level line can meet between the lowest and the highest one
    level: Vec<[V3; 3]>,
    /// Every triangle that an upright line can meet close to the axis
    upright: Vec<[V3; 3]>,
}

impl Lines {
    /// Prepares for level lines between two heights, and for upright ones up to a distance from the
    /// axis
    pub(super) fn new(
        solid: &kernel::Solid,
        frame: kernel::Plane,
        heights: [f64; 2],
        far: f64,
    ) -> Self {
        let own = |p: V3| {
            let p = p - frame.origin();
            v3(
                p.dot(frame.x().vector()),
                p.dot(frame.y().vector()),
                p.dot(frame.normal().vector()),
            )
        };
        let mut lines = Self {
            level: Vec::new(),
            upright: Vec::new(),
        };
        for triangle in solid.places() {
            let t = triangle.map(own);
            let [a, b, c] = t;
            let (low, high) = (a.low(b).low(c), a.high(b).high(c));
            if low.z <= heights[1] && high.z >= heights[0] {
                lines.level.push(t);
            }
            if low.x <= far && high.x >= -far && low.y <= far && high.y >= -far {
                lines.upright.push(t);
            }
        }
        lines
    }

    /// The material along the axis at a place beside it, from below to above
    pub(super) fn upright(&self, at: V2) -> Vec<Stretch> {
        along(&self.upright, |p| v3(p.x - at.x, p.y - at.y, p.z))
    }

    /// The material outward from the axis at a height, from the inside to the outside
    pub(super) fn outward(&self, way: V2, height: f64) -> Vec<Stretch> {
        let mut found = along(&self.level, |p| {
            v3(
                p.y * way.x - p.x * way.y,
                p.z - height,
                p.x * way.x + p.y * way.y,
            )
        });
        found.retain_mut(|own| {
            own.from = own.from.max(0.0);
            own.to > own.from
        });
        found
    }
}

/// The material along the third axis of a frame, on the line where the other two are zero
fn along(triangles: &[[V3; 3]], frame: impl Fn(V3) -> V3) -> Vec<Stretch> {
    let mut cuts = Vec::new();
    for t in triangles {
        let t = t.map(&frame);
        // both triangles of an edge judge it the same way, so none is counted twice or missed
        let mut is_met = false;
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let is_rising = a.y < b.y || a.y == b.y && a.x < b.x;
            let (p, q) = if is_rising { (a, b) } else { (b, a) };
            if (p.y > 0.0) != (q.y > 0.0) && 0.0 < p.x - (q.x - p.x) * p.y / (q.y - p.y) {
                is_met = !is_met;
            }
        }
        let n = (t[1] - t[0]).cross(t[2] - t[0]);
        if is_met && n.z != 0.0 {
            cuts.push(t[0].z + (t[0].x * n.x + t[0].y * n.y) / n.z);
        }
    }
    cuts.sort_by(f64::total_cmp);
    let (pairs, _) = cuts.as_chunks::<2>();
    pairs
        .iter()
        .map(|&[from, to]| Stretch { from, to })
        .collect()
}

/// Evenly spread ways around the axis. They start off the world axes, where the corners of a part
/// often lie
pub(super) fn ways(count: usize) -> impl Iterator<Item = V2> + Clone {
    (0..count).map(move |k| way(360.0 * (k as f64 + 0.37) / count as f64))
}

/// The way at an angle in degrees
pub(super) fn way(degrees: f64) -> V2 {
    let (sin, cos) = kernel::trig::sin_cos_degrees(degrees);
    v2(cos, sin)
}
