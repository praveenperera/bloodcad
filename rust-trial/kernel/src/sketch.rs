//! `cad/path.blood`, `cad/profile.blood` and `cad/drawing.blood`: outlines and what they enclose

use crate::curve::{Bounds2, CurveKind};
use crate::fault::Fault;
use crate::math::{V2, atan2, v2};
use crate::mix::{Mix, Strand, gather_profiles, mix_strands};
use crate::plane::{Affine2, Plane};
use crate::region::{Region, check_apart};
use crate::solid::ShapeError;
use crate::surface::Curve;
use crate::tolerance::{JOIN, MEET, MOST_DRAWN, MOST_POINTS, Tolerance};
use crate::tree::BoxTree;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const PLACE: f64 = 0.01;

/// An outline that is not closed yet
pub struct Path {
    first: V2,
    last: V2,
    curves: Vec<Curve>,
}

/// A closed outline
#[derive(Clone, Debug)]
pub struct Loop {
    pub curves: Vec<Curve>,
}

fn circle_arc(from: V2, to: V2, center: V2, clockwise: bool) -> Curve {
    let a = from.minus(center);
    let b = to.minus(center);
    let angle = atan2(a.cross(b), a.dot(b));
    let sweep = if clockwise {
        if angle >= 0.0 { angle - TAU } else { angle }
    } else if angle <= 0.0 {
        angle + TAU
    } else {
        angle
    };
    Curve::Arc { from, to, center, u: a, v: a.left(), start: 0.0, sweep }
}

impl Path {
    pub fn start(at: V2) -> Result<Path, ShapeError> {
        if !at.in_reach() {
            return Err(ShapeError::OutOfReach);
        }
        Ok(Path { first: at, last: at, curves: vec![] })
    }
    pub fn line_to(&mut self, to: V2) -> Result<(), ShapeError> {
        if !to.in_reach() {
            return Err(ShapeError::OutOfReach);
        }
        if to.minus(self.last).len() <= JOIN {
            return Err(ShapeError::Degenerate);
        }
        self.curves.push(Curve::Line { from: self.last, to });
        self.last = to;
        Ok(())
    }
    pub fn tangent_arc_to(&mut self, to: V2) -> Result<(), ShapeError> {
        if !to.in_reach() {
            return Err(ShapeError::OutOfReach);
        }
        let heading = self.curves.last().ok_or(ShapeError::Degenerate)?.heading(1.0);
        let chord = to.minus(self.last);
        if chord.len() <= JOIN {
            return Err(ShapeError::Degenerate);
        }
        let side = 2.0 * heading.left().dot(chord);
        if side.abs() <= 1e-9 * chord.len() {
            return Err(ShapeError::StraightArc);
        }
        let center = self.last.plus(heading.left().times(chord.dot(chord) / side));
        self.curves.push(circle_arc(self.last, to, center, side < 0.0));
        self.last = to;
        Ok(())
    }
    pub fn close(mut self) -> Result<Loop, ShapeError> {
        if self.first.minus(self.last).len() > JOIN {
            self.line_to(self.first)?;
        }
        if self.curves.is_empty() || self.curves.len() == 1 && self.curves[0].swept().abs() <= 1e-9 {
            return Err(ShapeError::Degenerate);
        }
        Ok(Loop { curves: self.curves })
    }
}

impl Loop {
    pub fn polygon(points: &[V2]) -> Result<Loop, ShapeError> {
        if points.len() < 3 {
            return Err(ShapeError::Degenerate);
        }
        let mut p = Path::start(points[0])?;
        for &to in &points[1..] {
            p.line_to(to)?;
        }
        p.close()
    }
    pub fn circle(radius: f64) -> Result<Loop, ShapeError> {
        if !v2(radius, radius).in_reach() {
            return Err(ShapeError::OutOfReach);
        }
        if !(radius > JOIN) {
            return Err(ShapeError::Degenerate);
        }
        let ends = [v2(radius, 0.0), v2(0.0, radius), v2(-radius, 0.0), v2(0.0, -radius)];
        let curves = (0..4)
            .map(|i| Curve::Arc {
                from: ends[i],
                to: ends[(i + 1) % 4],
                center: v2(0.0, 0.0),
                u: v2(radius, 0.0),
                v: v2(0.0, radius),
                start: i as f64 * FRAC_PI_2,
                sweep: FRAC_PI_2,
            })
            .collect();
        Ok(Loop { curves })
    }
    /// A rectangle around the origin with round corners that leave a line on every side
    pub fn rounded_rectangle(width: f64, height: f64, radius: f64) -> Result<Loop, Fault> {
        if radius.abs() <= JOIN {
            return Err(Fault::NotPorted("Loop.rectangle"));
        }
        if !(radius > JOIN) {
            return Err(ShapeError::Degenerate.into());
        }
        if !(width > 2.0 * radius + JOIN && height > 2.0 * radius + JOIN) {
            return Err(Fault::NotPorted("Loop.soft_rectangle"));
        }
        let x = width / 2.0;
        let y = height / 2.0;
        let mut p = Path::start(v2(radius - x, -y))?;
        p.line_to(v2(x - radius, -y))?;
        p.tangent_arc_to(v2(x, radius - y))?;
        p.line_to(v2(x, y - radius))?;
        p.tangent_arc_to(v2(x - radius, y))?;
        p.line_to(v2(radius - x, y))?;
        p.tangent_arc_to(v2(-x, y - radius))?;
        p.line_to(v2(-x, radius - y))?;
        p.tangent_arc_to(v2(radius - x, -y))?;
        Ok(p.close()?)
    }
    pub fn moved(&self, m: &Affine2) -> Result<Loop, ShapeError> {
        if !(m.x.in_reach() && m.y.in_reach() && m.origin.in_reach()) {
            return Err(ShapeError::OutOfReach);
        }
        if !(m.x.cross(m.y).abs() > 1e-9 * m.x.len() * m.y.len()) {
            return Err(ShapeError::Singular);
        }
        let curves: Vec<Curve> = self.curves.iter().map(|c| c.moved(m)).collect();
        if curves.iter().any(|c| !c.from_point().in_reach()) {
            return Err(ShapeError::OutOfReach);
        }
        Ok(Loop { curves })
    }
    pub fn area(&self) -> f64 {
        let mut twice = 0.0;
        for c in &self.curves {
            twice += c.swept();
        }
        twice / 2.0
    }
    pub fn length(&self) -> f64 {
        let mut sum = 0.0;
        for c in &self.curves {
            sum += c.length();
        }
        sum
    }
    fn reversed(&self) -> Loop {
        Loop { curves: self.curves.iter().rev().map(|c| c.reversed()).collect() }
    }
    pub fn bounds(&self) -> Bounds2 {
        self.curves.iter().fold(self.curves[0].bounds(), |b, c| b.join(c.bounds()))
    }
    fn facets(&self, tolerance: Tolerance) -> Vec<usize> {
        let mut counts: Vec<usize> = self.curves.iter().map(|c| c.facets(tolerance)).collect();
        let n = counts.len();
        for i in 0..n {
            let k = (i + 1) % n;
            let (a, b) = (self.curves[i], self.curves[k]);
            if i == k || a.is_line() || b.is_line() || a.heading(1.0).dot(b.heading(0.0)) > -0.9 {
                continue;
            }
            let step = (a.length() / counts[i] as f64).min(b.length() / counts[k] as f64);
            for j in [i, k] {
                let wanted = (self.curves[j].length() / step - 1e-6).ceil();
                counts[j] = counts[j].max(if wanted > MOST_POINTS as f64 { MOST_POINTS + 1 } else { wanted as usize });
            }
        }
        if n == 2 && counts[0] + counts[1] == 2 {
            for i in 0..2 {
                if self.curves[i].kind() != CurveKind::Line {
                    counts[i] = 2;
                }
            }
        }
        counts
    }
    fn sample(&self, facets: &[usize]) -> Vec<V2> {
        let mut points = vec![];
        for (c, &n) in self.curves.iter().zip(facets) {
            for k in 0..n {
                points.push(c.at(k as f64 / n as f64));
            }
        }
        points
    }
    fn finer(&self, facets: &[usize], times: usize) -> Vec<usize> {
        (0..facets.len()).map(|k| if self.curves[k].is_line() { facets[k] } else { facets[k] * times }).collect()
    }
    fn runs_on(&self, k: usize, m: usize) -> bool {
        let n = self.curves.len();
        let mut between = 0.0;
        let mut i = (k + 1) % n;
        while i != m && between <= 2.0 * MEET {
            between += self.curves[i].length();
            i = (i + 1) % n;
        }
        between <= 2.0 * MEET
    }
    /// Whether an edge carries on the circle of the one before
    pub fn goes_on(&self, e: usize) -> bool {
        if e == 0 {
            return false;
        }
        match (self.curves[e - 1], self.curves[e]) {
            (Curve::Arc { center: a, u: ua, v: va, .. }, Curve::Arc { center: b, u: ub, v: vb, .. }) => {
                a.minus(b).len() == 0.0 && ua.minus(ub).len() == 0.0 && va.minus(vb).len() == 0.0
            }
            _ => false,
        }
    }
    pub fn drawing(self) -> Result<Drawing, ShapeError> {
        Ok(Drawing { profiles: vec![Profile::with_holes(&self, &[])?] })
    }
}

/// An outline with its holes
#[derive(Clone, Debug)]
pub struct Profile {
    pub loops: Vec<Loop>,
}

const FACET_TIMES: [usize; 6] = [1, 2, 4, 8, 16, 32];

/// Builds with more and more facets until they no longer cross, unless the curves themselves meet
pub fn facets_apart<T>(
    meet: impl Fn() -> bool,
    build: impl Fn(usize) -> Result<T, ShapeError>,
) -> Result<T, ShapeError> {
    let mut first = None;
    for times in FACET_TIMES {
        match build(times) {
            Ok(made) => return Ok(made),
            Err(e) => {
                let e = first.unwrap_or(e);
                if e != ShapeError::SelfCrossing && e != ShapeError::StrayHole {
                    return Err(e);
                }
                if first.is_none() && meet() {
                    return Err(e);
                }
                first = Some(e);
            }
        }
    }
    Err(first.unwrap_or(ShapeError::SelfCrossing))
}

fn count_points(facets: &[Vec<usize>]) -> Result<(), ShapeError> {
    let mut count = 0;
    for &n in facets.iter().flatten() {
        if n > MOST_POINTS {
            return Err(ShapeError::TooFine);
        }
        count += n;
    }
    if count > MOST_DRAWN { Err(ShapeError::TooManyPoints) } else { Ok(()) }
}

pub fn raise_facets(facets: &mut [Vec<usize>], own: &[Vec<usize>]) {
    for (into, from) in facets.iter_mut().zip(own) {
        for (a, &b) in into.iter_mut().zip(from) {
            *a = (*a).max(b);
        }
    }
}

impl Profile {
    pub fn with_holes(outline: &Loop, holes: &[Loop]) -> Result<Profile, ShapeError> {
        let mut loops = vec![if outline.area() < 0.0 { outline.reversed() } else { outline.clone() }];
        for h in holes {
            loops.push(if h.area() > 0.0 { h.reversed() } else { h.clone() });
        }
        let p = Profile { loops };
        let facets = p.facets(Tolerance::standard());
        facets_apart(|| loops_meet(&p.loops), |times| p.region_with(&p.finer(&facets, times)))?;
        Ok(p)
    }
    fn moved(&self, m: &Affine2) -> Result<Profile, ShapeError> {
        let holes = self.loops[1..].iter().map(|l| l.moved(m)).collect::<Result<Vec<Loop>, ShapeError>>()?;
        Profile::with_holes(&self.loops[0].moved(m)?, &holes)
    }
    pub fn facets(&self, tolerance: Tolerance) -> Vec<Vec<usize>> {
        self.loops.iter().map(|l| l.facets(tolerance)).collect()
    }
    pub fn finer(&self, facets: &[Vec<usize>], times: usize) -> Vec<Vec<usize>> {
        self.loops.iter().zip(facets).map(|(l, f)| l.finer(f, times)).collect()
    }
    pub fn region_with(&self, facets: &[Vec<usize>]) -> Result<Region, ShapeError> {
        count_points(facets)?;
        Region::new(self.loops.iter().zip(facets).map(|(l, f)| l.sample(f)).collect())
    }
}

struct LoopCurve {
    of: usize,
    index: usize,
    curve: Curve,
}

fn same_until(c: Curve, d: Curve, from: f64, to: f64) -> bool {
    (1..4).all(|i| d.nearest(c.at(from + (to - from) * f64::from(i) / 4.0)).distance <= 3.0 * MEET)
}

pub fn loops_meet(loops: &[Loop]) -> bool {
    let mut all: Vec<LoopCurve> = vec![];
    let mut boxes = vec![];
    let mut of_piece = vec![];
    for (i, l) in loops.iter().enumerate() {
        for (k, &c) in l.curves.iter().enumerate() {
            let n = match c {
                Curve::Line { .. } => 1,
                Curve::Arc { sweep, .. } => 1 + (sweep.abs() * 8.0 / PI) as usize,
                Curve::Bezier { .. } => 4,
            };
            for j in 0..n {
                let b =
                    if n == 1 { c.bounds() } else { c.piece(j as f64 / n as f64, (j + 1) as f64 / n as f64).bounds() };
                let mut b = b.flat();
                (b.low.x, b.low.y) = (b.low.x - MEET, b.low.y - MEET);
                (b.high.x, b.high.y) = (b.high.x + MEET, b.high.y + MEET);
                boxes.push(b);
                of_piece.push(all.len());
            }
            all.push(LoopCurve { of: i, index: k, curve: c });
        }
    }
    let tree = BoxTree::new(boxes);
    let (mut stack, mut near) = (vec![], vec![]);
    let mut piece = 0;
    let mut seen = vec![all.len(); all.len()];
    for x in 0..all.len() {
        let a = &all[x];
        near.clear();
        while piece < of_piece.len() && of_piece[piece] == x {
            tree.collect(&tree.boxes[piece], &mut stack, &mut near);
            piece += 1;
        }
        for &found in &near {
            let y = of_piece[found];
            let b = &all[y];
            let same = a.of == b.of;
            if y <= x || seen[y] == x {
                continue;
            }
            seen[y] = x;
            for p in a.curve.meeting(b.curve).points {
                let l = &loops[a.of];
                let after = same && l.runs_on(a.index, b.index) && same_until(a.curve, b.curve, p.s, 1.0);
                let before = same && l.runs_on(b.index, a.index) && same_until(a.curve, b.curve, p.s, 0.0);
                if !after && !before {
                    return true;
                }
            }
        }
    }
    false
}

/// One or more profiles that stay apart
#[derive(Clone, Debug)]
pub struct Drawing {
    pub profiles: Vec<Profile>,
}

/// A drawing on a plane
#[derive(Clone, Debug)]
pub struct Sheet {
    pub drawing: Drawing,
    pub plane: Plane,
}

fn around(tree: &BoxTree, p: V2, stack: &mut Vec<usize>, near: &mut Vec<usize>) {
    near.clear();
    tree.collect(&Bounds2::around(p).flat().grown(MEET), stack, near);
}

impl Drawing {
    fn checked(profiles: Vec<Profile>) -> Result<Drawing, Fault> {
        if profiles.is_empty() {
            return Err(Fault::Nothing);
        }
        let d = Drawing { profiles };
        d.regions(Tolerance::standard())?;
        match d.film_at() {
            Some(p) => Err(Fault::Unclear(p)),
            None => Ok(d),
        }
    }
    pub fn regions(&self, tolerance: Tolerance) -> Result<Vec<Region>, ShapeError> {
        let facets: Vec<Vec<Vec<usize>>> = self.profiles.iter().map(|p| p.facets(tolerance)).collect();
        facets_apart(|| loops_meet(&self.loops()), |times| self.regions_with(&facets, times))
    }
    fn regions_with(&self, facets: &[Vec<Vec<usize>>], times: usize) -> Result<Vec<Region>, ShapeError> {
        let finer: Vec<Vec<Vec<usize>>> = self.profiles.iter().zip(facets).map(|(p, f)| p.finer(f, times)).collect();
        count_points(&finer.concat())?;
        let mut out = vec![];
        let mut loops = vec![];
        for (p, f) in self.profiles.iter().zip(&finer) {
            let r = p.region_with(f)?;
            loops.extend(r.loops.iter().cloned());
            out.push(r);
        }
        if out.len() > 1 {
            check_apart(&loops)?;
        }
        Ok(out)
    }
    pub fn loops(&self) -> Vec<Loop> {
        self.profiles.iter().flat_map(|p| p.loops.iter().cloned()).collect()
    }
    fn film_at(&self) -> Option<V2> {
        let mut curves = vec![];
        let mut homes = vec![];
        for l in self.loops() {
            let home = (curves.len(), l.curves.len());
            for c in l.curves {
                curves.push(c);
                homes.push(home);
            }
        }
        let tree = BoxTree::new(curves.iter().map(|c| c.bounds().flat()).collect());
        let (mut stack, mut near) = (vec![], vec![]);
        for i in 0..curves.len() {
            for ahead in [true, false] {
                let corner = if ahead { curves[i].from_point() } else { curves[i].to_point() };
                around(&tree, corner, &mut stack, &mut near);
                let is_own = |k: usize| {
                    curves[k].from_point().minus(corner).len() <= JOIN
                        || curves[k].to_point().minus(corner).len() <= JOIN
                };
                if !near.iter().any(|&k| !is_own(k) && curves[k].nearest(corner).distance <= MEET) {
                    continue;
                }
                let (first, count) = homes[i];
                let mut walked = vec![];
                let mut place: Option<V2> = None;
                for step in 0..count {
                    let k = first + (i - first + if ahead { step } else { count - step }) % count;
                    let c = if ahead { curves[k] } else { curves[k].reversed() };
                    if let Some(p) = place {
                        if c.from_point().minus(p).len() > 2.0 * MEET {
                            break;
                        }
                    } else if let Some(t) = c.way_out(corner, PLACE) {
                        place = Some(c.at(t));
                    }
                    walked.push(k);
                }
                if let Some(p) = place {
                    around(&tree, p, &mut stack, &mut near);
                    if near.iter().any(|k| !walked.contains(k) && curves[*k].nearest(p).distance <= MEET) {
                        return Some(corner);
                    }
                }
            }
        }
        None
    }
    pub fn bounds(&self) -> Bounds2 {
        self.profiles.iter().fold(self.profiles[0].loops[0].bounds(), |b, p| b.join(p.loops[0].bounds()))
    }
    fn mixed(&self, others: &[Drawing], mix: Mix) -> Result<Drawing, Fault> {
        let mut strands = vec![];
        for l in self.loops() {
            strands.extend(l.curves.iter().map(|&curve| Strand { curve, first: 1, second: 0 }));
        }
        for l in others.iter().flat_map(Drawing::loops) {
            strands.extend(l.curves.iter().map(|&curve| Strand { curve, first: 0, second: 1 }));
        }
        Drawing::checked(gather_profiles(&mix_strands(&strands, mix)?)?)
    }
    pub fn cut(&self, other: &Drawing) -> Result<Drawing, Fault> {
        self.mixed(std::slice::from_ref(other), Mix::Cut)
    }
    pub fn moved(&self, m: &Affine2) -> Result<Drawing, Fault> {
        Drawing::checked(self.profiles.iter().map(|p| p.moved(m)).collect::<Result<Vec<Profile>, ShapeError>>()?)
    }
    pub fn centered(&self, at: V2) -> Result<Drawing, Fault> {
        let b = self.bounds();
        let by = at.minus(b.low.plus(b.high).times(0.5));
        self.moved(&Affine2::shift(by.x, by.y))
    }
    pub fn copies(&self, places: &[Affine2]) -> Result<Drawing, Fault> {
        let all = places.iter().map(|m| self.moved(m)).collect::<Result<Vec<Drawing>, Fault>>()?;
        let (first, rest) = all.split_first().ok_or(Fault::Nothing)?;
        first.mixed(rest, Mix::Join)
    }
    pub fn on(self, plane: Plane) -> Sheet {
        Sheet { drawing: self, plane }
    }
}
