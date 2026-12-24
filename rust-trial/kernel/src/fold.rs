//! `cad/fold.blood`, and `grain`, `steps_at` and `least_depth` that it uses from `stl.blood` and `import.blood`

use crate::bounds::Bounds;
use crate::math::{V3, v3};
use crate::pieces::Pieces;
use crate::solid::shells_of;
use crate::tangle::{Facet, are_folded, facet_of};
use crate::tolerance::SPECK;
use crate::tree::BoxTree;

/// Places where a surface lies on itself count from this width on, in mm
pub const PLACE: f64 = 0.01;
const OPPOSITE: f64 = -0.99;
const OPPOSITE_RUN: usize = 16;
const MOST_OPPOSITE: usize = 128;

/// Whether a wall, a gap or an edge is too thin for a file, and where
pub fn fold_in_file(at: &[[V3; 3]], pair: &[usize]) -> Option<V3> {
    let facets: Vec<Facet> = at.iter().map(|&t| file_facet(t)).collect();
    folded_at(&facets, pair)
}

pub fn folded_at(facets: &[Facet], pair: &[usize]) -> Option<V3> {
    let (shell, count) = shells_of(pair);
    folded_among(facets, pair, &shell, count)
}

/// A triangle as a file holds it, with a depth that its numbers can still tell apart
pub fn file_facet(t: [V3; 3]) -> Facet {
    facet_of(t, SPECK.max(grain(t)))
}

fn grain(t: [V3; 3]) -> f64 {
    let mut far: f64 = 0.0;
    for p in t {
        far = far.max(p.x.abs()).max(p.y.abs()).max(p.z.abs());
    }
    far / 8_388_608.0
}

fn steps_at(corners: [V3; 3]) -> V3 {
    let mut far = v3(0.0, 0.0, 0.0);
    for p in corners {
        far = far.high(v3(p.x.abs(), p.y.abs(), p.z.abs()));
    }
    far.times(1.0 / 8_388_608.0)
}

fn least_depth(blur: V3, n: V3) -> f64 {
    (SPECK * n.len()).max(v3(blur.x * n.x, blur.y * n.y, blur.z * n.z).len())
}

pub(crate) fn axis_parts(n: V3) -> [f64; 6] {
    [n.x, -n.x, n.y, -n.y, n.z, -n.z]
}

pub(crate) fn folded_among(facets: &[Facet], pair: &[usize], shell: &[usize], count: usize) -> Option<V3> {
    let is_needle: Vec<bool> = facets.iter().map(Facet::is_needle).collect();
    let mut has_turned = vec![false; count];
    for (h, &g) in pair.iter().enumerate() {
        let (a, b) = (&facets[h / 3], &facets[g / 3]);
        if h > g || !are_folded(a.at, b.at, a.deep.max(b.deep)) {
            continue;
        }
        let far = a.at[(h + 2) % 3];
        let is_double = b.at[(g + 2) % 3].minus(far).len() == 0.0;
        if is_double || a.height > PLACE && b.height > PLACE {
            return Some(a.at[h % 3].plus(a.at[(h + 1) % 3]).times(0.5));
        }
        has_turned[shell[h / 3]] = true;
    }
    let mut sides = Sides::of(facets);
    let mut found = vec![];
    let mut flat: Vec<Places> = (0..count).map(|_| Places::default()).collect();
    let mut close: Vec<Places> = (0..count).map(|_| Places::default()).collect();
    let mut next = 0;
    while next < facets.len() {
        let first = next;
        next = (first + OPPOSITE_RUN).min(facets.len());
        sides.collect_across(facets, first, next, &mut found);
        for &(t, u) in &found {
            let own = shell[t];
            if u <= t || shell[u] != own || facets[t].normal.dot(facets[u].normal) > OPPOSITE {
                continue;
            }
            let (a, b) = (&facets[t], &facets[u]);
            let limit = a.deep.max(b.deep);
            let Some(piece) = a.piece_on(b, limit) else { continue };
            let middle = piece.room.center();
            if !is_needle[t]
                && !is_needle[u]
                && are_folded(a.at, b.at, limit)
                && flat[own].add(piece.clone(), limit) > PLACE
            {
                return Some(middle);
            }
            if has_turned[own] && close[own].add(piece, limit) > PLACE {
                return Some(middle);
            }
        }
    }
    lost_wall_between(facets, pair, shell, count, &mut sides)
}

fn lost_wall_between(facets: &[Facet], pair: &[usize], shell: &[usize], count: usize, sides: &mut Sides) -> Option<V3> {
    if count == 1 {
        return None;
    }
    let mut volumes = vec![0.0; count];
    let mut from: Vec<Option<V3>> = vec![None; count];
    for t in 0..facets.len() {
        let [a, b, c] = facets[t].at;
        let o = from[shell[t]].unwrap_or(a);
        from[shell[t]] = Some(o);
        volumes[shell[t]] += a.minus(o).dot(b.minus(o).cross(c.minus(o)));
    }
    let mut thin: Vec<Places> = (0..count).map(|_| Places::default()).collect();
    let mut found = vec![];
    let mut pieces: Option<Pieces> = None;
    for t in 0..facets.len() {
        let own = shell[t];
        if volumes[own] >= 0.0 {
            continue;
        }
        sides.collect_opposite(&facets[t], &mut found);
        for &u in &found {
            let other = shell[u];
            if other == own || u < t && volumes[other] < 0.0 || facets[t].normal.dot(facets[u].normal) > OPPOSITE {
                continue;
            }
            let limit = facets[t].across().max(facets[u].across());
            let Some(piece) = facets[t].piece_on(&facets[u], limit) else { continue };
            let known = pieces.get_or_insert_with(|| Pieces::new(facets, pair, shell, count));
            let (home, beside) = (known.home(own), known.home(other));
            let Some(body) = home else { continue };
            if beside != home {
                continue;
            }
            let middle = piece.room.center();
            if thin[body].add(piece, limit) > PLACE {
                return Some(middle);
            }
        }
    }
    None
}

/// The triangles in six groups, by the axis that they face the most
pub(crate) struct Sides {
    pub(crate) trees: Vec<BoxTree>,
    numbers: Vec<Vec<usize>>,
    stack: Vec<usize>,
    near: Vec<usize>,
}

impl Sides {
    pub(crate) fn of(facets: &[Facet]) -> Sides {
        let mut numbers: Vec<Vec<usize>> = (0..6).map(|_| vec![]).collect();
        for (t, f) in facets.iter().enumerate() {
            let parts = axis_parts(f.normal);
            let mut best = 0;
            for k in 1..6 {
                if parts[k] > parts[best] {
                    best = k;
                }
            }
            numbers[best].push(t);
        }
        let trees =
            numbers.iter().map(|own| BoxTree::new(own.iter().map(|&t| facets[t].file_box()).collect())).collect();
        Sides { trees, numbers, stack: vec![], near: vec![] }
    }

    fn collect_across(&mut self, facets: &[Facet], from: usize, to: usize, found: &mut Vec<(usize, usize)>) {
        found.clear();
        let probes: Vec<Bounds> = facets[from..to].iter().map(Facet::file_box).collect();
        let wanted: Vec<[bool; 6]> = facets[from..to].iter().map(Facet::groups_across).collect();
        let mut around: Vec<(usize, usize)> = vec![];
        let mut is_near = true;
        for k in 0..6 {
            let mut whole = Bounds::none();
            for i in 0..probes.len() {
                if wanted[i][k] {
                    whole = whole.join(probes[i]);
                }
            }
            if whole.low.x > whole.high.x {
                continue;
            }
            is_near = self.trees[k].collect_few(&whole, MOST_OPPOSITE, &mut self.stack, &mut self.near);
            if !is_near {
                break;
            }
            for &i in &self.near {
                around.push((k, i));
            }
        }
        if !is_near {
            let mut own = vec![];
            for (t, f) in facets.iter().enumerate().take(to).skip(from) {
                self.collect_opposite(f, &mut own);
                for &u in &own {
                    found.push((t, u));
                }
            }
            return;
        }
        for n in 0..probes.len() {
            for &(k, i) in &around {
                if wanted[n][k] && self.trees[k].boxes[i].touches(&probes[n]) {
                    found.push((from + n, self.numbers[k][i]));
                }
            }
        }
    }

    pub(crate) fn collect_opposite(&mut self, f: &Facet, found: &mut Vec<usize>) {
        found.clear();
        let probe = f.file_box();
        let wanted = f.groups_across();
        for (k, _) in wanted.iter().enumerate().filter(|w| *w.1) {
            self.near.clear();
            self.trees[k].collect(&probe, &mut self.stack, &mut self.near);
            for &i in &self.near {
                found.push(self.numbers[k][i]);
            }
        }
    }
}

/// One or more places where a surface lies on itself
#[derive(Clone, Copy)]
pub struct Patch {
    widest: f64,
    area: f64,
    room: Bounds,
}

impl Patch {
    pub fn none() -> Patch {
        Patch { widest: 0.0, area: 0.0, room: Bounds::none() }
    }
    pub fn join(self, b: Patch) -> Patch {
        Patch { widest: self.widest.max(b.widest), area: self.area + b.area, room: self.room.join(b.room) }
    }
    pub fn width(&self) -> f64 {
        if self.area > 0.0 { self.widest.max(self.area / self.room.size().len()) } else { 0.0 }
    }
    fn of(outline: &[V3]) -> Patch {
        let mut doubled = v3(0.0, 0.0, 0.0);
        let mut long: f64 = 0.0;
        for i in 0..outline.len() {
            let next = outline[(i + 1) % outline.len()];
            doubled = doubled.plus(outline[i].minus(outline[0]).cross(next.minus(outline[0])));
            for q in outline {
                long = long.max(q.minus(outline[i]).len());
            }
        }
        let area = 0.5 * doubled.len();
        Patch { widest: if long > 0.0 { area / long } else { 0.0 }, area, room: Bounds::of(outline) }
    }
}

/// A flat piece of a place, whose corners go around counterclockwise as seen from the tip of the normal
#[derive(Clone)]
struct FlatPiece {
    outline: Vec<V3>,
    normal: V3,
    room: Bounds,
}

impl FlatPiece {
    fn is_beside(&self, b: &FlatPiece, near: f64) -> bool {
        self.room.grown(near).touches(&b.room) && !self.has_beyond(b, near) && !b.has_beyond(self, near)
    }

    fn has_beyond(&self, b: &FlatPiece, near: f64) -> bool {
        for i in 0..self.outline.len() {
            let from = self.outline[i];
            let side = self.outline[(i + 1) % self.outline.len()].minus(from);
            if side.len() <= near {
                continue;
            }
            let out = side.cross(self.normal).unit();
            if b.outline.iter().all(|p| p.minus(from).dot(out) > near) {
                return true;
            }
        }
        false
    }
}

/// A place with all its pieces
struct Place {
    all: Patch,
    pieces: Vec<FlatPiece>,
}

impl Place {
    fn reaches(&self, piece: &FlatPiece, near: f64) -> bool {
        if !self.all.room.grown(near).touches(&piece.room) {
            return false;
        }
        self.pieces.iter().rev().any(|p| p.is_beside(piece, near))
    }
}

/// Places that do not touch each other
#[derive(Default)]
struct Places {
    groups: Vec<Place>,
}

impl Places {
    /// Adds a piece, and returns how wide the place is that it belongs to
    fn add(&mut self, piece: FlatPiece, near: f64) -> f64 {
        let mut one = Place { all: Patch::of(&piece.outline), pieces: vec![piece.clone()] };
        let mut i = 0;
        while i < self.groups.len() {
            if !self.groups[i].reaches(&piece, near) {
                i += 1;
                continue;
            }
            let mut met = self.groups.swap_remove(i);
            met.all = met.all.join(one.all);
            for s in &one.pieces {
                met.pieces.push(s.clone());
            }
            one = met;
        }
        let width = one.all.width();
        self.groups.push(one);
        width
    }
}

fn part_above(outline: &[V3], measure: impl Fn(V3) -> f64) -> Vec<V3> {
    let mut out = vec![];
    for i in 0..outline.len() {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        let (x, y) = (measure(a), measure(b));
        if x >= 0.0 {
            out.push(a);
        }
        if x > 0.0 && y < 0.0 || x < 0.0 && y > 0.0 {
            out.push(a.plus(b.minus(a).times(x / (x - y))));
        }
    }
    out
}

impl Facet {
    fn across(&self) -> f64 {
        least_depth(steps_at(self.at), self.normal)
    }
    fn is_needle(&self) -> bool {
        self.height <= 1.5 * self.deep
    }
    pub(crate) fn file_box(&self) -> Bounds {
        Bounds::of(&self.at).grown(self.deep)
    }

    fn groups_across(&self) -> [bool; 6] {
        let parts = axis_parts(self.normal.times(-1.0));
        let mut most: f64 = 0.0;
        for p in parts {
            most = most.max(p);
        }
        let least = most - 0.3;
        parts.map(|p| p >= least)
    }

    /// The part of this one that lies straight over or under `b`
    pub fn part_over(&self, b: &Facet) -> Vec<V3> {
        let mut p = self.at.to_vec();
        for k in 0..3 {
            let from = b.at[k];
            let inward = b.normal.cross(b.at[(k + 1) % 3].minus(from));
            p = part_above(&p, |x| inward.dot(x.minus(from)));
        }
        p
    }

    fn piece_on(&self, b: &Facet, limit: f64) -> Option<FlatPiece> {
        let mut p = self.part_over(b);
        p = part_above(&p, |x| limit - b.over(x));
        p = part_above(&p, |x| limit + b.over(x));
        if p.len() < 3 {
            return None;
        }
        let room = Bounds::of(&p);
        if room.size().len() == 0.0 { None } else { Some(FlatPiece { outline: p, normal: self.normal, room }) }
    }

    /// Where the front of this one is within `limit` of the front of `b`
    pub fn patch_on(&self, b: &Facet, limit: f64) -> Option<Patch> {
        self.piece_on(b, limit).map(|s| Patch::of(&s.outline))
    }
}
