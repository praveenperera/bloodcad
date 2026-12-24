//! The outline of a flat patch, cut where it touches or crosses itself

use std::cmp::Ordering;
use std::collections::HashSet;

use crate::budget::{Limit, step};
use crate::ids::{Id, PointId, id};
use crate::region::line_box;
use crate::tolerance::{REACH, SPECK};
use crate::tree::BoxTree;
use crate::trig::atan2;
use crate::vector::{V2, v2};

id! {
    /// A place on an outline. Corners and crossings closer than a speck count as one
    Spot
}

/// A point on one side of an outline that belongs to a place
#[derive(Clone, Copy, Debug)]
pub(super) struct Notch {
    pub(super) side: usize,
    pub(super) along: f64,
    pub(super) spot: Spot,
}

/// An outline of a flat patch, with the places where it touches or crosses itself
pub(super) struct Outline {
    /// The place of each corner
    pub(super) spot: Vec<Spot>,
    /// By side, and in order along each
    pub(super) notches: Vec<Notch>,
    /// How many places there are
    pub(super) spots: usize,
}

/// The order of two numbers, neither of which is ever no number
fn by_number(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

impl Outline {
    /// `follower` holds the corner that each one leads to
    pub(super) fn new(at: &[V2], follower: &[usize], speck: f64) -> Result<Self, Limit> {
        let side = |i: usize| (at[i], at[follower[i]]);
        // the box around a side holds its first corner as well
        let sides = BoxTree::new(
            (0..at.len())
                .map(|i| line_box(at[i], at[follower[i]]).grown(speck))
                .collect(),
        );
        let (mut stack, mut near) = (Vec::new(), Vec::new());
        let spot = corner_spots(at, follower, speck, &sides)?;
        let mut notches = Vec::new();
        // which places each side runs through
        let mut through: Vec<Vec<Spot>> = Vec::with_capacity(at.len());
        for i in 0..at.len() {
            let mut places = vec![spot[i], spot[follower[i]]];
            let (a, b) = side(i);
            let d = b - a;
            sides.neighbors(line_box(a, a + d).grown(speck), &mut stack, &mut near);
            step(1 + near.len())?;
            for &k in &near {
                let k = k as usize;
                let p = at[k] - a;
                // not a number on a side without length, which then runs through nothing
                let along = p.dot(d) / d.dot(d);
                let is_between = along > 0.0 && along < 1.0;
                if is_between && d.cross(p).abs() <= speck * d.len() && !places.contains(&spot[k]) {
                    places.push(spot[k]);
                    notches.push(Notch {
                        side: i,
                        along,
                        spot: spot[k],
                    });
                }
            }
            through.push(places);
        }
        let mut spots = at.len();
        for i in 0..at.len() {
            let (a, b) = side(i);
            sides.neighbors(line_box(a, b), &mut stack, &mut near);
            step(1 + near.len())?;
            for &j in &near {
                let j = j as usize;
                if j <= i {
                    continue;
                }
                let (c, d) = side(j);
                if a.x.max(b.x) < c.x.min(d.x)
                    || c.x.max(d.x) < a.x.min(b.x)
                    || a.y.max(b.y) < c.y.min(d.y)
                    || c.y.max(d.y) < a.y.min(b.y)
                {
                    continue;
                }
                let (u, v) = (b - a, d - c);
                let (ha, hb) = (v.cross(a - c), v.cross(b - c));
                let (hc, hd) = (u.cross(c - a), u.cross(d - a));
                if (ha > 0.0) == (hb > 0.0) || (hc > 0.0) == (hd > 0.0) {
                    continue;
                }
                // two lines that already share a place do not cross again
                if through[i].iter().any(|p| through[j].contains(p)) {
                    continue;
                }
                let crossing = Spot::new(spots);
                spots += 1;
                for (side, along) in [(i, ha / (ha - hb)), (j, hc / (hc - hd))] {
                    notches.push(Notch {
                        side,
                        along,
                        spot: crossing,
                    });
                }
            }
        }
        notches.sort_by(|a, b| {
            a.side
                .cmp(&b.side)
                .then(by_number(a.along, b.along))
                .then(a.spot.cmp(&b.spot))
        });
        Ok(Self {
            spot,
            notches,
            spots,
        })
    }
}

/// The place of each corner. Corners closer than a speck get the same one
fn corner_spots(
    at: &[V2],
    follower: &[usize],
    speck: f64,
    sides: &BoxTree,
) -> Result<Vec<Spot>, Limit> {
    let (mut stack, mut near) = (Vec::new(), Vec::new());
    let mut spot: Vec<Spot> = (0..at.len()).map(Spot::new).collect();
    let mut leader = vec![0; at.len()];
    for (i, &next) in follower.iter().enumerate() {
        leader[next] = i;
    }
    for i in 0..at.len() {
        sides.neighbors(line_box(at[i], at[i]), &mut stack, &mut near);
        step(1 + near.len())?;
        for j in near.iter().map(|&j| j as usize).take_while(|&j| j < i) {
            // a side must not shrink to a point, that would leave a hole in the mesh
            if spot[follower[i]] == spot[j] || spot[leader[i]] == spot[j] {
                continue;
            }
            if (at[j] - at[i]).len() <= speck {
                spot[i] = spot[j];
                break;
            }
        }
    }
    Ok(spot)
}

/// One piece of an outline, from its point to that of the piece `next`
#[derive(Clone, Copy, Debug)]
pub(super) struct Piece {
    pub(super) at: V2,
    pub(super) vertex: PointId,
    pub(super) next: usize,
}

/// A side seen from one of its ends. `piece` is the one that starts it
#[derive(Clone, Copy, Debug)]
struct Spoke {
    angle: f64,
    rank: i64,
    piece: usize,
    arrives: bool,
}

/// Connects the sides that meet at one place anew, so that no path crosses another
///
/// Going around the place, an arriving side and a leaving side next to each other belong together,
/// like brackets. `visits` are the pieces that start at the place, and `leader` holds the piece
/// before each in `before`
pub(super) fn uncross(before: &[Piece], leader: &[usize], visits: &[usize], pieces: &mut [Piece]) {
    let hub = before[visits[0]];
    let mut spokes: Vec<Spoke> = visits
        .iter()
        .flat_map(|&v| [(leader[v], true), (v, false)])
        .map(|(piece, arrives)| {
            let far = if arrives {
                before[piece]
            } else {
                before[before[piece].next]
            };
            let d = far.at - hub.at;
            // sides between the same two points lie side by side, so their order turns around at
            // the other end
            let rank = i64::try_from(piece).expect("a count of pieces");
            Spoke {
                angle: atan2(d.y, d.x),
                rank: if hub.vertex < far.vertex { rank } else { -rank },
                piece,
                arrives,
            }
        })
        .collect();
    spokes.sort_by(|a, b| by_number(a.angle, b.angle).then(a.rank.cmp(&b.rank)));
    let mut open: Vec<Spoke> = Vec::new();
    for s in spokes {
        match open.pop_if(|top| top.arrives != s.arrives) {
            Some(top) if s.arrives => pieces[s.piece].next = top.piece,
            Some(top) => pieces[top.piece].next = s.piece,
            None => open.push(s),
        }
    }
}

/// A closed row of pieces
struct Ring {
    /// Twice the area
    area: f64,
    /// A point in the middle of the longest side
    middle: V2,
}

/// For each piece of simple rings, whether its ring bounds a part that looks up
///
/// A clockwise ring is either a hole in such a part, or the outside of a part that looks down
pub(super) fn facing_up(pieces: &[Piece]) -> Result<Vec<bool>, Limit> {
    let mut ring_of: Vec<Option<usize>> = vec![None; pieces.len()];
    let mut rings: Vec<Ring> = Vec::new();
    for i in 0..pieces.len() {
        if ring_of[i].is_some() {
            continue;
        }
        let first = pieces[i].at;
        let mut area = 0.0;
        let mut longest = -1.0;
        let mut middle = first;
        let mut j = i;
        loop {
            ring_of[j] = Some(rings.len());
            let a = pieces[j].at;
            j = pieces[j].next;
            let b = pieces[j].at;
            area += (a - first).cross(b - first);
            if (b - a).len() > longest {
                longest = (b - a).len();
                middle = (a + b) * 0.5;
            }
            if j == i {
                break;
            }
        }
        rings.push(Ring { area, middle });
    }
    let ring_of: Vec<usize> = ring_of.into_iter().flatten().collect();
    let edges = BoxTree::new(
        pieces
            .iter()
            .map(|p| line_box(p.at, pieces[p.next].at))
            .collect(),
    );
    let (mut stack, mut near) = (Vec::new(), Vec::new());
    let up: Vec<bool> = rings
        .iter()
        .enumerate()
        .map(|(l, ring)| {
            let p = ring.middle;
            // the rings with an odd number of sides right of the point go around it
            let mut around = HashSet::new();
            let probe = line_box(p, v2(2.0 * REACH, p.y)).grown(SPECK);
            edges.neighbors(probe, &mut stack, &mut near);
            step(1 + near.len())?;
            for &i in &near {
                let (a, k) = (pieces[i as usize], ring_of[i as usize]);
                let (a, b) = (a.at, pieces[a.next].at);
                let passes = k != l
                    && (a.y > p.y) != (b.y > p.y)
                    && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y);
                if passes && !around.insert(k) {
                    around.remove(&k);
                }
            }
            let depth: i32 = around
                .iter()
                .map(|&k| if rings[k].area > 0.0 { 1 } else { -1 })
                .sum();
            Ok(if ring.area >= 0.0 {
                depth >= 0
            } else {
                depth > 0
            })
        })
        .collect::<Result<_, Limit>>()?;
    Ok(ring_of.into_iter().map(|l| up[l]).collect())
}
