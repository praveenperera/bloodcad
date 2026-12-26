//! The pull that the balance of forces demands in a cut through a part
//!
//! Where every load on one side of a cut is known and nothing holds that side, the cut has to carry them, whatever the
//! part looks like. This needs no mesh, no stiffness and no way to even out a peak, so a solver that lost strain under
//! a groove or closed a slot falls below it, and has no measure to hide behind

use std::collections::BTreeMap;

use crate::case::{Case, Inside, Push};
use crate::patch::Patch;
use crate::point::{Point, point};
use crate::surface::{Surface, edge_of, edges};

/// How many cuts along one direction, at the most
const MOST_CUTS: usize = 600;
/// How far beside a step of the part a cut lies, in mm
const BESIDE: f64 = 0.002;

/// A cut that carries more than any other in its direction
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    /// Square to the cut
    pub facing: Point,
    /// How far along that direction it lies, in mm
    pub at: f64,
    /// What is left of the part there, in mm2
    pub area: f64,
    /// The largest pull in it, in MPa, when the stress runs along straight lines, as `6 M / (w t t)` has it. It is the
    /// even pull of the force alone where the cut has several pieces, since nothing makes these bend as one
    pub pull: f64,
}

/// A force at a place, and a moment
struct Load {
    at: Point,
    force: Point,
    moment: Point,
    /// The corners of the loaded face
    face: Vec<Point>,
}

/// The cut with the largest pull along the layers and the one across them, for a case whose loads are given
///
/// Cuts that lean against the layers are left out, since neither limit belongs to them. A part with a core has none
pub fn cuts(s: &Surface, case: &Case) -> (Option<Cut>, Option<Cut>) {
    if matches!(case.inside, Inside::Core { .. }) {
        return (None, None);
    }
    let scored = s.scored(&case.patches());
    let loads = case.loads.iter();
    let faces = Faces {
        part: s,
        holds: (case.holds.iter())
            .flat_map(|(patch, _)| corners_of(&scored, *patch))
            .collect(),
        loads: loads
            .map(|(patch, push)| load_of(&scored, *patch, *push))
            .collect(),
    };
    let (mut along, mut across): (Option<Cut>, Option<Cut>) = (None, None);
    for axis in directions(case) {
        let to_up = axis.dot(case.up).abs();
        let best = if to_up < 1e-6 {
            &mut along
        } else if to_up > 1.0 - 1e-6 {
            &mut across
        } else {
            continue;
        };
        for at in steps(s, axis) {
            for side in [1.0, -1.0] {
                let Some(own) = cut(&faces, axis * side, at * side) else {
                    continue;
                };
                if best.is_none_or(|old| own.pull > old.pull) {
                    *best = Some(own);
                }
            }
        }
    }
    (along, across)
}

/// The three axes, the direction of the layers, two square to it, and square to each flat face that is held or loaded
fn directions(case: &Case) -> Vec<Point> {
    let up = case.up;
    let first = up.square_to();
    let faces = case.patches().into_iter().filter_map(|patch| match patch {
        Patch::Flat { facing, .. } => Some(facing),
        Patch::Round { .. } => None,
    });
    let mut out: Vec<Point> = Point::AXES.to_vec();
    for one in [up, first, up.cross(first)].into_iter().chain(faces) {
        if out.iter().all(|own| own.dot(one).abs() < 1.0 - 1e-6) {
            out.push(one);
        }
    }
    out
}

/// Beside each step of the part, and some between two steps that are far apart
fn steps(s: &Surface, axis: Point) -> Vec<f64> {
    let mut all: Vec<f64> = s.points.iter().map(|a| a.dot(axis)).collect();
    all.sort_by(f64::total_cmp);
    all.dedup_by(|a, b| (*a - *b).abs() < 4.0 * BESIDE);
    let length = all.last().zip(all.first()).map_or(0.0, |(a, b)| a - b);
    let mut out = vec![];
    for pair in all.windows(2) {
        let (low, high) = (pair[0] + BESIDE, pair[1] - BESIDE);
        let count = ((high - low) / length * 80.0).ceil().max(1.0) as usize;
        out.extend((0..=count).map(|i| low + (high - low) * i as f64 / count as f64));
    }
    let every = out.len().div_ceil(MOST_CUTS).max(1);
    out.into_iter().step_by(every).collect()
}

/// A part with what holds it and what loads it
struct Faces<'a> {
    part: &'a Surface,
    holds: Vec<Point>,
    loads: Vec<Load>,
}

fn corners_of(s: &Surface, patch: Patch) -> Vec<Point> {
    let own = (0..s.corners.len()).filter(|t| patch.has(s, *t));
    own.flat_map(|t| s.places(t)).collect()
}

fn load_of(s: &Surface, patch: Patch, push: Push) -> Load {
    let none = point(0.0, 0.0, 0.0);
    let own = (0..s.corners.len()).filter(|t| patch.has(s, *t));
    let (mut area, mut middle, mut toward, mut around) = (0.0, none, none, none);
    for t in own {
        let half = s.around(t) * 0.5;
        area += half.len();
        middle = middle + s.middle(t) * half.len();
        toward = toward - half;
        around = around - s.middle(t).cross(half);
    }
    let at = middle * (1.0 / area);
    let (force, moment) = match push {
        Push::Force(way) => (way, none),
        // the moment of the pressure around the middle of the face
        Push::Pressure(size) => (toward * size, (around - at.cross(toward)) * size),
        Push::Twist { axis, moment, .. } => (none, axis * moment),
    };
    Load {
        at,
        force,
        moment,
        face: corners_of(s, patch),
    }
}

/// What the cut at `at` along `n` has to carry for all that lies before it, seen from there. None when a hold or only
/// a part of a load lies there, or no load at all
fn cut(faces: &Faces, n: Point, at: f64) -> Option<Cut> {
    let side = |face: &[Point]| {
        let far = face.iter().map(|a| a.dot(n) - at);
        far.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
            (low.min(x), high.max(x))
        })
    };
    // a hold before the cut takes a part that nobody knows
    if side(&faces.holds).0 < BESIDE / 2.0 {
        return None;
    }
    let mut before = vec![];
    for load in &faces.loads {
        let (low, high) = side(&load.face);
        if high < 0.0 {
            before.push(load);
        } else if low < 0.0 {
            return None;
        }
    }
    if before.is_empty() {
        return None;
    }
    let plane = Plane::of(faces.part, n, at)?;
    let force = before
        .iter()
        .fold(point(0.0, 0.0, 0.0), |sum, one| sum + one.force);
    let moment = before.iter().fold(point(0.0, 0.0, 0.0), |sum, one| {
        sum + one.moment + (one.at - plane.middle).cross(one.force)
    });
    Some(Cut {
        facing: n,
        at,
        area: plane.area,
        pull: plane.pull(force, moment),
    })
}

/// The shape of a cut
struct Plane {
    n: Point,
    u: Point,
    v: Point,
    area: f64,
    middle: Point,
    /// Second moments around the middle: along u, along v and mixed
    second: [f64; 3],
    pieces: usize,
    /// Its corners from the middle, along u and v
    corners: Vec<(f64, f64)>,
}

impl Plane {
    fn of(s: &Surface, n: Point, at: f64) -> Option<Self> {
        let u = n.square_to();
        let v = n.cross(u);
        // each triangle that the plane crosses gives a line, with the part on its left. Both ends lie on edges that
        // the next triangle has too
        type Side = ((usize, usize), (f64, f64));
        let mut lines: BTreeMap<(usize, usize), (Side, Side)> = BTreeMap::new();
        for t in 0..s.corners.len() {
            let mut ends: Vec<Side> = vec![];
            for (a, b) in edges(s.corners[t]) {
                let (from, to) = (s.points[a].dot(n) - at, s.points[b].dot(n) - at);
                if (from < 0.0) == (to < 0.0) {
                    continue;
                }
                let place = s.points[a] + (s.points[b] - s.points[a]) * (from / (from - to));
                ends.push((edge_of(a, b), (place.dot(u), place.dot(v))));
            }
            let [one, two] = ends[..] else { continue };
            // the way of the line with the part on its left is n x normal
            let left = n.cross(s.normal(t));
            let way = (two.1.0 - one.1.0) * left.dot(u) + (two.1.1 - one.1.1) * left.dot(v);
            let (one, two) = if way < 0.0 { (two, one) } else { (one, two) };
            lines.insert(one.0, (one, two));
        }
        let (mut area, mut first, mut second) = (0.0, (0.0, 0.0), [0.0; 3]);
        let mut corners = vec![];
        let mut pieces = 0;
        while let Some((_, (start, mut now))) = lines.pop_first() {
            let mut own = vec![start.1, now.1];
            while now.0 != start.0 {
                let (_, next) = lines.remove(&now.0)?;
                now = next;
                own.push(now.1);
            }
            let mut size = 0.0;
            for pair in own.windows(2) {
                let ((x, y), (z, w)) = (pair[0], pair[1]);
                let k = x * w - z * y;
                size += k / 2.0;
                first.0 += k * (x + z) / 6.0;
                first.1 += k * (y + w) / 6.0;
                second[0] += k * (x * x + x * z + z * z) / 12.0;
                second[1] += k * (y * y + y * w + w * w) / 12.0;
                second[2] += k * (x * w + 2.0 * x * y + 2.0 * z * w + z * y) / 24.0;
            }
            area += size;
            pieces += usize::from(size > 0.0);
            corners.extend(own);
        }
        if area.is_nan() || area <= 1e-9 {
            return None;
        }
        let (x, y) = (first.0 / area, first.1 / area);
        let second = [
            second[0] - area * x * x,
            second[1] - area * y * y,
            second[2] - area * x * y,
        ];
        corners.iter_mut().for_each(|a| *a = (a.0 - x, a.1 - y));
        Some(Self {
            n,
            u,
            v,
            area,
            middle: u * x + v * y + n * at,
            second,
            pieces,
            corners,
        })
    }

    /// The largest pull when `force` and `moment` around its middle act on the part before it
    fn pull(&self, force: Point, moment: Point) -> f64 {
        // what lies behind the cut pulls back at the part before it
        let even = -force.dot(self.n) / self.area;
        if self.pieces != 1 {
            return even.max(0.0);
        }
        let [uu, vv, uv] = self.second;
        let (a, b) = (moment.dot(self.v), -moment.dot(self.u));
        let whole = uu * vv - uv * uv;
        let (du, dv) = ((a * vv - b * uv) / whole, (b * uu - a * uv) / whole);
        let each = self.corners.iter().map(|(x, y)| even + du * x + dv * y);
        each.fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASE: &str = "part a.stl\nstiffness 2800 ratio 0.35\nallowed along 0.012 across 0.006\nsolid\nup 0 0 1\n\
        hold face 0 5 2 facing -1 0 0 size 10 4 along 0 1 0\n";

    #[test]
    fn a_bent_arm_has_six_moments_over_width_and_height_twice() {
        let text =
            format!("{CASE}load face 75 5 4 facing 0 0 1 size 10 10 along 1 0 0 force 0 0 -10\n");
        let (along, across) = cuts(
            &Surface::cuboid(80.0, 10.0, 4.0),
            &Case::parse(&text).unwrap(),
        );
        let along = along.unwrap();
        // 10 N, 75 mm away, on 10 x 4 mm
        assert!(
            (along.pull / (6.0 * 750.0 / 160.0) - 1.0).abs() < 1e-3,
            "{along:?}"
        );
        assert!((along.area - 40.0).abs() < 1e-9);
        // nothing pulls the layers of a lying arm apart
        assert!(across.is_none_or(|own| own.pull < 1.0), "{across:?}");
    }
    #[test]
    fn a_pull_spreads_over_what_is_left() {
        let text =
            format!("{CASE}load face 80 5 2 facing 1 0 0 size 10 4 along 0 1 0 force 400 0 0\n");
        let (along, _) = cuts(
            &Surface::cuboid(80.0, 10.0, 4.0),
            &Case::parse(&text).unwrap(),
        );
        assert!((along.unwrap().pull - 10.0).abs() < 1e-6);
    }
}
