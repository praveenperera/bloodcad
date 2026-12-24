//! `cad/text.blood` and `cad/text_fill.blood`: letters as outlines
//!
//! Not ported: text along an arc, level tops of round letters, and lines that end or center at the start

use crate::fault::{Fault, TextError};
use crate::font::{Contour, Font, Stroke};
use crate::math::{V2, atan2, v2};
use crate::plane::Affine2;
use crate::region::encloses;
use crate::sketch::{Drawing, Loop, Profile};
use crate::solid::ShapeError;
use crate::tolerance::{JOIN, MOST_POINTS, Tolerance};
use crate::trig::{rem_euclid, sin_cos};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::f64::consts::TAU;

const MOST_TEXT_CHARACTERS: usize = 10_000;
const MOST_TEXT_POINTS: usize = 500_000;

struct SetGlyph {
    glyph: usize,
    x: i64,
}

fn needs_shaping(c: char) -> bool {
    matches!(c as u32,
        0x0300..=0x036f | 0x0590..=0x109f | 0x1780..=0x18af | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x200d
        | 0x202a..=0x202e | 0x20d0..=0x20ff | 0xa800..=0xabff | 0xfb1d..=0xfdff | 0xfe00..=0xfe2f
        | 0xfe70..=0xfeff | 0x10800..=0x11fff | 0x1e800..=0x1efff)
}

impl Font {
    fn set(&self, text: &str) -> Result<Vec<Vec<SetGlyph>>, Fault> {
        let mut lines: Vec<Vec<SetGlyph>> = vec![vec![]];
        let mut width = 0;
        for (count, c) in text.replace("\r\n", "\n").chars().enumerate() {
            if count + 1 > MOST_TEXT_CHARACTERS {
                return Err(TextError::TooLong.into());
            }
            if c == '\n' {
                lines.push(vec![]);
                width = 0;
                continue;
            }
            if c < ' ' || ('\u{7f}'..'\u{a0}').contains(&c) {
                return Err(TextError::Control(c).into());
            }
            if needs_shaping(c) {
                return Err(TextError::NeedsShaping(c).into());
            }
            let glyph = self.glyph(c)?;
            if glyph == 0 {
                return Err(TextError::Missing(c).into());
            }
            let line = lines.last_mut().expect("there is always a line");
            if let Some(last) = line.last() {
                width += self.kerning(last.glyph, glyph)?;
            }
            line.push(SetGlyph { glyph, x: width });
            width += self.advance(glyph)? as i64;
        }
        Ok(lines)
    }

    /// Draws text of one size that starts at the origin, one line below the other
    pub fn draw(&self, text: &str, size: f64) -> Result<Drawing, Fault> {
        if !(0.5..=2000.0).contains(&size) {
            return Err(TextError::BadSize.into());
        }
        let scale = size / self.units as f64;
        let tolerance = Tolerance::standard();
        let mut groups = TextGroups { groups: vec![], points: 0 };
        let mut drawn: HashMap<usize, Vec<Contour>> = HashMap::new();
        let lines = self.set(text)?;
        if lines.len() > 1 {
            return Err(Fault::NotPorted("text of more than one line"));
        }
        for g in &lines[0] {
            let contours = match drawn.entry(g.glyph) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(place) => place.insert(self.contours(g.glyph)?),
            };
            let origin = v2(0.0, -0.0).plus(v2(g.x as f64 * scale, 0.0));
            let at = Affine2 { x: v2(scale, 0.0), y: v2(0.0, scale), origin };
            for c in contours.iter() {
                groups.add(spots(c, &at, tolerance)?)?;
            }
        }
        let mut profiles = vec![];
        for g in groups.groups {
            profiles.append(&mut filled_area(g.contours)?);
        }
        if profiles.is_empty() { Err(Fault::Nothing) } else { Ok(Drawing { profiles }) }
    }
}

struct TextGroup {
    low: Spot,
    high: Spot,
    contours: Vec<Vec<Spot>>,
}

struct TextGroups {
    groups: Vec<TextGroup>,
    points: usize,
}

impl TextGroups {
    fn add(&mut self, spots: Vec<Spot>) -> Result<(), TextError> {
        if spots.len() < 3 {
            return Ok(());
        }
        self.points += spots.len();
        if self.points > MOST_TEXT_POINTS {
            return Err(TextError::TooLong);
        }
        let mut made = TextGroup { low: spots[0], high: spots[0], contours: vec![] };
        for &s in &spots {
            made.low = made.low.low(s);
            made.high = made.high.high(s);
        }
        made.contours.push(spots);
        let mut i = 0;
        while i < self.groups.len() {
            let o = &self.groups[i];
            if o.low.x > made.high.x || o.high.x < made.low.x || o.low.y > made.high.y || o.high.y < made.low.y {
                i += 1;
                continue;
            }
            let mut near = self.groups.swap_remove(i);
            made.low = made.low.low(near.low);
            made.high = made.high.high(near.high);
            near.contours.append(&mut made.contours);
            made.contours = near.contours;
            i = 0;
        }
        self.groups.push(made);
        Ok(())
    }
}

fn spots(c: &Contour, at: &Affine2, tolerance: Tolerance) -> Result<Vec<Spot>, Fault> {
    let start = at.point(c.start);
    let mut spots = vec![Spot::on_grid(start)?];
    let mut from = start;
    for &s in &c.strokes {
        let (curve, n) = match s {
            Stroke::Line { to } => {
                let to = at.point(to);
                (TextCurve { from, a: from, b: to, to }, 1)
            }
            Stroke::Quadratic { pull, to } => {
                let to = at.point(to);
                let p = at.point(pull);
                let a = from.plus(p.times(2.0)).times(1.0 / 3.0);
                let b = to.plus(p.times(2.0)).times(1.0 / 3.0);
                let curve = TextCurve { from, a, b, to };
                (curve, curve.facets(tolerance)?)
            }
        };
        for k in 1..=n {
            spots.push(Spot::on_grid(if k == n { curve.to } else { curve.at(k as f64 / n as f64) })?);
        }
        from = curve.to;
    }
    spots.dedup();
    Ok(spots)
}

#[derive(Clone, Copy)]
struct TextCurve {
    from: V2,
    a: V2,
    b: V2,
    to: V2,
}

const TEXT_ROUNDING: f64 = 0.00005;
const LEAST_TEXT_CHORD: f64 = 0.0001;
const TEXT_CORNER: f64 = 0.0005;

impl TextCurve {
    fn at(&self, t: f64) -> V2 {
        let u = 1.0 - t;
        self.from
            .times(u * u * u)
            .plus(self.a.times(3.0 * u * u * t))
            .plus(self.b.times(3.0 * u * t * t))
            .plus(self.to.times(t * t * t))
    }
    fn facets(&self, tolerance: Tolerance) -> Result<usize, ShapeError> {
        if tolerance.chord < LEAST_TEXT_CHORD {
            return Err(ShapeError::TooFine);
        }
        let first = self.from.minus(self.a.times(2.0)).plus(self.b).len();
        let bend = first.max(self.a.minus(self.b.times(2.0)).plus(self.to).len());
        let wanted = (0.75 * bend / (tolerance.chord - TEXT_ROUNDING)).sqrt().ceil();
        if !(wanted <= MOST_POINTS as f64) {
            return Err(ShapeError::TooFine);
        }
        let mut n = (wanted as usize).max(1);
        let most_turn = tolerance.step * (1.0 + 1e-9);
        let mut too_few = 0;
        while self.sharpest_turn(n) > most_turn {
            if n == MOST_POINTS {
                return Err(ShapeError::TooFine);
            }
            too_few = n;
            n = (n + n / 4 + 1).min(MOST_POINTS);
        }
        while too_few > 0 && n - too_few > 1 {
            let half = (too_few + n) / 2;
            if self.sharpest_turn(half) > most_turn {
                too_few = half;
            } else {
                n = half;
            }
        }
        Ok(n)
    }
    fn sharpest_turn(&self, n: usize) -> f64 {
        let mut sharpest: f64 = 0.0;
        let start = if self.a.minus(self.from).len() > JOIN { self.a } else { self.b };
        let end = if self.to.minus(self.b).len() > JOIN { self.b } else { self.a };
        let mut heading = start.minus(self.from);
        let mut from = self.from;
        let mut before: f64 = 0.0;
        for k in 1..=n {
            let to = self.at(k as f64 / n as f64);
            let step = to.minus(from);
            let length = step.len();
            if before.max(length) >= TEXT_CORNER {
                let turn = atan2(heading.cross(step), heading.dot(step)).abs();
                sharpest = sharpest.max(if k == 1 { 2.0 * turn } else { turn });
            }
            heading = step;
            before = length;
            from = to;
        }
        if before < TEXT_CORNER {
            return sharpest;
        }
        let last = self.to.minus(end);
        sharpest.max(2.0 * atan2(heading.cross(last), heading.dot(last)).abs())
    }
}

const TEXT_GRID: f64 = 16384.0;
const TEXT_REACH: f64 = 8000.0;
const MOST_TEXT_EDGES: usize = 40_000;
const TEXT_GAP: f64 = 32.0;
const TEXT_THREAD: f64 = 16.0;

/// A point on a fine grid, where areas and sides are exact
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Spot {
    x: i64,
    y: i64,
}

impl Spot {
    fn on_grid(p: V2) -> Result<Spot, TextError> {
        if !(p.x.abs() <= TEXT_REACH && p.y.abs() <= TEXT_REACH) {
            return Err(TextError::TooLarge);
        }
        Ok(Spot { x: (p.x * TEXT_GRID).round() as i64, y: (p.y * TEXT_GRID).round() as i64 })
    }
    fn place(self) -> V2 {
        v2(self.x as f64 / TEXT_GRID, self.y as f64 / TEXT_GRID)
    }
    fn minus(self, b: Spot) -> Spot {
        Spot { x: self.x - b.x, y: self.y - b.y }
    }
    fn cross(self, b: Spot) -> i64 {
        self.x * b.y - self.y * b.x
    }
    fn dot(self, b: Spot) -> i64 {
        self.x * b.x + self.y * b.y
    }
    fn low(self, b: Spot) -> Spot {
        Spot { x: self.x.min(b.x), y: self.y.min(b.y) }
    }
    fn high(self, b: Spot) -> Spot {
        Spot { x: self.x.max(b.x), y: self.y.max(b.y) }
    }
    fn vector(self) -> V2 {
        v2(self.x as f64, self.y as f64)
    }
}

#[derive(Clone, Copy)]
struct TextEdge {
    from: Spot,
    to: Spot,
    winding: i64,
}

#[derive(Clone, Copy)]
struct TextSide {
    from: Spot,
    to: Spot,
}

#[derive(Default)]
struct TextEdges {
    all: Vec<TextEdge>,
    known: HashMap<(Spot, Spot), usize>,
}

impl TextEdges {
    fn add(&mut self, a: Spot, b: Spot, winding: i64) {
        if a == b {
            return;
        }
        let ordered = a.x < b.x || a.x == b.x && a.y < b.y;
        let edge =
            if ordered { TextEdge { from: a, to: b, winding } } else { TextEdge { from: b, to: a, winding: -winding } };
        match self.known.get(&(edge.from, edge.to)) {
            Some(&i) => self.all[i].winding += edge.winding,
            None => {
                self.known.insert((edge.from, edge.to), self.all.len());
                self.all.push(edge);
            }
        }
    }
    fn sorted(mut self) -> Vec<TextEdge> {
        self.all.retain(|e| e.winding != 0);
        self.all.sort_by_key(|e| e.from.x);
        self.all
    }
}

impl TextEdge {
    fn holds(&self, p: Spot) -> bool {
        let along = self.to.minus(self.from);
        let at = p.minus(self.from);
        along.cross(at) == 0 && at.dot(along) > 0 && at.dot(along) < along.dot(along)
    }
}

fn text_cuts(e: &TextEdge, f: &TextEdge) -> (Vec<Spot>, Vec<Spot>) {
    let first: Vec<Spot> = [f.from, f.to].into_iter().filter(|&p| e.holds(p)).collect();
    let second: Vec<Spot> = [e.from, e.to].into_iter().filter(|&p| f.holds(p)).collect();
    if !first.is_empty() || !second.is_empty() {
        return (first, second);
    }
    let (d, g) = (e.to.minus(e.from), f.to.minus(f.from));
    let (a, b) = (d.cross(f.from.minus(e.from)), d.cross(f.to.minus(e.from)));
    let (c, h) = (g.cross(e.from.minus(f.from)), g.cross(e.to.minus(f.from)));
    if !((a < 0 && b > 0 || a > 0 && b < 0) && (c < 0 && h > 0 || c > 0 && h < 0)) {
        return (vec![], vec![]);
    }
    let t = c as f64 / (c as f64 - h as f64);
    let step = d.vector().times(t);
    let p = Spot { x: e.from.x + step.x.round() as i64, y: e.from.y + step.y.round() as i64 };
    let unless_end = |s: &TextEdge| if p != s.from && p != s.to { vec![p] } else { vec![] };
    (unless_end(e), unless_end(f))
}

fn untangled(mut edges: Vec<TextEdge>) -> Result<Vec<TextEdge>, TextError> {
    for _ in 0..100 {
        if edges.len() > MOST_TEXT_EDGES {
            return Err(TextError::TooComplex);
        }
        let mut cuts: Vec<Vec<Spot>> = vec![vec![]; edges.len()];
        let mut found = 0;
        for i in 0..edges.len() {
            let e = edges[i];
            let (low, high) = (e.from.low(e.to).y, e.from.high(e.to).y);
            for k in i + 1..edges.len() {
                let f = edges[k];
                if f.from.x > e.to.x {
                    break;
                }
                if f.from.low(f.to).y > high || f.from.high(f.to).y < low {
                    continue;
                }
                let (mut first, mut second) = text_cuts(&e, &f);
                found += first.len() + second.len();
                cuts[i].append(&mut first);
                cuts[k].append(&mut second);
            }
            if found > 4 * MOST_TEXT_EDGES {
                return Err(TextError::TooComplex);
            }
        }
        if found == 0 {
            return Ok(edges);
        }
        let mut next = TextEdges::default();
        for (e, own) in edges.iter().zip(&mut cuts) {
            let along = e.to.minus(e.from);
            own.sort_by_key(|p| p.minus(e.from).dot(along));
            let mut from = e.from;
            for &p in &*own {
                next.add(from, p, e.winding);
                from = p;
            }
            next.add(from, e.to, e.winding);
        }
        edges = next.sorted();
    }
    Err(TextError::TooComplex)
}

fn filled_sides(edges: &[TextEdge]) -> Vec<TextSide> {
    let mut sides = vec![];
    for (i, e) in edges.iter().enumerate() {
        let m = Spot { x: e.from.x + e.to.x, y: e.from.y + e.to.y };
        let mut beyond = 0;
        for (k, f) in edges.iter().enumerate() {
            if k == i || 2 * f.to.x < m.x {
                continue;
            }
            let up = f.to.y > f.from.y;
            let (low, high) = if up { (f.from, f.to) } else { (f.to, f.from) };
            if m.y < 2 * low.y || m.y >= 2 * high.y {
                continue;
            }
            let at = Spot { x: m.x - 2 * low.x, y: m.y - 2 * low.y };
            if high.minus(low).cross(at) > 0 {
                beyond += if up { f.winding } else { -f.winding };
            }
        }
        let rising = e.to.y > e.from.y;
        let (left, right) = if rising { (beyond + e.winding, beyond) } else { (beyond, beyond - e.winding) };
        if left != 0 && right == 0 {
            sides.push(TextSide { from: e.from, to: e.to });
        }
        if left == 0 && right != 0 {
            sides.push(TextSide { from: e.to, to: e.from });
        }
    }
    sides
}

fn clockwise_from(back: Spot, d: Spot) -> u8 {
    match back.cross(d) {
        c if c < 0 => 0,
        c if c > 0 => 2,
        _ if back.dot(d) < 0 => 1,
        _ => 3,
    }
}

fn is_hook(back: Spot, out: Spot) -> bool {
    back.dot(out) > 0 && (back.cross(out) as f64).abs() < back.vector().len().max(out.vector().len())
}

struct TextRing {
    spots: Vec<Spot>,
    changed: bool,
}

fn rings(mut sides: Vec<TextSide>) -> Result<Vec<TextRing>, TextError> {
    sides.sort_by_key(|s| (s.from.x, s.from.y));
    let mut leaving: HashMap<Spot, usize> = HashMap::new();
    for i in 0..sides.len() {
        if i == 0 || sides[i].from != sides[i - 1].from {
            leaving.insert(sides[i].from, i);
        }
    }
    let mut used = vec![false; sides.len()];
    let mut rings = vec![];
    for first in 0..sides.len() {
        if used[first] {
            continue;
        }
        let mut ring = TextRing { spots: vec![], changed: false };
        let mut i = first;
        loop {
            used[i] = true;
            let at = sides[i].to;
            let back = sides[i].from.minus(at);
            let &start = leaving.get(&at).ok_or(TextError::TooComplex)?;
            let mut next = start;
            let mut end = start + 1;
            while end < sides.len() && sides[end].from == at {
                end += 1;
            }
            for k in start..end {
                let (d, best) = (sides[k].to.minus(at), sides[next].to.minus(at));
                let (turn, least) = (clockwise_from(back, d), clockwise_from(back, best));
                if turn < least || turn == least && best.cross(d) > 0 {
                    next = k;
                }
            }
            let out = sides[next].to.minus(at);
            if end - start > 1 {
                ring.changed = true;
                ring.spots.push(stepped_back(at, back, out));
            } else if is_hook(back, out) {
                ring.changed = true;
            } else if back.cross(out) != 0 {
                ring.spots.push(at);
            }
            i = next;
            if i == first {
                break;
            }
            if used[i] {
                return Err(TextError::TooComplex);
            }
        }
        rings.push(ring);
    }
    Ok(rings)
}

fn stepped_back(at: Spot, back: Spot, out: Spot) -> Spot {
    let (o, b) = (out.vector(), back.vector());
    let half = rem_euclid(atan2(o.cross(b), o.dot(b)), TAU) / 2.0;
    let (s, c) = sin_cos(half);
    let u = o.times(TEXT_GAP / o.len());
    Spot { x: at.x + (u.x * c - u.y * s).round() as i64, y: at.y + (u.x * s + u.y * c).round() as i64 }
}

impl TextRing {
    fn twice_area(&self) -> f64 {
        let o = self.spots[0];
        self.spots[1..].windows(2).fold(0.0, |sum, w| sum + w[0].minus(o).cross(w[1].minus(o)) as f64)
    }
    fn length(&self) -> f64 {
        let n = self.spots.len();
        (0..n).fold(0.0, |sum, i| sum + self.spots[(i + 1) % n].minus(self.spots[i]).vector().len())
    }
}

fn separate_rings(mut contours: Vec<Vec<Spot>>) -> Result<Vec<TextRing>, TextError> {
    for _ in 0..8 {
        let mut edges = TextEdges::default();
        for c in &contours {
            for i in 0..c.len() {
                edges.add(c[i], c[(i + 1) % c.len()], 1);
            }
        }
        let rings = rings(filled_sides(&untangled(edges.sorted())?))?;
        if !rings.iter().any(|r| r.changed) {
            return Ok(rings);
        }
        contours = rings.into_iter().map(|r| r.spots).collect();
    }
    Err(TextError::TooComplex)
}

fn filled_area(contours: Vec<Vec<Spot>>) -> Result<Vec<Profile>, Fault> {
    let mut outer: Vec<(f64, Vec<V2>)> = vec![];
    let mut holes: Vec<Vec<V2>> = vec![];
    for r in separate_rings(contours)? {
        if r.spots.len() < 3 {
            continue;
        }
        let area = r.twice_area();
        if area.abs() <= TEXT_THREAD * r.length() {
            continue;
        }
        let points = r.spots.iter().map(|s| s.place()).collect();
        if area > 0.0 { outer.push((area, points)) } else { holes.push(points) }
    }
    outer.sort_by(|a, b| crate::curve::curve_order(a.0, b.0));
    let mut inside: Vec<Vec<Loop>> = vec![vec![]; outer.len()];
    for h in holes {
        let home = outer.iter().position(|o| encloses(&o.1, h[0])).ok_or(TextError::TooComplex)?;
        inside[home].push(Loop::polygon(&h)?);
    }
    outer.iter().zip(&inside).map(|(o, own)| Ok(Profile::with_holes(&Loop::polygon(&o.1)?, own)?)).collect()
}
