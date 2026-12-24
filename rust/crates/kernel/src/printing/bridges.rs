//! The stretches of low edges that nothing holds from below or from the side

use super::air::START_HEIGHT;
use super::grid::{Facing, LOOK, ON_BORDER, SUPPORT_CELLS, SupportGrid, WALL_TILT, height_on};
use super::places::SMALL_OVERHANG;
use super::{LayerHeight, ON_BED, from_above};
use crate::bounds::Bounds2;
use crate::budget::Pace;
use crate::curve::by_place;
use crate::ids::{PointId, Table, Triangle};
use crate::solid::Solid;
use crate::vector::{V2, V3, v2};

/// How far a layer may reach over air along an edge that grows out of the part, in mm
pub(super) const SHORT_EDGE: f64 = 2.0;
/// Steps to the side of an edge, in mm, in the search for what its first layer grows out of
const SIDE_STEP: f64 = 0.05;
/// So many of them are as far as a layer may reach
const SIDE_STEPS: u32 = (SHORT_EDGE / SIDE_STEP + 0.5) as u32;
/// Pieces of an edge that are searched one by one, in mm
const EDGE_STEP: f64 = 0.25;
/// How far from the ends of a stretch the search begins, in mm
const END_INSET: f64 = 1e-4;

/// An edge from which the part rises on both sides
#[derive(Clone, Copy)]
pub(super) struct LowEdge {
    pub(super) ends: [PointId; 2],
}

/// A piece of a way, as shares of the way
#[derive(Clone, Copy)]
struct Stretch {
    from: f64,
    to: f64,
}

/// A stretch of an edge that has room for a layer below all of it
#[derive(Clone, Copy)]
pub(super) struct Bridge {
    pub(super) ends: [V3; 2],
    /// The corners between which its edge runs
    pub(super) edge: [PointId; 2],
    /// The corners of the edge where it ends, unless it ends on the way between them
    pub(super) corners: [Option<PointId>; 2],
    pub(super) gap: f64,
}

impl Bridge {
    /// Whether two stretches lie less than a millimeter apart, over more than a touch of their
    /// ends
    pub(super) fn runs_beside(&self, other: &Self) -> bool {
        let along = self.ends[1] - self.ends[0];
        let share = |p: V3| along.dot(p - self.ends[0]) / along.dot(along);
        let (p, q) = (share(other.ends[0]), share(other.ends[1]));
        let (from, to) = (p.min(q).max(0.0), p.max(q).min(1.0));
        if to <= from || p == q {
            return false;
        }
        let at = (from + to) / 2.0;
        let there = other.ends[0] + (other.ends[1] - other.ends[0]) * ((at - p) / (q - p));
        (there - (self.ends[0] + along * at)).len() < 1.0
    }
}

/// How a face has to climb away from its lowest edge, as a sine. One that belongs to a small
/// overhang may be level
fn least_climb(overhang: f64) -> f64 {
    if overhang > 0.0 {
        -WALL_TILT
    } else {
        WALL_TILT
    }
}

/// The part of a stretch where a height that goes evenly from `first` to `last` is at least 0 and
/// below `layer`
fn stretch_between(whole: Stretch, first: f64, last: f64, layer: f64) -> Option<Stretch> {
    let Stretch { from, to } = whole;
    let (mut low, mut high) = (from, to);
    // both limits as lines that have to be above 0
    for (p, q) in [
        (first + ON_BED, last + ON_BED),
        (layer - first, layer - last),
    ] {
        if p <= 0.0 && q <= 0.0 {
            return None;
        }
        let cross = from + (to - from) * p / (p - q);
        if p < 0.0 {
            low = low.max(cross);
        } else if q < 0.0 {
            high = high.min(cross);
        }
    }
    (low < high).then_some(Stretch {
        from: low,
        to: high,
    })
}

/// The stretch of a way from `a` to `b` that runs over a face, seen from above
fn stretch_over(p: [V3; 3], a: V2, b: V2) -> Option<Stretch> {
    let flat = p.map(from_above);
    let turn = (flat[1] - flat[0]).cross(flat[2] - flat[1]);
    if turn == 0.0 {
        return None;
    }
    let way = if turn > 0.0 { 1.0 } else { -1.0 };
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for k in 0..3 {
        let side = flat[(k + 1) % 3] - flat[k];
        let slack = (side.x.abs() + side.y.abs()) * ON_BORDER;
        let first = way * side.cross(a - flat[k]) + slack;
        let last = way * side.cross(b - flat[k]) + slack;
        if first < 0.0 && last < 0.0 {
            return None;
        }
        if first < 0.0 {
            low = low.max(first / (first - last));
        } else if last < 0.0 {
            high = high.min(first / (first - last));
        }
    }
    (low < high).then_some(Stretch {
        from: low,
        to: high,
    })
}

/// The faces of a part from below and from above, to ask what is beside or below its edges
pub(super) struct Surroundings<'a> {
    s: &'a Solid,
    up: &'a SupportGrid<'a>,
    down: SupportGrid<'a>,
    layer: f64,
}

impl<'a> Surroundings<'a> {
    pub(super) fn new<P: Pace>(
        s: &'a Solid,
        up: &'a SupportGrid<'a>,
        layer: LayerHeight,
    ) -> Result<Self, P::End> {
        Ok(Self {
            s,
            up,
            down: SupportGrid::at_pace::<P>(s, Facing::Down, SUPPORT_CELLS)?,
            layer: layer.mm(),
        })
    }

    fn is_inside(&self, at: V2, z: f64) -> bool {
        self.up.is_inside(&self.down, at, z)
    }

    /// Whether the layer that starts at a place grows out of something lower on one of its two
    /// sides. `side` is the way to one
    fn holds_beside<P: Pace>(&self, at: V3, side: V2) -> Result<bool, P::End> {
        Ok(self.reaches_lower::<P>(at, side)? || self.reaches_lower::<P>(at, side * -1.0)?)
    }

    fn reaches_lower<P: Pace>(&self, at: V3, side: V2) -> Result<bool, P::End> {
        for i in 1..=SIDE_STEPS {
            // both heights ask the faces above and those below
            P::step(4 * LOOK)?;
            let there = v2(at.x, at.y) + side * (f64::from(i) * SIDE_STEP);
            // two edges of the same height do not hold each other
            if self.is_inside(there, at.z - START_HEIGHT) {
                return Ok(true);
            }
            if !self.is_inside(there, at.z + self.layer) {
                return Ok(false);
            }
        }
        Ok(false)
    }

    /// The stretches of a way whose first layer joins nothing lower at its sides
    fn unheld<P: Pace>(&self, a: V3, b: V3) -> Result<Vec<Stretch>, P::End> {
        let along = b - a;
        let flat = v2(along.x, along.y);
        let side = v2(along.y, -along.x) * (1.0 / flat.len());
        let count = (flat.len() / EDGE_STEP).ceil().max(1.0) as u64;
        let is_held = |share: f64| self.holds_beside::<P>(a + along * share, side);
        // right at an end, the face that ends the way would count as beside it
        let inset = (END_INSET / flat.len()).min(0.25);
        let mut out = Vec::new();
        // where the stretch at hand began to be over air
        let mut begun = if is_held(inset)? { None } else { Some(0.0) };
        let mut before = inset;
        for i in 1..=count {
            let at = (i as f64 / count as f64).min(1.0 - inset);
            if is_held(at)? == begun.is_none() {
                before = at;
                continue;
            }
            // the change lies between two samples, and ten halvings find it
            let mut behind = at;
            for _ in 0..10 {
                let half = (before + behind) / 2.0;
                if is_held(half)? == begun.is_none() {
                    before = half;
                } else {
                    behind = half;
                }
            }
            let change = (before + behind) / 2.0;
            before = at;
            begun = match begun {
                Some(from) => {
                    out.push(Stretch { from, to: change });
                    None
                }
                None => Some(change),
            };
        }
        out.extend(begun.map(|from| Stretch { from, to: 1.0 }));
        Ok(out)
    }

    /// Finds the stretches of an edge that nothing holds from below. Gives the lowest height at
    /// which something does
    pub(super) fn bridges_along<P: Pace>(
        &self,
        edge: LowEdge,
        out: &mut Vec<Bridge>,
    ) -> Result<Option<f64>, P::End> {
        let Self { s, up, layer, .. } = *self;
        let [a, b] = edge.ends.map(|p| s.points()[p]);
        let along = b - a;
        // each face below holds one stretch, as its distance to the edge changes evenly
        let mut held: Vec<Stretch> = Vec::new();
        // where faces begin and end, the room below may jump
        let mut borders: Vec<f64> = vec![0.0, 1.0];
        let way = Bounds2::around(from_above(a)).with(from_above(b));
        for l in up.cells_along(a, b).flat_map(|c| up.landings_in(c)) {
            P::step(1)?;
            if !l.around.meets(way) {
                continue;
            }
            let face = s.triangle(l.triangle);
            let Some(over) = stretch_over(face, from_above(a), from_above(b)) else {
                continue;
            };
            let turn = s.normal(l.triangle);
            let room = |share: f64| {
                let p = a + along * share;
                p.z - height_on(face, turn, from_above(p))
            };
            let (first, last) = (room(over.from), room(over.to));
            borders.extend([over.from, over.to]);
            // a face that rises from an end of the edge does not hold it
            let is_own = l
                .triangle
                .sides()
                .iter()
                .any(|&h| edge.ends.contains(&s.corners()[h]));
            if is_own && first <= ON_BED && last <= ON_BED {
                continue;
            }
            held.extend(stretch_between(over, first, last, layer));
        }
        // the bed holds it too
        let whole = Stretch { from: 0.0, to: 1.0 };
        held.extend(stretch_between(whole, a.z, b.z, layer));
        held.sort_by(|p, q| by_place(&p.from, &q.from));
        borders.sort_by(by_place);
        let lowest = held
            .iter()
            .map(|h| a.z + along.z * (if along.z > 0.0 { h.from } else { h.to }))
            .reduce(f64::min);
        held.push(Stretch { from: 1.0, to: 1.0 });
        let (mut done, mut k) = (0.0_f64, 0);
        for h in held {
            if (h.from - done) * along.len() > ON_BORDER * 10.0 {
                let (first, last) = (a + along * done, a + along * h.from);
                for part in self.unheld::<P>(first, last)? {
                    // an end that did not move stays exactly where it is
                    let start = if part.from == 0.0 {
                        done
                    } else {
                        done + (h.from - done) * part.from
                    };
                    let end = if part.to == 1.0 {
                        h.from
                    } else {
                        done + (h.from - done) * part.to
                    };
                    let (mut gap, mut from) = (0.0_f64, start);
                    while k < borders.len() && borders[k] <= start {
                        k += 1;
                    }
                    while from < end {
                        let to = match borders.get(k) {
                            Some(&border) if border < end => {
                                k += 1;
                                border
                            }
                            _ => end,
                        };
                        if to <= from {
                            continue;
                        }
                        // between two borders the room is largest near an end. Both ends of a
                        // narrow gap count as covered by its sides
                        P::step(3 * LOOK)?;
                        for at in [
                            from + 1e-6 * (to - from),
                            (from + to) / 2.0,
                            to - 1e-6 * (to - from),
                        ] {
                            gap = gap.max(up.room_beside(a + along * at, &edge.ends));
                        }
                        from = to;
                    }
                    out.push(Bridge {
                        ends: [a + along * start, a + along * end],
                        gap,
                        edge: edge.ends,
                        corners: [
                            (start == 0.0).then_some(edge.ends[0]),
                            (end == 1.0).then_some(edge.ends[1]),
                        ],
                    });
                }
            }
            done = done.max(h.to);
        }
        Ok(lowest)
    }
}

impl Solid {
    /// The edges from which both faces rise, with material above, that climb by less than `slope`,
    /// a sine
    ///
    /// `hangs` has the area of the overhang that each face belongs to. Large ones are left out,
    /// and a small one may also be level
    pub(super) fn low_edges(&self, hangs: &Table<Triangle, f64>, slope: f64) -> Vec<LowEdge> {
        let mut out = Vec::new();
        for (h, &other) in self.pair().numbered() {
            let (own, across) = (hangs[h.triangle()], hangs[other.triangle()]);
            if other < h || own > SMALL_OVERHANG || across > SMALL_OVERHANG {
                continue;
            }
            let along = self.corner(h.after()) - self.corner(h);
            if along.z.abs() >= slope * along.len() {
                continue;
            }
            // the way from the edge into each face, at right angles to it
            let (n, m) = (self.normal(h.triangle()), self.normal(other.triangle()));
            let (into, over) = (n.cross(along), along.cross(m));
            if into.z <= least_climb(own) * into.len() || over.z <= least_climb(across) * over.len()
            {
                continue;
            }
            // material above means that each face lies behind the other one
            if n.dot(over) < 0.0 {
                out.push(LowEdge {
                    ends: [self.corners()[h], self.corners()[h.after()]],
                });
            }
        }
        out
    }
}
