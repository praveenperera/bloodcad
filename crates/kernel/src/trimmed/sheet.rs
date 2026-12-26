//! Free surfaces that are rolled out flat, and the places on them nearest to a point

use super::curve::halved;
use super::surface::{SurfacePlace, SurfaceSpline};
use super::way::{Both, Way};
use super::work::Work;
use crate::ids::PointId;
use crate::nearest::closest_on_triangle;
use crate::tolerance::{LEVEL, Tolerance};
use crate::trig::atan2;
use crate::vector::{V2, V3, v2};

/// A free surface with what it takes to roll it out flat and to find places on it
///
/// Its u becomes the `x` of the flat surface and its v the `y`, each stretched evenly. Where one of
/// its sides is a single point, a pole, that is an end of v
#[derive(Clone, Debug)]
pub(super) struct SplineSheet {
    spline: SurfaceSpline,
    /// 1 if u cross v points to the outside, and otherwise -1
    turn: f64,
    low: V2,
    high: V2,
    /// How long one of u and one of v are on the flat surface
    scale: V2,
    /// Whether the surface meets itself at the two ends of u and of v
    pub(super) closed: Both<bool>,
    pub(super) poles: Poles,
    /// Places all over the surface, a row of v for each u
    us: Vec<f64>,
    vs: Vec<f64>,
    grid: Vec<V3>,
    /// Numbers of u and of v so close that no bump hides between them
    every: Both<Vec<f64>>,
}

/// The point at the low and at the high end of v if there is only one
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Poles {
    pub(super) low: Option<V3>,
    pub(super) high: Option<V3>,
}

impl Poles {
    fn is_empty(self) -> bool {
        self.low.is_none() && self.high.is_none()
    }
}

/// Where small steps towards a point led
struct Settled {
    at: V2,
    /// How far the place is from the point, in mm
    far: f64,
    /// Whether no step leads nearer. Not so when they ran out on the way
    has_ended: bool,
}

/// Sides of a surface that are this close, in mm, are one line or one point
pub(super) const SHEET_SAME: f64 = 1e-5;

/// An edge misses its surface by less than this, in mm, or another part of the surface is meant
const SHEET_MISS: f64 = 1e-4;

/// How long a row of places is, and how many facets it takes
#[derive(Clone, Copy)]
struct RowSize {
    long: f64,
    count: f64,
}

impl RowSize {
    /// The length of a row, and how many facets it takes to follow how the surface turns along it,
    /// at least 1
    ///
    /// A twisted surface turns along lines that are straight, and wants more facets there too
    fn of(row: impl Iterator<Item = SurfacePlace> + Clone, t: Tolerance) -> Self {
        let (mut long, mut count) = (0.0, 0.0);
        for (a, b) in row.clone().zip(row.skip(1)) {
            let step = b.at.distance_to(a.at);
            long += step;
            let (a, b) = (a.by_u.cross(a.by_v), b.by_u.cross(b.by_v));
            // a direction that is none makes no angle
            let angle = atan2(a.cross(b).len(), a.dot(b));
            count += (angle * step / (8.0 * t.chord)).sqrt().max(angle / t.step);
        }
        Self {
            long,
            count: count.max(1.0),
        }
    }

    fn most(rows: impl Iterator<Item = Self>) -> Self {
        let none = Self {
            long: 0.0,
            count: 1.0,
        };
        rows.fold(none, |a, b| Self {
            long: a.long.max(b.long),
            count: a.count.max(b.count),
        })
    }
}

impl SplineSheet {
    pub(super) fn new(spline: &SurfaceSpline, outward: bool, t: Tolerance) -> Self {
        let turn = if outward { 1.0 } else { -1.0 };
        let s = Self::seen(spline.clone(), turn, t);
        if !s.poles.is_empty() {
            return s;
        }
        let other = Self::seen(spline.swapped(), -turn, t);
        if other.poles.is_empty() { s } else { other }
    }

    fn seen(spline: SurfaceSpline, turn: f64, t: Tolerance) -> Self {
        let [us, vs] = spline.stops();
        let spots = spline.places(&us, &vs);
        let grid: Vec<V3> = spots.iter().map(|s| s.at).collect();
        let (n, m) = (us.len(), vs.len());
        let low = v2(spline.u().low(), spline.v().low());
        let high = v2(spline.u().high(), spline.v().high());
        let every = Both {
            x: spline.u().parted(spline.u().degree() + 1),
            y: spline.v().parted(spline.v().degree() + 1),
        };
        let is_same = |a: V3, b: V3| a.distance_to(b) <= SHEET_SAME;
        let (first, last) = (grid[0], grid[m - 1]);
        let sides: Vec<[V3; 2]> = every
            .x
            .iter()
            .map(|&u| [low.y, high.y].map(|v| spline.at(u, v).at))
            .collect();
        let closed = Both {
            x: every
                .y
                .iter()
                .all(|&v| is_same(spline.at(low.x, v).at, spline.at(high.x, v).at)),
            y: sides.iter().all(|&[a, b]| is_same(a, b)),
        };
        let poles = Poles {
            low: sides.iter().all(|s| is_same(s[0], first)).then_some(first),
            high: sides.iter().all(|s| is_same(s[1], last)).then_some(last),
        };
        // a facet as wide and as tall as the tolerance lets it be becomes about square
        let along = RowSize::most((0..m).map(|j| RowSize::of((0..n).map(|i| spots[i * m + j]), t)));
        let across =
            RowSize::most((0..n).map(|i| RowSize::of((0..m).map(|j| spots[i * m + j]), t)));
        let side = (along.long / along.count).min(across.long / across.count);
        let scale = v2(
            side * along.count / (high.x - low.x),
            side * across.count / (high.y - low.y),
        );
        Self {
            spline,
            turn,
            low,
            high,
            scale,
            closed,
            poles,
            us,
            vs,
            grid,
            every,
        }
    }

    pub(super) fn flat(&self, uv: V2) -> V2 {
        v2(
            self.turn * self.scale.x * (uv.x - self.low.x),
            self.scale.y * (uv.y - self.low.y),
        )
    }

    pub(super) fn unflat(&self, at: V2) -> V2 {
        v2(
            self.low.x + self.turn * at.x / self.scale.x,
            self.low.y + at.y / self.scale.y,
        )
    }

    /// Where the high end of v lies on the flat surface
    pub(super) fn top(&self) -> f64 {
        self.flat(self.high).y
    }

    /// The length once around on the flat surface, or none where the surface has ends
    pub(super) fn period(&self, way: Way) -> Option<f64> {
        let long = match way {
            Way::X => self.scale.x * (self.high.x - self.low.x),
            Way::Y => self.scale.y * (self.high.y - self.low.y),
        };
        self.closed[way].then_some(long)
    }

    /// The place inside of a flat triangle where the surface is farthest from the facet between
    /// `corners`, if that is more than `most`. It only looks where the surface can have a bump of
    /// its own, and in the middle
    pub(super) fn hidden(&self, [a, b, c]: [V2; 3], corners: [V3; 3], most: f64) -> Option<V2> {
        let size = (b - a).cross(c - a);
        let has_size = size > 0.0;
        if !has_size {
            return None;
        }
        let [p, q, r] = [a, b, c].map(|at| self.unflat(at));
        let us = numbers_between(
            &self.every.x,
            p.x.min(q.x).min(r.x),
            p.x.max(q.x).max(r.x),
            self.closed.x,
        );
        let (mut best, mut found) = (most, None);
        let mut look = |uv: V2, at: V2, [x, y]: [f64; 2]| {
            let there = self.at(uv).at;
            let facet = corners[0] * (1.0 - x - y) + corners[1] * x + corners[2] * y;
            // the same place on the facet can be to the side of the nearest one
            if there.distance_to(facet) <= best {
                return;
            }
            let far = there.distance_to(closest_on_triangle(there, corners));
            if far > best {
                (best, found) = (far, Some(at));
            }
        };
        // a surface that bends both ways can rise in the middle although it keeps to the three sides
        let middle = (a + b + c) * (1.0 / 3.0);
        look(self.unflat(middle), middle, [1.0 / 3.0; 2]);
        for u in us {
            // only the part of the row that is inside
            let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
            for (from, to) in [(p, q), (q, r), (r, p)] {
                if (from.x - u) * (to.x - u) > 0.0 {
                    continue;
                }
                let ends = if from.x == to.x {
                    [from.y, to.y]
                } else {
                    [from.y + (to.y - from.y) * (u - from.x) / (to.x - from.x); 2]
                };
                for v in ends {
                    low = low.min(v);
                    high = high.max(v);
                }
            }
            for v in numbers_between(&self.every.y, low, high, self.closed.y) {
                let at = self.flat(v2(u, v));
                let (x, y) = ((at - a).cross(c - a) / size, (b - a).cross(at - a) / size);
                if x < 0.0 || y < 0.0 || x + y > 1.0 {
                    continue;
                }
                look(v2(u, v), at, [x, y]);
            }
        }
        found
    }

    /// Places beyond an end go on at the other one if the surface is closed there, and otherwise
    /// stop at the end
    fn kept(&self, uv: V2) -> V2 {
        v2(
            kept_within(uv.x, self.low.x, self.high.x, self.closed.x),
            kept_within(uv.y, self.low.y, self.high.y, self.closed.y),
        )
    }

    pub(super) fn at(&self, uv: V2) -> SurfacePlace {
        let p = self.kept(uv);
        self.spline.at(p.x, p.y)
    }

    /// The direction that the outside is in, or none where the surface has no direction
    pub(super) fn normal(&self, uv: V2) -> Option<V3> {
        self.faced(uv).1
    }

    /// A place on the surface and the direction that the outside is in there
    pub(super) fn faced(&self, uv: V2) -> (V3, Option<V3>) {
        let at = self.kept(uv);
        let spot = self.spline.at(at.x, at.y);
        if let Some(n) = self.spline.direction(spot) {
            return (spot.at, Some(n * self.turn));
        }
        // at a pole u leads nowhere, so a place a little beside it tells the direction
        let middle = (self.low + self.high) * 0.5;
        let out = [1e-6, 1e-3].into_iter().find_map(|by| {
            let aside = if self.poles.is_empty() {
                (middle.x - at.x) * by
            } else {
                0.0
            };
            let near = self.spline.at(at.x + aside, at.y + (middle.y - at.y) * by);
            self.spline.direction(near)
        });
        (spot.at, out.map(|n| n * self.turn))
    }

    /// Whether all places with this v are one point
    fn is_pole(&self, v: f64) -> bool {
        (v <= self.low.y && self.poles.low.is_some())
            || (v >= self.high.y && self.poles.high.is_some())
    }

    /// The place on the surface nearest to a point. `near` is a guess, such as the place of the
    /// point before it
    pub(super) fn nearest(&self, p: V3, near: Option<V2>) -> V2 {
        let mut best = (self.low, f64::INFINITY);
        if let Some(uv) = near {
            let found = self.settled(p, uv);
            best = (found.at, found.far);
            // steps that ran out can end near the point too, but short of the nearest place
            if found.has_ended && found.far <= SHEET_MISS {
                return found.at;
            }
        }
        let (n, m) = (self.us.len(), self.vs.len());
        let far: Vec<f64> = self.grid.iter().map(|q| q.distance_to(p)).collect();
        let mut starts: Vec<(f64, usize)> = Vec::new();
        for i in 0..n {
            for j in 0..m {
                let k = i * m + j;
                let own = far[k];
                // a pole is one place for every u, so it neither tells where to start nor hides the
                // row beside it
                if i > 0 && self.is_pole(self.vs[j]) {
                    continue;
                }
                let is_least = (i == 0 || own <= far[k - m])
                    && (i + 1 == n || own <= far[k + m])
                    && (j == 0 || self.is_pole(self.vs[j - 1]) || own <= far[k - 1])
                    && (j + 1 == m || self.is_pole(self.vs[j + 1]) || own <= far[k + 1]);
                if is_least {
                    starts.push((own, k));
                }
            }
        }
        starts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for &(_, k) in starts.iter().take(6) {
            let found = self.settled(p, v2(self.us[k / m], self.vs[k % m]));
            if found.far < best.1 {
                best = (found.at, found.far);
            }
        }
        best.0
    }

    /// The nearest place that small steps from `from` lead to
    ///
    /// One that lies on a side as far as anybody can tell is put there exactly, so a straight side
    /// stays straight
    fn settled(&self, p: V3, from: V2) -> Settled {
        let Settled {
            at: uv,
            far,
            has_ended,
        } = self.stepped(p, from);
        let spot = self.at(uv);
        let onto = |x: f64, low: f64, high: f64, by: V3| {
            let room = LEVEL / by.len().max(1e-9);
            if x - low <= room {
                low
            } else if high - x <= room {
                high
            } else {
                x
            }
        };
        let at = v2(
            onto(uv.x, self.low.x, self.high.x, spot.by_u),
            onto(uv.y, self.low.y, self.high.y, spot.by_v),
        );
        Settled { at, far, has_ended }
    }

    fn stepped(&self, p: V3, from: V2) -> Settled {
        let mut uv = self.kept(from);
        let mut spot = self.at(uv);
        let mut far = spot.at.distance_to(p);
        let mut damp = 0.0;
        let ended = |at, far| Settled {
            at,
            far,
            has_ended: true,
        };
        for _ in 0..60 {
            let away = p - spot.at;
            let (a, b, c) = (
                spot.by_u.dot(spot.by_u),
                spot.by_u.dot(spot.by_v),
                spot.by_v.dot(spot.by_v),
            );
            let (g, h) = (spot.by_u.dot(away), spot.by_v.dot(away));
            // an end that the step would lead over holds its direction, and at a pole u leads
            // nowhere
            let holds_u = self.is_pole(uv.y)
                || spot.by_u.len() * (self.high.x - self.low.x) <= 1e-9
                || !self.closed.x
                    && ((uv.x <= self.low.x && g <= 0.0) || (uv.x >= self.high.x && g >= 0.0));
            let holds_v = !self.closed.y
                && ((uv.y <= self.low.y && h <= 0.0) || (uv.y >= self.high.y && h >= 0.0));
            let (a1, c1) = (a * (1.0 + damp) + 1e-300, c * (1.0 + damp) + 1e-300);
            let size = a1 * c1 - b * b;
            let by = match (holds_u, holds_v) {
                (true, true) => return ended(uv, far),
                (true, false) => v2(0.0, h / c1),
                (false, true) => v2(g / a1, 0.0),
                (false, false) if size > 1e-14 * a1 * c1 => {
                    v2((g * c1 - h * b) / size, (h * a1 - g * b) / size)
                }
                (false, false) => v2(g / (2.0 * a1), h / (2.0 * c1)),
            };
            let next = self.kept(uv + by);
            let there = self.at(next);
            let left = there.at.distance_to(p);
            if left <= far + 1e-13 {
                let step = there.at.distance_to(spot.at);
                (uv, spot, far) = (next, there, left);
                damp = if damp < 1e-6 { 0.0 } else { damp * 0.1 };
                if step <= 1e-11 {
                    return ended(uv, far);
                }
            } else {
                damp = (damp * 10.0).max(1e-3);
                if damp > 1e12 {
                    return ended(uv, far);
                }
            }
        }
        Settled {
            at: uv,
            far,
            has_ended: false,
        }
    }

    /// New points on a cut along the surface between two places of the flat one, where it bends. At
    /// least one
    pub(super) fn seam(&self, way: Way, line: f64, ends: [f64; 2], w: &mut Work) -> Vec<PointId> {
        let [from, to] = ends;
        let at = |part: f64| {
            let place = way.place(line, from + (to - from) * part);
            self.at(self.unflat(place)).at
        };
        let stops = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0].map(|i| i / 8.0);
        halved(at, &stops, w.tolerance, usize::MAX)
            .into_iter()
            .map(|p| w.points.push(p))
            .collect()
    }
}

fn kept_within(x: f64, low: f64, high: f64, closed: bool) -> f64 {
    if x >= low && x <= high {
        x
    } else if closed {
        x - (high - low) * ((x - low) / (high - low)).floor()
    } else {
        x.max(low).min(high)
    }
}

/// Those of the rising numbers that lie from `low` to `high`. A closed row starts anew behind its
/// last one
fn numbers_between(row: &[f64], low: f64, high: f64, closed: bool) -> Vec<f64> {
    let (first, last) = (row[0], row[row.len() - 1]);
    let mut out = Vec::new();
    let mut turn = if closed {
        ((low - first) / (last - first)).floor()
    } else {
        0.0
    };
    loop {
        let by = turn * (last - first);
        let from = row.partition_point(|x| x + by < low);
        out.extend(
            row[from..]
                .iter()
                .map(|x| x + by)
                .take_while(|&x| x <= high),
        );
        turn += 1.0;
        if !closed || first + turn * (last - first) > high {
            return out;
        }
    }
}
