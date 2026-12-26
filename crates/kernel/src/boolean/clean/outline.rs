//! The outline of a flat patch and the borders inside of it, cut where they touch or cross

use std::cmp::Ordering;

use crate::budget::{Limit, step};
use crate::clip::Seam;
use crate::ids::{Id, PointId, Table, id};
use crate::region::line_box;
use crate::tree::BoxTree;
use crate::trig::atan2;
use crate::vector::V2;

id! {
    /// A place on an outline. Corners and crossings closer than a speck count as one
    Spot
}

/// A point on a side of an outline, or on a border, that belongs to a place
#[derive(Clone, Copy, Debug)]
pub(super) struct Notch {
    pub(super) side: usize,
    pub(super) along: f64,
    pub(super) spot: Spot,
}

/// An outline of a flat patch with the borders inside, and the places where any of them touch or
/// cross
pub(super) struct Outline {
    /// How many sides there are
    sides: usize,
    /// The corners at both ends of each side, and then of each border
    pub(super) lines: Vec<[usize; 2]>,
    /// The place of each corner
    pub(super) spot: Vec<Spot>,
    /// By side, and in order along each. The borders count as further sides
    pub(super) notches: Vec<Notch>,
    /// How many places there are
    pub(super) spots: usize,
}

/// The order of two numbers, neither of which is ever no number
fn by_number(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

impl Outline {
    /// `follower` holds the corner that each corner of the outline leads to. The corners behind
    /// those are the ends of `borders`
    pub(super) fn new(
        at: &[V2],
        follower: &[usize],
        borders: &[[usize; 2]],
        speck: f64,
    ) -> Result<Self, Limit> {
        let lines: Vec<[usize; 2]> = (follower.iter().enumerate())
            .map(|(i, &next)| [i, next])
            .chain(borders.iter().copied())
            .collect();
        let side = |i: usize| {
            let [a, b] = lines[i];
            (at[a], at[b])
        };
        let corners = BoxTree::new(at.iter().map(|&p| line_box(p, p).grown(speck)).collect());
        let (mut stack, mut near) = (Vec::new(), Vec::new());
        let spot = corner_spots(at, follower, speck, &corners)?;
        let mut notches = Vec::new();
        // which places each side runs through
        let mut through: Vec<Vec<Spot>> = Vec::with_capacity(lines.len());
        for (i, ends) in lines.iter().enumerate() {
            let mut places = ends.map(|k| spot[k]).to_vec();
            let (a, b) = side(i);
            let d = b - a;
            corners.neighbors(line_box(a, b), &mut stack, &mut near);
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
        let sides = BoxTree::new(
            (0..lines.len())
                .map(side)
                .map(|(a, b)| line_box(a, b).grown(speck))
                .collect(),
        );
        let mut spots = at.len();
        for i in 0..lines.len() {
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
            sides: follower.len(),
            lines,
            spot,
            notches,
            spots,
        })
    }

    /// Which places the sides have also without the borders
    pub(super) fn spots_of_rim(&self) -> Table<Spot, bool> {
        let sides = self.sides;
        let mut times: Table<Spot, usize> = Table::filled(self.spots, 0);
        for &spot in &self.spot[..sides] {
            times[spot] = 2;
        }
        // a rim crossing can use a border corner instead of a new spot. Each side has at most
        // one notch per spot, so two visits always come from distinct sides
        for n in self.notches.iter().filter(|n| n.side < sides) {
            times[n.spot] += 1;
        }
        times.map(|&n| n >= 2)
    }
}

/// The place of each corner. Corners closer than a speck get the same one, that of the outline if one
/// of them is on it
fn corner_spots(
    at: &[V2],
    follower: &[usize],
    speck: f64,
    corners: &BoxTree,
) -> Result<Vec<Spot>, Limit> {
    let (mut stack, mut near) = (Vec::new(), Vec::new());
    let mut spot: Vec<Spot> = (0..at.len()).map(Spot::new).collect();
    let mut leader = vec![0; follower.len()];
    for (i, &next) in follower.iter().enumerate() {
        leader[next] = i;
    }
    for i in 0..at.len() {
        corners.neighbors(line_box(at[i], at[i]), &mut stack, &mut near);
        step(1 + near.len())?;
        for j in near.iter().map(|&j| j as usize).take_while(|&j| j < i) {
            // a side must not shrink to a point, that would leave a hole in the mesh. A border has
            // new triangles on both sides, which then meet without it
            let is_end = |k: &[usize]| k.get(i).is_some_and(|&k| spot[k] == spot[j]);
            if is_end(follower) || is_end(&leader) {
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

/// A place with the point that stands for it
#[derive(Clone, Copy, Debug)]
pub(super) struct Corner {
    pub(super) at: V2,
    pub(super) vertex: PointId,
    pub(super) spot: Spot,
}

/// What a piece is part of
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Strand {
    /// The outline
    Rim,
    /// One of the two sides of a border between faces. The pieces of both sides lead to each other
    /// until they are connected anew
    Border {
        /// Whether the part around it looks up
        is_up: bool,
        /// The piece on the other side, even after reconnection
        opposite: usize,
    },
}

/// One piece of an outline or of one side of a border, from its point to that of the piece `next`
#[derive(Clone, Copy, Debug)]
pub(super) struct Piece {
    pub(super) at: V2,
    pub(super) vertex: PointId,
    pub(super) spot: Spot,
    pub(super) next: usize,
    /// What the triangle on this piece finds across from it
    pub(super) across: Seam,
    pub(super) strand: Strand,
}

impl Piece {
    pub(super) fn corner(&self) -> Corner {
        Corner {
            at: self.at,
            vertex: self.vertex,
            spot: self.spot,
        }
    }
}

/// A side seen from one of its ends. `piece` is the one that starts it
#[derive(Clone, Copy, Debug)]
struct Spoke {
    angle: f64,
    rank: i64,
    piece: usize,
    arrives: bool,
    /// Whether it is the second one that a turn to the left meets of the two sides of a border.
    /// What a border parts lies outside of its two sides, and nothing between them
    closes: bool,
}

/// Connects the pieces that meet at the same places anew, so that no path crosses another. `spots`
/// is how many places there are
pub(super) fn reconnect(spots: usize, pieces: &mut [Piece]) {
    let mut visits: Table<Spot, Vec<usize>> = Table::filled(spots, Vec::new());
    for (i, p) in pieces.iter().enumerate() {
        visits[p.spot].push(i);
    }
    let before = pieces.to_vec();
    let mut leader = vec![0; before.len()];
    for (i, p) in before.iter().enumerate() {
        leader[p.next] = i;
    }
    for v in visits.iter().filter(|v| v.len() > 1) {
        uncross(&before, &leader, v, pieces);
    }
}

/// Connects the sides that meet at one place anew, so that no path crosses another
///
/// Going around the place, an arriving side and a leaving side next to each other belong together,
/// like brackets. `visits` are the pieces that start at the place, and `leader` holds the piece
/// before each in `before`
fn uncross(before: &[Piece], leader: &[usize], visits: &[usize], pieces: &mut [Piece]) {
    let hub = before[visits[0]];
    let mut spokes: Vec<Spoke> = visits
        .iter()
        .flat_map(|&v| [(leader[v], true), (v, false)])
        .map(|(piece, arrives)| {
            let next = before[piece].next;
            let far = before[if arrives { piece } else { next }];
            let d = far.at - hub.at;
            let (first, closes) = match before[piece].strand {
                Strand::Rim => (piece, false),
                Strand::Border { is_up, opposite } => (piece.min(opposite), arrives != is_up),
            };
            // sides between the same two points lie side by side, so their order turns around at
            // the other end
            let rank = i64::try_from(first).expect("a count of pieces");
            Spoke {
                angle: atan2(d.y, d.x),
                rank: if hub.vertex < far.vertex { rank } else { -rank },
                piece,
                arrives,
                closes,
            }
        })
        .collect();
    spokes.sort_by(|a, b| {
        by_number(a.angle, b.angle)
            .then(a.rank.cmp(&b.rank))
            .then(a.closes.cmp(&b.closes))
    });
    // brackets that begin between the two sides of a border would pair these with each other
    if let Some(start) = spokes.iter().position(|s| s.closes) {
        spokes.rotate_left(start);
    }
    let mut open: Vec<Spoke> = Vec::new();
    for s in spokes {
        match open.pop_if(|top| top.arrives != s.arrives) {
            Some(top) if s.arrives => pieces[s.piece].next = top.piece,
            Some(top) => pieces[top.piece].next = s.piece,
            None => open.push(s),
        }
    }
}
