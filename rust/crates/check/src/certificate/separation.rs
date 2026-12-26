//! Whether planes prove that a part comes away from another one along a straight way
//!
//! The claim behind each witness is about a move without end: the second part goes along the way for
//! ever, and never comes closer to the first one than the gap. Three things prove it:
//!
//! - every triangle of one part and every triangle of the other are together in one cell
//! - in each cell a plane has all corners of the first part on one side, all corners of the second
//!   one on the other, and at least the gap between the two
//! - the way never runs back through a plane, so what is behind it stays there
//!
//! So the two surfaces do not meet during the whole move. At its end the parts are far from each
//! other, and parts can only begin to share material where their surfaces meet. So they share none at
//! the start either, also when one of them could lie in the other without touching its surface

use std::ops::Range;

use super::format::{Separation, Step};
use super::interval::{Interval, Spot};
use super::placed::{Placed, place_of};
use super::{Flaw, Side};

/// How far the length of a normal or of a way may be off
const UNIT: f64 = 1e-9;

/// A way, or the normal of a plane
#[derive(Clone, Copy)]
struct Heading(Spot);

impl Heading {
    fn new(numbers: [f64; 3]) -> Result<Self, Flaw> {
        let way = Spot::exact(place_of(numbers).ok_or(Flaw::NotUnit)?);
        let square = way.square();
        let is_unit = square.low() >= 1.0 - UNIT && square.high() <= 1.0 + UNIT;
        is_unit.then_some(Self(way)).ok_or(Flaw::NotUnit)
    }
}

/// Where the second part starts, and how far it has to be from the first one then
pub(super) struct Start {
    /// How the claim moves the second part before anything else
    pub(super) moved: Spot,
    /// How far it goes along the way before it is free
    pub(super) freed_by: Interval,
    /// The gap that has to be there. At zero, any gap will do
    pub(super) gap: Interval,
}

/// Two parts and a claim about them, for one plane after the other
struct Pair<'a> {
    first: &'a Placed,
    second: &'a Placed,
    /// The whole move of the second part before the way without end begins
    moved: Spot,
    gap: Interval,
}

pub(super) fn check(
    first: &Placed,
    second: &Placed,
    start: &Start,
    by: &Separation,
    triangle_limit: usize,
) -> Result<(), Flaw> {
    let pair = |way: Heading| Pair {
        first,
        second,
        moved: start.moved + way.0.scaled(start.freed_by),
        gap: start.gap,
    };
    match by {
        Separation::Plane { normal, offset_mm } => {
            let way = Heading::new(*normal)?;
            pair(way).plane(
                way,
                *offset_mm,
                first.corners().iter().copied(),
                second.corners().iter().copied(),
            )
        }
        Separation::Pieces {
            way,
            first_order,
            second_order,
            steps,
        } => {
            has_each_once(Side::First, first_order, first.count())?;
            has_each_once(Side::Second, second_order, second.count())?;
            let way = Heading::new(*way)?;
            pair(way).pieces(way, [first_order, second_order], steps, triangle_limit)
        }
    }
}

/// Whether a list has every number below `count` once and no other one
fn has_each_once(side: Side, order: &[usize], count: usize) -> Result<(), Flaw> {
    let mut seen = vec![false; count];
    for &number in order {
        match seen.get_mut(number) {
            Some(is_seen) if !*is_seen => *is_seen = true,
            Some(_) => return Err(Flaw::Repeated(side, number)),
            None => return Err(Flaw::NoTriangle(side, number)),
        }
    }
    match seen.iter().position(|is_seen| !is_seen) {
        Some(number) => Err(Flaw::LeftOut(side, number)),
        None => Ok(()),
    }
}

impl Pair<'_> {
    /// Goes through the cells. Each step takes one from a stack, and a cut puts both halves back, so
    /// no pair of triangles can get lost, and the proof is whole once the stack is empty
    fn pieces(
        &self,
        way: Heading,
        orders: [&[usize]; 2],
        steps: &[Step],
        triangle_limit: usize,
    ) -> Result<(), Flaw> {
        let [first, second] = orders;
        let mut cells = vec![(0..first.len(), 0..second.len())];
        // Each charged triangle accounts for its three corners, including repeat visits
        // when another cell uses the same triangle.
        let mut visits_left = triangle_limit;
        for step in steps {
            let (a, b) = cells.pop().ok_or(Flaw::StepsLeft)?;
            match *step {
                Step::SplitFirst(at) => {
                    let (front, back) = halves(a, at)?;
                    cells.push((back, b.clone()));
                    cells.push((front, b));
                }
                Step::SplitSecond(at) => {
                    let (front, back) = halves(b, at)?;
                    cells.push((a.clone(), back));
                    cells.push((a, front));
                }
                Step::Plane { normal, offset_mm } => {
                    let normal = Heading::new(normal)?;
                    if normal.0.dot(way.0).low() < 0.0 {
                        return Err(Flaw::WayBack);
                    }
                    visits_left = visits_left
                        .checked_sub(a.len() + b.len())
                        .ok_or(Flaw::TooManyCorners)?;
                    let first = first[a].iter().flat_map(|&t| self.first.corners_of(t));
                    let second = second[b].iter().flat_map(|&t| self.second.corners_of(t));
                    self.plane(normal, offset_mm, first, second)?;
                }
            }
        }
        if cells.is_empty() {
            Ok(())
        } else {
            Err(Flaw::CellsLeft(cells.len()))
        }
    }

    /// Whether a plane has the corners of the first part below it and those of the second one above
    /// it, with the gap between them
    fn plane(
        &self,
        normal: Heading,
        offset: f64,
        first: impl Iterator<Item = Spot>,
        second: impl Iterator<Item = Spot>,
    ) -> Result<(), Flaw> {
        let place = Interval::exact(place_of([offset, 0.0, 0.0]).ok_or(Flaw::NoPlane)?.x);
        let up = normal.0;
        let mut top = f64::NEG_INFINITY;
        for corner in first {
            let height = corner.dot(up);
            if !place.is_surely_at_least(height) {
                return Err(Flaw::Beyond(Side::First));
            }
            top = top.max(height.high());
        }
        let mut bottom = f64::INFINITY;
        for corner in second {
            let height = (corner + self.moved).dot(up);
            if !height.is_surely_at_least(place) {
                return Err(Flaw::Beyond(Side::Second));
            }
            bottom = bottom.min(height.low());
        }
        let gap = Interval::exact(bottom) - Interval::exact(top);
        // the normal is not exactly 1 long, so the gap is compared in its measure
        let is_wide = gap.is_surely_positive()
            && gap
                .square()
                .is_surely_at_least(self.gap.square() * up.square());
        is_wide.then_some(()).ok_or(Flaw::Narrow)
    }
}

/// Both halves of a run, neither of which may be empty
fn halves(run: Range<usize>, at: usize) -> Result<(Range<usize>, Range<usize>), Flaw> {
    if run.start < at && at < run.end {
        Ok((run.start..at, at..run.end))
    } else {
        Err(Flaw::BadCut(at))
    }
}
