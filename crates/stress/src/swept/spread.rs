//! Measures the wall of a tube against the solid that it was made from

use feruscad_kernel::{Solid, V3};

use super::{CHORD, End};
use crate::shells::tree::{Triangle, TriangleTree, double_area, foot_on, normal};

/// How straight the old face must lie behind a place, as a cosine, so that the nearest place is as
/// far as the wall is thick
const BEHIND: f64 = 0.99;

/// How different a new face may look from the old one that it was moved from, as a cosine. Only a
/// wall that twists turns on past a corner
const ALIKE: f64 = 0.9;

/// Two faces that turn by less than this, 15 degrees, stand for one curve, as a cosine
const SHARP: f64 = 0.966;

/// Triangles smaller than this, as twice their area, have no direction worth a look
const NO_AREA: f64 = 1e-9;

/// About so many triangles are looked at. A large mesh takes no longer than a small one
const LOOKS: usize = 1500;

/// What the facets of both faces may be off
const SLACK: f64 = 0.02 + 2.0 * CHORD;

/// Where a wall misses its thickness the most, in mm
#[derive(Clone, Copy, Debug, Default)]
pub struct TubeMiss {
    /// By how much
    pub by: f64,
    /// Where, or nowhere
    pub at: Option<V3>,
}

impl TubeMiss {
    fn add(&mut self, by: f64, at: V3) {
        // a distance that is no number counts as the largest
        if by > self.by || by.is_nan() {
            *self = Self { by, at: Some(at) };
        }
    }
}

/// How far the wall of a tube is off
#[derive(Clone, Copy, Debug, Default)]
pub struct TubeSpread {
    /// How much thinner than asked for it is
    pub thin: TubeMiss,
    /// How much thicker it is
    pub thick: TubeMiss,
    /// How much thicker at places without an old face straight behind them, as beside a sharp
    /// corner
    pub corner: TubeMiss,
    /// How many places were measured
    pub places: usize,
}

/// Which side of the outline a wall lies on
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TubeSide {
    /// Inside of it
    Inside,
    /// Around it
    Around,
}

/// An edge between two faces that stays sharp when a wall is made
struct SharpEdge {
    ends: [V3; 2],
    /// How much farther than the wall is thick two faces beside this edge meet when they move
    farther: f64,
}

/// A wall and the solid that it lies along
pub struct TubeWall<'a> {
    /// The whole shape without a passage
    full: TriangleTree,
    /// The way that each of its triangles looks. One without an area looks nowhere
    looks: Vec<Option<V3>>,
    edges: Vec<SharpEdge>,
    /// The planes in which it stops
    ends: &'a [End],
    side: TubeSide,
    wall: f64,
}

/// All triangles of a solid
pub(super) fn triangles_of(s: &Solid) -> Vec<Triangle> {
    s.triangles().map(|t| s.triangle(t)).collect()
}

/// The point of a segment that is closest to a place
fn foot_between([from, to]: [V3; 2], p: V3) -> V3 {
    let way = to - from;
    from + way * ((p - from).dot(way) / way.dot(way)).clamp(0.0, 1.0)
}

impl End {
    /// How many of the points lie in this plane
    fn holds(self, points: &[V3]) -> usize {
        let is_on = |p: &&V3| (**p - self.at).dot(self.way).abs() < 1e-6;
        points.iter().filter(is_on).count()
    }
}

impl<'a> TubeWall<'a> {
    /// A wall of this thickness, in mm
    pub fn new(full: &Solid, ends: &'a [End], side: TubeSide, wall: f64) -> Self {
        let triangles = triangles_of(full);
        let has_area = |t: Triangle| double_area(t) >= NO_AREA;
        Self {
            looks: triangles
                .iter()
                .map(|&t| has_area(t).then(|| normal(t)))
                .collect(),
            edges: sharp_edges(full, ends),
            full: TriangleTree::new(triangles),
            ends,
            side,
            wall,
        }
    }

    /// Says what is wrong with a tube, and with its open ends
    ///
    /// `spare` is how much thicker its wall may be, as a share of it
    pub fn fault(&self, tube: &Solid, spare: f64) -> Option<String> {
        let triangles = triangles_of(tube);
        if let Some(why) = self.ends.iter().find_map(|&e| {
            let most = match self.side {
                TubeSide::Inside => 2.0 * (1.0 + spare) * self.wall + SLACK,
                // sharp corners of a wall around an outline are farther out, by any amount
                TubeSide::Around => f64::INFINITY,
            };
            self.rim_fault(&triangles, e, most)
        }) {
            return Some(why);
        }
        let found = self.spread(tube);
        if found.places == 0 {
            return Some("no wall to measure".into());
        }
        let limits = [
            (found.thin, 0.01, "thinner"),
            (found.thick, spare, "thicker"),
            // the guide allows a tenth where surfaces fold
            (found.corner, 0.1, "thicker beside a corner"),
        ];
        limits.into_iter().find_map(|(miss, most, how)| {
            let is_right = miss.by <= most * self.wall + SLACK;
            (!is_right).then(|| {
                let TubeMiss { by, at } = miss;
                format!("a wall of {} is {how} by {by} at {at:?}", self.wall)
            })
        })
    }

    /// Says why an end of a tube is not flat or has another wall than it should
    fn rim_fault(&self, tube: &[Triangle], end: End, most: f64) -> Option<String> {
        // the outline of the full shape in the end plane
        let full = self.full.triangles.iter();
        let outline: Vec<[V3; 2]> = full
            .filter(|&&t| end.holds(&t) == 2)
            .flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]])
            .filter(|side| end.holds(side) == 2)
            .collect();
        let gap = |p: V3| {
            let feet = outline
                .iter()
                .map(|&side| (foot_between(side, p) - p).len());
            feet.fold(f64::INFINITY, f64::min)
        };
        let level = tube.iter().filter(|&&t| end.holds(&t) == 3).flatten();
        let inner: Vec<(V3, f64)> = level
            .map(|&p| (p, gap(p)))
            .filter(|&(_, gap)| !self.is_old_face(gap))
            .collect();
        if inner.len() < 3 {
            return Some(format!("an end at {:?} that is not flat", end.at));
        }
        // level, a wall that leans is wider than square to its surface, twice as wide at 60
        // degrees. Outlines that twist by a quarter turn in 10 mm lean by that much
        let is_right = |gap: f64| gap >= 0.99 * self.wall - SLACK && gap <= most;
        let wrong = inner.into_iter().find(|&(_, gap)| !is_right(gap))?;
        Some(format!(
            "a rim of {} and not {} at {:?}",
            wrong.1, self.wall, wrong.0
        ))
    }

    /// Whether something this far from the full shape is a face that was there before
    fn is_old_face(&self, gap: f64) -> bool {
        gap < 0.2 * self.wall && gap < 4.0 * CHORD
    }

    /// Whether a place is so close to an end that the wall there is not all around it
    fn is_near_end(&self, p: V3) -> bool {
        let mut ends = self.ends.iter();
        ends.any(|e| (p - e.at).dot(e.way).abs() < 1.5 * self.wall)
    }

    /// Measures from many places on the new face of a tube to the solid that it was made from
    pub fn spread(&self, tube: &Solid) -> TubeSpread {
        let mut out = TubeSpread::default();
        let triangles = triangles_of(tube);
        for &t in triangles.iter().step_by(triangles.len() / LOOKS + 1) {
            if double_area(t) < 1e-12 {
                continue;
            }
            let middle = (t[0] + t[1] + t[2]) * (1.0 / 3.0);
            // long triangles reach far from their middle
            let places = t.map(|corner| middle + (corner - middle) * 0.9);
            for p in [middle].into_iter().chain(places) {
                self.measure(p, normal(t), &mut out);
            }
        }
        out
    }

    fn measure(&self, p: V3, own: V3, out: &mut TubeSpread) {
        let Some(near) = self.full.nearest(p) else {
            out.thin.add(f64::INFINITY, p);
            return;
        };
        let (gap, wall) = (near.gap, self.wall);
        // the face that was there before, and the ends, whose own faces are nearer
        if self.is_old_face(gap) || self.is_near_end(p) {
            return;
        }
        out.places += 1;
        // the way that the old face looks here, and from the new face to it
        let (old, back) = match self.side {
            TubeSide::Inside => (own * -1.0, own * -1.0),
            TubeSide::Around => (own, own * -1.0),
        };
        let foot = foot_on(p, self.full.triangles[near.on]);
        if gap <= wall {
            out.thin.add(wall - gap, p);
        // on the other side of a corner, the far side of the passage can be the nearest
        } else if (foot - p).dot(back) > BEHIND * gap {
            out.thick.add(gap - wall, p);
        // the search through all faces is slow
        } else if gap - wall > out.corner.by {
            out.corner.add(self.thickness_at(old, p, gap) - wall, p);
        }
    }

    /// How far a place on the new face is from the old face that it was moved from
    ///
    /// Both faces of a wall stay sharp where the path or the outline has a corner, so there their
    /// edges are farther apart than the wall is thick, and the nearest place says nothing. So as
    /// far from a sharp edge as two walls can meet, this measures to the planes of the old faces
    /// that look about like the new one, also past the edge where they end. Of these it takes the
    /// one that fits the wall best, as nothing tells which one was moved. So beside a sharp edge
    /// this can miss an error, and nowhere else
    fn thickness_at(&self, old: V3, p: V3, gap: f64) -> f64 {
        let wall = self.wall;
        let mut reach: f64 = 0.0;
        for e in &self.edges {
            // at a corner of the outline on a corner of the path, up to three edges as sharp as
            // this one add up
            let far = e.farther * e.farther * e.farther * wall;
            if (foot_between(e.ends, p) - p).len() <= far {
                reach = reach.max(far);
            }
        }
        let mut best = gap;
        for (&t, look) in self.full.triangles.iter().zip(&self.looks) {
            let Some(look) = look.filter(|look| look.dot(old) > ALIKE) else {
                continue;
            };
            let far = (p - t[0]).dot(look).abs();
            if (far - wall).abs() < (best - wall).abs() && (foot_on(p, t) - p).len() <= reach {
                best = far;
            }
        }
        best
    }
}

/// The edges that stay sharp when a wall is made, so not those around the ends
fn sharp_edges(full: &Solid, ends: &[End]) -> Vec<SharpEdge> {
    let mut out = Vec::new();
    for (h, &other) in full.pair().numbered() {
        let (one, two) = (full.triangle(h.triangle()), full.triangle(other.triangle()));
        if h > other || double_area(one) < NO_AREA || double_area(two) < NO_AREA {
            continue;
        }
        let cos = normal(one).dot(normal(two));
        let side = [h, h.after()].map(|h| full.points()[full.corners()[h]]);
        // the edge around an end is where the wall stops
        let is_rim = ends.iter().any(|e| e.holds(&side) == 2);
        if cos <= SHARP && !is_rim {
            out.push(SharpEdge {
                ends: side,
                farther: (2.0 / (1.0 + cos).max(1e-3)).sqrt(),
            });
        }
    }
    out
}
