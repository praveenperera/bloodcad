//! The material between two walls, over all heights that both have

use super::sides::{Sides, Wall};
use super::{Pinch, PinchKind, SAME, ThinEnds, ThinExtent, ThinPlace, WALL};

/// How far from the end of a wall a cut goes, so that it meets no corner, in mm
const INSIDE: f64 = 1e-3;

/// How far from its lowest height a pair is asked how fast it opens, in mm
const NEARBY: f64 = 0.1;

/// The lowest height is known this well, in mm
const EXACT: f64 = 1e-7;

/// Two walls that part by many mm for each mm of height are this far apart at most where they pass each
/// other, as that height is only known to [`EXACT`]
const PASSING: f64 = 1e-3;

/// Of the heights that are left, each step of the search keeps this share
const GOLDEN: f64 = 0.618_033_988_749_894_9;

/// Thin material between two walls
#[derive(Clone, Copy, Debug)]
pub(super) struct Between {
    /// In order, as they are the key of the pair
    pub(super) walls: [Wall; 2],
    /// The heights that both have, as far as there is material between them
    pub(super) heights: [f64; 2],
    /// The least distance between them
    pub(super) least: f64,
    /// The height of that
    pub(super) lowest: f64,
    /// Whether it opens so slowly that it is a wall
    pub(super) is_wall: bool,
}

fn ordered([a, b]: [Wall; 2]) -> [Wall; 2] {
    if a <= b { [a, b] } else { [b, a] }
}

impl Between {
    /// The material between two walls, if it is thinner than `below` at some height
    pub(super) fn of(sides: &Sides<'_>, walls: [Wall; 2], below: f64) -> Option<Self> {
        let walls = ordered(walls);
        let [one, two] = walls.map(|w| sides.heights(w));
        let heights = [one[0].max(two[0]), one[1].min(two[1])];
        if heights[0] >= heights[1] {
            return None;
        }
        let width = |h: f64| sides.near(walls, h).width;
        let (mut lowest_z, mut least) = lowest(width, heights, below)?;
        let [out, other] = walls.map(|w| sides.way_out(w));
        let corner_cone = match walls {
            [Wall::Face(_), Wall::Corner(h)] => Some((1, sides.corner_cone(h))),
            [Wall::Corner(h), Wall::Face(_)] => Some((0, sides.corner_cone(h))),
            _ => None,
        };
        let has_material = |h: f64| {
            let near = sides.near(walls, h);
            let way = near.ends[1] - near.ends[0];
            if !(near.width > SAME && way.dot(out) < 0.0 && way.dot(other) > 0.0) {
                return false;
            }
            if let Some((idx, [d_in, d_out])) = corner_cone {
                // a circle touching a concave corner enters one of the corner's own faces whenever
                // the vector from the corner into the circle has a positive component along that
                // face; 0.065 is slightly above sqrt(1 - 0.998^2) from `WidthEdge::blocks`
                let from_corner = near.ends[1 - idx] - near.ends[idx];
                let limit = 0.065 * near.width;
                if from_corner.dot(d_in) > limit || from_corner.dot(d_out) > limit {
                    return false;
                }
            }
            true
        };
        let (heights, least) = if least > PASSING {
            if has_material(lowest_z) {
                (heights, least)
            } else if corner_cone.is_some() {
                // a skewed face can be blocked at the lowest height and enter the corner's clear
                // cone partway up or down; narrow to the clear side if one exists
                let clear = clear_span(heights, lowest_z, &has_material)?;
                let (z, w) = lowest(width, clear, below)?;
                lowest_z = z;
                (clear, w)
            } else {
                return None;
            }
        } else {
            // where they touch, they can pass each other, and beyond that is air between them
            match heights.map(has_material) {
                [true, true] => {
                    (least <= SAME || has_material(lowest_z)).then_some((heights, least))?
                }
                [true, false] if lowest_z > heights[0] => ([heights[0], lowest_z], 0.0),
                [false, true] if lowest_z < heights[1] => ([lowest_z, heights[1]], 0.0),
                [true, false] | [false, true] => {
                    if has_material(lowest_z) {
                        (heights, least)
                    } else if corner_cone.is_some() {
                        let clear = clear_span(heights, lowest_z, &has_material)?;
                        let (z, w) = lowest(width, clear, below)?;
                        lowest_z = z;
                        (clear, w)
                    } else {
                        return None;
                    }
                }
                [false, false] => {
                    if corner_cone.is_some() {
                        let clear = clear_span(heights, lowest_z, &has_material)?;
                        let (z, w) = lowest(width, clear, below)?;
                        lowest_z = z;
                        (clear, w)
                    } else {
                        return None;
                    }
                }
            }
        };
        if heights[0] >= heights[1] {
            return None;
        }
        // a tilted floor cannot swallow a wall that meets it; other pairs are convex, so nowhere
        // else do they open more slowly than here
        let is_floor = matches!(walls, [Wall::Face(a), Wall::Face(b)] if sides.is_floor(a, b));
        let is_wall = !is_floor
            && heights.iter().any(|&end| {
                let far = NEARBY.min((end - lowest_z).abs());
                far > EXACT && width(lowest_z + far.copysign(end - lowest_z)) - least < WALL * far
            });
        Some(Self {
            walls,
            heights,
            least,
            lowest: lowest_z,
            is_wall,
        })
    }

    /// The heights where it is no wider than at its lowest one. More than one for parallel walls
    pub(super) fn lowest_heights(&self, sides: &Sides<'_>) -> impl Iterator<Item = f64> {
        let ends = self.heights.map(|h| {
            let is_same = h != self.lowest && sides.near(self.walls, h).width <= self.least + SAME;
            is_same.then_some(h)
        });
        std::iter::once(self.lowest).chain(ends.into_iter().flatten())
    }

    /// A height a little beside the lowest one, and not at the end of a wall
    fn inside(&self) -> f64 {
        self.inside_of(self.lowest)
    }

    /// A height that both walls have, or a little beside it at the end of a wall
    pub(super) fn inside_of(&self, height: f64) -> f64 {
        let [from, to] = self.heights;
        let by = INSIDE.min(0.5 * (to - from));
        height.clamp(from + by, to - by)
    }

    /// The height for a cut: just inside of the lowest one, where it meets no corner and is hardly
    /// wider
    pub(super) fn cut_height(&self, sides: &Sides<'_>, below: f64) -> f64 {
        let inner = self.inside();
        if inner == self.lowest || sides.near(self.walls, inner).width <= self.least + 0.01 * below
        {
            return inner;
        }
        // sides that part so fast are a crest; stay clear of `CLEAR_OF_PLANE` (1e-4) where possible
        // so `Solid::section` keeps its fast path instead of falling back to a 3D Boolean cut
        let span = (inner - self.lowest).abs();
        let step = (0.01 * span).max(2e-4).min(span);
        self.lowest + step.copysign(inner - self.lowest)
    }

    /// The heights where it is thinner than `below`, which follow each other
    pub(super) fn reach(&self, sides: &Sides<'_>, below: f64) -> [f64; 2] {
        self.heights.map(|end| {
            let is_thin = |h: f64| sides.near(self.walls, h).width < below;
            if is_thin(end) {
                return end;
            }
            let (mut thin, mut wide) = (self.lowest, end);
            for _ in 0..30 {
                let middle = 0.5 * (thin + wide);
                if is_thin(middle) {
                    thin = middle;
                } else {
                    wide = middle;
                }
            }
            thin
        })
    }

    /// Whether its sides meet with only air straight above or below that place
    ///
    /// A ridge can end at a wall. What is under that end is on the border to the wall, so it asks a
    /// little farther along the ridge
    pub(super) fn ends_in_air(&self, sides: &Sides<'_>) -> bool {
        if self.least > SAME {
            return false;
        }
        let at = sides
            .middle(self.walls, self.inside())
            .at_height(self.lowest);
        let [low, high] = self.heights.map(|end| (end - self.lowest).abs() <= SAME);
        let is_air = |up: f64| sides.is_air_beyond(at, up);
        (low || !high) && is_air(-1.0) || (high || !low) && is_air(1.0)
    }

    /// Whether it is a ridge that closes towards something it stands on or carries, at least along a part
    /// of it. The same ridge can end in air beside that
    pub(super) fn is_foot(&self, sides: &Sides<'_>) -> bool {
        let [from, to] = self.heights;
        let up = if self.lowest - from <= to - self.lowest {
            -1.0
        } else {
            1.0
        };
        let is_end = (self.lowest - if up > 0.0 { to } else { from }).abs() <= SAME;
        !self.is_wall
            && is_end
            && self
                .walls
                .iter()
                .any(|&w| sides.stops_at(w, self.lowest, up))
    }

    /// The material at a height that both walls have
    pub(super) fn place(&self, sides: &Sides<'_>, height: f64) -> ThinPlace {
        let near = sides.middle(self.walls, height);
        ThinPlace {
            width: near.width,
            at: near.at_height(height),
            ends: ThinEnds::Between(self.walls.map(|w| sides.slice(w, height))),
        }
    }

    /// The pinch at its lowest height
    pub(super) fn pinch(&self, sides: &Sides<'_>, below: f64, kind: PinchKind) -> Pinch {
        let height = if kind == PinchKind::Upright {
            0.5 * (self.heights[0] + self.heights[1])
        } else {
            self.cut_height(sides, below)
        };
        Pinch {
            width: self.least,
            place: self.place(sides, height),
            beside: Vec::new(),
            reach: [height; 2],
            kind,
            extent: ThinExtent::Wall,
        }
    }

    pub(super) fn kind(&self, sides: &Sides<'_>) -> PinchKind {
        if let [Wall::Face(a), Wall::Face(b)] = self.walls
            && sides.is_floor(a, b)
        {
            return PinchKind::Floor;
        }
        if self.walls.iter().all(|&w| sides.is_upright(w)) {
            return PinchKind::Upright;
        }
        match (self.ends_in_air(sides), self.is_wall) {
            (false, _) => PinchKind::Waist,
            (true, true) => PinchKind::Edge,
            (true, false) => PinchKind::Tip,
        }
    }
}

/// The lowest place of a convex function and its value there, or None if that is not below a limit
pub(super) fn lowest(
    of: impl Fn(f64) -> f64,
    [from, to]: [f64; 2],
    below: f64,
) -> Option<(f64, f64)> {
    let at = |x: f64| (x, of(x));
    let (mut a, mut d) = (at(from), at(to));
    let (mut b, mut c) = (
        at(to - GOLDEN * (to - from)),
        at(from + GOLDEN * (to - from)),
    );
    let least = |all: [(f64, f64); 4]| {
        let lower = |a: (f64, f64), b: (f64, f64)| if b.1 < a.1 { b } else { a };
        all.into_iter().reduce(lower).expect("there are four")
    };
    loop {
        let best = least([a, b, c, d]);
        // a convex function lies above each line through two of its places, beyond them
        let line = |p: (f64, f64), q: (f64, f64), x: f64| {
            if p.0 == q.0 {
                return p.1;
            }
            p.1 + (q.1 - p.1) * (x - p.0) / (q.0 - p.0)
        };
        let bound = line(b, c, a.0)
            .min(line(b, c, d.0))
            .min(line(a, b, c.0).max(line(c, d, b.0)));
        if best.1 >= below && bound >= below {
            return None;
        }
        if d.0 - a.0 <= EXACT || best.1 - bound <= 0.1 * EXACT {
            return (best.1 < below).then_some(best);
        }
        if b.1 <= c.1 {
            d = c;
            c = b;
            b = at(d.0 - GOLDEN * (d.0 - a.0));
        } else {
            a = b;
            b = c;
            c = at(a.0 + GOLDEN * (d.0 - a.0));
        }
        // rounding can put the two inner places in the wrong order at the very end
        if b.0 > c.0 {
            (b, c) = (c, b);
        }
    }
}

/// The part of `[low, high]` where a corner-face pair is not blocked by the corner's own faces,
/// given a height `blocked` where it is
fn clear_span(
    [low, high]: [f64; 2],
    blocked: f64,
    clear: &impl Fn(f64) -> bool,
) -> Option<[f64; 2]> {
    let bisect = |mut good: f64, mut bad: f64| {
        for _ in 0..24 {
            let mid = 0.5 * (good + bad);
            if clear(mid) {
                good = mid;
            } else {
                bad = mid;
            }
        }
        good
    };
    match (clear(low), clear(high)) {
        (true, true) => Some([low, high]),
        (true, false) => Some([low, bisect(low, blocked.max(low))]),
        (false, true) => Some([bisect(high, blocked.min(high)), high]),
        (false, false) => {
            let mid = 0.5 * (low + high);
            clear(mid).then(|| [bisect(mid, low), bisect(mid, high)])
        }
    }
}
