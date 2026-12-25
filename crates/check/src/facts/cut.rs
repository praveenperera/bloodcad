//! Cuts through a surface, as closed lines

use rustc_hash::FxHashMap;

use super::asked::Frame;
use super::shape::Shape;
use crate::point::Point;
use crate::text::brief;
use crate::tree::Tree;

/// A place in a cut, in the two directions of its frame
pub(super) type Spot = [f64; 2];

/// Outlines that are smaller than this, in mm2, are specks where a plane grazes a rounding
const LEAST_AREA: f64 = 1e-3;

/// A closed line in a cut. Around a hole the area is below zero
pub(super) struct Loop {
    /// At least one
    pub points: Vec<Spot>,
    pub area: f64,
    pub low: Spot,
    pub high: Spot,
}

/// A circle that lies closest to some places, and how far these are from it at most
#[derive(Clone, Copy)]
pub(super) struct Ring {
    pub middle: Spot,
    pub radius: f64,
    pub off: f64,
}

/// An edge of the mesh by the numbers of its corners, the smaller one first
type Edge = (u32, u32);

/// One piece of a cut, from one edge of the mesh to the next
struct Piece {
    to: Edge,
    from_at: Point,
    /// The piece that begins at the same edge and is taken after this one
    after: Option<usize>,
}

impl Tree {
    /// The cut square to the way of a frame, `up` mm along it. A corner in the plane counts as above it
    fn loops(&self, f: &Frame, up: f64) -> Vec<Loop> {
        let level = f.at.dot(f.way) + up;
        let mut first: FxHashMap<Edge, usize> = FxHashMap::default();
        let mut pieces: Vec<Piece> = Vec::new();
        let mut order: Vec<Edge> = Vec::new();
        self.search(
            |b| {
                // the corner of the box that lies farthest along the way, and the one that lies nearest
                let (mut far, mut near) = (0.0, 0.0);
                for k in 0..3 {
                    let (l, h) = (
                        b.low.part(k) * f.way.part(k),
                        b.high.part(k) * f.way.part(k),
                    );
                    far += l.max(h);
                    near += l.min(h);
                }
                !(far < level - 1e-9 || near > level + 1e-9)
            },
            |_, t| {
                let h = t.at.map(|p| p.dot(f.way) - level);
                let (mut from, mut to) = (None, None);
                for i in 0..3 {
                    let j = (i + 1) % 3;
                    if (h[i] >= 0.0) == (h[j] >= 0.0) {
                        continue;
                    }
                    // both triangles at an edge have to find the same place on it
                    let (l, m) = if t.ids[i] < t.ids[j] { (i, j) } else { (j, i) };
                    let key = (t.ids[l], t.ids[m]);
                    if h[i] >= 0.0 {
                        from = Some((key, t.at[l].along(t.at[m] - t.at[l], h[l] / (h[l] - h[m]))));
                    } else {
                        to = Some(key);
                    }
                }
                if let (Some((key, from_at)), Some(to)) = (from, to) {
                    let after = first.insert(key, pieces.len());
                    pieces.push(Piece { to, from_at, after });
                    order.push(key);
                }
            },
        );
        // a frame whose two directions are mirrored turns the lines around
        let side = if f.u.cross(f.v).dot(f.way) < 0.0 {
            -1.0
        } else {
            1.0
        };
        let mut out = Vec::new();
        for start in order {
            loop {
                let mut points = Vec::new();
                let mut key = start;
                while let Some(at) = first.remove(&key) {
                    let p = &pieces[at];
                    if let Some(next) = p.after {
                        first.insert(key, next);
                    }
                    let q = p.from_at - f.at;
                    points.push([q.dot(f.u), q.dot(f.v)]);
                    key = p.to;
                }
                let Some(whole) = Loop::new(points, side) else {
                    break;
                };
                if whole.area.abs() >= LEAST_AREA {
                    out.push(whole);
                }
            }
        }
        out
    }
}

impl Loop {
    fn new(points: Vec<Spot>, side: f64) -> Option<Self> {
        let &start = points.first()?;
        let mut sum = 0.0;
        let (mut low, mut high) = (start, start);
        for (i, &p) in points.iter().enumerate() {
            let q = points[(i + 1) % points.len()];
            sum += (p[0] - start[0]) * (q[1] - start[1]) - (p[1] - start[1]) * (q[0] - start[0]);
            low = [low[0].min(p[0]), low[1].min(p[1])];
            high = [high[0].max(p[0]), high[1].max(p[1])];
        }
        Some(Self {
            points,
            area: side * sum / 2.0,
            low,
            high,
        })
    }

    pub(super) fn is_hole(&self) -> bool {
        self.area < 0.0
    }

    pub(super) fn middle(&self) -> Spot {
        [
            (self.low[0] + self.high[0]) / 2.0,
            (self.low[1] + self.high[1]) / 2.0,
        ]
    }

    /// What shape an outline has, for a message
    pub(super) fn describe(&self, f: &Frame) -> String {
        if self.points.len() >= 8
            && let Some(r) = Ring::of(&self.points)
            && r.off < 0.03 * r.radius + 0.02
        {
            return format!(
                "d {} at {}",
                brief(2.0 * r.radius),
                f.place(r.middle[0], r.middle[1])
            );
        }
        let m = self.middle();
        let (wide, high) = (
            brief(self.high[0] - self.low[0]),
            brief(self.high[1] - self.low[1]),
        );
        format!(
            "an outline {wide} x {high} mm around {}",
            f.place(m[0], m[1])
        )
    }
}

impl Ring {
    /// The circle with the least squares of how far it misses, after Kåsa
    pub(super) fn of(points: &[Spot]) -> Option<Self> {
        if points.len() < 3 {
            return None;
        }
        let n = points.len() as f64;
        let (mut mx, mut my) = (0.0, 0.0);
        for p in points {
            mx += p[0] / n;
            my += p[1] / n;
        }
        let (mut xx, mut xy, mut yy, mut xz, mut yz, mut z) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for p in points {
            let (x, y) = (p[0] - mx, p[1] - my);
            let r2 = x * x + y * y;
            xx += x * x;
            xy += x * y;
            yy += y * y;
            xz += x * r2;
            yz += y * r2;
            z += r2;
        }
        let spread: f64 = xx * yy - xy * xy;
        if spread.abs() < 1e-12 {
            return None;
        }
        let (a, b) = (
            (xz * yy - yz * xy) / (2.0 * spread),
            (yz * xx - xz * xy) / (2.0 * spread),
        );
        let radius = (a * a + b * b + z / n).sqrt();
        let off = points.iter().fold(0.0_f64, |off, p| {
            let (x, y) = (p[0] - mx - a, p[1] - my - b);
            off.max(((x * x + y * y).sqrt() - radius).abs())
        });
        Some(Self {
            middle: [mx + a, my + b],
            radius,
            off,
        })
    }
}

impl Shape<'_> {
    /// The cut square to the way of a frame, `up` mm along it
    pub(super) fn loops(&self, f: &Frame, up: f64) -> Vec<Loop> {
        self.solids
            .iter()
            .flat_map(|s| s.tree.loops(f, up))
            .collect()
    }
}
