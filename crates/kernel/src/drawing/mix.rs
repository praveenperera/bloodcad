//! Booleans of outlines
//!
//! All curves are cut where they meet. A ray then tells for every piece how often both operands
//! wind around the places on its right and left. The pieces between inside and outside stay and
//! are joined to loops, so lines stay lines and arcs stay arcs

mod chain;
mod cut;
mod link;

use std::collections::HashMap;
use std::ops::{Add, AddAssign, Neg};

use crate::budget::{CURVES, step};
use crate::curve::{Curve, MEET};
use crate::error::{
    Excess, ShapeError,
    ShapeErrorKind::{TooManyPoints, Unclear},
};
use crate::ids::{Id, id};
use crate::path::Loop;
use crate::side::ends_beside;
use crate::tolerance::MOST_DRAWN;
use crate::tree::{BoxTree, TreeKind};
use crate::trig::{cos, sin};
use crate::vector::V2;

use chain::chain_links;
use cut::cut_strands;
use link::link_strands;

/// Which points of two operands stay
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mix {
    Join,
    Cut,
    Common,
}

impl Mix {
    fn keeps(self, around: Winding) -> bool {
        let (first, second) = (around.first != 0, around.second != 0);
        match self {
            Self::Join => first || second,
            Self::Cut => first && !second,
            Self::Common => first && second,
        }
    }
}

/// What becomes of a result that touches itself in a point
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Contact {
    /// It is no drawing, as no printer can make two parts that hang together in a point
    Refuse,
    /// The loops stay with the material on their own side of the point. A loop that comes to such a
    /// point twice ends `CONTACT_GAP` before it
    Part,
}

/// How often both operands wind around a place, or how much that changes across a curve
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Winding {
    pub(crate) first: i32,
    pub(crate) second: i32,
}

impl Winding {
    /// The outline of the first operand, with the material on its left
    pub(crate) const FIRST: Self = Self {
        first: 1,
        second: 0,
    };
    /// The outline of the second operand, with the material on its left
    pub(crate) const SECOND: Self = Self {
        first: 0,
        second: 1,
    };
}

impl Add for Winding {
    type Output = Self;
    fn add(self, w: Self) -> Self {
        Self {
            first: self.first + w.first,
            second: self.second + w.second,
        }
    }
}

impl AddAssign for Winding {
    fn add_assign(&mut self, w: Self) {
        *self = *self + w;
    }
}

impl Neg for Winding {
    type Output = Self;
    fn neg(self) -> Self {
        Self {
            first: -self.first,
            second: -self.second,
        }
    }
}

id! {
    /// One of several drawings that are the second operand together
    Member
}

/// A curve with the change of both winding numbers from its right to its left
#[derive(Clone, Copy, Debug)]
pub(crate) struct Strand {
    pub(crate) curve: Curve,
    pub(crate) step: Winding,
    /// The part of the second operand that it belongs to, or nothing when several share it
    pub(crate) member: Option<Member>,
}

impl Strand {
    /// A curve of operands that are one shape each
    pub(crate) fn new(curve: Curve, step: Winding) -> Self {
        let member = Some(Member::new(0));
        Self {
            curve,
            step,
            member,
        }
    }
}

id! {
    /// A point where strands end
    Joint
}

/// A strand between two joints
#[derive(Clone, Copy, Debug)]
struct Link {
    curve: Curve,
    from: Joint,
    to: Joint,
    step: Winding,
    member: Option<Member>,
}

impl Link {
    fn reversed(self) -> Self {
        Self {
            curve: self.curve.reversed(),
            from: self.to,
            to: self.from,
            ..self
        }
    }
}

impl Loop {
    /// The curves of the loop with the same change of the winding numbers
    pub(crate) fn strands(&self, step: Winding) -> impl Iterator<Item = Strand> {
        self.curves()
            .iter()
            .map(move |&curve| Strand::new(curve, step))
    }
}

/// Outlines around everything that `mix` keeps. The inside of each loop is on its left
pub(crate) fn mix_strands(
    strands: &[Strand],
    mix: Mix,
    contact: Contact,
) -> Result<Vec<Loop>, ShapeError> {
    chain_links(&mixed_links(strands, mix)?, contact)
}

/// Outlines around everything that a mix keeps, unless they touch
pub(super) enum Outlined {
    Loops(Vec<Loop>),
    /// Points where they touch each other, as more than one outline goes on from there
    Touching(Vec<V2>),
}

/// The same as [`mix_strands`], with all points where the result touches itself
pub(super) fn outlined(strands: &[Strand], mix: Mix) -> Result<Outlined, ShapeError> {
    let links = mixed_links(strands, mix)?;
    let mut leaving: HashMap<Joint, usize> = HashMap::new();
    let mut touching = Vec::new();
    for l in &links {
        let ways = leaving.entry(l.from).or_default();
        *ways += 1;
        if *ways == 2 {
            touching.push(l.curve.from_point());
        }
    }
    if touching.is_empty() {
        chain_links(&links, Contact::Refuse).map(Outlined::Loops)
    } else {
        Ok(Outlined::Touching(touching))
    }
}

/// Fails for more curves than a drawing may have. Whoever is about to make many asks before that
pub(super) fn check_drawn(count: usize) -> Result<(), ShapeError> {
    check_count(count, MOST_DRAWN)
}

fn check_count(count: usize, most: usize) -> Result<(), ShapeError> {
    if count > most {
        Err(TooManyPoints(Excess { count, most }).into())
    } else {
        Ok(())
    }
}

/// How often `mixed_links` cuts again
const MOST_RECUTS: usize = 2;

/// The pieces between inside and outside, with the inside on their left
fn mixed_links(strands: &[Strand], mix: Mix) -> Result<Vec<Link>, ShapeError> {
    check_drawn(strands.len())?;
    let mut links = link_strands(&cut_strands(strands)?)?;
    // joined ends move a curve by next to nothing. It can then run along another one that it was
    // not cut at, and no side of the two is clear. Cutting what came out once more parts them
    for _ in 0..MOST_RECUTS {
        match sided_links(&links, mix) {
            Err(e) if e.kind == Unclear => {}
            decided => return decided,
        }
        // the stored end of an arc can lie `MEET` off its circle, which turns a short piece of it
        // all the way
        let again: Vec<Strand> = links
            .iter()
            .map(|l| Strand {
                curve: or_line(l.curve, 8.0 * MEET),
                step: l.step,
                member: l.member,
            })
            .collect();
        links = link_strands(&cut_strands(&again)?)?;
    }
    sided_links(&links, mix)
}

/// The straight way between the ends of a curve no longer than `short`, or else the curve
fn or_line(c: Curve, short: f64) -> Curve {
    if c.length() > short {
        c
    } else {
        Curve::Line {
            from: c.from_point(),
            to: c.to_point(),
        }
    }
}

/// The links that have the inside on one side only, turned so that it is on their left
fn sided_links(links: &[Link], mix: Mix) -> Result<Vec<Link>, ShapeError> {
    let rays = Rays::new(links);
    let mut kept = Vec::new();
    for (i, &l) in links.iter().enumerate() {
        let around = rays.winding_right_of(i)?;
        match (mix.keeps(around), mix.keeps(around + l.step)) {
            (false, true) => kept.push(l),
            (true, false) => kept.push(l.reversed()),
            _ => {}
        }
    }
    Ok(kept)
}

/// Links in a tree, for rays that count what they cross
struct Rays<'a> {
    links: &'a [Link],
    tree: BoxTree,
}

impl<'a> Rays<'a> {
    fn new(links: &'a [Link]) -> Self {
        let tree = BoxTree::new(links.iter().map(|l| l.curve.bounds().flat()).collect());
        Self { links, tree }
    }

    /// How often both operands wind around the points just right of the middle of a link
    ///
    /// Counts what a ray from there crosses. A ray that passes close to an end of a curve or nearly
    /// along one could miscount, so several rays compete and the clearest wins
    fn winding_right_of(&self, i: usize) -> Result<Winding, ShapeError> {
        let curve = self.links[i].curve;
        let mut best = 0.0;
        let mut answer = Winding::default();
        let mut stack = Vec::new();
        let mut ahead = Vec::new();
        for t in [0.5f64, 0.37, 0.71, 0.13, 0.9] {
            let o = curve.at(t);
            let side = curve.heading(t).left() * -1.0;
            for lean in [0.0f64, 0.6, -0.6] {
                let d = side * cos(lean) + side.left() * sin(lean);
                ahead.clear();
                self.collect_ahead(o, d, &mut stack, &mut ahead);
                step(CURVES + ahead.len())?;
                if let Some((clear, count)) = self.count(i, o, d, &ahead, best) {
                    best = clear;
                    answer = count;
                }
                if best > 0.2 {
                    return Ok(answer);
                }
            }
        }
        if best < 1e-3 {
            Err(Unclear.in_sketch(curve.at(0.5)))
        } else {
            Ok(answer)
        }
    }

    /// What a ray from link `i` crosses, and how clear that is from 0 to 1. Nothing when it is no
    /// clearer than `least`
    fn count(&self, i: usize, o: V2, d: V2, ahead: &[usize], least: f64) -> Option<(f64, Winding)> {
        let mut clear = 1f64;
        let mut count = Winding::default();
        for &k in ahead {
            if clear <= least {
                return None;
            }
            let Link { curve: c, step, .. } = self.links[k];
            clear = clear.min(ends_beside(&c, o, d));
            // most curves are lines that the ray passes by, which needs no search
            if let Curve::Line { from, to } = c
                && d.cross(from - o) * d.cross(to - o) > 0.0
            {
                continue;
            }
            for u in c.passes(o, d) {
                let along = d.dot(c.raw(u) - o);
                if k == i && along.abs() <= 1e-7 {
                    continue;
                }
                let slope = d.cross(c.heading(u));
                // how far the ray stays from everything that could change the count
                let margin = slope.abs().min(along.abs() / (100.0 * MEET));
                clear = clear.min(margin);
                if along > 0.0 {
                    count += if slope > 0.0 { step } else { -step };
                }
            }
        }
        (clear > least).then_some((clear, count))
    }

    /// Adds the number of every link whose box lies ahead of a point
    fn collect_ahead(&self, o: V2, d: V2, stack: &mut Vec<u32>, found: &mut Vec<usize>) {
        if self.links.is_empty() {
            return;
        }
        stack.push(0);
        while let Some(i) = stack.pop() {
            let node = &self.tree.nodes[i as usize];
            if !node.bounds.lies_ahead(o, d) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    let near = self.tree.order[TreeKind::leaf(first, count)]
                        .iter()
                        .map(|&k| k as usize);
                    found.extend(near.filter(|&k| self.tree.boxes[k].lies_ahead(o, d)));
                }
                TreeKind::Branch { right } => stack.extend([right, i + 1]),
            }
        }
    }
}
