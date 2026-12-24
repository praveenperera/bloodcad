//! `cad/drawing_mix.blood`: cuts and joins outlines

use crate::bounds::Bounds;
use crate::curve::{Bounds2, curve_is_round, curve_order};
use crate::fault::Fault;
use crate::math::{V2, v2};
use crate::sketch::{Loop, Profile};
use crate::solid::ShapeError;
use crate::surface::Curve;
use crate::tolerance::{MEET, MOST_DRAWN};
use crate::tree::{BoxTree, TreeKind};
use crate::trig::{cos, sin};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;

/// Which points of two operands stay
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mix {
    Join,
    Cut,
}

impl Mix {
    fn keeps(self, first: i64, second: i64) -> bool {
        match self {
            Mix::Join => first != 0 || second != 0,
            Mix::Cut => first != 0 && second == 0,
        }
    }
}

/// A curve with the change of the winding number of both operands from its right to its left
#[derive(Clone, Copy)]
pub struct Strand {
    pub curve: Curve,
    pub first: i64,
    pub second: i64,
}

#[derive(Clone, Copy)]
struct Link {
    curve: Curve,
    from: usize,
    to: usize,
    first: i64,
    second: i64,
}

pub fn mix_strands(strands: &[Strand], mix: Mix) -> Result<Vec<Loop>, Fault> {
    chain_links(&mixed_links(strands, mix)?)
}

fn mixed_links(strands: &[Strand], mix: Mix) -> Result<Vec<Link>, Fault> {
    if strands.len() > MOST_DRAWN {
        return Err(ShapeError::TooManyPoints.into());
    }
    let links = link_strands(&cut_strands(strands))?;
    let tree = BoxTree::new(links.iter().map(|l| l.curve.bounds().flat()).collect());
    let mut kept = vec![];
    for (i, &l) in links.iter().enumerate() {
        let (first, second) = winding_right_of(&links, &tree, i)?;
        let right = mix.keeps(first, second);
        let left = mix.keeps(first + l.first, second + l.second);
        if left != right {
            kept.push(if left { l } else { Link { curve: l.curve.reversed(), from: l.to, to: l.from, ..l } });
        }
    }
    Ok(kept)
}

fn cut_strands(strands: &[Strand]) -> Vec<Strand> {
    let boxes: Vec<Bounds2> = strands.iter().map(|s| s.curve.bounds()).collect();
    let mut places: Vec<Vec<f64>> = vec![vec![]; strands.len()];
    let mut order: Vec<usize> = (0..strands.len()).collect();
    order.sort_by(|&a, &b| curve_order(boxes[a].low.x, boxes[b].low.x));
    for (i, &a) in order.iter().enumerate() {
        places[a].extend(self_crossing(strands[a].curve));
        for &b in &order[i + 1..] {
            if boxes[b].low.x > boxes[a].high.x + MEET {
                break;
            }
            if !boxes[a].comes_within(boxes[b], MEET) {
                continue;
            }
            for p in strands[a].curve.meeting(strands[b].curve).points {
                places[a].push(p.s);
                places[b].push(p.t);
            }
        }
    }
    let mut cuts: Vec<V2> = vec![];
    let mut seen = HashSet::new();
    for (s, own) in strands.iter().zip(&mut places) {
        *own = distinct_places(own);
        for &t in &*own {
            let p = s.curve.at(t);
            if seen.insert(((p.x * 1e11).round() as i64, (p.y * 1e11).round() as i64)) {
                cuts.push(p);
            }
        }
    }
    cuts.sort_by(|a, b| curve_order(a.x, b.x));
    let mut out = vec![];
    for (i, s) in strands.iter().enumerate() {
        let c = s.curve;
        let first = cuts.partition_point(|p| p.x < boxes[i].low.x - MEET);
        for &p in &cuts[first..] {
            if p.x > boxes[i].high.x + MEET {
                break;
            }
            if p.y < boxes[i].low.y - MEET || p.y > boxes[i].high.y + MEET {
                continue;
            }
            if places[i].iter().any(|&t| c.at(t).minus(p).len() <= 1e-12) {
                continue;
            }
            let on = c.nearest(p);
            if on.distance <= MEET {
                places[i].push(on.t);
            }
        }
        out.extend(c.split(&places[i]).into_iter().map(|curve| Strand { curve, ..*s }));
    }
    out
}

fn distinct_places(places: &[f64]) -> Vec<f64> {
    let mut sorted = places.to_vec();
    sorted.sort_by(|&a, &b| curve_order(a, b));
    let mut out: Vec<f64> = vec![];
    for t in sorted {
        if out.last().is_none_or(|&last| t > last + 1e-12) {
            out.push(t);
        }
    }
    out
}

fn self_crossing(c: Curve) -> Vec<f64> {
    let Curve::Bezier { from, a, b, to } = c else { return vec![] };
    let p = a.minus(from);
    let q = b.minus(a).minus(p);
    let r = to.minus(b).minus(b.minus(a)).minus(q);
    let k = q.cross(r);
    if k == 0.0 {
        return vec![];
    }
    let sum = -p.cross(r) / k;
    let squares = 3.0 * p.cross(q) / k;
    let product = sum * sum - squares;
    let d = sum * sum - 4.0 * product;
    if d <= 0.0 {
        return vec![];
    }
    let s = 0.5 * (sum - d.sqrt());
    let t = 0.5 * (sum + d.sqrt());
    if s > 0.0 && t < 1.0 { vec![s, 0.5 * (s + t), t] } else { vec![] }
}

const MOST_JOINED: f64 = 2.0 * MEET;

fn link_strands(strands: &[Strand]) -> Result<Vec<Link>, Fault> {
    let ends: Vec<V2> = strands.iter().flat_map(|s| [s.curve.from_point(), s.curve.to_point()]).collect();
    let mut parent: Vec<usize> = (0..ends.len()).collect();
    let mut order = parent.clone();
    order.sort_by(|&a, &b| curve_order(ends[a].x, ends[b].x));
    for (i, &p) in order.iter().enumerate() {
        for &q in &order[i + 1..] {
            if ends[q].x - ends[p].x > MEET {
                break;
            }
            if ends[p].minus(ends[q]).len() <= MEET {
                let a = drawing_top(&mut parent, p);
                let b = drawing_top(&mut parent, q);
                if a < b {
                    parent[b] = a;
                } else {
                    parent[a] = b;
                }
            }
        }
    }
    for i in 0..ends.len() {
        if ends[i].minus(ends[drawing_top(&mut parent, i)]).len() > MOST_JOINED {
            return Err(Fault::Unclear(ends[i]));
        }
    }
    let mut links: Vec<Link> = vec![];
    let mut known: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (i, s) in strands.iter().enumerate() {
        let from = drawing_top(&mut parent, 2 * i);
        let to = drawing_top(&mut parent, 2 * i + 1);
        if from == to && s.curve.length() <= 8.0 * MEET {
            continue;
        }
        let c = s.curve.pinned(ends[from], ends[to]);
        let others = known.entry((from.min(to), from.max(to))).or_default();
        if let Some(&k) = others.iter().rev().find(|&&k| lies_along(links[k].curve, c)) {
            let l = &mut links[k];
            let on = l.curve.nearest(c.at(0.5));
            let same = l.curve.heading(on.t).dot(c.heading(0.5)) > 0.0;
            l.first += if same { s.first } else { -s.first };
            l.second += if same { s.second } else { -s.second };
            continue;
        }
        others.push(links.len());
        links.push(Link { curve: c, from, to, first: s.first, second: s.second });
    }
    links.retain(|l| l.first != 0 || l.second != 0);
    Ok(links)
}

fn drawing_top(parent: &mut [usize], i: usize) -> usize {
    let mut k = i;
    while parent[k] != k {
        parent[k] = parent[parent[k]];
        k = parent[k];
    }
    k
}

fn lies_along(c: Curve, d: Curve) -> bool {
    [0.5, 0.25, 0.75].iter().all(|&t| !(c.nearest(d.at(t)).distance > 2.0 * MEET))
}

fn winding_right_of(links: &[Link], tree: &BoxTree, i: usize) -> Result<(i64, i64), Fault> {
    let l = links[i];
    let mut best = 0.0;
    let mut answer = (0, 0);
    let mut ahead = vec![];
    for t in [0.5, 0.37, 0.71, 0.13, 0.9] {
        let o = l.curve.at(t);
        let side = l.curve.heading(t).left().times(-1.0);
        for lean in [0.0, 0.6, -0.6] {
            let d = side.times(cos(lean)).plus(side.left().times(sin(lean)));
            let mut clear: f64 = 1.0;
            let (mut first, mut second) = (0, 0);
            ahead.clear();
            tree.collect_ahead(o, d, &mut ahead);
            for &k in &ahead {
                if clear <= best {
                    break;
                }
                let c = links[k].curve;
                clear = clear.min(c.ends_beside(o, d));
                if let Curve::Line { from, to } = c
                    && d.cross(from.minus(o)) * d.cross(to.minus(o)) > 0.0
                {
                    continue;
                }
                for u in c.passes(o, d) {
                    let along = d.dot(c.raw(u).minus(o));
                    if k == i && along.abs() <= 1e-7 {
                        continue;
                    }
                    let slope = d.cross(c.heading(u));
                    let margin = slope.abs().min(along.abs() / (100.0 * MEET));
                    clear = clear.min(margin);
                    if along > 0.0 {
                        first += if slope > 0.0 { links[k].first } else { -links[k].first };
                        second += if slope > 0.0 { links[k].second } else { -links[k].second };
                    }
                }
            }
            if clear > best {
                best = clear;
                answer = (first, second);
            }
            if best > 0.2 {
                return Ok(answer);
            }
        }
    }
    if best < 1e-3 { Err(Fault::Unclear(l.curve.at(0.5))) } else { Ok(answer) }
}

impl BoxTree {
    fn collect_ahead(&self, o: V2, d: V2, found: &mut Vec<usize>) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            let node = &self.nodes[i];
            if !node.bounds.lies_ahead(o, d) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    found.extend(self.order[first..first + count].iter().filter(|&&k| self.boxes[k].lies_ahead(o, d)));
                }
                TreeKind::Branch { right } => {
                    stack.push(right);
                    stack.push(i + 1);
                }
            }
        }
    }
}

impl Bounds {
    /// Whether a ray from `o` along `d` can come within `MEET` of the box, seen from above
    pub(crate) fn lies_ahead(&self, o: V2, d: V2) -> bool {
        let (x, y) = (0.5 * (self.low.x + self.high.x) - o.x, 0.5 * (self.low.y + self.high.y) - o.y);
        let (wide, high) = (0.5 * (self.high.x - self.low.x) + MEET, 0.5 * (self.high.y - self.low.y) + MEET);
        let (across, along) = (d.x.abs(), d.y.abs());
        (d.x * y - d.y * x).abs() <= wide * along + high * across
            && d.x * x + d.y * y + wide * across + high * along >= -MEET
    }
}

fn chain_links(links: &[Link]) -> Result<Vec<Loop>, Fault> {
    if links.is_empty() {
        return Err(Fault::Nothing);
    }
    let mut next: HashMap<usize, usize> = HashMap::new();
    let mut arrivals = HashSet::new();
    for (i, l) in links.iter().enumerate() {
        if next.insert(l.from, i).is_some() {
            return Err(Fault::Touching(l.curve.from_point()));
        }
        if !arrivals.insert(l.to) {
            return Err(Fault::Touching(l.curve.to_point()));
        }
    }
    let mut used = vec![false; links.len()];
    let mut loops = vec![];
    for i in 0..links.len() {
        if used[i] {
            continue;
        }
        let mut curves = vec![];
        let mut k = i;
        let (mut only_first, mut only_second) = (false, false);
        loop {
            used[k] = true;
            only_first |= links[k].second == 0;
            only_second |= links[k].first == 0;
            curves.push(links[k].curve);
            // outlines that do not touch have one way on at most
            let Some(&after) = next.get(&links[k].to) else {
                return Err(Fault::Unclear(links[k].curve.to_point()));
            };
            if after == i {
                break;
            }
            if used[after] {
                return Err(Fault::Unclear(links[k].curve.to_point()));
            }
            k = after;
        }
        let l = Loop { curves };
        if only_first && only_second && l.is_sliver() {
            continue;
        }
        loops.push(Loop { curves: tidy_curves(&l.curves) });
    }
    if loops.is_empty() { Err(Fault::Nothing) } else { Ok(loops) }
}

impl Curve {
    /// Where the curve first is this far from a place that its start is nearer to
    pub fn way_out(self, place: V2, distance: f64) -> Option<f64> {
        let mut low = 0.0;
        let mut high = 1.0;
        for i in 1..=17 {
            if i == 17 {
                return None;
            }
            let t = f64::from(i) / 16.0;
            if self.at(t).minus(place).len() >= distance {
                high = t;
                break;
            }
            low = t;
        }
        for _ in 0..60 {
            let middle = 0.5 * (low + high);
            if self.at(middle).minus(place).len() >= distance {
                high = middle;
            } else {
                low = middle;
            }
        }
        Some(high)
    }
    fn followed_by(self, d: Curve) -> Option<Curve> {
        let Curve::Arc { from, to: joint, center, u, v, start, sweep } = self else { return None };
        let Curve::Arc { to, center: q, u: u2, v: other_v, start: s2, sweep: w2, .. } = d else { return None };
        let same_way = u.cross(v) * sweep * u2.cross(other_v) * w2 > 0.0;
        let same = center.minus(q).len() <= 1e-9
            && if curve_is_round(u, v) && curve_is_round(u2, other_v) {
                (u.len() - u2.len()).abs() <= 1e-9 && self.heading(1.0).dot(d.heading(0.0)) > 0.0
            } else {
                u.minus(u2).len() + v.minus(other_v).len() <= 1e-9 && (start + sweep - s2).abs() <= 1e-6
            };
        if same && same_way && sweep.abs() + w2.abs() < TAU - 0.1 && joint.minus(to).len() > 0.0 {
            let sweep = sweep + if sweep > 0.0 { w2.abs() } else { -w2.abs() };
            return Some(Curve::Arc { from, to, center, u, v, start, sweep });
        }
        None
    }
}

impl Loop {
    fn is_sliver(&self) -> bool {
        if self.area().abs() > MEET * self.length() {
            return false;
        }
        self.curves.iter().enumerate().all(|(i, c)| {
            [0.25, 0.5, 0.75].iter().all(|&t| {
                let p = c.at(t);
                self.curves.iter().enumerate().any(|(k, d)| k != i && d.nearest(p).distance <= 2.0 * MEET)
            })
        })
    }
    fn winds_around(&self, p: V2) -> Result<i64, Fault> {
        let mut best = 0.0;
        let mut answer = 0;
        for angle in [0.3, 1.4, 2.9, 3.7, 4.4, 5.6] {
            let d = v2(cos(angle), sin(angle));
            let mut clear: f64 = 1.0;
            let mut count = 0;
            for c in &self.curves {
                if !c.bounds().flat().lies_ahead(p, d) {
                    continue;
                }
                clear = clear.min(c.ends_beside(p, d));
                for u in c.passes(p, d) {
                    let along = d.dot(c.raw(u).minus(p));
                    let slope = d.cross(c.heading(u));
                    clear = clear.min(slope.abs()).min(along.abs() / (100.0 * MEET));
                    if along > 0.0 {
                        count += if slope > 0.0 { 1 } else { -1 };
                    }
                }
            }
            if clear > best {
                best = clear;
                answer = count;
            }
            if best > 0.2 {
                return Ok(answer);
            }
        }
        if best < 1e-3 { Err(Fault::Unclear(p)) } else { Ok(answer) }
    }
}

struct Whole {
    curve: Curve,
    joints: Vec<V2>,
}

fn tidy_curves(curves: &[Curve]) -> Vec<Curve> {
    let mut out: Vec<Whole> = vec![];
    for &curve in curves {
        let next = Whole { curve, joints: vec![] };
        match out.last().and_then(|w| w.followed_by(&next)) {
            Some(joined) => *out.last_mut().expect("just seen") = joined,
            None => out.push(next),
        }
    }
    while out.len() > 2 {
        let Some(joined) = out[out.len() - 1].followed_by(&out[0]) else { break };
        out[0] = joined;
        out.pop();
    }
    out.iter().map(|w| w.curve).collect()
}

impl Whole {
    fn followed_by(&self, next: &Whole) -> Option<Whole> {
        let mut joints = self.joints.clone();
        joints.push(self.curve.to_point());
        joints.extend(&next.joints);
        if let (Curve::Line { from, to: joint }, Curve::Line { to, .. }) = (self.curve, next.curve) {
            let whole = to.minus(from);
            let n = whole.len();
            if n <= MEET || whole.dot(joint.minus(from)) <= 0.0 || whole.dot(to.minus(joint)) <= 0.0 {
                return None;
            }
            if joints.iter().any(|p| whole.cross(p.minus(from)).abs() > MEET * n) {
                return None;
            }
            return Some(Whole { curve: Curve::Line { from, to }, joints });
        }
        Some(Whole { curve: self.curve.followed_by(next.curve)?, joints })
    }
}

/// Sorts loops into outlines with their holes. Outlines run counterclockwise and holes clockwise
pub fn gather_profiles(loops: &[Loop]) -> Result<Vec<Profile>, Fault> {
    let mut outlines: Vec<(f64, usize)> =
        loops.iter().enumerate().map(|(i, l)| (l.area(), i)).filter(|o| o.0 > 0.0).collect();
    outlines.sort_by(|a, b| curve_order(a.0, b.0));
    let mut holes: Vec<Vec<Loop>> = vec![vec![]; outlines.len()];
    let tree = BoxTree::new(outlines.iter().map(|o| loops[o.1].bounds().flat()).collect());
    let (mut stack, mut around) = (vec![], vec![]);
    for h in loops {
        if h.area() > 0.0 {
            continue;
        }
        let p = h.curves[0].at(0.5);
        tree.neighbors(&Bounds2::around(p).flat(), &mut stack, &mut around);
        let mut home = None;
        for &k in &around {
            if loops[outlines[k].1].winds_around(p)? != 0 {
                home = Some(k);
                break;
            }
        }
        holes[home.ok_or(Fault::Unclear(p))?].push(h.clone());
    }
    let mut order: Vec<usize> = (0..outlines.len()).collect();
    order.sort_by_key(|&k| outlines[k].1);
    order.iter().map(|&k| Ok(Profile::with_holes(&loops[outlines[k].1], &holes[k])?)).collect()
}
