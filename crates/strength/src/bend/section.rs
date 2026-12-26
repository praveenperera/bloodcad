//! What the balance of forces asks of the section through a place
//!
//! Whatever peaks a rounding, a hole or the edge of a held face adds, the section behind it carries
//! some force and some bending. Spread as evenly as an even pull and an even bending can, they are the
//! stress of the formulas for a bar and an arm. So this is the low end of a stress, and the only one
//! that tells that a part breaks
//!
//! The force and the bending are the sum of all loads and pushes on one side of the section. That sum
//! does not hang on how well the cells tell the stress. It needs a section that parts the material in two:
//! what one side of a hole carries alone is no matter of balance, but both sides together are

use feruscad_kernel::{V3, in_parallel, v3};

use crate::bend::balance::{between, sum_of_sizes};
use crate::bend::skin::Skin;
use crate::bend::stage::{Setup, Stage};
use crate::bend::stiff::Stress;
use crate::bend::stress::Spot;
use crate::bend::touch::Patch;
use crate::bend::worst::Asks;

/// How far before and behind a place the section may lie, as shares of the length of its line. A place on
/// an inner edge is where a narrow part meets a wide one, and only the section on one side tells
const STEPS: [f64; 6] = [-0.1, -0.03, -0.004, 0.004, 0.03, 0.1];

/// So many more lie evenly along each of the ways of the part, as what is pushed the most may lie far
/// from what is pulled the most. Others go between the corners of the surface, for narrow grooves that the
/// cells may not have seen
const ALONG: usize = 24;

/// The formula for a bent arm asks at most so many times what the balance of forces proves: 1.5 times for
/// a square bar and 1.7 for a round one. In an odder section, a thin tip far from the middle would be asked
/// much more, though the rest may carry it all. So only what is proven counts there
const OF_BARS: f64 = 1.72;

/// Lines in a section around which one side of the part could turn
const TURNS: usize = 24;

/// A force on a small piece of the surface
#[derive(Clone, Copy, Debug)]
pub(crate) struct Push {
    pub(crate) at: V3,
    pub(crate) force: V3,
    /// The triangle of the surface that it lies in
    pub(crate) triangle: u32,
    /// It is spread evenly over that whole triangle, so a section can part it
    pub(crate) is_spread: bool,
}

/// All that is known to choose sections and to sum up what they carry
pub(crate) struct Sections<'a> {
    skin: &'a Skin,
    /// The loads, and what holds the part against them. They add up to nothing
    pushes: Vec<Push>,
    /// Where something holds or stops the part. What pushes there lies close to the edge, so a section
    /// that meets such a place may carry a peak alone
    stops: Vec<&'a Patch>,
    /// The ways of the part as somebody drew it, along which most parts are cut the shortest
    axes: [V3; 3],
}

impl<'a> Sections<'a> {
    pub(crate) fn new(setup: &'a Setup, stage: &Stage) -> Self {
        let axes = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
        Self {
            skin: &setup.skin,
            pushes: stage.pushes(setup),
            stops: setup.held.iter().chain(&setup.against).collect(),
            axes: axes.map(|way| setup.skin.turn.there(way)),
        }
    }

    /// The most that the balance of forces asks of any section, by one measure, and where. They go through
    /// these places, each with its stress and the length of its line, and all along the part
    pub(crate) fn least(&self, places: &[(&Spot, Stress, f64)], asks: Asks) -> (f64, V3) {
        let mut planes: Vec<(V3, V3)> = Vec::new();
        for &(spot, evened, long) in places {
            let at = spot.at + spot.way.unwrap_or_default() * (0.02 * long);
            for normal in self.normals(evened, spot.way, asks) {
                planes.extend(STEPS.map(|step| (at + normal * (step * long), normal)));
            }
        }
        let along: &[V3] = match &asks {
            Asks::Lines => &self.axes,
            Asks::Layers(up) => std::slice::from_ref(up),
            Asks::LayersInAnyWay | Asks::Walls { .. } => &[],
        };
        for &way in along {
            let far = self.skin.points.iter().map(|p| p.dot(way));
            let (low, high) = far.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
            let share = |n: usize| (n as f64 + 0.5) / ALONG as f64;
            let at = |n| way * (low + (high - low) * share(n));
            planes.extend((0..ALONG).map(|n| (at(n), way)));
            let between = between(self.skin, way, 1e-6 * (high - low));
            planes.extend(between.into_iter().map(|far| (way * far, way)));
        }
        let each = in_parallel(&planes, |&(at, normal)| self.across(at, normal, asks));
        let mut each: Vec<Asked> = each.into_iter().flatten().collect();
        each.sort_by(|a, b| b.much.total_cmp(&a.much));
        let none = (0.0, V3::default());
        let mut most: (f64, V3) = none;
        for asked in each {
            // what counts is never more than the formula
            if asked.much <= most.0 {
                break;
            }
            let much = asked.section.shear_of(asks);
            let much = much.max(asked.much * asked.section.share_that_counts());
            if much > most.0 {
                most = (much, asked.at);
            }
        }
        most
    }

    /// Across what the sections go: what pulls or pushes the most there, or the layers themselves
    fn normals(&self, s: Stress, way: Option<V3>, asks: Asks) -> Vec<V3> {
        match asks {
            Asks::Layers(up) => vec![up],
            // laid another way, nothing may pull at its layers
            Asks::LayersInAnyWay => Vec::new(),
            // what the lines of a wall take from each other was never measured. That it is no more than
            // layers do is careful for a part to hold, and tells nothing of when one breaks
            Asks::Walls { .. } => Vec::new(),
            Asks::Lines => {
                // the section holds the line, so it goes across the narrowest material
                let way = way.unwrap_or(v3(0.0, 0.0, 1.0));
                let (a, b) = beside(way);
                let (aa, ab, bb) = (a.dot(on(s, a)), a.dot(on(s, b)), b.dot(on(s, b)));
                let turn = 0.5 * feruscad_trig::atan2(2.0 * ab, aa - bb);
                let (sin, cos) = feruscad_trig::sin_cos(turn);
                let main = [a * cos + b * sin, b * cos - a * sin, way];
                main.into_iter().chain(self.axes).collect()
            }
        }
    }

    /// What is asked in one plane: of each piece in it that parts the material in two
    /// alone, and of all of them together. None of those that meet a stop count
    fn across(&self, at: V3, normal: V3, asks: Asks) -> Vec<Asked> {
        let (a, b) = beside(normal);
        let above: Vec<bool> = (self.skin.points.iter())
            .map(|p| (*p - at).dot(normal) > 0.0)
            .collect();
        let loops = self.loops(at, normal, &above, |p| [(p - at).dot(a), (p - at).dot(b)]);
        let is_above = |push: &Push| (push.at - at).dot(normal) > 0.0;
        let all: Vec<&Loop> = loops.iter().collect();
        let mut found = vec![self.sum(&all, is_above, at, normal)];
        // how many others lie around the start of each
        let depth: Vec<usize> = (0..loops.len())
            .map(|n| {
                let others = loops.iter().enumerate().filter(|&(m, _)| m != n);
                let around = others.filter(|(_, l)| is_within(&l.outline, loops[n].outline[0]));
                around.count()
            })
            .collect();
        let outer: Vec<usize> = (0..loops.len())
            .filter(|&n| depth[n].is_multiple_of(2))
            .collect();
        for &n in outer.iter().filter(|_| outer.len() > 1) {
            // a piece with the holes in it
            let is_hole = |&m: &usize| {
                depth[m] == depth[n] + 1 && is_within(&loops[n].outline, loops[m].outline[0])
            };
            let own = std::iter::once(n).chain((0..loops.len()).filter(is_hole));
            let own: Vec<&Loop> = own.map(|n| &loops[n]).collect();
            if own.iter().any(|l| l.is_stopped) {
                continue;
            }
            if let Some(sides) = self.sides(&own, &above) {
                // away from the section, a push is on the side to which the surface goes on
                let is_beyond =
                    |push: &Push| sides[push.triangle as usize].unwrap_or(is_above(push));
                found.push(self.sum(&own, is_beyond, at, normal));
            }
        }
        let of = found.into_iter().flatten().map(|section| {
            let (much, [x, y]) = section.least(asks);
            Asked {
                much,
                at: at + a * x + b * y,
                section,
            }
        });
        of.collect()
    }

    /// On which side of these lines each triangle lies, if they part the surface in two. Nothing for the
    /// triangles that they cross
    fn sides(&self, own: &[&Loop], above: &[bool]) -> Option<Vec<Option<bool>>> {
        let mut is_crossed = vec![false; self.skin.triangles.len()];
        for &t in own.iter().flat_map(|l| &l.triangles) {
            is_crossed[t as usize] = true;
        }
        let mut first: Vec<u32> = (0..self.skin.points.len() as u32).collect();
        let find = |first: &mut Vec<u32>, mut p: u32| {
            while first[p as usize] != p {
                first[p as usize] = first[first[p as usize] as usize];
                p = first[p as usize];
            }
            p
        };
        for (corners, is_crossed) in self.skin.triangles.iter().zip(&is_crossed) {
            for (p, q) in [(0, 1), (1, 2), (2, 0)].map(|(i, j)| (corners[i], corners[j])) {
                if !is_crossed || above[p as usize] == above[q as usize] {
                    let (p, q) = (find(&mut first, p), find(&mut first, q));
                    first[p as usize] = q;
                }
            }
        }
        // what hangs together with the corners on each side
        let mut ends = [Vec::new(), Vec::new()];
        for &t in own.iter().flat_map(|l| &l.triangles) {
            for p in self.skin.triangles[t as usize] {
                let of = find(&mut first, p);
                let own = &mut ends[usize::from(above[p as usize])];
                if !own.contains(&of) {
                    own.push(of);
                }
            }
        }
        let [low, high] = ends;
        if low.iter().any(|p| high.contains(p)) {
            return None;
        }
        let sides = self.skin.triangles.iter().zip(is_crossed);
        let sides = sides.map(|(corners, is_crossed)| {
            (!is_crossed).then(|| high.contains(&find(&mut first, corners[0])))
        });
        Some(sides.collect())
    }

    /// What the pushes on one side ask of the material within these lines
    fn sum(
        &self,
        own: &[&Loop],
        is_beyond: impl Fn(&Push) -> bool,
        at: V3,
        normal: V3,
    ) -> Option<Section> {
        if own.iter().any(|l| l.is_stopped) {
            return None;
        }
        // the area and its moments, from the triangles between the start and each side. All lines go
        // around the material the same way, so holes count below zero
        let mut sums = [0.0; 6];
        for l in own {
            let mut p = l.outline[l.outline.len() - 1];
            for &q in &l.outline {
                let twice = p[0] * q[1] - p[1] * q[0];
                let second = |i: usize, j: usize| {
                    let sum = [p[0] + q[0], p[1] + q[1]];
                    (sum[i] * sum[j] + p[i] * p[j] + q[i] * q[j]) / 24.0
                };
                let of = [
                    0.5,
                    (p[0] + q[0]) / 6.0,
                    (p[1] + q[1]) / 6.0,
                    second(0, 0),
                    second(0, 1),
                    second(1, 1),
                ];
                for (to, x) in sums.iter_mut().zip(of) {
                    *to += twice * x;
                }
                p = q;
            }
        }
        let sums = sums.map(|x| x * sums[0].signum());
        let area = sums[0];
        if area <= 0.0 {
            return None;
        }
        let middle = [sums[1] / area, sums[2] / area];
        let spread = [
            sums[3] - area * middle[0] * middle[0],
            sums[4] - area * middle[0] * middle[1],
            sums[5] - area * middle[1] * middle[1],
        ];
        let (a, b) = beside(normal);
        let center = at + a * middle[0] + b * middle[1];
        let (mut force, mut turn) = (V3::default(), V3::default());
        let mut is_crossed = vec![false; self.skin.triangles.len()];
        for &t in own.iter().flat_map(|l| &l.triangles) {
            is_crossed[t as usize] = true;
        }
        for push in &self.pushes {
            let (to, share) = if push.is_spread && is_crossed[push.triangle as usize] {
                beyond(self.skin.places(push.triangle), at, normal)
            } else if is_beyond(push) {
                (push.at, 1.0)
            } else {
                continue;
            };
            force = force + push.force * share;
            turn = turn + (to - center).cross(push.force * share);
        }
        let sides = |l: &&Loop| {
            let before = l.outline.iter().cycle().skip(l.outline.len() - 1);
            let own: Vec<_> = before.zip(&l.outline).map(|(&p, &q)| [p, q]).collect();
            own
        };
        Some(Section {
            sides: own.iter().flat_map(sides).collect(),
            middle,
            spread,
            area,
            pull: force.dot(normal) / area,
            shear: (force - normal * force.dot(normal)).len() / area,
            turns: [-turn.dot(b), turn.dot(a)],
        })
    }

    /// Where the surface meets a plane, as closed lines around the material
    fn loops(
        &self,
        at: V3,
        normal: V3,
        above: &[bool],
        flat: impl Fn(V3) -> [f64; 2],
    ) -> Vec<Loop> {
        let skin = self.skin;
        // the side at which the line leaves a triangle, if it is met at all
        let leaves = |t: u32| {
            let own = skin.triangles[t as usize].map(|p| above[p as usize]);
            (0..3).find(|&j| own[j] && !own[(j + 1) % 3])
        };
        let mut is_done = vec![false; skin.triangles.len()];
        let mut out = Vec::new();
        for first in 0..skin.triangles.len() as u32 {
            let mut own = Loop {
                outline: Vec::new(),
                triangles: Vec::new(),
                is_stopped: false,
            };
            let mut t = first;
            while !is_done[t as usize] {
                is_done[t as usize] = true;
                let Some(side) = leaves(t) else { break };
                let places = skin.places(t);
                let (p, q, r) = (places[side], places[(side + 1) % 3], places[(side + 2) % 3]);
                let far = |p: V3| (p - at).dot(normal);
                let meet = |p: V3, q: V3| p + (q - p) * (far(p) / (far(p) - far(q)));
                let end = meet(p, q);
                // the third corner is on one side or the other, and so is where the line came in
                let start = if far(r) > 0.0 { meet(r, q) } else { meet(p, r) };
                own.outline.push(flat(end));
                own.triangles.push(t);
                own.is_stopped |= self.stops.iter().any(|s| s.meets(t, start, end));
                t = skin.beside[t as usize][side];
            }
            if own.outline.len() > 2 {
                out.push(own);
            }
        }
        out
    }
}

/// A closed line around some material, or around a hole in it
struct Loop {
    outline: Vec<[f64; 2]>,
    /// The triangles of the surface that it crosses
    triangles: Vec<u32>,
    is_stopped: bool,
}

/// What a section asks by the formula, and where
struct Asked {
    much: f64,
    at: V3,
    section: Section,
}

/// The middle of the part of a triangle that is beyond a plane, and its share of the whole
fn beyond(places: [V3; 3], at: V3, normal: V3) -> (V3, f64) {
    let far = places.map(|p| (p - at).dot(normal));
    let mut own: Vec<V3> = Vec::new();
    for j in 0..3 {
        let k = (j + 1) % 3;
        if far[j] > 0.0 {
            own.push(places[j]);
        }
        if (far[j] > 0.0) != (far[k] > 0.0) {
            own.push(places[j] + (places[k] - places[j]) * (far[j] / (far[j] - far[k])));
        }
    }
    let size = |p: V3, q: V3, r: V3| (q - p).cross(r - p).len();
    let whole = size(places[0], places[1], places[2]);
    let (mut sum, mut area) = (V3::default(), 0.0);
    for pair in own.windows(2).skip(1) {
        let each = size(own[0], pair[0], pair[1]);
        sum = sum + (own[0] + pair[0] + pair[1]) * (each / 3.0);
        area += each;
    }
    if area <= 0.0 {
        return (at, 0.0);
    }
    (sum * (1.0 / area), area / whole)
}

/// What a section carries, for each area of it
struct Section {
    /// All around its material, holes the other way around
    sides: Vec<[[f64; 2]; 2]>,
    area: f64,
    middle: [f64; 2],
    /// The second moments of the area
    spread: [f64; 3],
    pull: f64,
    shear: f64,
    /// The bending, as the sum of the pull times the way along each of the two ways in the section
    turns: [f64; 2],
}

impl Section {
    /// What some place of it is asked at least, and that place. Bars are pulled, so a push alone never
    /// tells that a part breaks
    fn least(&self, asks: Asks) -> (f64, [f64; 2]) {
        let [uu, uv, vv] = self.spread;
        let [u, v] = self.turns;
        let whole = (uu * vv - uv * uv).max(f64::MIN_POSITIVE);
        let slope = [(u * vv - v * uv) / whole, (v * uu - u * uv) / whole];
        let middle = self.middle;
        let at = |p: [f64; 2]| {
            let from = [p[0] - middle[0], p[1] - middle[1]];
            (self.pull + slope[0] * from[0] + slope[1] * from[1], p)
        };
        let ends = self.sides.iter().map(|side| at(side[0]));
        let none = (self.shear_of(asks), middle);
        ends.fold(none, |a, b| if b.0 > a.0 { b } else { a })
    }

    /// The even shear. How much of it layers take was not measured either
    fn shear_of(&self, asks: Asks) -> f64 {
        match asks {
            Asks::Lines => self.shear,
            _ => 0.0,
        }
    }

    /// How much of what the formula asks counts, which is all of it unless the section is odd or
    /// under axial compression where a zero-tension field may carry the load
    ///
    /// For any way in which one side of the part could move as a whole, the work of what it carries is
    /// that of the stress in the section. So some place there is under at least that work over the way of
    /// all places together
    fn share_that_counts(&self) -> f64 {
        let [uu, uv, vv] = self.spread;
        let [u, v] = self.turns;
        let whole = (uu * vv - uv * uv).max(f64::MIN_POSITIVE);
        let slope = [(u * vv - v * uv) / whole, (v * uu - u * uv) / whole];
        let from = |p: [f64; 2]| [p[0] - self.middle[0], p[1] - self.middle[1]];
        let sides: Vec<[[f64; 2]; 2]> = self.sides.iter().map(|side| side.map(from)).collect();
        let along = |way: [f64; 2], p: [f64; 2]| way[0] * p[0] + way[1] * p[1];
        let bend_most = sides
            .iter()
            .map(|side| along(slope, side[0]).abs())
            .fold(0.0, f64::max);
        let tensile_formula = sides
            .iter()
            .map(|side| self.pull + along(slope, side[0]))
            .fold(0.0, f64::max);
        if tensile_formula <= 0.0 {
            return 0.0;
        }
        // under real axial compression, a 100% compressive stress field exists whenever the resultant
        // lies inside the convex hull; only the exact one-sided tensile lower bound counts
        if self.pull < -1e-6 * bend_most {
            let mut tensile_proof = 0.0_f64;
            let mut try_way = |way: [f64; 2]| {
                let long = along(way, way).sqrt();
                if long <= 0.0 {
                    return;
                }
                let way = way.map(|x| x / long);
                let w_min = sides
                    .iter()
                    .map(|[p, _]| along(way, *p))
                    .fold(f64::INFINITY, f64::min);
                if w_min < 0.0 {
                    let bound = self.pull + along(way, self.turns) / (self.area * -w_min);
                    tensile_proof = tensile_proof.max(bound);
                }
            };
            try_way(slope);
            try_way(self.turns);
            for n in 0..TURNS {
                let angle = 2.0 * std::f64::consts::PI * n as f64 / TURNS as f64;
                let (sin, cos) = feruscad_trig::sin_cos(angle);
                try_way([cos, sin]);
            }
            return (tensile_proof / tensile_formula).clamp(0.0, 1.0);
        }
        let pull = self.pull.max(0.0);
        let mut bend_proof = 0.0_f64;
        let mut proof = pull;
        for way in [slope, self.turns] {
            let long = along(way, way).sqrt();
            if long <= 0.0 {
                continue;
            }
            let way = way.map(|x| x / long);
            let wide = sides
                .iter()
                .map(|side| along(way, side[0]).abs())
                .fold(0.0, f64::max);
            for n in 0..=TURNS {
                let off = wide * (2.0 * n as f64 / TURNS as f64 - 1.0);
                let sum: f64 = (sides.iter())
                    .map(|[p, q]| {
                        let twice = p[0] * q[1] - p[1] * q[0];
                        let far = [-off, along(way, *p) - off, along(way, *q) - off];
                        twice.signum() * sum_of_sizes(far, twice.abs() / 2.0)
                    })
                    .sum();
                let denom = sum.abs().max(f64::MIN_POSITIVE);
                bend_proof = bend_proof.max(along(way, self.turns).abs() / denom);
                let work = along(way, self.turns) - off * pull * self.area;
                proof = proof.max(work.abs() / denom);
            }
        }
        if bend_most <= OF_BARS * bend_proof {
            1.0
        } else {
            (proof / tensile_formula).clamp(0.0, 1.0)
        }
    }
}

/// Two ways square to one and to each other, so that the first, the second and that one are like x, y
/// and z
fn beside(way: V3) -> (V3, V3) {
    let side = if way.x.abs() < 0.6 {
        v3(1.0, 0.0, 0.0)
    } else {
        v3(0.0, 1.0, 0.0)
    };
    let a = way.cross(side).unit();
    (a, way.cross(a))
}

/// The force on a plane through a stress, over its area
fn on(s: Stress, n: V3) -> V3 {
    v3(
        s[0] * n.x + s[3] * n.y + s[5] * n.z,
        s[3] * n.x + s[1] * n.y + s[4] * n.z,
        s[5] * n.x + s[4] * n.y + s[2] * n.z,
    )
}

/// Whether a place lies within a closed line
fn is_within(outline: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut is_inside = false;
    let mut before = outline[outline.len() - 1];
    for &next in outline {
        if (before[1] > p[1]) != (next[1] > p[1]) {
            let share = (p[1] - before[1]) / (next[1] - before[1]);
            is_inside ^= p[0] < before[0] + share * (next[0] - before[0]);
        }
        before = next;
    }
    is_inside
}

#[cfg(test)]
mod tests {
    use feruscad_kernel::{BoxPosition, Solid, block};

    use super::*;
    use crate::bend::skin::Turn;

    fn boxed(low: V3, high: V3) -> Solid {
        block(high - low, BoxPosition::Center((low + high) * 0.5)).unwrap()
    }

    /// The least stress in the section through a place across a way, with these forces beyond it
    fn least(part: &Solid, pushes: &[(V3, V3)], at: V3, across: V3) -> [f64; 2] {
        [0, 1].map(|n| {
            let skin = Skin::new(part, Turn::number(n));
            let there = |v: V3| skin.turn.there(v);
            let far = |t: u32, p: V3| {
                feruscad_kernel::closest_on_triangle(p, skin.places(t)).distance_to(p)
            };
            let all = 0..skin.triangles.len() as u32;
            let pushes = pushes.iter().map(|&(at, force)| {
                let at = there(at);
                let near = |a: &u32, b: &u32| far(*a, at).total_cmp(&far(*b, at));
                Push {
                    at,
                    force: there(force),
                    triangle: all.clone().min_by(near).unwrap(),
                    is_spread: false,
                }
            });
            let sections = Sections {
                skin: &skin,
                pushes: pushes.collect(),
                stops: Vec::new(),
                axes: [V3::default(); 3],
            };
            let all = sections.across(there(at), there(across), Asks::Lines);
            all.iter().map(|a| a.much).fold(0.0, f64::max)
        })
    }

    const X: V3 = v3(1.0, 0.0, 0.0);

    #[track_caller]
    fn is(found: [f64; 2], exact: f64) {
        for x in found {
            assert!((x - exact).abs() < 1e-9 * exact, "{x} and not {exact}");
        }
    }

    #[test]
    fn an_arm_carries_what_the_formula_says_from_both_sides() {
        let arm = boxed(v3(0.0, 0.0, 0.0), v3(30.0, 6.0, 4.0));
        let at = v3(10.0, 3.0, 3.0);
        // 6 F l / (w t^2), and F / (w t) with it. The wall pulls at its top and pushes at its bottom
        let end = [
            (v3(30.0, 3.0, 2.0), v3(48.0, 0.0, 10.0)),
            (v3(0.0, 3.0, 2.0), v3(-48.0, 0.0, -10.0)),
            (v3(0.0, 3.0, 0.0), v3(-75.0, 0.0, 0.0)),
            (v3(0.0, 3.0, 4.0), v3(75.0, 0.0, 0.0)),
        ];
        let bent = 6.0 * 10.0 * 20.0 / (6.0 * 16.0);
        is(least(&arm, &end, at, X), bent + 2.0);
        is(least(&arm, &end, at, -X), bent + 2.0);
        // sideways the arm is wider
        let aside = [(v3(30.0, 3.0, 2.0), v3(0.0, 10.0, 0.0))];
        is(least(&arm, &aside, at, X), 6.0 * 10.0 * 20.0 / (4.0 * 36.0));
        // a push tells nothing but its shear
        let push = [(v3(30.0, 3.0, 2.0), v3(-48.0, 0.0, 0.0))];
        assert!(least(&arm, &push, at, X).iter().all(|x| *x < 1e-12));
    }

    /// What one side of the hole carries hangs on how stiff it is, and both together carry the load
    #[test]
    fn both_sides_of_a_hole_count_together() {
        let part = boxed(v3(0.0, 0.0, 0.0), v3(30.0, 12.0, 2.0));
        let part = part
            .cut(&boxed(v3(13.0, 4.0, -1.0), v3(17.0, 8.0, 3.0)))
            .unwrap();
        let end = [(v3(30.0, 6.0, 1.0), v3(160.0, 0.0, 0.0))];
        is(least(&part, &end, v3(15.0, 9.0, 1.0), X), 10.0);
    }

    /// A corner of the end that is pulled, cut off askew, is under the same pull as the rest
    #[test]
    fn a_section_parts_a_load() {
        let part = boxed(v3(0.0, 0.0, 0.0), v3(30.0, 6.0, 4.0));
        for turn in 0..Turn::COUNT {
            let skin = Skin::new(&part, Turn::number(turn));
            let pushes = (0..skin.triangles.len() as u32).filter_map(|triangle| {
                let places = skin.places(triangle);
                let there = skin.turn.there(X);
                let normal = (places[1] - places[0]).cross(places[2] - places[0]);
                (normal.unit().dot(there) > 0.9).then(|| Push {
                    at: (places[0] + places[1] + places[2]) * (1.0 / 3.0),
                    force: there * (2.0 * normal.len() / 2.0),
                    triangle,
                    is_spread: true,
                })
            });
            let sections = Sections {
                skin: &skin,
                pushes: pushes.collect(),
                stops: Vec::new(),
                axes: [V3::default(); 3],
            };
            let askew = v3(1.0, 1.0, 1.0).unit();
            for deep in [0.01, 0.5, 2.0] {
                let at = skin.turn.there(v3(30.0, 6.0, 4.0) - askew * deep);
                let all = sections.across(at, skin.turn.there(askew), Asks::Lines);
                assert_eq!(all.len(), 1);
                let of = &all[0].section;
                assert!((of.pull - 2.0 / 3.0).abs() < 1e-6, "{}", of.pull);
                assert!(
                    (of.shear - 2.0 * 2f64.sqrt() / 3.0).abs() < 1e-6,
                    "{}",
                    of.shear
                );
                // as even as it is, there is no bending
                assert!((all[0].much - of.shear).abs() < 1e-6, "{}", all[0].much);
            }
        }
    }

    /// A square section takes 1.5 times as much bending when all of it is at the limit as when its edge is,
    /// and one with three sides 2.343 times
    #[test]
    fn a_section_that_is_no_bar_counts_as_proven() {
        let section = |outline: &[[f64; 2]], spread: f64, area: f64| {
            let before = outline.iter().cycle().skip(outline.len() - 1);
            Section {
                sides: before.zip(outline).map(|(&p, &q)| [p, q]).collect(),
                area,
                middle: [0.0, 0.0],
                spread: [spread, 0.0, spread],
                pull: 0.0,
                shear: 0.0,
                turns: [0.0, 5.0],
            }
        };
        let square = [[-3.0, -3.0], [3.0, -3.0], [3.0, 3.0], [-3.0, 3.0]];
        let square = section(&square, 108.0, 36.0).share_that_counts();
        assert!((square - 1.0).abs() < 1e-9, "{square}");
        let half = 3f64.sqrt();
        let three = [[-half, -1.0], [half, -1.0], [0.0, 2.0]];
        let area = half * 3.0;
        let three = section(&three, 2.0 * half * 27.0 / 36.0, area).share_that_counts();
        assert!((three - 1.0 / 2.343).abs() < 0.01, "{three}");
    }

    /// Of two arms that one root holds, each carries its own load
    #[test]
    fn one_arm_of_two_counts_alone() {
        let part = boxed(v3(0.0, 0.0, 0.0), v3(30.0, 6.0, 10.0));
        let part = part
            .cut(&boxed(v3(5.0, -1.0, 4.0), v3(31.0, 7.0, 6.0)))
            .unwrap();
        let ends = [
            (v3(30.0, 3.0, 2.0), v3(0.0, 0.0, -10.0)),
            (v3(30.0, 3.0, 8.0), v3(0.0, 0.0, 10.0)),
        ];
        let bent = 6.0 * 10.0 * 20.0 / (6.0 * 16.0);
        is(least(&part, &ends, v3(10.0, 3.0, 1.0), X), bent);
        is(least(&part, &ends, v3(10.0, 3.0, 9.0), X), bent);
    }

    /// An asymmetric T-section under compression and bending whose resultant lies inside the section
    /// admits a 100% compressive stress field and proves no tensile failure
    #[test]
    fn a_compressed_asymmetric_t_section_has_no_proven_tension() {
        // flange 20x2 at y in [-3, -1], web 2x10 at y in [-1, 9]; area = 60, centroid at [0, 0]
        let outline = [
            [-10.0, -3.0],
            [10.0, -3.0],
            [10.0, -1.0],
            [1.0, -1.0],
            [1.0, 9.0],
            [-1.0, 9.0],
            [-1.0, -1.0],
            [-10.0, -1.0],
        ];
        let before = outline.iter().cycle().skip(outline.len() - 1);
        let sides: Vec<[[f64; 2]; 2]> = before.zip(&outline).map(|(&p, &q)| [p, q]).collect();
        let make = |moment: f64| Section {
            sides: sides.clone(),
            area: 60.0,
            middle: [0.0, 0.0],
            // here I_x = 1336.67, I_y = 660.0 (u is x and v is y, so bending about x uses spread[2] = I_xx = 660)
            spread: [1_336.666_666_666_7, 0.0, 660.0],
            pull: -40.0,
            shear: 0.0,
            turns: [0.0, moment],
        };
        // with N = -2400 N, M = 4800 N*mm -> resultant at y = -2.0 (inside flange [-3, -1])
        // elastic Navier at rib tip y = +9 is -40 + 4800/660 * 9 = +25.45 MPa
        let inside = make(4800.0);
        assert!(inside.least(Asks::Lines).0 > 25.0);
        assert_eq!(inside.share_that_counts(), 0.0);

        // with M = 9600 N*mm -> resultant at y = -4.0 (outside flange): exact one-sided tensile proof is
        // -40 + 9600 / (60 * 3) = +13.33 MPa
        let outside = make(9600.0);
        let proven = outside.least(Asks::Lines).0 * outside.share_that_counts();
        assert!((proven - 40.0 / 3.0).abs() < 0.1, "{proven}");
    }

    /// Scaling both axial pull and bending moment down to tiny unit loads (as in `Ask::Opens`)
    /// must not change `share_that_counts`
    #[test]
    fn share_that_counts_is_scale_invariant_at_small_unit_loads() {
        let outline = [
            [-10.0, -3.0],
            [10.0, -3.0],
            [10.0, -1.0],
            [1.0, -1.0],
            [1.0, 9.0],
            [-1.0, 9.0],
            [-1.0, -1.0],
            [-10.0, -1.0],
        ];
        let before = outline.iter().cycle().skip(outline.len() - 1);
        let sides: Vec<[[f64; 2]; 2]> = before.zip(&outline).map(|(&p, &q)| [p, q]).collect();
        let at_scale = |scale: f64, moment: f64| Section {
            sides: sides.clone(),
            area: 60.0,
            middle: [0.0, 0.0],
            spread: [1_336.666_666_666_7, 0.0, 660.0],
            pull: -40.0 * scale,
            shear: 0.0,
            turns: [0.0, moment * scale],
        };
        // at scale 1e-8, |pull| = 4e-7 < 1e-6: must still recognize axial compression
        let inside_tiny = at_scale(1e-8, 4800.0);
        assert_eq!(inside_tiny.share_that_counts(), 0.0);
        let outside_unit = at_scale(1.0, 9600.0).share_that_counts();
        let outside_tiny = at_scale(1e-8, 9600.0).share_that_counts();
        assert!(
            (outside_tiny - outside_unit).abs() < 1e-9,
            "{outside_tiny} vs {outside_unit}"
        );
    }
}
