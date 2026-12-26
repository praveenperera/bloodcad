//! Directions along an edge, and along the path of the ball beside it

use crate::edge::walk::SAME_FACE;
use crate::tolerance::SPECK;
use crate::vector::{ORIGIN, V3};

/// Directions along an edge or a path are taken over at least this many times the tolerance
pub(super) const STEADY: f64 = 20.0;

/// So many sides on each side of a point tell how long the sides are there
const CLOSE_BY: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Back,
    Ahead,
}

/// Points along an edge, with the sharp corners among them
#[derive(Clone, Copy)]
pub(super) struct Line<'a> {
    pub(super) is_sharp: &'a [bool],
    pub(super) is_closed: bool,
}

/// Where a step along a path ends
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StepEnd {
    /// At the first point that is far enough away
    AtPoint,
    /// Inside of the side before it
    AtReach,
}

/// The steps from a point back and ahead
#[derive(Clone, Copy, Debug)]
pub(super) struct Steps {
    back: V3,
    ahead: V3,
}

impl Steps {
    /// The direction at the middle of three points of the circle through them. `None` if both steps
    /// lead nowhere
    pub(super) fn circle_way(self) -> Option<V3> {
        let (a, b) = (self.back, self.ahead);
        match (a.len() < 1e-9, b.len() < 1e-9) {
            (true, true) => None,
            (true, false) => Some(b.unit()),
            (false, true) => Some(a.unit()),
            (false, false) => {
                let way = a.unit() * b.len() + b.unit() * a.len();
                (way.len() >= 1e-9).then(|| way.unit())
            }
        }
    }
}

impl Line<'_> {
    /// The next point, or the one before
    fn step_on(self, k: usize, way: Way) -> Option<usize> {
        let n = self.is_sharp.len();
        match way {
            Way::Ahead if k + 1 < n => Some(k + 1),
            Way::Ahead => self.is_closed.then_some(0),
            Way::Back if k > 0 => Some(k - 1),
            Way::Back => self.is_closed.then_some(n - 1),
        }
    }

    /// The direction of an edge at each of its points. Zero where it has none
    ///
    /// A Boolean leaves tiny sides that point anywhere, so the direction is taken over some way.
    /// That is up to `reach`, but no longer than the sides close by, because those are as long as
    /// the bend of the edge allows
    pub(super) fn edge_ways(self, edge: &[V3], reach: f64) -> Vec<V3> {
        (0..edge.len())
            .map(|i| {
                let far = [Way::Back, Way::Ahead]
                    .into_iter()
                    .map(|way| self.longest_beside(edge, i, way))
                    .filter(|&longest| longest > 0.0)
                    .fold(reach, f64::min);
                let step = |way| self.weighed_step(edge, i, way, far);
                Steps {
                    back: step(Way::Back),
                    ahead: step(Way::Ahead),
                }
                .circle_way()
                .unwrap_or(ORIGIN)
            })
            .collect()
    }

    /// The longest side close by, up to a sharp corner
    fn longest_beside(self, edge: &[V3], i: usize, way: Way) -> f64 {
        let mut longest: f64 = 0.0;
        let mut k = i;
        for _ in 0..CLOSE_BY {
            if k != i && self.is_sharp[k] {
                break;
            }
            let Some(next) = self.step_on(k, way) else {
                break;
            };
            longest = longest.max((edge[next] - edge[k]).len());
            k = next;
        }
        longest
    }

    /// The way to the first point that is `far` away
    fn weighed_step(self, edge: &[V3], i: usize, way: Way, far: f64) -> V3 {
        let mut out = ORIGIN;
        let mut k = i;
        for _ in 1..edge.len() {
            let Some(next) = self.step_on(k, way) else {
                break;
            };
            k = next;
            let step = match way {
                Way::Back => edge[i] - edge[k],
                Way::Ahead => edge[k] - edge[i],
            };
            // the length is a weight, so a long straight side counts no more than the others
            out = step * (far / step.len().max(SPECK)).min(1.0);
            if step.len() >= far - SPECK || self.is_sharp[k] {
                break;
            }
        }
        out
    }

    /// The direction of the path that a ball takes beside an edge, for sections of the edge in the
    /// given `ways`
    ///
    /// Stays with the direction of the edge where the path has a gap. The same holds where the ball
    /// turns on the spot, because small errors would swing it around there
    pub(super) fn ball_ways(
        self,
        path: &[Option<V3>],
        edge: &[V3],
        ways: &[V3],
        reach: f64,
    ) -> Vec<V3> {
        let points: Vec<Option<V3>> = edge.iter().copied().map(Some).collect();
        (0..path.len())
            .map(|i| {
                let own = self.steps_beside(path, ways, reach, i, StepEnd::AtPoint);
                let beside = self.steps_beside(&points, ways, reach, i, StepEnd::AtPoint);
                // compared with the way along the edge, on the side where the ball moves less
                let share = [(own.back, beside.back), (own.ahead, beside.ahead)]
                    .into_iter()
                    .filter(|(_, b)| b.len() > 1e-9)
                    .fold(1.0, |share: f64, (a, b)| share.min(a.len() / b.len()));
                let part = (4.0 * share - 1.0).clamp(0.0, 1.0);
                // the far end of a long side would count for much more than a bend on the way
                // there, and the directions at two neighbors could change places. So these steps
                // are as long as the reach, and end inside of the side
                self.steps_beside(path, ways, reach, i, StepEnd::AtReach)
                    .circle_way()
                    .map_or(ways[i], |way| (ways[i] * (1.0 - part) + way * part).unit())
            })
            .collect()
    }

    /// The steps from a point `reach` far back and ahead, or as far as the way goes on without a
    /// sharp corner or a long bend
    pub(super) fn steps_beside(
        self,
        path: &[Option<V3>],
        ways: &[V3],
        reach: f64,
        i: usize,
        end: StepEnd,
    ) -> Steps {
        let step = |way| {
            let mut out = ORIGIN;
            let Some(own) = path[i] else { return out };
            let mut k = i;
            for _ in 1..path.len() {
                let Some(next) = self.step_on(k, way) else {
                    break;
                };
                k = next;
                if let Some(p) = path[k] {
                    let there = match way {
                        Way::Back => own - p,
                        Way::Ahead => p - own,
                    };
                    out = match end {
                        StepEnd::AtReach => step_within(out, there, reach),
                        StepEnd::AtPoint => there,
                    };
                }
                if out.len() >= reach - SPECK
                    || self.is_sharp[k]
                    || ways[k].dot(ways[i]) < SAME_FACE
                {
                    break;
                }
            }
            out
        };
        Steps {
            back: step(Way::Back),
            ahead: step(Way::Ahead),
        }
    }
}

/// The place on the way from `a` to `b` that is `reach` away from the origin, or `b` if that is
/// closer
fn step_within(a: V3, b: V3, reach: f64) -> V3 {
    if b.len() <= reach {
        return b;
    }
    let d = b - a;
    let (long, along) = (d.dot(d), a.dot(d));
    let inside = reach * reach - a.dot(a);
    if long < SPECK * SPECK || inside <= 0.0 {
        return a;
    }
    a + d * (((along * along + long * inside).sqrt() - along) / long)
}
