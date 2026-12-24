//! `cad/boolean.blood`, and `join_all` and `cut_all` of `cad/feature_join.blood`

use crate::bounds::Bounds;
use crate::clip::{Clipper, Side, Weave};
use crate::cross::{Hit, Pairing, Role};
use crate::math::{V2, V3, v2, v3};
use crate::near::{Assembly, Cutout, Rim, Woven};
use crate::solid::{ShapeError, Solid, after};
use crate::tangle::DEEP;
use crate::tolerance::{FINEST, HAIR, LEVEL, SPECK};
use std::cmp::Ordering;

/// What to do with two solids
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operation {
    Union,
    Cut,
    Intersect,
}

/// How much of two solids a Boolean looks at. `All` leaves out nothing and has to give the same result
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Changed,
    All,
}

/// A solid free of tangles, and whether it has a skin. `changed` marks the triangles that may be new
pub struct Settled {
    pub solid: Solid,
    pub skin: bool,
    pub changed: Vec<bool>,
}

/// Material in either solid
pub fn union(p: &Solid, q: &Solid) -> Result<Solid, ShapeError> {
    combine(p, q, Operation::Union)
}

/// Material in `p` and not in `q`
pub fn cut(p: &Solid, q: &Solid) -> Result<Solid, ShapeError> {
    combine(p, q, Operation::Cut)
}

/// Material in both
pub fn intersect(p: &Solid, q: &Solid) -> Result<Solid, ShapeError> {
    combine(p, q, Operation::Intersect)
}

/// Joins neighbors in pairs, so that no point goes through more Booleans than needed. `None` without any solid
pub fn join_all(solids: &[Solid]) -> Result<Option<Solid>, ShapeError> {
    let mut row: Vec<Solid> = solids.to_vec();
    while row.len() > 1 {
        let mut next = vec![];
        for i in 0..row.len().div_ceil(2) {
            next.push(if 2 * i + 1 < row.len() { union(&row[2 * i], &row[2 * i + 1])? } else { row[2 * i].clone() });
        }
        row = next;
    }
    Ok(row.pop())
}

/// Material in `base` and in none of the tools. No tools leave the base unchanged
pub fn cut_all(base: &Solid, tools: &[Solid]) -> Result<Solid, ShapeError> {
    if tools.is_empty() {
        return Ok(base.clone());
    }
    cut_all_unproven(base, tools)?.proven_made()
}

/// The same without the last proof
pub fn cut_all_unproven(base: &Solid, tools: &[Solid]) -> Result<Solid, ShapeError> {
    match join_all(tools)? {
        None => Ok(base.clone()),
        Some(all) => cut(base, &all),
    }
}

/// One edge of the result with the faces on its left and right
#[derive(Clone, Copy)]
struct Seam {
    from: usize,
    to: usize,
    left: usize,
    right: usize,
}

/// A stop on a line where material starts or ends
#[derive(Clone, Copy)]
struct Stop {
    place: f64,
    vertex: usize,
    starts: bool,
}

fn pair_stops(stops: &mut [Stop], left: usize, right: usize, seams: &mut Vec<Seam>) {
    stops.sort_by(|a, b| {
        if a.starts != b.starts {
            if a.starts { Ordering::Less } else { Ordering::Greater }
        } else if a.place < b.place {
            Ordering::Less
        } else if a.place > b.place {
            Ordering::Greater
        } else {
            a.vertex.cmp(&b.vertex)
        }
    });
    let half = stops.len() / 2;
    for i in 0..half {
        seams.push(Seam { from: stops[i].vertex, to: stops[half + i].vertex, left, right });
    }
}

/// Which points of an input survive, and how often. A negative count faces the other way
pub struct Kept {
    pub times: Vec<i64>,
    pub first: Vec<usize>,
}

fn keep_points(at: &[V3], times: Vec<i64>, points: &mut Vec<V3>) -> Kept {
    let mut first = vec![];
    for v in 0..at.len() {
        first.push(points.len());
        for _ in 0..times_over(times[v]) {
            points.push(at[v]);
        }
    }
    Kept { times, first }
}

#[inline]
fn times_over(n: i64) -> usize {
    (if n < 0 { -n } else { n }) as usize
}

/// A stop on the line where a face of the first solid meets a face of the second
#[derive(Clone, Copy)]
struct Trace {
    first: usize,
    second: usize,
    vertex: usize,
    starts: bool,
}

/// The seams between the faces so far, with the ends of those between two solids and the sides that copies take
struct Seams {
    all: Vec<Seam>,
    traces: Vec<Trace>,
    rims: Vec<Rim>,
}

/// How the numbers of one solid follow those of the other
#[derive(Clone, Copy)]
struct Numbering {
    faces: usize,
    sides: usize,
    outside: usize,
}

/// The crossings along the edges of one solid, and the number of the first point of each
#[derive(Clone, Copy)]
struct Hits<'a> {
    all: &'a [Hit],
    vertex: &'a [usize],
}

#[expect(clippy::too_many_arguments, reason = "the same list as in Blood")]
fn cut_edges(
    s: &Cutout,
    whole: &Solid,
    at_nudge: &[V3],
    kept: &Kept,
    hits: Hits,
    sign: i64,
    role: Role,
    number: Numbering,
    points: &[V3],
    seams: &mut Seams,
) {
    let mut at = 0;
    let mut stops: Vec<Stop> = vec![];
    let borrowed = s.borrowed(whole);
    let mut next = 0;
    for h in 0..s.corners.len() {
        while next < borrowed.len() && borrowed[next].0 < s.side_in_whole(h) {
            seams.borrow(s, borrowed[next], kept, number);
            next += 1;
        }
        if !s.leads(h) {
            continue;
        }
        let from = s.corners[h];
        let to = s.corners[after(h)];
        let left = h / 3 + number.faces;
        let right = if let Some(g) = s.pair[h] { g / 3 + number.faces } else { number.outside };
        if at == hits.all.len() || hits.all[at].edge != h {
            let n = kept.times[from];
            for i in 0..times_over(n) {
                let a = kept.first[from] + i;
                let b = kept.first[to] + i;
                if s.pair[h].is_none() {
                    let side = number.sides + whole.pair[s.side_in_whole(h)];
                    seams.rims.push(Rim { seam: 2 * seams.all.len() + 1, side });
                }
                seams.all.push(if n > 0 {
                    Seam { from: a, to: b, left, right }
                } else {
                    Seam { from: b, to: a, left, right }
                });
            }
            continue;
        }
        stops.clear();
        let line = at_nudge[to].minus(at_nudge[from]);
        let n = kept.times[from];
        for i in 0..times_over(n) {
            stops.push(Stop { place: line.dot(at_nudge[from]), vertex: kept.first[from] + i, starts: n > 0 });
        }
        let n = kept.times[to];
        for i in 0..times_over(n) {
            stops.push(Stop { place: line.dot(at_nudge[to]), vertex: kept.first[to] + i, starts: n < 0 });
        }
        while at < hits.all.len() && hits.all[at].edge == h {
            let change = sign * hits.all[at].s;
            for i in 0..times_over(change) {
                let vertex = hits.vertex[at] + i;
                let starts = change < 0;
                stops.push(Stop { place: line.dot(points[vertex]), vertex, starts });
                let face = hits.all[at].face;
                let (own, across) = (left - number.faces, right - number.faces);
                if role == Role::FirstCuts {
                    seams.traces.push(Trace { first: own, second: face, vertex, starts: !starts });
                    seams.traces.push(Trace { first: across, second: face, vertex, starts });
                } else {
                    seams.traces.push(Trace { first: face, second: own, vertex, starts });
                    seams.traces.push(Trace { first: face, second: across, vertex, starts: !starts });
                }
            }
            at += 1;
        }
        pair_stops(&mut stops, left, right, &mut seams.all);
    }
    for &b in &borrowed[next..] {
        seams.borrow(s, b, kept, number);
    }
}

impl Seams {
    fn borrow(&mut self, s: &Cutout, edge: (usize, usize), kept: &Kept, number: Numbering) {
        let (side, h) = edge;
        let (from, to) = (s.corners[after(h)], s.corners[h]);
        if kept.times[from] == 0 {
            return;
        }
        self.rims.push(Rim { seam: 2 * self.all.len(), side: number.sides + side });
        self.all.push(Seam {
            from: kept.first[from],
            to: kept.first[to],
            left: number.outside,
            right: h / 3 + number.faces,
        });
    }
}

const STUCK_REACHES: [f64; 3] = [4.0, 0.0, -4.0];

/// Joins, cuts or intersects two solids
pub fn combine(p: &Solid, q: &Solid, op: Operation) -> Result<Solid, ShapeError> {
    Ok(combine_marked(p, q, op, Look::Changed)?.solid)
}

/// The same, with a mark for each triangle that may be new
pub fn combine_marked(p: &Solid, q: &Solid, op: Operation, look: Look) -> Result<Settled, ShapeError> {
    let mut made = combine_moved(p, q, op, STUCK_REACHES[0], look);
    if matches!(made, Err(ShapeError::Tangled)) && p.has_stuck_corner() {
        for reach in &STUCK_REACHES[1..] {
            made = combine_moved(p, q, op, *reach, look);
            if !matches!(made, Err(ShapeError::Tangled)) {
                break;
            }
        }
    }
    made
}

/// Puts the points of the crossings behind the others, and returns the number of the first one of each
fn add_hits(hits: &[Hit], points: &mut Vec<V3>, nudged: &mut Vec<V3>) -> Vec<usize> {
    let mut first = vec![];
    for h in hits {
        first.push(points.len());
        for _ in 0..times_over(h.s) {
            points.push(h.at);
            nudged.push(h.nudged);
        }
    }
    first
}

fn combine_moved(p: &Solid, q: &Solid, op: Operation, stuck_reach: f64, look: Look) -> Result<Settled, ShapeError> {
    let (a, b) = (p.bounds(), q.bounds());
    let whole = a.join(b);
    let slack = 1e-9 * (whole.size().len() + whole.low.len() + whole.high.len());
    let far = f64::INFINITY;
    let (room_p, room_q) = (b.grown(slack + 16.0 * HAIR), a.grown(slack + 16.0 * HAIR));
    let near_p = if look == Look::All {
        p.cutout_whole(a)
    } else {
        p.cutout(a, Bounds { low: v3(room_p.low.x, room_p.low.y, -far), high: room_p.high })
    };
    let near_q = if look == Look::All {
        q.cutout_whole(b)
    } else {
        q.cutout(b, Bounds { low: room_q.low, high: v3(room_q.high.x, room_q.high.y, far) })
    };
    let k = Pairing::new(p, near_p, near_q, if op == Operation::Union { 1.0 } else { -1.0 }, stuck_reach);
    let tree_p = k.p.tree(slack + 4.0 * HAIR);
    let tree_q = k.q.tree(slack + 4.0 * HAIR);
    let hits_p = k.hits(&tree_q, Role::FirstCuts);
    let hits_q = k.hits(&tree_p, Role::SecondCuts);
    let sign: i64 = if op == Operation::Intersect { 1 } else { -1 };
    let base_p: i64 = if op == Operation::Intersect { 0 } else { 1 };
    let base_q: i64 = if op == Operation::Union { 1 } else { 0 };
    let mut points = vec![];
    let times_p = k.winding(&tree_q, Role::FirstCuts, &hits_p).iter().map(|w| base_p + sign * w).collect();
    let kept_p = keep_points(&k.p.at, times_p, &mut points);
    let times_q = k.winding(&tree_p, Role::SecondCuts, &hits_q).iter().map(|w| base_q + sign * w).collect();
    let kept_q = keep_points(&k.q.at, times_q, &mut points);
    let mut nudged = vec![];
    keep_points(&k.moved, kept_p.times.clone(), &mut nudged);
    keep_points(&k.q.at, kept_q.times.clone(), &mut nudged);
    let new_p = add_hits(&hits_p, &mut points, &mut nudged);
    let new_q = add_hits(&hits_q, &mut points, &mut nudged);
    let faces_p = k.p.triangles.len();
    let faces = faces_p + k.q.triangles.len();
    let mut seams = Seams { all: vec![], traces: vec![], rims: vec![] };
    cut_edges(
        &k.p,
        p,
        &k.moved,
        &kept_p,
        Hits { all: &hits_p, vertex: &new_p },
        sign,
        Role::FirstCuts,
        Numbering { faces: 0, sides: 0, outside: faces },
        &nudged,
        &mut seams,
    );
    cut_edges(
        &k.q,
        q,
        &k.q.at,
        &kept_q,
        Hits { all: &hits_q, vertex: &new_q },
        sign,
        Role::SecondCuts,
        Numbering { faces: faces_p, sides: p.corners.len(), outside: faces },
        &nudged,
        &mut seams,
    );
    let Seams { all: mut seams, mut traces, rims } = seams;
    trace_seams(&mut traces, faces_p, &nudged, &mut seams);

    let mut weave = Weave::default();
    let mut clipper = Clipper { next_edge: seams.len(), ..Clipper::default() };
    let sides = FaceSides::new(&seams, faces + 1);
    let mut from = vec![];
    for f in 0..faces {
        let normal = if f < faces_p {
            k.p.normal(f, &k.moved)
        } else {
            let n = k.q.normal(f - faces_p, &k.q.at);
            if op == Operation::Cut { n.times(-1.0) } else { n }
        };
        sides.fill(f, &seams, &nudged, normal, &mut clipper, &mut weave);
        while from.len() < weave.corners.len() / 3 {
            from.push(f);
        }
    }
    let mut together = Assembly::new(&points);
    let few_p = k.p.triangles.len() < k.q.triangles.len();
    let old_p = if few_p { vec![false; faces_p] } else { k.p.untouched(&kept_p, &hits_p, &hits_q) };
    let old_q = if few_p { k.q.untouched(&kept_q, &hits_q, &hits_p) } else { vec![false; faces - faces_p] };
    let woven = Woven { corners: &weave.corners, from: &from };
    together.add(p, &k.p, base_p == 1, &woven, &old_p, 0, 0);
    together.add(q, &k.q, base_q == 1, &woven, &old_q, faces_p, p.face_count());
    let raw = together.finish(p, q, &weave, &rims, op == Operation::Cut).ok_or(ShapeError::Nothing)?;
    let fresh = if look == Look::All { vec![true; raw.fresh.len()] } else { raw.fresh };
    let done = proven_clean(&raw.solid, &fresh)?;
    if done.skin && !p.has_skin() && !q.has_skin() {
        return Err(ShapeError::Tangled);
    }
    Ok(done)
}

fn proven_clean(raw: &Solid, fresh: &[bool]) -> Result<Settled, ShapeError> {
    let mut fair: Option<Settled> = None;
    for speck in [SPECK, SPECK / 10.0, FINEST] {
        let cleaned = if speck == SPECK {
            raw.cleaned_near(fresh, speck)
        } else {
            raw.cleaned_near(&vec![true; fresh.len()], speck)
        };
        let Some(clean) = cleaned else {
            if speck == SPECK {
                return Err(ShapeError::Nothing);
            }
            break;
        };
        let (crease, needle) = (0.5 * speck, 1.5 * speck);
        let strict = clean.solid.flaws_near(&clean.changed, LEVEL / 10.0, crease, needle);
        if !strict.tangled {
            let mut solid = clean.solid;
            solid.at_rest = speck == SPECK && clean.at_rest && !strict.doubtful;
            return Ok(Settled { solid, skin: strict.skin, changed: clean.changed });
        }
        if fair.is_some() {
            continue;
        }
        let mild = clean.solid.flaws_near(&clean.changed, DEEP, crease, needle);
        if !mild.tangled {
            fair = Some(Settled { solid: clean.solid, skin: mild.skin, changed: clean.changed });
        }
    }
    fair.ok_or(ShapeError::Tangled)
}

fn trace_seams(traces: &mut [Trace], faces_p: usize, points: &[V3], seams: &mut Vec<Seam>) {
    traces.sort_by(|a, b| a.first.cmp(&b.first).then(a.second.cmp(&b.second)).then(a.vertex.cmp(&b.vertex)));
    let mut stops: Vec<Stop> = vec![];
    let mut i = 0;
    while i < traces.len() {
        let mut end = i;
        let first = points[traces[i].vertex];
        let mut room = Bounds { low: first, high: first };
        while end < traces.len() && traces[end].first == traces[i].first && traces[end].second == traces[i].second {
            room = room.with(points[traces[end].vertex]);
            end += 1;
        }
        let d = room.size();
        stops.clear();
        for t in &traces[i..end] {
            let at = points[t.vertex];
            let place = if d.x >= d.y && d.x >= d.z {
                at.x
            } else if d.y >= d.z {
                at.y
            } else {
                at.z
            };
            stops.push(Stop { place, vertex: t.vertex, starts: t.starts });
        }
        pair_stops(&mut stops, traces[i].first, traces[i].second + faces_p, seams);
        i = end;
    }
}

/// The seam sides around each face. Side `2e` runs along seam `e` with its left face, `2e + 1` back
struct FaceSides {
    first: Vec<usize>,
    sides: Vec<usize>,
}

/// Drops the axis closest to the normal, and keeps the turning direction
pub fn drop_axis(p: V3, normal: V3) -> V2 {
    let x = normal.x.abs();
    let y = normal.y.abs();
    let z = normal.z.abs();
    if z >= x && z >= y {
        if normal.z >= 0.0 { v2(p.x, p.y) } else { v2(p.y, p.x) }
    } else if x >= y {
        if normal.x >= 0.0 { v2(p.y, p.z) } else { v2(p.z, p.y) }
    } else if normal.y >= 0.0 {
        v2(p.z, p.x)
    } else {
        v2(p.x, p.z)
    }
}

fn seam_start(seams: &[Seam], side: usize) -> usize {
    if side.is_multiple_of(2) { seams[side / 2].from } else { seams[side / 2].to }
}

impl FaceSides {
    fn new(seams: &[Seam], faces: usize) -> FaceSides {
        let mut first = vec![0; faces + 1];
        for s in seams {
            first[s.left + 1] += 1;
            first[s.right + 1] += 1;
        }
        for f in 0..faces {
            first[f + 1] += first[f];
        }
        let mut next = first.clone();
        let mut sides = vec![0; 2 * seams.len()];
        for (e, s) in seams.iter().enumerate() {
            sides[next[s.left]] = 2 * e;
            next[s.left] += 1;
            sides[next[s.right]] = 2 * e + 1;
            next[s.right] += 1;
        }
        FaceSides { first, sides }
    }

    fn fill(&self, face: usize, seams: &[Seam], points: &[V3], normal: V3, clipper: &mut Clipper, weave: &mut Weave) {
        let low = self.first[face];
        let n = self.first[face + 1] - low;
        if n == 0 {
            return;
        }
        clipper.clear();
        let mut starts: Vec<(usize, usize)> = vec![];
        if n > 16 {
            for i in 0..n {
                starts.push((seam_start(seams, self.sides[low + i]), i));
            }
            starts.sort_by_key(|a| a.0);
        }
        for i in 0..n {
            let side = self.sides[low + i];
            let from = seam_start(seams, side);
            let to = seam_start(seams, side ^ 1);
            let mut next = n;
            if n > 16 {
                let mut lo = 0;
                let mut hi = n;
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    if starts[mid].0 < to {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                if lo < n && starts[lo].0 == to {
                    next = starts[lo].1;
                }
            } else {
                for j in 0..n {
                    if seam_start(seams, self.sides[low + j]) == to {
                        next = j;
                    }
                }
            }
            assert!(next < n);
            clipper.add(drop_axis(points[from], normal), from, Side::Edge(side ^ 1), next);
        }
        let mut seen = vec![false; n];
        for i in 0..n {
            if seen[i] {
                continue;
            }
            clipper.close_loop(i);
            let mut j = i;
            loop {
                seen[j] = true;
                j = clipper.nodes[j].next;
                if j == i {
                    break;
                }
            }
        }
        clipper.clip(weave);
    }
}

/// Follows the joins through named edges and vanished slivers until each links two triangle sides
pub fn settle_joins(joins: &[(Side, Side)]) -> Vec<(usize, usize)> {
    let mut edges = 0;
    for j in joins {
        for s in [j.0, j.1] {
            if let Side::Edge(e) = s
                && e >= edges
            {
                edges = e + 1;
            }
        }
    }
    let mut across = vec![Side::Edge(0); edges + edges % 2];
    for j in joins {
        if let Side::Edge(e) = j.0 {
            across[e] = j.1;
        }
        if let Side::Edge(e) = j.1 {
            across[e] = j.0;
        }
    }
    let mut links = vec![];
    for j in joins {
        if let Side::Half(h) = j.0 {
            links.push((h, follow_slivers(&across, j.1)));
        }
        if let Side::Half(h) = j.1 {
            links.push((h, follow_slivers(&across, j.0)));
        }
    }
    links
}

fn follow_slivers(across: &[Side], start: Side) -> usize {
    let mut s = start;
    loop {
        match s {
            Side::Half(h) => return h,
            Side::Edge(e) => s = across[e ^ 1],
        }
    }
}
