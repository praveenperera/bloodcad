//! What a slicer needs to know about a surface, and the verdict on it

use std::fmt;

use rayon::prelude::*;

use crate::contact::{
    Budget, Contact, Contacts, Edge, Groups, Search, Spent, contact, crossing_in_line, skin,
    surfaces,
};
use crate::mesh::{Mesh, Triangle};
use crate::overlap::shared_place;
use crate::patch::{Patch, WIDE, widest_place};
use crate::point::{Bounds, Point};
use crate::text::spot_fixed;
use crate::tree::Tree;

/// The answer to one question about a surface. A question that was not looked at has an answer of its own, so nobody can
/// take it for one that passed
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer<F> {
    /// It was looked at everywhere, and nothing is wrong
    Passed,
    /// Something is wrong
    Found(F),
    /// It was not looked at, or only in part
    NotChecked(Unchecked),
}

impl<F> Answer<F> {
    fn of(found: Option<F>) -> Self {
        found.map_or(Self::Passed, Self::Found)
    }

    /// Whether it was looked at everywhere and nothing is wrong
    pub fn has_passed(&self) -> bool {
        matches!(self, Self::Passed)
    }

    /// What is wrong, if something was found
    pub fn found(&self) -> Option<&F> {
        if let Self::Found(f) = self {
            Some(f)
        } else {
            None
        }
    }
}

/// Why a question has no answer
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unchecked {
    /// An open surface goes around nothing, so nothing is inside of it or outside
    #[error("the surface is open")]
    Open,
    /// So many triangles lie on each other that to compare them would take too long
    #[error("too many of its triangles lie on each other to compare them all")]
    TooMuchContact,
    /// Every line from a surface that faces inward runs too close to an edge to count what it goes through
    #[error("no line tells whether a surface that faces inward has material around it")]
    Sides,
}

/// Pairs of triangles with something wrong between them, and a place where it is
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pairs {
    /// How many pairs, at least one
    pub count: u64,
    /// A place where it is
    pub at: Point,
}

/// What has its material outside
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsideOut {
    /// The surface as a whole, which its volume tells
    Whole,
    /// So many closed surfaces that face inward with no material around them. They look like hollows by their volume alone
    Pieces(u64),
}

/// What was found out about a surface. [`Report::verdict`] says what it means
#[derive(Clone, Debug)]
pub struct Report {
    /// How many triangles there are
    pub triangles: usize,
    /// The box around it
    pub bounds: Bounds,
    /// Edges without exactly one triangle in each direction
    pub edges: Answer<u64>,
    /// Triangles without area
    pub flat: Answer<u64>,
    /// Pairs that pass through each other, or share a line in which the surface crosses itself
    pub crossing: Answer<Pairs>,
    /// Pairs of one surface that lie on each other. A wall or gap thinner than the file can show looks the same
    pub folded: Answer<u64>,
    /// Pairs of two surfaces that have a wall without thickness between them, such as a cavity that reaches the outer face,
    /// and the middle of its widest place. Bodies that touch each other do not count
    pub skins: Answer<Pairs>,
    /// Whether it, or a piece of it, has its material outside
    pub inside_out: Answer<InsideOut>,
    /// A place that two of its bodies both have. They may overlap by less than a crossing of triangles shows, or one may lie
    /// within the other
    pub shared: Answer<Point>,
    /// Surfaces that share no corner with each other
    pub parts: usize,
    /// Closed surfaces that face outward, each of which is a solid of its own. Two that meet at a corner count as two
    pub pieces: usize,
    /// Surfaces that face inward, around a sealed hollow. Those that `inside_out` found are among them
    pub hollows: usize,
    /// Points - edges + triangles
    pub euler: i64,
    /// The sum over all triangles, in mm3, which is the volume of a closed surface and means nothing for an open one
    pub sum: f64,
}

/// What a report means
#[derive(Clone, Debug)]
pub enum Verdict {
    /// Closed, without crossings, folds, walls without thickness and flat triangles, and not inside out
    Clean(Sound),
    /// At least one thing is wrong
    Faulty(Vec<Fault>),
    /// Nothing wrong was found, but not all was looked at
    NotChecked(Unchecked),
}

/// The measures of a surface that passed every check. There is no other way to get one
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    volume: f64,
    bounds: Bounds,
    pieces: usize,
    hollows: usize,
}

impl Sound {
    /// The volume in mm3
    pub fn volume(&self) -> f64 {
        self.volume
    }

    /// The box around it
    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    /// Separate solids. Two that meet at a corner count as two
    pub fn pieces(&self) -> usize {
        self.pieces
    }

    /// Sealed hollows
    pub fn hollows(&self) -> usize {
        self.hollows
    }
}

/// One thing that is wrong with a surface
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    /// Edges that do not join two triangles
    Open(u64),
    /// Triangles without area
    Flat(u64),
    /// Pairs of triangles that cross
    Crossing(Pairs),
    /// Pairs that lie folded onto each other
    Folded(u64),
    /// Pairs with a wall without thickness between them
    Skin(Pairs),
    /// The material is outside
    InsideOut(InsideOut),
    /// Two bodies share material around this place, though none of their triangles is sure to cross
    Shared(Point),
    /// Not everything could be looked at
    Unchecked(Unchecked),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(n) => write!(
                f,
                "it is not closed, with {n} edges that do not join two triangles"
            ),
            Self::Flat(n) => write!(f, "{n} of its triangles are flat"),
            Self::Crossing(p) => write!(
                f,
                "{} pairs of its triangles cross, as at {}",
                p.count,
                spot_fixed(p.at, 3)
            ),
            Self::Folded(n) => write!(f, "{n} pairs of its triangles lie folded onto each other"),
            Self::Skin(p) => write!(
                f,
                "{} pairs of its triangles have a wall without thickness between them",
                p.count
            ),
            Self::InsideOut(InsideOut::Whole) => write!(f, "it is inside out"),
            Self::InsideOut(InsideOut::Pieces(n)) => {
                write!(f, "{n} of its pieces have their material outside")
            }
            Self::Shared(at) => write!(
                f,
                "two of its bodies share material, as at {}",
                spot_fixed(*at, 3)
            ),
            Self::Unchecked(why) => write!(f, "not all of it was checked, as {why}"),
        }
    }
}

impl Report {
    /// All that is wrong, in the order in which it is told. Empty for a surface that is clean or not fully checked
    pub fn faults(&self) -> Vec<Fault> {
        let found = [
            self.edges.found().map(|&n| Fault::Open(n)),
            self.flat.found().map(|&n| Fault::Flat(n)),
            self.crossing.found().map(|&p| Fault::Crossing(p)),
            self.folded.found().map(|&n| Fault::Folded(n)),
            self.skins.found().map(|&p| Fault::Skin(p)),
            self.inside_out.found().map(|&i| Fault::InsideOut(i)),
            self.shared
                .found()
                // bodies that cross are told already
                .filter(|_| self.crossing.found().is_none())
                .map(|&at| Fault::Shared(at)),
        ];
        found.into_iter().flatten().collect()
    }

    /// The first question without an answer
    pub fn unchecked(&self) -> Option<Unchecked> {
        fn why<F>(a: &Answer<F>) -> Option<Unchecked> {
            if let Answer::NotChecked(why) = a {
                Some(*why)
            } else {
                None
            }
        }
        why(&self.edges)
            .or(why(&self.flat))
            .or(why(&self.crossing))
            .or(why(&self.folded))
            .or(why(&self.skins))
            .or(why(&self.inside_out))
            .or(why(&self.shared))
    }

    /// What all answers together mean
    pub fn verdict(&self) -> Verdict {
        let faults = self.faults();
        if !faults.is_empty() {
            return Verdict::Faulty(faults);
        }
        match self.unchecked() {
            Some(why) => Verdict::NotChecked(why),
            None => Verdict::Clean(Sound {
                volume: self.sum,
                bounds: self.bounds,
                pieces: self.pieces,
                hollows: self.hollows,
            }),
        }
    }

    /// Whether everything was checked and nothing is wrong
    pub fn is_clean(&self) -> bool {
        matches!(self.verdict(), Verdict::Clean(_))
    }
}

/// How much work a report may take, in pairs of triangles that are compared
///
/// A part of a million triangles takes some ten million, and a file whose triangles all lie on each other far more
pub const USUAL_WORK: u64 = 4_000_000_000;

impl Mesh {
    /// Checks the surface with all processor cores
    pub fn report(&self) -> Report {
        self.report_within(USUAL_WORK)
    }

    /// The same with another limit for the pairs of triangles that are compared. Beyond it, the questions about them stay
    /// without an answer
    pub fn report_within(&self, work: u64) -> Report {
        self.report_with(&Tree::new(self), work)
    }

    pub(crate) fn report_with(&self, tree: &Tree, work: u64) -> Report {
        let edges = Edge::sorted(self);
        let surface = surfaces(self, &edges);
        let budget = Budget::new(work);
        let contacts = Search::new(tree, &surface).all(&budget);
        let sides = Sides::of(self, &edges);
        summary(self, &surface, contacts.ok(), sides, (tree, &budget))
    }

    /// The first pairs that cross or fold, or have a wall without thickness between them, with their corners, for finding out
    /// where a mesh goes wrong
    pub fn explain(&self, most: usize) -> String {
        let mut out = String::new();
        let (tree, surface) = (Tree::new(self), surfaces(self, &Edge::sorted(self)));
        let mut shown = 0;
        let budget = Budget::new(USUAL_WORK);
        for (i, a) in self.triangles().iter().enumerate() {
            let around = tree.with_room(a.bounds);
            for j in tree.meeting(a.bounds) {
                let j = j as usize;
                let b = &self.triangles()[j];
                if j <= i || !around.meets(b.bounds) {
                    continue;
                }
                let Some(kind) = trouble_between(&tree, a, b, surface[i] == surface[j], &budget)
                else {
                    continue;
                };
                out += &format!("{kind}\n");
                for t in [a, b] {
                    out += &format!("  {i}/{j}");
                    for p in t.at {
                        out += &format!("  ({})", spot_fixed(p, 6));
                    }
                    out.push('\n');
                }
                shown += 1;
                if shown == most {
                    return out;
                }
            }
        }
        out
    }
}

/// What is wrong between two triangles, in words
fn trouble_between(
    tree: &Tree,
    a: &Triangle,
    b: &Triangle,
    is_same: bool,
    budget: &Budget,
) -> Option<String> {
    let deep = a.grain(b);
    let moved = 2.0 * a.bounds.join(b.bounds).rounding();
    if a.crossing_with(b, deep, moved).is_some() {
        return Some("crossing".to_owned());
    }
    if crossing_in_line(tree, a, b, deep).is_some() {
        return Some("crossing in a line along their edges".to_owned());
    }
    if !is_same {
        let wall = skin(tree, a, b, budget).unwrap_or_default();
        return wall.first().map(|w| {
            format!(
                "a wall without thickness at {}",
                spot_fixed(w.size.middle, 3)
            )
        });
    }
    match contact(a, b, deep) {
        Contact::Fold => Some("folded".to_owned()),
        // sides in one plane that share no place are nothing to look at
        Contact::Turned(s) if s.size.area > 0.0 => Some("folded behind a needle".to_owned()),
        Contact::Flat(s) if s.size.area > 0.0 => Some("lying on each other".to_owned()),
        Contact::Apart | Contact::Turned(_) | Contact::Flat(_) | Contact::Close(_) => None,
    }
}

/// What the edges alone tell
struct Sides {
    bad: u64,
    edges: i64,
}

impl Sides {
    fn of(mesh: &Mesh, edges: &[Edge]) -> Self {
        let mut out = Self { bad: 0, edges: 0 };
        for same in edges.chunk_by(|a, b| a.ends == b.ends) {
            let ends = same[0].ends;
            let (low, high) = ((ends >> 32) as u32, ends as u32);
            if low == high {
                // a triangle with two corners at one place has a side from there to there
                out.bad += u64::from(same.len() != 1);
                continue;
            }
            // a triangle has at most two of the sides, one each way, when its corners are two places only
            let mut there = 0;
            for (k, e) in same.iter().enumerate() {
                if k > 0 && same[k - 1].triangle == e.triangle {
                    continue;
                }
                let ids = mesh.triangles()[e.triangle as usize].ids;
                there += (0..3)
                    .filter(|&k| ids[k] == low && ids[(k + 1) % 3] == high)
                    .count();
            }
            let back = same.len() - there;
            if there != 1 || back != 1 {
                out.bad += u64::from(there > 0) + u64::from(back > 0);
            }
            out.edges += 1;
        }
        out
    }
}

/// Everything about a surface, given the group of each triangle and what it has contact with. `contacts` is nothing when
/// they were not all looked at
fn summary(
    mesh: &Mesh,
    surface: &[u32],
    contacts: Option<Vec<(u32, Contacts)>>,
    sides: Sides,
    (tree, budget): (&Tree, &Budget),
) -> Report {
    let triangles = mesh.triangles();
    let first = &triangles[0];
    let mut flat = 0;
    let mut six = 0.0;
    // six times the volume of each surface, measured from a point on it, which keeps a small one far away accurate
    let mut volumes = vec![0.0; triangles.len()];
    let mut joined = Groups::new(mesh.corners());
    for (i, t) in triangles.iter().enumerate() {
        let n = t.cross();
        flat += u64::from(n.len() == 0.0);
        six += (t.at[0] - first.bounds.low).dot(n);
        let own = surface[i] as usize;
        volumes[own] += (t.at[0] - triangles[own].at[0]).dot(n);
        for k in 0..3 {
            joined.join(t.ids[k], t.ids[(k + 1) % 3]);
        }
    }
    let own = |i: &usize| surface[*i] as usize == *i;
    let pieces = (0..triangles.len())
        .filter(own)
        .filter(|&i| volumes[i] > 0.0)
        .count();
    // what lies flat goes around nothing, so it is neither
    let hollows = (0..triangles.len())
        .filter(own)
        .filter(|&i| volumes[i] < 0.0)
        .count();
    let parts = joined
        .finish()
        .iter()
        .enumerate()
        .filter(|&(i, &root)| root as usize == i)
        .count();
    let is_open = sides.bad > 0;
    let (crossing, folded, skins) = match contacts {
        Some(all) => between(surface, all, is_open),
        None => {
            let why = Unchecked::TooMuchContact;
            (
                Answer::NotChecked(why),
                Answer::NotChecked(why),
                Answer::NotChecked(why),
            )
        }
    };
    let some = |n: u64| Answer::of((n > 0).then_some(n));
    let sum = six / 6.0;
    Report {
        triangles: triangles.len(),
        bounds: tree.bounds(),
        edges: some(sides.bad),
        flat: some(flat),
        crossing,
        folded,
        skins,
        // the volume of an open surface says nothing
        inside_out: if is_open {
            Answer::NotChecked(Unchecked::Open)
        } else {
            inside_out(tree, surface, &volumes, sum, budget)
        },
        shared: if is_open {
            Answer::NotChecked(Unchecked::Open)
        } else {
            match shared_place(tree, surface, &volumes, budget) {
                Ok(found) => Answer::of(found),
                Err(Spent) => Answer::NotChecked(Unchecked::TooMuchContact),
            }
        },
        parts,
        pieces,
        hollows,
        euler: mesh.corners() as i64 - sides.edges + triangles.len() as i64,
        sum,
    }
}

/// How many triangles of a surface are tried for a line that tells on which side of it the material is
const TRIES: usize = 8;

/// How far from the surface that is asked, in mm. Nothing is that thin in a file
const BESIDE: f64 = 1e-7;

/// Whether a closed surface has its material outside, or pieces of it have
fn inside_out(
    tree: &Tree,
    surface: &[u32],
    volumes: &[f64],
    sum: f64,
    budget: &Budget,
) -> Answer<InsideOut> {
    if sum <= 0.0 {
        return Answer::Found(InsideOut::Whole);
    }
    // the largest triangle has the least rounding, so it comes first
    let size = |i: u32| tree.triangles[i as usize].cross().len();
    let mut inward: Vec<(u32, f64, u32)> = (0..)
        .zip(surface)
        .filter(|&(i, &own)| volumes[own as usize] < 0.0 && size(i) > 0.0)
        .map(|(i, &own)| (own, size(i), i))
        .collect();
    inward.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)).then(a.2.cmp(&b.2)));
    let of_each: Vec<&[(u32, f64, u32)]> = inward.chunk_by(|a, b| a.0 == b.0).collect();
    let has_material_around = |own: &&[(u32, f64, u32)]| {
        for &(_, size, i) in own.iter().take(TRIES) {
            let t = &tree.triangles[i as usize];
            let middle = (t.at[0] + t.at[1] + t.at[2]) * (1.0 / 3.0);
            let mut looks = 0;
            let turns = tree.turns_counted(middle.along(t.cross(), -BESIDE / size), &mut looks);
            budget
                .take(looks)
                .map_err(|Spent| Unchecked::TooMuchContact)?;
            if let Some(turns) = turns {
                return Ok(turns > 0);
            }
        }
        Err(Unchecked::Sides)
    };
    let all: Result<Vec<bool>, Unchecked> = of_each.par_iter().map(has_material_around).collect();
    match all {
        Ok(all) => {
            let upset = all.iter().filter(|&&is_around| !is_around).count() as u64;
            Answer::of((upset > 0).then_some(InsideOut::Pieces(upset)))
        }
        Err(why) => Answer::NotChecked(why),
    }
}

/// What the contacts of all triangles mean. What one surface does says nothing about another one
fn between(
    surface: &[u32],
    contacts: Vec<(u32, Contacts)>,
    is_open: bool,
) -> (Answer<Pairs>, Answer<u64>, Answer<Pairs>) {
    let mut of_surface: std::collections::BTreeMap<u32, Contacts> =
        std::collections::BTreeMap::new();
    for (i, c) in contacts {
        of_surface.entry(surface[i as usize]).or_default().add(c);
    }
    let looked: Vec<(u64, Patch)> = of_surface
        .par_iter()
        .map(|(_, c)| (c.folded(), widest_place(&c.skin)))
        .collect();
    let (mut crossing, mut folded, mut skins) = (None::<Pairs>, 0, None::<Pairs>);
    let mut widest = 0.0;
    for (c, (folds, skin)) in of_surface.values().zip(looked) {
        // an open surface goes around nothing, so what lies on both sides of a line says nothing there
        let crossed = c.crossing + if is_open { 0 } else { c.in_line };
        if let Some(at) = c.crossing_at.filter(|_| crossed > 0) {
            crossing.get_or_insert(Pairs { count: 0, at }).count += crossed;
        }
        folded += folds;
        if skin.width() > WIDE {
            let all = skins.get_or_insert(Pairs {
                count: 0,
                at: skin.middle,
            });
            all.count += c.skins;
            if skin.width() > widest {
                widest = skin.width();
                all.at = skin.middle;
            }
        }
    }
    let crossing = match crossing {
        // crossings that run along edges cannot be told without an inside
        None if is_open => Answer::NotChecked(Unchecked::Open),
        found => Answer::of(found),
    };
    (
        crossing,
        Answer::of((folded > 0).then_some(folded)),
        Answer::of(skins),
    )
}

#[cfg(kani)]
mod proofs;
