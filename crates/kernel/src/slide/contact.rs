//! The first contact of two solids on a straight way

use super::SlideError;
use super::touch::{Touch, square_to};
use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::budget::{STEPS, check_budget};
use crate::gap::Meeting;
use crate::ids::{Id, Triangle};
use crate::solid::Solid;
use crate::tolerance::REACH;
use crate::tree::{BoxTree, TreeKind};
use crate::vector::V3;

/// Solids this close count as meeting, in mm. It is far above rounding, so the search always ends
const TOUCH: f64 = 1e-4;

/// The first contact is found to within this share of the way
const INSTANT: f64 = 1e-7;

/// How far solids may move against each other, compared with their size, before a look at smaller
/// parts pays
const LONG_MOVE: f64 = 0.5;

/// The longest step between two positions, as a share of the way
const LONGEST_STEP: f64 = 1.0 / 72.0;

/// Most positions on a way
const MOST_POSITIONS: usize = 20_000;

/// Most pairs of boxes and triangles that one search looks at
const MOST_WORK: u64 = 100_000_000;

/// A straight way through space
pub(super) struct Way {
    along: V3,
    /// In mm
    length: f64,
}

/// Where two solids meet first
#[derive(Clone, Copy)]
pub(super) struct Contact {
    /// The way until then, in mm
    pub(super) travel: f64,
    pub(super) place: V3,
}

/// A stretch of the way
#[derive(Clone, Copy)]
struct Stretch {
    /// Half of its length, as a share of the whole way
    half: f64,
    /// From the start of the way to the middle
    by: V3,
    /// How far anything moves in half of the stretch
    pace: V3,
    far: f64,
    /// The whole way, which is how fast anything moves
    drift: V3,
}

/// Something of each solid that may come near something of the other
#[derive(Clone, Copy)]
enum Pair {
    /// Nodes of the trees
    Nodes {
        a: u32,
        b: u32,
    },
    Facets {
        a: Triangle,
        b: Triangle,
    },
}

/// How far a triangle of the first solid reaches along a direction, and by how much that may change
/// during a stretch
#[derive(Clone, Copy)]
struct Reach {
    along: V3,
    low: f64,
    high: f64,
    pace: f64,
}

/// A triangle of the first solid during a stretch. `reach` is that across its own plane, if it has
/// one
#[derive(Clone, Copy)]
struct Facet {
    id: Triangle,
    corners: [V3; 3],
    bounds: Bounds,
    reach: Option<Reach>,
}

impl Way {
    /// Fails when the way is longer than the kernel reaches
    pub(super) fn new(along: V3, length: f64) -> Result<Self, SlideError> {
        if length <= REACH {
            Ok(Self { along, length })
        } else {
            Err(SlideError::OutOfReach)
        }
    }

    /// The move after so many mm
    pub(super) fn by(&self, value: f64) -> V3 {
        self.along * value
    }

    fn stretch(&self, middle: f64, half: f64) -> Stretch {
        let drift = self.along * self.length;
        let part = |x: f64| x.abs() * half;
        Stretch {
            half,
            by: self.by(self.length * middle),
            pace: V3 {
                x: part(drift.x),
                y: part(drift.y),
                z: part(drift.z),
            },
            far: V3 {
                x: drift.x.abs(),
                y: drift.y.abs(),
                z: drift.z.abs(),
            }
            .len()
                * half,
            drift,
        }
    }

    /// Ways from the start, close enough that the solid moves by at most `stride` mm from one to
    /// the next. None when that takes far too many
    ///
    /// Solids that are apart first have to come together, so their distance does not count
    pub(super) fn positions(&self, first: &Solid, second: &Solid, stride: f64) -> Option<Vec<f64>> {
        let (one, two) = (first.bounds(), second.bounds());
        let mut out = Vec::new();
        let mut within = 0.0;
        let mut step: f64 = LONGEST_STEP;
        while within < 1.0 {
            if out.len() >= MOST_POSITIONS {
                return None;
            }
            out.push(self.length * within);
            step = step.min(LONGEST_STEP).min(1.0 - within);
            while self.travel(one, two, within + step / 2.0, step / 2.0, stride) > stride {
                step /= 1.5;
            }
            within += step;
            step *= 1.5;
        }
        out.push(self.length);
        Some(out)
    }

    /// How far the solid moves from the start of a stretch to its end, without what the two are
    /// apart
    fn travel(&self, one: Bounds, two: Bounds, middle: f64, half: f64, stride: f64) -> f64 {
        let s = self.stretch(middle, half);
        // a little room, for what comes in during that time
        let (a, b) = (s.moved(one).grown(2.0 * stride), two.grown(2.0 * stride));
        2.0 * half * s.drift.len() - a.gap2(b).sqrt()
    }

    /// Where the two meet first, if they do
    pub(super) fn first_contact(
        &self,
        first: &Solid,
        second: &Solid,
    ) -> Result<Option<Contact>, SlideError> {
        let start = first.moved(Affine::shift(self.by(0.0)))?;
        if let Meeting::Overlaps { .. } = start.meeting(second)? {
            let place = start.intersect(second)?.centroid();
            return Ok(Some(Contact { travel: 0.0, place }));
        }
        let hunt = Hunt {
            way: self,
            first,
            second,
            tree: first.tree(0.0),
            other: second.tree(0.0),
        };
        hunt.run()
    }
}

impl Stretch {
    /// The box around a box of the first solid in the middle of the stretch
    fn moved(&self, b: Bounds) -> Bounds {
        let middle = b.center() + self.by;
        let wide = b.size() * 0.5;
        Bounds {
            low: middle - wide,
            high: middle + wide,
        }
    }

    /// Whether everything in a box of the first solid, where it is in the middle of the stretch,
    /// stays away from another box all the time
    #[inline]
    fn keeps_off(&self, b: Bounds, other: Bounds) -> bool {
        // boxes that slide along each other stay apart across the slide
        (b.low.x - other.high.x).max(other.low.x - b.high.x) - self.pace.x > 0.0
            || (b.low.y - other.high.y).max(other.low.y - b.high.y) - self.pace.y > 0.0
            || (b.low.z - other.high.z).max(other.low.z - b.high.z) - self.pace.z > 0.0
            || b.gap2(other).sqrt() - self.far > 0.0
    }

    /// None for no direction at all
    fn reach(&self, p: [V3; 3], along: V3) -> Option<Reach> {
        let long = along.len();
        if long.is_nan() || long <= 0.0 {
            return None;
        }
        let n = along * (1.0 / long);
        let [a, b, c] = p.map(|x| n.dot(x));
        Some(Reach {
            along: n,
            low: a.min(b).min(c),
            high: a.max(b).max(c),
            pace: n.dot(self.drift).abs() * self.half,
        })
    }

    /// Whether two triangles stay apart all the time, from the gap between them in the middle of it
    fn are_apart(&self, p: [V3; 3], q: [V3; 3], t: Touch) -> bool {
        // a plane across the shortest line between them separates them, and only motion towards it
        // counts
        let n = (t.on_a - t.on_b) * (1.0 / t.gap);
        let toward = n.dot(self.drift).abs() * self.half;
        let low = p
            .iter()
            .fold(f64::INFINITY, |low, &x| low.min(n.dot(x - t.on_b) - toward));
        let high = q
            .iter()
            .fold(f64::NEG_INFINITY, |high, &x| high.max(n.dot(x - t.on_b)));
        (low - high).max(t.gap - self.drift.len() * self.half) > 0.0
    }
}

impl Reach {
    /// Whether a triangle of the second solid stays away along that direction
    fn is_clear_of(&self, q: [V3; 3]) -> bool {
        let [a, b, c] = q.map(|x| self.along.dot(x));
        (self.low - a.max(b).max(c)).max(a.min(b).min(c) - self.high) - self.pace > 0.0
    }
}

/// The search for the first contact, with the first solid moving as seen from the second
struct Hunt<'a> {
    way: &'a Way,
    first: &'a Solid,
    second: &'a Solid,
    tree: BoxTree,
    other: BoxTree,
}

impl Hunt<'_> {
    /// Looks at stretches of the way from its start on, and cuts them in half until all pairs are
    /// decided
    fn run(&self) -> Result<Option<Contact>, SlideError> {
        let mut until = 1.0;
        let mut found = None;
        let mut work = 0u64;
        let mut open = vec![(0.5, 0.5, vec![Pair::Nodes { a: 0, b: 0 }])];
        while let Some((middle, half, mut pairs)) = open.pop() {
            if middle - half >= until {
                continue;
            }
            let s = self.way.stretch(middle, half);
            let mut left = Vec::new();
            // pairs with the same triangle of the first solid mostly follow each other
            let mut last: Option<Facet> = None;
            while let Some(pair) = pairs.pop() {
                work += 1;
                if work % STEPS == 1 {
                    check_budget()?;
                }
                if work > MOST_WORK {
                    return Err(SlideError::Unproven {
                        from: self.way.length * (middle - half),
                    });
                }
                match pair {
                    Pair::Nodes { a, b } => {
                        let (m, n) = (self.tree.nodes[a as usize], self.other.nodes[b as usize]);
                        if s.keeps_off(s.moved(m.bounds), n.bounds) {
                            continue;
                        }
                        let size = (m.bounds.size().len() / 2.0) + n.bounds.size().len() / 2.0;
                        // solids that move past each other by more than their size come close to
                        // too many others. A shorter stretch leaves fewer pairs to look at
                        if s.drift.len() * half > size * LONG_MOVE {
                            left.push(pair);
                        } else {
                            self.open_up(a, b, &s, &mut pairs);
                        }
                    }
                    Pair::Facets { a, b } => {
                        let here = match last {
                            Some(l) if l.id == a => l,
                            _ => self.facet(a, &s),
                        };
                        last = Some(here);
                        // most triangles of nearby nodes are far apart, which their boxes show at
                        // once
                        if s.keeps_off(here.bounds, self.other.boxes[b.row()]) {
                            continue;
                        }
                        let q = self.second.triangle(b);
                        // the plane of one often keeps the other away, such as around a pin in its
                        // hole
                        if here.reach.is_some_and(|r| r.is_clear_of(q))
                            || s.reach(here.corners, square_to(q))
                                .is_some_and(|r| r.is_clear_of(q))
                        {
                            continue;
                        }
                        let t = Touch::of(here.corners, q);
                        if t.gap <= TOUCH {
                            if middle < until {
                                until = middle;
                                found = Some(Contact {
                                    travel: self.way.length * middle,
                                    place: (t.on_a + t.on_b) * 0.5,
                                });
                            }
                            if half > INSTANT {
                                left.push(pair);
                            }
                        } else if !s.are_apart(here.corners, q, t) {
                            left.push(pair);
                        }
                    }
                }
            }
            if !left.is_empty() {
                let quarter = half / 2.0;
                open.push((middle + quarter, quarter, left.clone()));
                open.push((middle - quarter, quarter, left));
            }
        }
        Ok(found)
    }

    fn facet(&self, id: Triangle, s: &Stretch) -> Facet {
        let corners = self.first.triangle(id).map(|p| p + s.by);
        Facet {
            id,
            corners,
            bounds: Bounds::of(&corners),
            reach: s.reach(corners, square_to(corners)),
        }
    }

    /// Replaces two nodes by the smaller ones, the nearest ones last, or by the triangles in them
    ///
    /// Leaves out triangles that stay away from all of the other node
    fn open_up(&self, a: u32, b: u32, s: &Stretch, out: &mut Vec<Pair>) {
        let (m, n) = (self.tree.nodes[a as usize], self.other.nodes[b as usize]);
        let first_is_larger = m.bounds.size().len() >= n.bounds.size().len();
        let ends = |right: u32, of: u32| [of + 1, right];
        let halves: [(u32, u32); 2] = match (m.kind, n.kind) {
            (
                TreeKind::Leaf { first, count },
                TreeKind::Leaf {
                    first: second,
                    count: more,
                },
            ) => {
                let here = s.moved(m.bounds);
                let near_first = self.tree.order[TreeKind::leaf(first, count)]
                    .iter()
                    .filter(|&&t| !s.keeps_off(s.moved(self.tree.boxes[t as usize]), n.bounds));
                let near_second: Vec<Triangle> = self.other.order[TreeKind::leaf(second, more)]
                    .iter()
                    .filter(|&&t| !s.keeps_off(here, self.other.boxes[t as usize]))
                    .map(|&t| Triangle::new(t as usize))
                    .collect();
                for &t in near_first {
                    let a = Triangle::new(t as usize);
                    out.extend(near_second.iter().map(|&b| Pair::Facets { a, b }));
                }
                return;
            }
            (TreeKind::Branch { right }, TreeKind::Leaf { .. }) => ends(right, a).map(|a| (a, b)),
            (TreeKind::Leaf { .. }, TreeKind::Branch { right }) => ends(right, b).map(|b| (a, b)),
            (TreeKind::Branch { right }, TreeKind::Branch { .. }) if first_is_larger => {
                ends(right, a).map(|a| (a, b))
            }
            (TreeKind::Branch { .. }, TreeKind::Branch { right }) => ends(right, b).map(|b| (a, b)),
        };
        let gap = |(a, b): (u32, u32)| {
            let center = |tree: &BoxTree, i: u32| tree.nodes[i as usize].bounds.center();
            (center(&self.tree, a) + s.by - center(&self.other, b)).len()
        };
        let [one, two] = halves;
        let order = if gap(one) <= gap(two) {
            [two, one]
        } else {
            [one, two]
        };
        out.extend(order.map(|(a, b)| Pair::Nodes { a, b }));
    }
}
