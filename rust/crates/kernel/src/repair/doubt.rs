//! How much of the volume the covers of holes leave open

use crate::ids::{PointId, Side};
use crate::moments::Moments;
use crate::trig::{acos, cos};
use crate::vector::{ORIGIN, V3};

use super::bench::Bench;

/// Main directions of the planes around a hole with less weight than this share of all say nothing
/// about where the planes meet. Walls that lean by less than about 0.2 degrees count as parallel, as
/// the rounding of a file turns small triangles by that much
const PLANE_SHARE: f64 = 0.000_01;

/// How much more a roof holds than a pyramid of its height does. No roof of flat faces from the rim
/// up holds more
const RIDGE: f64 = 1.5;

/// Rounding in a file moves the meeting point of the faces by less than this share of its distance
const PEAK_SLACK: f64 = 0.01;

/// The longest way of a tube, as a multiple of the distance between its holes
const TUBE_DETOUR: f64 = 2.0;

/// The least cosine between a tube and the direction of the holes at its ends. Holes in one plane
/// have none
const TUBE_LEAN: f64 = 0.01;

/// The sine of the angle up to which a tube lies on a face
const WALL_LEAN: f64 = 0.01;

/// How far a tube may lead back over the faces around a hole of three sides, as the mean cosine
const TRIANGLE_BACK: f64 = 0.1;

/// The signed volume between `o` and a triangle
pub(super) fn wedge(o: V3, [p, q, r]: [V3; 3]) -> f64 {
    (p - o).dot((q - o).cross(r - o)) / 6.0
}

/// The highest place of the faces around a hole when they are drawn on
struct Peak {
    tip: V3,
    /// Whether all of them meet there, and not along a ridge
    sharp: bool,
}

/// A hole as another one sees it
pub(super) struct HoleShape {
    pub(super) middle: V3,
    /// Points out of the cover and is as long as the cover is large
    pub(super) area: V3,
    /// The open sides around it, those of holes within a ring too
    pub(super) sides: Vec<Side>,
}

/// The least and the most that a volume can be
#[derive(Clone, Copy)]
struct Range {
    low: f64,
    high: f64,
}

impl Range {
    fn with(self, x: f64) -> Self {
        Self {
            low: self.low.min(x),
            high: self.high.max(x),
        }
    }
}

impl Bench {
    /// How far apart the volumes are that different covers of a hole give
    ///
    /// `sides` are the open sides around the hole, those of holes within a ring too. The cover holds
    /// the triangles from `first` on
    pub(super) fn cover_doubt(
        &self,
        rim: &[PointId],
        sides: &[Side],
        first: usize,
        is_flat: bool,
    ) -> f64 {
        let o = self.rim_middle(sides);
        let cover = self.triangles.ids().skip(first);
        let volume = cover.fold(0.0, |sum, t| sum + wedge(o, self.places(t)));
        let mut range = Range {
            low: volume,
            high: volume,
        };
        // covers over the points of one flat rim are all the same
        if !is_flat {
            let all = self.cover_range(rim, o);
            range = range.with(all.low).with(all.high);
        }
        if let Some(peak) = self.meeting_point(sides, o) {
            // a cover runs along an open side the other way
            let fan = sides.iter().fold(0.0, |sum, &h| {
                sum + wedge(o, [self.at(h.after()), self.at(h), peak.tip])
            });
            let share = if peak.sharp { 1.0 } else { RIDGE };
            range = range.with(volume + (fan - volume) * share);
        }
        range.high - range.low
    }

    /// The middle of the sides, by their length
    pub(super) fn rim_middle(&self, sides: &[Side]) -> V3 {
        let (mut sum, mut length) = (ORIGIN, 0.0);
        for &h in sides {
            let (a, b) = (self.at(h), self.at(h.after()));
            let n = (b - a).len();
            sum = sum + (a + b) * (n / 2.0);
            length += n;
        }
        if length > 0.0 {
            sum * (1.0 / length)
        } else {
            self.at(sides[0])
        }
    }

    /// The least and the most volume between `o` and a cover that uses the points of the rim only
    ///
    /// Some of those covers pass through the rest of the surface, so the true range can be smaller
    fn cover_range(&self, ids: &[PointId], o: V3) -> Range {
        let n = ids.len();
        // the range over the corners i to k is at i * n + k
        let none = Range {
            low: 0.0,
            high: 0.0,
        };
        let mut of = vec![none; n * n];
        for span in 2..n {
            for i in 0..n - span {
                let k = i + span;
                let mut mine = Range {
                    low: f64::INFINITY,
                    high: f64::NEG_INFINITY,
                };
                for j in i + 1..k {
                    let own = wedge(o, [ids[i], ids[j], ids[k]].map(|p| self.points[p]));
                    let (left, right) = (of[i * n + j], of[j * n + k]);
                    mine.low = mine.low.min(left.low + right.low + own);
                    mine.high = mine.high.max(left.high + right.high + own);
                }
                of[i * n + k] = mine;
            }
        }
        of[n - 1]
    }

    /// Where the faces around a hole meet when they are drawn on across it, as close to all of them
    /// as possible
    ///
    /// Along a direction that all faces share, as between parallel walls, it stays at `o`. `None`
    /// when they meet on the side that they come from
    fn meeting_point(&self, sides: &[Side], o: V3) -> Option<Peak> {
        let mut planes = Moments::default();
        let (mut right, mut total) = (ORIGIN, 0.0);
        for &h in sides {
            let (n, from) = (self.normal_at(h), self.at(h));
            let weight = (self.at(h.after()) - from).len();
            planes.add(n, weight);
            right = right + n * (weight * n.dot(from - o));
            total += weight;
        }
        let tip = planes
            .main_axes()
            .into_iter()
            .filter(|m| m.value > PLANE_SHARE * total)
            .fold(o, |tip, m| tip + m.axis * (m.axis.dot(right) / m.value));
        let (mut ahead, mut far, mut off) = (0.0, 0.0, 0.0);
        for &h in sides {
            let side = self.at(h.after()) - self.at(h);
            let n = self.normal_at(h);
            let to = tip - (self.at(h) + side * 0.5);
            // twice the area of face between the side and the tip, less than 0 where the face has to
            // turn back. A ragged rim has such sides too, so only the sum tells
            ahead += side.cross(n).dot(to);
            far += side.len() * to.len();
            off += side.len() * to.dot(n).abs();
        }
        (ahead >= -PEAK_SLACK * far).then_some(Peak {
            tip,
            sharp: off <= PEAK_SLACK * far,
        })
    }

    /// The unit normal of the triangle that a side belongs to
    fn normal_at(&self, h: Side) -> V3 {
        self.turn_of(h.triangle()).unit()
    }

    /// For each hole, half the volume of the widest tube that could join it to another one
    ///
    /// This is an estimate. A bore that was wider inside than at both of its ends holds more. Two
    /// covers close the wall of a lost bore, or the ends of a ring with a piece missing, just as well
    /// as a tube from rim to rim does. Both holes have the same largest tube when they belong
    /// together
    pub(super) fn tunnel_doubt(&self, holes: &[HoleShape]) -> Vec<f64> {
        let mut most = vec![0.0_f64; holes.len()];
        for i in 0..holes.len() {
            for k in 0..i {
                let half = self.tunnel_volume(&holes[i], &holes[k]) / 2.0;
                most[i] = most[i].max(half);
                most[k] = most[k].max(half);
            }
        }
        most
    }

    /// The volume of a tube between two holes, or 0 when none can lead from one to the other
    ///
    /// The tube is as wide as the larger hole on its whole way, as a counterbore can be. When the
    /// holes do not look straight at each other, it runs straight out of each and turns once
    fn tunnel_volume(&self, p: &HoleShape, q: &HoleShape) -> f64 {
        let way = q.middle - p.middle;
        let length = way.len();
        let (first, last) = (p.area.len(), q.area.len());
        if length == 0.0 || first == 0.0 || last == 0.0 {
            return 0.0;
        }
        let along = way * (1.0 / length);
        // the covers look at each other or away from each other
        let (leave, arrive) = (p.area.dot(along) / first, -q.area.dot(along) / last);
        let is_facing =
            leave > TUBE_LEAN && arrive > TUBE_LEAN || leave < -TUBE_LEAN && arrive < -TUBE_LEAN;
        if !is_facing || !self.has_room(p, q, along) || !self.has_room(q, p, along * -1.0) {
            return 0.0;
        }
        let (one, other) = (acos(leave.abs().min(1.0)), acos(arrive.abs().min(1.0)));
        let way_round = cos((one - other) / 2.0) / cos((one + other) / 2.0);
        first.max(last) * length * way_round.min(TUBE_DETOUR)
    }

    /// Whether the wall of a tube to another hole can start at a hole
    ///
    /// It cannot where the faces around the hole lead straight to the other one, as the walls of a
    /// box without top and bottom do. The tube would lie on them. It can on any other face, also on
    /// one that slopes up to the hole.
    ///
    /// One lost triangle is far more common than a bore with three walls. So a hole of three sides
    /// counts only when its faces lie about square to the tube, as around a bore in a flat face
    fn has_room(&self, hole: &HoleShape, other: &HoleShape, way: V3) -> bool {
        let (mut taken, mut back, mut length) = (0.0, 0.0, 0.0);
        for &h in &hole.sides {
            let side = self.at(h.after()) - self.at(h);
            let middle = self.at(h) + side * 0.5;
            let normal = self.normal_at(h);
            let away = side.cross(normal);
            let leads_there = other.sides.iter().any(|&g| {
                let to = self.at(g) - middle;
                to.dot(normal).abs() <= WALL_LEAN * to.len() && to.dot(away) < 0.0
            });
            if leads_there {
                taken += side.len();
            }
            back -= way.dot(away);
            length += side.len();
        }
        taken < length / 2.0 && (hole.sides.len() > 3 || back < TRIANGLE_BACK * length)
    }
}
