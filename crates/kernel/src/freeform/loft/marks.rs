//! Where the outlines of a loft have corners, where its guides run, and the columns between them

use super::outline::{Outline, Stop, Track};
use super::{GuidedLoftOptions, LoftEnd, TOUCH};
use crate::budget::Limit;
use crate::curve::by_place;
use crate::freeform::error::{
    FreeformError,
    FreeformErrorKind::{Askew, Astray, Creased, Crosses},
};
use crate::vector::V3;
use crate::wire::Wire;

/// A guide ends level in the top of a dome up to this sine, about 6 degrees
const LEVEL_SINE: f64 = 0.1;
/// Shares of the way closer than this to another place get no column or row for a joint
pub(super) const SLIVER: f64 = 1e-4;
/// Two places on the shared way closer than this are one
const SAME_PLACE: f64 = 1e-6;
/// Two stops closer than this do not lead onward
const STILL: f64 = 1e-9;
/// How many columns a whole loft has at first
const FIRST_COLUMNS: f64 = 24.0;

/// A guide at its place on the shared way, with the shares of its length at which it passes the
/// rows
#[derive(Clone, Debug)]
pub(super) struct Guide {
    pub(super) u: f64,
    pub(super) line: Outline,
    pub(super) passes: Vec<f64>,
}

/// Where the outlines have corners, and where the guides run
///
/// `joints` are the places where a curve of an outline ends. A small rib or a round corner lies
/// between two of them, so that no column steps over it
pub(super) struct Marks {
    is_closed: bool,
    breaks: Vec<f64>,
    joints: Vec<f64>,
    pub(super) guides: Vec<Guide>,
    start: f64,
}

/// Places that belong together: a list for each outline, in the same order
struct Shared {
    places: Vec<Vec<f64>>,
    /// How many of them, from the first on, are corners of all outlines
    corners: usize,
}

impl Marks {
    /// Also gives the outlines the shared way along them
    pub(super) fn new(
        rings: Vec<Outline>,
        options: &GuidedLoftOptions,
    ) -> Result<(Self, Vec<Track>), FreeformError> {
        let is_closed = rings[0].is_closed;
        let mut shared = Shared::corners_of(&rings)?;
        let mut guides = Vec::with_capacity(options.guides.len());
        let mut guide_places = Vec::with_capacity(options.guides.len());
        for w in &options.guides {
            let (guide, places) = Guide::new(w, &rings, options)?;
            guides.push(guide);
            guide_places.push(shared.place(&rings, &places));
        }
        if is_closed && shared.places[0].is_empty() {
            let mut start = 0.0;
            shared.places[0].push(start);
            for i in 1..rings.len() {
                start = rings[i].closest_start(&rings[i - 1], start)?;
                shared.places[i].push(start);
            }
        }
        // in the order of the first outline, from the first of them on
        let on_first = &shared.places[0];
        let mut order: Vec<usize> = (0..on_first.len()).collect();
        order.sort_by(|&a, &b| by_place(&on_first[a], &on_first[b]));
        let start = if is_closed { on_first[order[0]] } else { 0.0 };
        let tracks: Vec<Track> = rings
            .into_iter()
            .enumerate()
            .map(|(i, ring)| shared.track(i, ring, &order))
            .collect::<Result<_, _>>()?;

        let mut all: Vec<f64> = tracks
            .iter()
            .flat_map(|t| t.line.corners.iter().map(|&c| t.u_of(c)))
            .collect();
        all.sort_by(by_place);
        let mut breaks: Vec<f64> = Vec::new();
        for b in all {
            let is_last = breaks.last().is_some_and(|l| b - l < SAME_PLACE);
            let is_first = is_closed && breaks.first().is_some_and(|f| f + 1.0 - b < SAME_PLACE);
            if !is_last && !is_first {
                breaks.push(b);
            }
        }
        for (g, k) in guides.iter_mut().zip(guide_places) {
            g.u = tracks[0].stop_u(shared.places[0][k]);
        }
        let joints = tracks
            .iter()
            .flat_map(|t| t.line.joints.iter().map(|&j| t.u_of(j)))
            .collect();
        let marks = Self {
            is_closed,
            start: breaks.first().copied().unwrap_or(start),
            breaks,
            joints,
            guides,
        };
        Ok((marks, tracks))
    }

    /// A place on the shared way, counted from the first column
    pub(super) fn place(&self, u: f64) -> f64 {
        if self.is_closed {
            u - (u - self.start).floor()
        } else {
            u
        }
    }

    /// The first columns: at every corner, guide and joint of an outline, and between those where
    /// they are far apart
    pub(super) fn columns(&self) -> Columns {
        let mut fixed = self.breaks.clone();
        fixed.extend(self.guides.iter().map(|g| self.place(g.u)));
        fixed.push(self.start);
        if self.is_closed {
            fixed.push(self.start + 1.0);
        } else {
            fixed.extend([0.0, 1.0]);
        }
        fixed.sort_by(by_place);
        let mut joints: Vec<f64> = self.joints.iter().map(|&j| self.place(j)).collect();
        joints.sort_by(by_place);
        let mut near = fixed.clone();
        for j in joints {
            // a joint in a sliver beside another place has nothing to show there
            let mut i = 0;
            while i + 1 < fixed.len() && fixed[i + 1] < j {
                i += 1;
            }
            let last = if near.len() > fixed.len() {
                (j - near[near.len() - 1]).abs()
            } else {
                1.0
            };
            let gap = (j - fixed[i]).abs().min((fixed[i + 1] - j).abs()).min(last);
            if gap > SLIVER {
                near.push(j);
            }
        }
        near.sort_by(by_place);
        let mut at: Vec<f64> = Vec::new();
        for w in near.windows(2) {
            let size = w[1] - w[0];
            if size < SAME_PLACE {
                continue;
            }
            let n = (FIRST_COLUMNS * size - 1e-9).ceil();
            at.extend((0..n as usize).map(|k| w[0] + size * k as f64 / n));
        }
        at.push(near[near.len() - 1]);
        let is_break = |a: f64| self.breaks.iter().any(|b| (a - b).abs() < SAME_PLACE);
        let breaks = (0..at.len()).filter(|&i| is_break(at[i])).collect();
        // without a corner the first column comes back smoothly
        if self.is_closed && self.breaks.is_empty() {
            at.pop();
        }
        Columns { at, breaks }
    }
}

impl Shared {
    /// The corners of all outlines, if they have equally many
    fn corners_of(rings: &[Outline]) -> Result<Self, Limit> {
        let count = rings[0].corners.len();
        if count == 0 || rings.iter().any(|r| r.corners.len() != count) {
            return Ok(Self {
                places: vec![Vec::new(); rings.len()],
                corners: 0,
            });
        }
        let mut places = vec![rings[0].corners.clone()];
        for w in rings.windows(2) {
            let (before, own) = (&w[0], &w[1]);
            let turn = if own.is_closed {
                own.corner_turn(before, &places[places.len() - 1])?
            } else {
                0
            };
            places.push(
                (0..count)
                    .map(|k| own.corners[(k + turn) % count])
                    .collect(),
            );
        }
        Ok(Self {
            places,
            corners: count,
        })
    }

    /// The number of places that a guide touches, one on each outline. A guide along a corner says
    /// nothing new
    fn place(&mut self, rings: &[Outline], places: &[f64]) -> usize {
        let count = self.places[0].len();
        let is_same = |k: usize| {
            rings.iter().enumerate().all(|(i, r)| {
                turn_gap(self.places[i][k], places[i], r.is_closed) * r.length <= TOUCH
            })
        };
        if let Some(k) = (0..count).rfind(|&k| is_same(k)) {
            return k;
        }
        for (all, &one) in self.places.iter_mut().zip(places) {
            all.push(one);
        }
        count
    }

    /// Outline number `i` with the shared way along it, through the places in this order
    fn track(&self, i: usize, ring: Outline, order: &[usize]) -> Result<Track, FreeformError> {
        let is_closed = ring.is_closed;
        let crossing = |share: f64| Crosses.at(ring.along(share));
        let mut stops: Vec<Stop> = Vec::with_capacity(order.len() + 2);
        let mut sharp: Vec<bool> = Vec::with_capacity(order.len() + 2);
        if !is_closed {
            stops.push(Stop::new(0.0, 0.0));
            sharp.push(false);
        }
        for &k in order {
            let (u, mut share) = (self.places[0][k], self.places[i][k]);
            if let (Some(first), Some(last)) = (stops.first(), stops.last()) {
                if is_closed {
                    share += (first.share - share).ceil();
                }
                // an end of an open outline that a guide touches
                if !is_closed && u < STILL && share < STILL {
                    continue;
                }
                if !last.leads_to(u, share) {
                    return Err(crossing(share));
                }
            }
            stops.push(Stop::new(u, share));
            sharp.push(k < self.corners);
        }
        let last = stops[stops.len() - 1];
        let end = if is_closed {
            Stop::new(stops[0].u + 1.0, stops[0].share + 1.0)
        } else {
            Stop::new(1.0, 1.0)
        };
        if !is_closed && end.u - last.u < STILL && end.share - last.share < STILL {
            stops.pop();
            sharp.pop();
        } else if !last.leads_to(end.u, end.share) {
            return Err(crossing(last.share));
        }
        stops.push(end);
        sharp.push(is_closed && sharp[0]);
        Ok(Track::new(ring, stops, |i| sharp[i]))
    }
}

impl Stop {
    fn leads_to(&self, u: f64, share: f64) -> bool {
        share > self.share + STILL && u > self.u + STILL
    }
}

/// How far apart two shares are, the short way around if closed
fn turn_gap(a: f64, b: f64, is_closed: bool) -> f64 {
    let d = (a - b).abs();
    if is_closed { d.min((1.0 - d).abs()) } else { d }
}

impl Guide {
    /// Also gives the share of each outline where the guide touches it
    fn new(
        w: &Wire,
        rings: &[Outline],
        options: &GuidedLoftOptions,
    ) -> Result<(Self, Vec<f64>), FreeformError> {
        if w.is_closed() {
            return Err(Astray.at(w.first_place()));
        }
        let mut line = Outline::new(w, false)?;
        if let Some(&c) = line.corners.first() {
            return Err(Creased.at(line.along(c)));
        }
        let mut places = Vec::with_capacity(rings.len());
        let mut passes = Vec::with_capacity(rings.len() + 2);
        if let Some(p) = options.start.tip() {
            passes.push(end_at(&line, p)?);
        }
        for r in rings {
            let near = r.nearest(&line);
            if near.gap > TOUCH {
                return Err(Astray.at(line.along(near.pass)));
            }
            // a guide at a corner goes exactly there, and not into a sliver beside it
            let mut share = near.share;
            let ends: &[f64] = if r.is_closed { &[] } else { &[0.0, 1.0] };
            for &c in r.corners.iter().chain(ends) {
                if turn_gap(share, c, r.is_closed) * r.length <= TOUCH {
                    share = c;
                }
            }
            places.push(share);
            passes.push(near.pass);
        }
        if let Some(p) = options.end.tip() {
            passes.push(end_at(&line, p)?);
        }
        // it may be drawn from either end
        if passes[passes.len() - 1] < passes[0] {
            line.turn();
            for p in &mut passes {
                *p = 1.0 - *p;
            }
        }
        // at the top of a dome all ways are level
        for (end, share, ring) in [
            (options.start, 0.0, &rings[0]),
            (options.end, 1.0, &rings[rings.len() - 1]),
        ] {
            if let LoftEnd::Round(tip) = end
                && line.way_at(share).dot(ring.normal).abs() > LEVEL_SINE
            {
                return Err(Askew.at(tip));
            }
        }
        if let Some(w) = passes.windows(2).find(|w| w[1] <= w[0] + STILL) {
            return Err(Astray.at(line.along(w[1])));
        }
        let guide = Self {
            u: 0.0,
            line,
            passes,
        };
        Ok((guide, places))
    }
}

/// The share at which a guide ends in a tip: 0 or 1
fn end_at(guide: &Outline, tip: V3) -> Result<f64, FreeformError> {
    let [first, last] = [0.0, 1.0].map(|s| (guide.along(s) - tip).len());
    if first.min(last) > TOUCH {
        return Err(Astray.at(tip));
    }
    Ok(if first < last { 0.0 } else { 1.0 })
}

/// Places on the shared way where the surface gets columns. The last one of a ring with corners is
/// its first again
#[derive(Clone, Debug)]
pub(super) struct Columns {
    pub(super) at: Vec<f64>,
    /// Which of them are corners
    pub(super) breaks: Vec<usize>,
}

impl Columns {
    /// The same columns with one more in the middle of each marked step
    pub(super) fn split(&self, is_coarse: &[bool]) -> Self {
        let mut out = Self {
            at: Vec::new(),
            breaks: Vec::new(),
        };
        for (j, &a) in self.at.iter().enumerate() {
            if self.breaks.contains(&j) {
                out.breaks.push(out.at.len());
            }
            out.at.push(a);
            if is_coarse.get(j).is_some_and(|&c| c) {
                out.at.push(0.5 * (a + self.after(j)));
            }
        }
        out
    }

    /// Where the step after a column ends
    pub(super) fn after(&self, j: usize) -> f64 {
        self.at.get(j + 1).copied().unwrap_or(self.at[0] + 1.0)
    }
}
