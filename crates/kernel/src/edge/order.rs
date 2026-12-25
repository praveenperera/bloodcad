//! The order of the work: which edges go first, and how the others are found again afterwards

use std::collections::VecDeque;

use crate::edge::corner::MixedId;
use crate::edge::error::Flaw;
use crate::edge::walk::{FLAT_EDGE, SAME_FACE};
use crate::edge::work::{EdgeForm, EdgeWork, Turn};
use crate::gap::segment_gap2;
use crate::ids::{PointId, Side, Table};
use crate::solid::Solid;
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::V3;

/// Sides shorter than this, in mm, say nothing about the direction of an edge
const HEADING: f64 = 0.1;

/// A point is on a marked edge up to this squared distance, in mm²
const ON_MARK: f64 = 1e-8;

/// A straight part of a chosen edge as a place in space, to find it again on a changed solid
#[derive(Clone, Copy, Debug)]
struct EdgeMark {
    line: [V3; 2],
    turn: Turn,
    /// The radius of its round, where each edge has its own
    radius: Option<f64>,
}

impl EdgeMark {
    fn of(s: &Solid, h: Side, radius: Option<f64>) -> Self {
        Self {
            line: [s.corner(h), s.corner(h.after())],
            turn: Turn::of(s.edge_bulge(h)),
            radius,
        }
    }

    fn holds(&self, p: V3) -> bool {
        segment_gap2([p, p], self.line) <= ON_MARK
    }

    /// Whether a side of a changed solid lies on it
    fn has(&self, s: &Solid, h: Side) -> bool {
        self.holds(s.corner(h)) && self.holds(s.corner(h.after()))
    }
}

/// A corner where an early edge ends between two later ones, with the marks of each of the two in
/// the order in which it leaves the corner
struct SplitCorner {
    edges: [Vec<EdgeMark>; 2],
}

/// How many chosen edges at a corner turn the way that one of them does, and how many the other way
struct Kinds {
    same: usize,
    other: usize,
}

/// Sides that are marked together with the ones on the other side of their edges
pub(crate) fn both_sides<'a>(
    s: &Solid,
    sides: impl IntoIterator<Item = &'a Side>,
) -> Table<Side, bool> {
    let mut out = Table::filled(s.corners().len(), false);
    mark_both(s, sides, &mut out);
    out
}

fn mark_both<'a>(
    s: &Solid,
    sides: impl IntoIterator<Item = &'a Side>,
    out: &mut Table<Side, bool>,
) {
    for &h in sides {
        out[h] = true;
        out[s.pair()[h]] = true;
    }
}

impl Solid {
    /// Adds the sides that carry the given ones on without a corner, in both directions
    pub(crate) fn whole_edges(&self, sides: &[Side]) -> Vec<Side> {
        let mut seen = both_sides(self, sides);
        let mut out = sides.to_vec();
        // each with whether it runs along the given side or back
        let mut work: Vec<(Side, bool)> = sides
            .iter()
            .flat_map(|&h| [(h, true), (self.pair()[h], false)])
            .collect();
        while let Some((h, is_ahead)) = work.pop() {
            let Some(k) = self.carried_on(h).filter(|&k| !seen[k]) else {
                continue;
            };
            mark_both(self, [&k], &mut seen);
            // keep the same face on the left
            out.push(if is_ahead { k } else { self.pair()[k] });
            work.push((k, is_ahead));
        }
        out
    }

    /// The only side that carries `h` on without a corner
    ///
    /// An edge ends where one of its two faces ends, however little the next one leans
    fn carried_on(&self, h: Side) -> Option<Side> {
        // `h` ends in the corner where its other side starts
        let back = self.pair()[h];
        let goes_on = |k: Side| {
            !self.runs_on(k)
                && self.edge_bulge(k) * self.edge_bulge(h) > 0.0
                && (self.is_one_curve(h, k)
                    || (self.along(k).dot(self.along(h)) >= SAME_FACE
                        || self.heading(k).dot(self.heading(back)) <= -SAME_FACE)
                        && self.faces_go_on(h, k))
        };
        let mut next = self.fan(back).skip(1).filter(|&k| goes_on(k));
        next.next().filter(|_| next.next().is_none())
    }

    /// The direction from the start of an edge to a point some way along it
    ///
    /// Where two curved faces meet, the facets of both leave tiny sides that point here and there
    pub(crate) fn heading(&self, h: Side) -> V3 {
        let start = self.corner(h);
        let mut k = h;
        loop {
            let way = self.corner(k.after()) - start;
            if way.len() >= HEADING {
                return way.unit();
            }
            // at a real corner the way ends
            let back = self.pair()[k];
            let mut next = self.fan(back).skip(1).filter(|&o| !self.runs_on(o));
            match (next.next(), next.next()) {
                (Some(o), None) if o != h && self.edge_bulge(o) * self.edge_bulge(h) > 0.0 => {
                    k = o;
                }
                _ => return way.unit(),
            }
        }
    }

    fn kinds_at(&self, h: Side, chosen: &Table<Side, bool>) -> Kinds {
        let turn = self.edge_bulge(h);
        let mut out = Kinds { same: 0, other: 0 };
        for k in self.fan(h).filter(|&k| chosen[k]) {
            if self.edge_bulge(k) * turn > 0.0 {
                out.same += 1;
            } else {
                out.other += 1;
            }
        }
        out
    }

    /// Marks of the whole edge that leaves a corner with side `h`, from there on
    fn edge_marks(&self, h: Side) -> Vec<EdgeMark> {
        let mut on = both_sides(self, &self.whole_edges(&[h]));
        let turn = Turn::of(self.edge_bulge(h));
        let mut out = Vec::new();
        let mut next = Some(h);
        while let Some(k) = next {
            let line = [self.corner(k), self.corner(k.after())];
            out.push(EdgeMark {
                line,
                turn,
                radius: None,
            });
            let back = self.pair()[k];
            on[k] = false;
            on[back] = false;
            next = self.fan(back).filter(|&o| on[o]).last();
        }
        out
    }

    /// Finds marked edges again after an earlier step shortened or moved their ends
    ///
    /// Two that met at a `split` corner are now joined by the edges that the earlier step left there
    fn refound(&self, marks: &[EdgeMark], split: &[SplitCorner]) -> Result<Vec<Side>, Flaw> {
        let found: Vec<Side> = self
            .corners()
            .ids()
            .filter(|&h| self.leads(h))
            .filter_map(|h| {
                let bulge = self.edge_bulge(h);
                if bulge.abs() < FLAT_EDGE {
                    return None;
                }
                let turn = Turn::of(bulge);
                let mark = marks.iter().find(|m| m.turn == turn && m.has(self, h))?;
                let [from, to] = mark.line;
                let way = self.corner(h.after()) - self.corner(h);
                Some(if way.dot(to - from) > 0.0 {
                    h
                } else {
                    self.pair()[h]
                })
            })
            .collect();
        if found.is_empty() {
            return Err(Flaw::TooLarge);
        }
        let mut whole = self.whole_edges(&found);
        for corner in split {
            let gap = self.gap_near(&whole, corner);
            whole.extend(gap);
        }
        Ok(whole)
    }

    /// The edges that join the loose ends of the two edges that met at a corner
    fn gap_near(&self, chosen: &[Side], corner: &SplitCorner) -> Vec<Side> {
        let on = both_sides(self, chosen);
        let turn = Turn::of(self.edge_bulge(chosen[0]));
        if corner.edges[0][0].turn != turn {
            return Vec::new();
        }
        // the chosen side that now comes first on each of the two edges, arriving at the corner
        let first = |marks: &[EdgeMark]| {
            let mut best: Option<(Side, f64)> = None;
            for h in chosen.iter().flat_map(|&h| [h, self.pair()[h]]) {
                let (Some(end), Some(start)) = (
                    place_on(marks, self.corner(h.after())),
                    place_on(marks, self.corner(h)),
                ) else {
                    continue;
                };
                if end < start && best.is_none_or(|(_, nearest)| nearest > end) {
                    best = Some((h, end));
                }
            }
            let (h, _) = best?;
            // where another chosen side goes on, the earlier step has joined the two already
            let others = self.fan(self.pair()[h]).filter(|&k| on[k]).count();
            (others == 1).then_some(h)
        };
        let [one, other] = &corner.edges;
        match (first(one), first(other)) {
            (Some(from), Some(to)) => self.way_between(from, to, &on),
            _ => Vec::new(),
        }
    }

    /// The way with the fewest sides from the end of `from` to the end of `to`, over edges that
    /// bulge the same way, the last one first. Empty if there is none close by
    fn way_between(&self, from: Side, to: Side, on: &Table<Side, bool>) -> Vec<Side> {
        /// A side on the way, and the place of the one before it. The first one has none
        struct Reached {
            side: Side,
            before: Option<usize>,
        }
        let start = self.corner(from.after());
        let goal = self.corners()[to.after()];
        let reach = 2.0 * (self.points()[goal] - start).len() + SPECK;
        let mut seen: Table<PointId, bool> = Table::filled(self.points().len(), false);
        let mut all = vec![Reached {
            side: from,
            before: None,
        }];
        let mut next = VecDeque::from([0]);
        while let Some(i) = next.pop_front() {
            for k in self.fan(self.pair()[all[i].side]) {
                let tip = self.corners()[k.after()];
                let is_open = !seen[tip]
                    && !on[k]
                    && !self.runs_on(k)
                    && self.edge_bulge(k) * self.edge_bulge(from) > 0.0
                    && (self.points()[tip] - start).len() <= reach;
                if !is_open {
                    continue;
                }
                seen[tip] = true;
                next.push_back(all.len());
                all.push(Reached {
                    side: k,
                    before: Some(i),
                });
                if tip == goal {
                    let last = all.last();
                    return std::iter::successors(last, |r| r.before.map(|i| &all[i]))
                        .filter(|r| r.before.is_some())
                        .map(|r| r.side)
                        .collect();
                }
            }
        }
        Vec::new()
    }
}

/// How far along a marked edge a point is, counted in marks
fn place_on(marks: &[EdgeMark], p: V3) -> Option<f64> {
    let i = marks.iter().position(|m| m.holds(p))?;
    let [from, to] = marks[i].line;
    Some(i as f64 + (p - from).len() / (to - from).len())
}

impl EdgeForm {
    /// One side at each corner with outer and inner edges that needs a patch
    ///
    /// Where only one edge turns its way, its round can go first, and the others roll over that.
    /// This does not work if those two differ in size, or if a patch at the other end of the single
    /// edge needs all fillings first
    pub(super) fn mixed_corners(&self, s: &Solid, chosen: &Table<Side, bool>) -> Vec<Side> {
        let mut out = Vec::new();
        // the side that is alone at each of the other corners
        let mut alone = Vec::new();
        let mut is_patched: Table<PointId, bool> = Table::filled(s.points().len(), false);
        for (h, &at) in s.corners().numbered() {
            if !chosen[h] || is_patched[at] {
                continue;
            }
            let Kinds { same, other } = s.kinds_at(h, chosen);
            if other == 0 || same + other == 2 {
                continue;
            }
            if same + other > 3 || self.differs_at(s, h, chosen) {
                is_patched[at] = true;
                out.push(h);
            } else if same == 1 {
                alone.push(h);
            }
        }
        loop {
            let before = out.len();
            for &h in &alone {
                let at = s.corners()[h];
                if is_patched[at] {
                    continue;
                }
                let has_patch =
                    |k: &Side| is_patched[s.corners()[*k]] || is_patched[s.corners()[k.after()]];
                if s.whole_edges(&[h]).iter().any(has_patch) {
                    is_patched[at] = true;
                    out.push(h);
                }
            }
            if out.len() == before {
                return out;
            }
        }
    }

    /// Whether two chosen edges that turn the same way arrive at the start of side `h` with
    /// different radii
    fn differs_at(&self, s: &Solid, h: Side, chosen: &Table<Side, bool>) -> bool {
        let Self::Each(radii) = self else {
            return false;
        };
        [Turn::Outer, Turn::Inner].into_iter().any(|turn| {
            let mut own = s
                .fan(h)
                .filter(|&k| chosen[k] && Turn::of(s.edge_bulge(k)) == turn)
                .filter_map(|k| radii[k]);
            own.next().is_some_and(|r| own.any(|other| other != r))
        })
    }

    /// The same on a changed solid, where these sides lie on the marks of a step
    fn on_marks(&self, s: &Solid, sides: &[Side], marks: &[EdgeMark]) -> Self {
        if let Self::All(shape) = self {
            return Self::All(shape.clone());
        }
        let mut radii = Table::filled(s.corners().len(), None);
        for &h in sides {
            if let Some(m) = marks.iter().find(|m| m.has(s, h)) {
                radii[h] = m.radius;
                radii[s.pair()[h]] = m.radius;
            }
        }
        Self::Each(radii)
    }
}

/// The parts of the work, one after the other
///
/// Where outer and inner edges meet, the one that is alone goes first. Its round then joins the
/// others. Of either kind, all fillings have to be there before the outer edges are cut
#[derive(Default)]
struct Steps {
    early: ByTurn,
    late: ByTurn,
}

#[derive(Default)]
struct ByTurn {
    inner: Vec<Side>,
    outer: Vec<Side>,
}

/// Works on all sides in an order that leaves simple corners for the later ones
pub(super) fn worked_edges(
    s: &Solid,
    sides: &[Side],
    form: &EdgeForm,
    tolerance: Tolerance,
) -> Result<Solid, Flaw> {
    let all = s.whole_edges(sides);
    if all.iter().any(|&h| s.edge_bulge(h).abs() < FLAT_EDGE) {
        return Err(Flaw::BadEdge);
    }
    let chosen = both_sides(s, &all);
    // one side at each corner that a patch closes, because no edge is alone there or the others
    // differ in size
    let mixed = form.mixed_corners(s, &chosen);
    let early = early_edges(s, &chosen, &mixed)?;
    let split = split_corners(s, &chosen, &early);
    let no_corners = Table::default();
    let whole = EdgeWork {
        solid: s,
        chosen: &chosen,
        leads: &chosen,
        form,
        tolerance,
        mixed: &no_corners,
        least: 1,
    };
    let mut corners: Table<MixedId, _> = Table::default();
    for &h in &mixed {
        check_mixed(whole, h, &early)?;
    }
    for &h in &mixed {
        corners.push(whole.corner_at(h, None)?);
    }
    // a patch of fewer facets would leave its place too far
    let least = if mixed.is_empty() {
        1
    } else {
        whole.most_facets().max(4)
    };
    let mut steps = Steps::default();
    for &h in &all {
        let part = if early[h] {
            &mut steps.early
        } else {
            &mut steps.late
        };
        match Turn::of(s.edge_bulge(h)) {
            Turn::Inner => part.inner.push(h),
            Turn::Outer => part.outer.push(h),
        }
    }
    let Steps { early, late } = steps;
    let mut made: Option<Solid> = None;
    for step in [early.inner, early.outer, late.inner, late.outer] {
        if step.is_empty() {
            continue;
        }
        let radius = |h: Side| match form {
            EdgeForm::Each(radii) => radii[h],
            EdgeForm::All(_) => None,
        };
        let marks: Vec<EdgeMark> = step
            .iter()
            .map(|&h| EdgeMark::of(s, h, radius(h)))
            .collect();
        let solid = made.as_ref().unwrap_or(s);
        let found = match &made {
            Some(changed) => changed.refound(&marks, &split)?,
            None => step,
        };
        let mut leads = Table::filled(solid.corners().len(), false);
        for &h in &found {
            leads[h] = true;
        }
        let work = EdgeWork {
            solid,
            chosen: &both_sides(solid, &found),
            leads: &leads,
            form: &form.on_marks(solid, &found, &marks),
            tolerance,
            mixed: &corners,
            least,
        };
        made = Some(work.apply()?);
    }
    Ok(made.unwrap_or_else(|| s.clone()))
}

/// Both sides of the edges that go before the others
fn early_edges(
    s: &Solid,
    chosen: &Table<Side, bool>,
    mixed: &[Side],
) -> Result<Table<Side, bool>, Flaw> {
    let mut is_patched: Table<PointId, bool> = Table::filled(s.points().len(), false);
    for &h in mixed {
        is_patched[s.corners()[h]] = true;
    }
    let mut alone = Vec::new();
    for (h, &at) in s.corners().numbered() {
        if !chosen[h] || is_patched[at] {
            continue;
        }
        let Kinds { same, other } = s.kinds_at(h, chosen);
        if other == 0 {
            continue;
        }
        if same == other {
            return Err(Flaw::BadEdge);
        }
        if same == 1 {
            alone.push(h);
        }
    }
    Ok(both_sides(s, &s.whole_edges(&alone)))
}

/// Corners where an early edge ends between two later ones, which are apart once it is gone
fn split_corners(
    s: &Solid,
    chosen: &Table<Side, bool>,
    early: &Table<Side, bool>,
) -> Vec<SplitCorner> {
    early
        .numbered()
        .filter(|&(_, &is_early)| is_early)
        .filter_map(|(h, _)| {
            let later: Vec<Side> = s.fan(h).filter(|&k| chosen[k] && !early[k]).collect();
            match later[..] {
                [a, b] => Some(SplitCorner {
                    edges: [s.edge_marks(a), s.edge_marks(b)],
                }),
                _ => None,
            }
        })
        .collect()
}

/// Checks that the edges at a corner with a patch come in an order that leaves all fillings there
/// before the outer edges are cut
fn check_mixed(w: EdgeWork<'_>, h: Side, early: &Table<Side, bool>) -> Result<(), Flaw> {
    if let EdgeForm::All(shape) = w.form
        && !shape.is_round()
    {
        return Err(Flaw::BadEdge);
    }
    let (inner, outer): (Vec<Side>, Vec<Side>) = w
        .solid
        .fan(h)
        .filter(|&k| w.chosen[k])
        .partition(|&k| w.solid.edge_bulge(k) < 0.0);
    let (&[filling, ..], &[cutting, ..]) = (&inner[..], &outer[..]) else {
        return Err(Flaw::BadEdge);
    };
    let is_split = inner.iter().any(|&k| early[k] != early[filling])
        || outer.iter().any(|&k| early[k] != early[cutting]);
    if is_split || early[cutting] && !early[filling] {
        return Err(Flaw::BadEdge);
    }
    Ok(())
}
