//! What a cut through a part takes at least, by the balance of forces alone
//!
//! The loads on one side of a cut go through it, however a part bends. For any way in which that side
//! could move as a whole, the work of the loads is that of the stress in the cut. So the stress there
//! is at least the work over the way of all places of the cut together. No solver takes part in this,
//! so a range that ends below it is wrong, whatever made it so. It never makes an answer better

use feruscad_kernel::{V3, v3};

use crate::bend::skin::Skin;

/// Even cuts along each way through the part
const CUTS: usize = 24;

/// Further cuts along each way, each one between two corners of the surface that are next to each other
/// along it. A narrow groove has no even cut
const BETWEEN: usize = 72;

/// Places in the cut around which that side of the part could turn
const TURNS: usize = 24;

/// A force and where it acts
pub(crate) struct Force {
    pub(crate) force: V3,
    /// The middle of the surface that it is spread over evenly
    pub(crate) at: V3,
    /// All of that surface
    pub(crate) places: Vec<V3>,
}

/// The least stress that some place of the part is under, as the plain pull that is as hard on it. `stops`
/// are places where something unknown may push or pull
pub(crate) fn least_stress(s: &Skin, loads: &[Force], stops: &[V3], axes: &[V3]) -> f64 {
    let mut ways: Vec<V3> = axes.to_vec();
    let middle = |of: &mut dyn Iterator<Item = V3>| {
        let (sum, count) = of.fold((V3::default(), 0.0), |(sum, n), p| (sum + p, n + 1.0));
        sum * (1.0 / f64::max(count, 1.0))
    };
    let from = middle(&mut stops.iter().copied());
    for load in loads {
        ways.extend([load.force, load.at - from]);
    }
    ways.into_iter()
        .filter(|way| way.len() > 1e-9)
        .map(|way| along(s, loads, stops, way.unit()))
        .fold(0.0, f64::max)
}

/// The same from cuts square to one way
fn along(s: &Skin, loads: &[Force], stops: &[V3], way: V3) -> f64 {
    let far = |p: &V3| p.dot(way);
    let ends = |of: &mut dyn Iterator<Item = f64>| {
        of.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
            (low.min(x), high.max(x))
        })
    };
    let (low, high) = ends(&mut s.points.iter().map(far));
    let (first, last) = ends(&mut stops.iter().map(far));
    // loads as they lie along the way
    let spans: Vec<(f64, f64)> = loads
        .iter()
        .map(|l| ends(&mut l.places.iter().map(far)))
        .collect();
    let slack = 1e-6 * (high - low);
    let even = (0..CUTS).map(|n| low + (high - low) * (n as f64 + 0.503) / CUTS as f64);
    let mut most: f64 = 0.0;
    for at in even.chain(between(s, way, slack)) {
        // the side without anything unknown
        let side = if last < at - slack {
            1.0
        } else if first > at + slack {
            -1.0
        } else {
            continue;
        };
        let is_beyond = |&(low, high): &(f64, f64)| {
            let (near, far) = if side > 0.0 {
                (low, high)
            } else {
                (-high, -low)
            };
            let at = side * at;
            match (near > at + slack, far < at - slack) {
                (true, _) => Some(true),
                (_, true) => Some(false),
                _ => None,
            }
        };
        let beyond: Option<Vec<bool>> = spans.iter().map(is_beyond).collect();
        let Some(beyond) = beyond else { continue };
        let own = loads.iter().zip(beyond).filter(|(_, is)| *is);
        let own: Vec<&Force> = own.map(|(load, _)| load).collect();
        if !own.is_empty() {
            most = most.max(Cut::new(s, way, at).least(&own));
        }
    }
    most
}

/// Halfway between corners of the surface that are next to each other along a way. If there are too many,
/// only each second or third and so on, of narrow and wide ones alike
pub(crate) fn between(s: &Skin, way: V3, slack: f64) -> Vec<f64> {
    let mut far: Vec<f64> = s.points.iter().map(|p| p.dot(way)).collect();
    far.sort_by(f64::total_cmp);
    let gaps = far.windows(2).map(|pair| (pair[1] - pair[0], pair[0]));
    let mut gaps: Vec<(f64, f64)> = gaps.filter(|(gap, _)| *gap > 4.0 * slack).collect();
    // even cuts find the wide ones
    gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
    let each = gaps.len().div_ceil(BETWEEN).max(1);
    let own = gaps.into_iter().step_by(each);
    own.map(|(gap, from)| from + gap / 2.0).collect()
}

/// A plane section, as the segments around its material
struct Cut {
    way: V3,
    /// Two ways in the plane, square to each other
    a: V3,
    b: V3,
    middle: V3,
    segments: Vec<[V3; 2]>,
    area: f64,
}

impl Cut {
    fn new(s: &Skin, way: V3, at: f64) -> Self {
        let side = if way.x.abs() < 0.6 {
            v3(1.0, 0.0, 0.0)
        } else {
            v3(0.0, 1.0, 0.0)
        };
        let a = way.cross(side).unit();
        let b = way.cross(a);
        let mut segments = Vec::new();
        for t in 0..s.triangles.len() as u32 {
            let places = s.places(t);
            let far = places.map(|p| p.dot(way) - at);
            let is_above = far.map(|x| x > 0.0);
            if is_above == [is_above[0]; 3] {
                continue;
            }
            let meets = (0..3).filter(|&j| is_above[j] != is_above[(j + 1) % 3]);
            // from the side that goes up to the one that goes down, so that all go around the same way
            let mut ends = [V3::default(); 2];
            for j in meets {
                let k = (j + 1) % 3;
                let much = far[j] / (far[j] - far[k]);
                let to = usize::from(is_above[j]);
                ends[to] = places[j] + (places[k] - places[j]) * much;
            }
            segments.push(ends);
        }
        let mut out = Self {
            way,
            a,
            b,
            middle: segments.first().map_or(V3::default(), |s| s[0]),
            segments,
            area: 0.0,
        };
        let (mut area, mut sum) = (0.0, V3::default());
        for [p, q] in &out.segments {
            let own = out.fan(*p, *q);
            area += own;
            sum = sum + (*p + *q + out.middle) * (own / 3.0);
        }
        out.area = area.abs();
        if out.area > 0.0 {
            out.middle = sum * (1.0 / area);
        }
        out
    }

    /// The area of the triangle from the middle to a segment, below zero the other way around
    fn fan(&self, p: V3, q: V3) -> f64 {
        (p - self.middle).cross(q - self.middle).dot(self.way) / 2.0
    }

    /// How far all places of the cut go together when it turns around the line where
    /// `(p - middle) * toward` is `off`, by an angle of 1
    fn sum(&self, toward: V3, off: f64) -> f64 {
        let far = |p: V3| (p - self.middle).dot(toward) - off;
        let of = |s: &[V3; 2]| {
            self.fan(s[0], s[1]).signum()
                * sum_of_sizes([-off, far(s[0]), far(s[1])], self.fan(s[0], s[1]).abs())
        };
        self.segments.iter().map(of).sum::<f64>().abs()
    }

    /// What these forces beyond it ask of its material at least
    fn least(&self, loads: &[&Force]) -> f64 {
        if self.area <= 0.0 {
            return 0.0;
        }
        let force = loads.iter().fold(V3::default(), |sum, l| sum + l.force);
        let turns = loads.iter().fold(V3::default(), |sum, l| {
            sum + (l.at - self.middle).cross(l.force)
        });
        let mut most = force.len() / self.area;
        // the axis of the bending lies in the plane
        let axis = turns - self.way * turns.dot(self.way);
        if axis.len() <= 1e-12 {
            return most;
        }
        let axis = axis.unit();
        for axis in [axis, self.a, self.b, (axis + self.a).unit()] {
            // turning by 1 around it moves a place by this much along the way through the cut
            let toward = axis.cross(self.way) * -1.0;
            let far = |p: V3| (p - self.middle).dot(toward);
            let ends = self.segments.iter().flatten().map(|p| far(*p));
            let wide = ends.fold(0.0, |a: f64, x| a.max(x.abs()));
            for n in 0..=TURNS {
                let off = wide * (2.0 * n as f64 / TURNS as f64 - 1.0);
                let work = turns.dot(axis) - off * force.dot(self.way);
                most = most.max(work.abs() / self.sum(toward, off));
            }
        }
        most
    }
}

/// The integral of the size of something that is linear over a triangle, from its three corners
pub(crate) fn sum_of_sizes(at: [f64; 3], area: f64) -> f64 {
    let whole = area * (at[0] + at[1] + at[2]) / 3.0;
    let is_above = at.map(|x| x > 0.0);
    let Some(odd) = (0..3)
        .find(|&k| is_above[k] != is_above[(k + 1) % 3] && is_above[k] != is_above[(k + 2) % 3])
    else {
        return whole.abs();
    };
    let [a, b, c] = [at[odd], at[(odd + 1) % 3], at[(odd + 2) % 3]];
    let own = area * (a / (a - b)) * (a / (a - c)) * a.abs() / 3.0;
    let rest = if is_above[odd] { -whole } else { whole };
    rest + 2.0 * own
}

#[cfg(test)]
mod tests {
    use feruscad_kernel::{BoxPosition, block};

    use super::*;
    use crate::bend::skin::Turn;

    #[test]
    fn a_sum_of_sizes_counts_both_sides() {
        assert!((sum_of_sizes([3.0, 3.0, 3.0], 2.0) - 6.0).abs() < 1e-12);
        assert!((sum_of_sizes([-3.0, -3.0, -3.0], 2.0) - 6.0).abs() < 1e-12);
        // half of a square from -1 to 1 along the diagonal
        let exact = |a: f64, b: f64, c: f64| {
            let steps = 400;
            let mut sum = 0.0;
            for i in 0..steps {
                for j in 0..steps - i {
                    let at = |k: i32| (f64::from(k) + 1.0 / 3.0) / f64::from(steps);
                    sum += (a + (b - a) * at(i) + (c - a) * at(j)).abs();
                    if j + 1 < steps - i {
                        let at = |k: i32| (f64::from(k) + 2.0 / 3.0) / f64::from(steps);
                        sum += (a + (b - a) * at(i) + (c - a) * at(j)).abs();
                    }
                }
            }
            sum / f64::from(steps * steps)
        };
        for at in [[1.0, -1.0, 0.5], [-2.0, 1.0, 1.0], [0.0, -1.0, 2.0]] {
            let [a, b, c] = at;
            assert!(
                (sum_of_sizes(at, 1.0) - exact(a, b, c)).abs() < 1e-3,
                "{at:?}"
            );
        }
    }

    /// An arm takes at least 4 F l / (w t^2), which is two thirds of the formula, and a rod F / (w t)
    #[test]
    fn an_arm_takes_at_least_two_thirds_of_the_formula() {
        let (long, wide, t) = (30.0, 6.0, 4.0);
        let part = block(
            v3(long, wide, t),
            BoxPosition::Center(v3(long / 2.0, 0.0, 0.0)),
        )
        .unwrap();
        for turn in 0..Turn::COUNT {
            let skin = Skin::new(&part, Turn::number(turn));
            let there = |x, y, z| skin.turn.there(v3(x, y, z));
            let end = |x| {
                let corners = [(-3.0, -2.0), (-3.0, 2.0), (3.0, -2.0), (3.0, 2.0)];
                corners.map(|(y, z)| there(x, y, z)).to_vec()
            };
            let axes = [
                there(1.0, 0.0, 0.0),
                there(0.0, 1.0, 0.0),
                there(0.0, 0.0, 1.0),
            ];
            let of = |force| {
                let load = Force {
                    force,
                    at: there(long, 0.0, 0.0),
                    places: end(long),
                };
                least_stress(&skin, &[load], &end(0.0), &axes)
            };
            let bent = of(there(0.0, 0.0, 10.0));
            let formula = 4.0 * 10.0 * long / (wide * t * t);
            // the first cut is a bit off the wall
            assert!(bent < formula && bent > 0.97 * formula, "{bent} {formula}");
            let pulled = of(there(48.0, 0.0, 0.0));
            assert!((pulled - 2.0).abs() < 1e-9, "{pulled}");
        }
    }
}
