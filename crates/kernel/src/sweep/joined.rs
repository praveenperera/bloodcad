//! From which corner the outlines of a loft run, and how the walls go from each to the next
//!
//! This is the only place that decides it for lofts and sweeps

use super::Section;
use super::error::SweepError;
use super::round::Round;
use crate::affine::Affine;
use crate::around::{best_corner, edges_match, shares_match};
use crate::budget::Limit;
use crate::curve::Curve;
use crate::path::Loop;
use crate::profile::Profile;
use crate::tolerance::REACH;
use crate::vector::{V2, V3};

/// Edges join each other only if they fit at least this well, measured by how well shares of the
/// way around fit
const EDGES_FIT: f64 = 0.5;

/// How the walls of a loft run from one outline to the next
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LoftWalls {
    /// From edge to edge, the first to the first
    Edges,
    /// From each point to the one at the same share of the way around
    Shares,
}

/// The next outline of a loft, started where it goes with the one before
pub(super) struct Joined {
    next: Loop,
    walls: LoftWalls,
    /// How far the walls turn on their way, counterclockwise around the normal of the first
    /// outline, in radians
    turn: f64,
}

/// An outline and the place of its sketch plane
#[derive(Clone, Copy)]
pub(crate) struct Placed<'a> {
    pub(crate) outline: &'a Loop,
    pub(crate) place: Affine,
}

impl Affine {
    /// The direction square to the sketch plane, on the side from which loops run counterclockwise
    pub(crate) fn normal(self) -> V3 {
        self.x.cross(self.y).unit()
    }

    /// Takes vectors of this sketch plane into space, tilted by the shortest way so that the plane
    /// lies along the other one
    pub(crate) fn carried(self, onto: Self) -> Self {
        let (a, b) = (self.normal(), onto.normal());
        let c = a.dot(b);
        // there is no shortest way to turn a plane over
        if c < -0.999 {
            return self;
        }
        let w = a.cross(b);
        // around `w` by the angle whose sine is its length and whose cosine is `c`
        let tilted = |v: V3| v + w.cross(v) + w.cross(w.cross(v)) * (1.0 / (1.0 + c));
        Self {
            x: tilted(self.x),
            y: tilted(self.y),
            z: b,
            origin: onto.origin,
        }
    }

    /// Directions in the sketch plane as directions in space
    pub(super) fn all_along(self, points: &[V2]) -> Vec<V3> {
        points.iter().map(|&p| self.along(p)).collect()
    }
}

/// Few points, enough to tell how outlines lie to each other
fn rough(l: &Loop) -> Vec<V2> {
    let facets: Vec<usize> = l
        .curves()
        .iter()
        .map(|c| if c.is_line() { 1 } else { 16 })
        .collect();
    l.sample(&facets)
}

impl Placed<'_> {
    /// This outline as the next one after `before`
    fn joined_to(self, before: Placed<'_>) -> Result<Joined, Limit> {
        let (carry, up) = (self.place.carried(before.place), before.place.normal());
        let a = before.place.all_along(&rough(before.outline));
        if let Some(l) = self.started_beside(carry, before)? {
            let b = carry.all_along(&rough(&l));
            let m = edges_match(&a, &b, up);
            let is_round = Round::of(before.outline).is_some() && Round::of(self.outline).is_some();
            if is_round || m.worth() >= EDGES_FIT * shares_match(&a, &b, up)?.worth() {
                return Ok(Joined {
                    next: l,
                    walls: LoftWalls::Edges,
                    turn: m.turn(),
                });
            }
        }
        let b = carry.all_along(&rough(self.outline));
        Ok(Joined {
            next: self.outline.clone(),
            walls: LoftWalls::Shares,
            turn: shares_match(&a, &b, up)?.turn(),
        })
    }

    /// How far the walls from another outline to this one turn on their way, counterclockwise around
    /// the normal of the first outline, in radians
    pub(crate) fn turn_from(self, before: Placed<'_>) -> Result<f64, Limit> {
        Ok(self.joined_to(before)?.turn)
    }

    /// The same loop, started so that its edges go with those of the loop beside it. None if they
    /// are not of the same kinds
    fn started_beside(self, carry: Affine, before: Placed<'_>) -> Result<Option<Loop>, Limit> {
        let (own, beside) = (self.outline.curves(), before.outline.curves());
        if let Some(r) = Round::of(self.outline) {
            // outlines with as many edges as the circle, but no arcs, join by the share of the way
            // around
            let is_alike = own.len() == beside.len() && edges_fit(beside, own, 0);
            return Ok(if is_alike || Round::of(before.outline).is_some() {
                r.beside(self.outline, carry, before.outline, before.place)
            } else {
                None
            });
        }
        if own.len() != beside.len() {
            return Ok(None);
        }
        let corners = |curves: &[Curve], place: Affine| -> Vec<V3> {
            curves.iter().map(|c| place.along(c.from_point())).collect()
        };
        let from = corners(beside, before.place);
        let to = corners(own, carry);
        let turn = best_corner(&from, &to, before.place.normal(), |t| {
            edges_fit(beside, own, t)
        })?;
        Ok(turn.map(|turn| {
            let (behind, ahead) = own.split_at(turn);
            Loop::of_curves([ahead, behind].concat())
        }))
    }
}

/// Whether lines join lines and arcs join arcs when edge `turn` of the second loop joins edge 0 of
/// the first. A circle has four arcs, which must not join four sides
fn edges_fit(a: &[Curve], b: &[Curve], turn: usize) -> bool {
    a.iter()
        .zip(b.iter().cycle().skip(turn))
        .all(|(c, d)| c.is_line() == d.is_line())
}

/// A chain of loops, each started where it goes with its neighbor, and how the walls run between
struct Chain {
    loops: Vec<Loop>,
    walls: Vec<LoftWalls>,
}

/// Starts every loop of a chain where it fits best to the one before
///
/// Circles and ellipses have no corners of their own. They start where they go with their neighbors
fn turned_chain(mut loops: Vec<Loop>, places: &[Affine]) -> Result<Chain, Limit> {
    let mut walls = vec![LoftWalls::Edges; loops.len() - 1];
    let anchor = loops
        .iter()
        .position(|l| Round::of(l).is_none())
        .unwrap_or(0);
    // first onward from the one that keeps its start, then back from it
    let onward = (anchor + 1..loops.len()).map(|k| (k, k - 1, k - 1));
    let backward = (0..anchor).rev().map(|k| (k, k + 1, k));
    for (k, beside, wall) in onward.chain(backward) {
        let own = Placed {
            outline: &loops[k],
            place: places[k],
        };
        let j = own.joined_to(Placed {
            outline: &loops[beside],
            place: places[beside],
        })?;
        walls[wall] = j.walls;
        loops[k] = j.next;
    }
    Ok(Chain { loops, walls })
}

/// Sections whose outlines all start where they go with each other, so that this need not be
/// decided again
pub(super) struct TurnedSections {
    /// One or more, with the same number of loops in each
    pub(super) sections: Vec<Section>,
    /// How the walls run, for each loop and each pair of neighbors
    pub(super) walls: Vec<Vec<LoftWalls>>,
}

impl TurnedSections {
    /// Starts every outline and hole of the sections where it fits best to the one before. Loops
    /// join in the order in which they are given
    pub(super) fn new(sections: &[Section]) -> Result<Self, SweepError> {
        let count = sections
            .first()
            .ok_or(SweepError::Mismatch)?
            .profile
            .loops()
            .len();
        for s in sections {
            let stretch = s.stretch();
            let is_usable = stretch > 0.0 && stretch <= REACH && s.place.origin.is_in_reach();
            if !is_usable {
                return Err(SweepError::BadSize);
            }
            if s.profile.loops().len() != count {
                return Err(SweepError::Mismatch);
            }
        }
        let places: Vec<Affine> = sections.iter().map(|s| s.place).collect();
        let mut turned: Vec<Vec<Loop>> = vec![Vec::with_capacity(count); sections.len()];
        let mut walls = Vec::with_capacity(count);
        for l in 0..count {
            let loops = sections
                .iter()
                .map(|s| s.profile.loops()[l].clone())
                .collect();
            let chain = turned_chain(loops, &places)?;
            for (all, own) in turned.iter_mut().zip(chain.loops) {
                all.push(own);
            }
            walls.push(chain.walls);
        }
        let sections = turned
            .into_iter()
            .zip(places)
            .map(|(loops, place)| Section {
                profile: Profile::of_loops(loops),
                place,
            })
            .collect();
        Ok(Self { sections, walls })
    }

    /// Whether all walls run from edge to edge
    pub(super) fn is_edge_to_edge(&self) -> bool {
        self.walls.iter().flatten().all(|&w| w == LoftWalls::Edges)
    }
}
