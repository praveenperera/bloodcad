//! The places along a path at which a sweep has a ring

use super::error::{SweepError, in_hundredths, up_to_hundredths};
use super::laws::{Motion, SweepLaw, SweepSizes};
use super::outline::SweepOutline;
use super::rings::{Way, ring_twist};
use super::wall::WALL_SLACK;
use crate::error::ShapeErrorKind::TooFine;
use crate::surface::span_circle;
use crate::tolerance::{MOST_POINTS, Tolerance, whole_steps};
use crate::vector::V3;
use crate::wire::{SpaceCurve, Wire};
use std::f64::consts::PI;

/// The least that a point has to move on from ring to ring, as a share of what the path does
const RING_ADVANCE: f64 = 1e-3;

/// How many rings one path may have at most
const MOST_RINGS: usize = MOST_POINTS * 10;

/// Why a path has a stop at a place
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cause {
    /// The path itself has a ring there
    Path,
    /// The caller asks for one
    Asked,
    /// It only splits a long way, and can go
    Split,
}

/// A stop along a path. A sharp corner has different directions before and after it
#[derive(Clone, Copy, Debug)]
pub(super) struct Station {
    pub(super) at: V3,
    pub(super) before: V3,
    pub(super) after: V3,
    /// The share of the way, from 0 to 1
    pub(super) share: f64,
    cause: Cause,
}

impl Station {
    /// A stop between two others, `t` of the way, that nobody asked for
    pub(super) fn toward(self, b: Self, t: f64) -> Self {
        let heading = (self.after * (1.0 - t) + b.before * t).unit();
        Self {
            at: self.at + (b.at - self.at) * t,
            before: heading,
            after: heading,
            share: self.share + (b.share - self.share) * t,
            cause: Cause::Split,
        }
    }

    /// Whether the path itself has a ring here
    pub(super) fn is_of_path(self) -> bool {
        self.cause == Cause::Path
    }

    /// Whether the path has a sharp corner here
    pub(super) fn is_corner(self) -> bool {
        self.before.dot(self.after) <= 1.0 - 1e-12
    }

    /// How far the miter of a sharp corner reaches along the piece that leaves it this way, with a
    /// wall around the outline
    fn miter_reach(self, row: &[V3], way: V3, wall: f64) -> f64 {
        if !self.is_corner() {
            return 0.0;
        }
        let turn = self.before.dot(self.after);
        let most = row
            .iter()
            .fold(0f64, |most, &p| most.max((p - self.at).dot(way)));
        // a miter leans by half of the angle of its corner
        most + wall * ((1.0 - turn) / (1.0 + turn)).sqrt()
    }
}

impl Wire {
    /// What the rings of a sweep follow from each of these stops to the next
    pub(super) fn ways(&self, stops: &[Station]) -> Vec<Way> {
        let mut far = 0.0;
        let mut pieces = Vec::with_capacity(self.curves().len());
        for c in self.curves() {
            far += c.length();
            let is_simple = c.is_line() || c.is_circle();
            pieces.push((far, if is_simple { Way::Simple } else { Way::Free }));
        }
        let way = |w: &[Station]| {
            let middle = (w[0].share + w[1].share) / 2.0 * far;
            let piece = pieces.partition_point(|&(end, _)| end < middle);
            pieces[piece.min(pieces.len() - 1)].1
        };
        stops.windows(2).map(way).collect()
    }
}

impl SpaceCurve {
    /// Whether it is a part of a circle
    fn is_circle(self) -> bool {
        match self {
            Self::Turn { u, v, rise, .. } => span_circle(u, v) && rise.len() == 0.0,
            Self::Line { .. } | Self::Bezier { .. } => false,
        }
    }

    /// Steps along the curve that keep a shape of the given reach around it within the tolerance
    fn sweep_steps(self, reach: f64, tolerance: Tolerance) -> usize {
        match self {
            Self::Line { .. } => return 1,
            Self::Turn { u, v, sweep, .. } => {
                let is_round = (u.len() - v.len()).abs() <= 1e-9 * u.len()
                    && u.dot(v).abs() <= 1e-9 * u.dot(u);
                if is_round {
                    return tolerance.facets(u.len() + reach, sweep.abs());
                }
            }
            Self::Bezier { .. } => {}
        }
        // a step `h` of `t` strays by a chord of the turn it makes, both on the path and around it
        let mut most = 1f64;
        for i in 0..=128 {
            let t = f64::from(i) / 128.0;
            let v = self.velocity(t);
            let speed = v.len();
            // where a curve stands still its direction says nothing
            if speed <= 1e-9 {
                continue;
            }
            let turn = v.cross(self.bend(t)).len() / (speed * speed);
            most = most
                .max(((speed + reach * turn) * turn / (8.0 * tolerance.chord)).sqrt())
                .max(turn / tolerance.step);
        }
        whole_steps((most - 1e-9).ceil())
    }
}

/// The change of an outline on its way, besides what `SweepOutline` says
#[derive(Clone, Debug)]
pub(super) struct SweepMotion {
    /// In degrees
    pub(super) turn: SweepLaw,
    pub(super) sizes: SweepSizes,
    /// Whether paths beside the way gave the sizes. Those have far more knots than a caller asks for
    pub(super) guided: bool,
}

impl SweepMotion {
    /// How far a wall turns between two shares in radians, and how it moves, as
    /// `Tolerance::wall_steps` takes them
    fn between(&self, s: &SweepOutline, from: f64, to: f64) -> (f64, Motion) {
        let Motion {
            rate: turn,
            bend: spin,
        } = self.turn.motion(from, to);
        let sizes = &self.sizes;
        let grow = sizes.x.motion(from, to).or(sizes.y.motion(from, to));
        let (right, up) = (sizes.right.motion(from, to), sizes.up.motion(from, to));
        let own = s.motion_between(from, to);
        let largest = sizes.most();
        let radian = PI / 180.0;
        let rate =
            grow.rate * s.reach + own.rate * largest + crate::trig::hypot(right.rate, up.rate);
        let bend = grow.bend * s.reach
            + own.bend * largest
            + 2.0 * grow.rate * own.rate
            + crate::trig::hypot(right.bend, up.bend)
            + spin * radian * sizes.reach(s.reach);
        (turn * radian, Motion { rate, bend })
    }

    /// The shares at which the outline changes its direction at once. The seam of a closed path is
    /// at 0 and 1
    pub(super) fn creases(&self, closed: bool) -> Vec<f64> {
        std::iter::once(&self.turn)
            .chain(self.sizes.all())
            .flat_map(|l| l.creases(closed))
            .collect()
    }
}

impl Tolerance {
    /// Even steps for a wall that turns by `radians` while its points move
    ///
    /// `reach` is the largest distance from the axis. Far too many come out as one more than
    /// `MOST_POINTS`
    pub(super) fn wall_steps(self, reach: f64, radians: f64, motion: Motion) -> usize {
        // a point that moves outward on something that turns bends its way as well
        let bend = motion.bend + 2.0 * motion.rate * radians + reach * radians * radians;
        let most = (bend / (8.0 * self.chord))
            .sqrt()
            .max(radians / self.step)
            .max(1.0);
        whole_steps((most - 1e-9).ceil())
    }
}

/// How many stops go between two shares, when the whole way would need so many pieces
pub(super) fn pieces_between(from: f64, to: f64, pieces: usize) -> usize {
    ((to - from) * pieces as f64 - 1e-9).ceil().max(1.0) as usize
}

/// A share of the way at which a ring goes
#[derive(Clone, Copy)]
struct Cut {
    at: f64,
    cause: Cause,
}

impl Wire {
    /// The path as stops for a shape of the given reach. The last stop of a closed path is its first
    pub(super) fn stations(
        &self,
        reach: f64,
        tolerance: Tolerance,
    ) -> Result<Vec<Station>, SweepError> {
        let mut out: Vec<Station> = Vec::new();
        let mut way = 0.0;
        for &c in self.curves() {
            let n = c.sweep_steps(reach, tolerance);
            if n > MOST_POINTS || out.len() + n > MOST_RINGS {
                return Err(TooFine.into());
            }
            for i in 0..=n {
                let t = i as f64 / n as f64;
                let at = c.at(t);
                let heading = c.tangent(t).vector();
                if let Some(last) = out.last_mut() {
                    if i == 0 {
                        last.after = heading;
                        continue;
                    }
                    way += (at - last.at).len();
                }
                out.push(Station {
                    at,
                    before: heading,
                    after: heading,
                    share: way,
                    cause: Cause::Path,
                });
            }
        }
        if self.is_closed() {
            let end = out.len() - 1;
            out[0].before = out[end].before;
            out[end].after = out[0].after;
        }
        // a path that turns straight back has no plane between its two directions
        if let Some(back) = out.iter().find(|o| o.before.dot(o.after) < -0.999) {
            return Err(SweepError::TurnsBack {
                along: in_hundredths(back.share),
            });
        }
        for o in &mut out {
            o.share /= way;
        }
        Ok(out)
    }

    /// The path as stops for an outline that changes on the way
    pub(super) fn stations_with(
        &self,
        s: &SweepOutline,
        m: &SweepMotion,
        length: f64,
        tolerance: Tolerance,
    ) -> Result<Vec<Station>, SweepError> {
        let reach = m.sizes.reach(s.reach);
        let (radians, motion) = m.between(s, 0.0, 1.0);
        let moves = 2.0 * (motion.rate + reach * radians);
        let is_bent = self.curves().iter().any(|c| !c.is_line());
        // on a bent path the bend and the change each get half of the tolerance
        let own = if is_bent && moves > 0.0 {
            tolerance.shrunk(2.0)
        } else {
            tolerance
        };
        let stops = self.stations(reach, own.shrunk(1.0 + moves / length))?;
        let rough = with_cuts(&stops, &cuts_of(s, m));
        let mut out = vec![rough[0]];
        for w in rough.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (turn, change) = m.between(s, a.share, b.share);
            let pieces = own.wall_steps(reach, turn, change);
            if pieces > MOST_POINTS {
                return Err(TooFine.into());
            }
            let n = pieces_between(a.share, b.share, pieces);
            if out.len() + n > MOST_RINGS {
                return Err(TooFine.into());
            }
            out.extend((1..n).map(|j| a.toward(b, j as f64 / n as f64)));
            out.push(b);
        }
        Ok(out)
    }
}

/// Every stop of the outline and of a law needs a ring of its own. A guide has too many, so only
/// its corners
fn cuts_of(s: &SweepOutline, m: &SweepMotion) -> Vec<Cut> {
    let asked = |at: f64| Cut {
        at,
        cause: Cause::Asked,
    };
    let mut cuts: Vec<Cut> = s.way.iter().map(|&at| asked(at)).collect();
    cuts.extend(s.extra.iter().map(|&at| Cut {
        at,
        cause: Cause::Split,
    }));
    for l in m.sizes.all() {
        let own = l.knots().iter().filter(|k| !m.guided || k.is_corner());
        cuts.extend(own.map(|k| asked(k.at)));
    }
    cuts.extend(m.turn.knots().iter().map(|k| asked(k.at)));
    cuts.sort_by(|a, b| a.at.total_cmp(&b.at));
    cuts
}

/// Puts the cuts between the stops of the path
fn with_cuts(stops: &[Station], cuts: &[Cut]) -> Vec<Station> {
    let mut out = vec![stops[0]];
    let mut cuts = cuts.iter().peekable();
    for w in stops.windows(2) {
        let (a, b) = (w[0], w[1]);
        while let Some(c) = cuts.next_if(|c| c.at < b.share - 1e-9) {
            let last = out.len() - 1;
            if c.at > out[last].share + 1e-9 {
                out.push(Station {
                    share: c.at,
                    cause: c.cause,
                    ..a.toward(b, (c.at - a.share) / (b.share - a.share))
                });
            } else if out[last].cause == Cause::Split {
                out[last].cause = c.cause;
            }
        }
        out.push(b);
    }
    out
}

/// Puts more stops where the sides turn far more from ring to ring than they do elsewhere
///
/// Every side is later cut into as many pieces as its worst place asks for, on the whole way
pub(super) fn more_stations(
    stops: &[Station],
    rows: &[Vec<V3>],
    outline: &[usize],
    tolerance: Tolerance,
) -> Vec<Station> {
    let twists: Vec<f64> = rows
        .windows(2)
        .map(|w| ring_twist(outline, &w[0], &w[1]))
        .collect();
    let mut sorted = twists.clone();
    sorted.sort_by(f64::total_cmp);
    let usual = sorted[sorted.len() / 2].max(tolerance.chord);
    let mut out = vec![stops[0]];
    for (w, twist) in stops.windows(2).zip(&twists) {
        let n = (twist / usual).round().clamp(1.0, 100.0) as usize;
        out.extend((1..n).map(|j| w[0].toward(w[1], j as f64 / n as f64)));
        out.push(w[1]);
    }
    out
}

/// Puts a stop on each side of a crease, where the moved walls of the two pieces beside it meet
///
/// A piece that starts to grow has a wider wall there in the plane of the crease. Without these
/// stops that width would run out only at the far end of the piece beside it. A sharp corner of the
/// path has a miter in place of them. On a closed path, `seam` says how many points further the last
/// ring lies on the first one
pub(super) fn crease_stations(
    stops: &[Station],
    rows: &[Vec<V3>],
    creases: &[f64],
    wall: f64,
    seam: Option<usize>,
) -> Vec<Station> {
    let mut out: Vec<Station> = Vec::with_capacity(stops.len());
    let last = stops.len() - 1;
    for (k, &b) in stops.iter().enumerate() {
        let is_crease = creases.iter().any(|c| (c - b.share).abs() <= 1e-9);
        if b.is_corner() || !is_crease {
            out.push(b);
            continue;
        }
        // the piece before the seam is at the other end of the stops
        let (end, start) = if k == 0 || k == last {
            (last, 0)
        } else {
            (k, k)
        };
        // half of the angle by which the outline leans more on one side than on the other
        let n = rows[k].len();
        let by = if start == end { 0 } else { seam.unwrap_or(0) };
        let sine = (0..n).fold(0f64, |most, i| {
            let j = (i + by) % n;
            let before = (rows[end][i] - rows[end - 1][i]).unit();
            let after = (rows[start + 1][j] - rows[start][j]).unit();
            most.max((after - before).len() / 2.0)
        });
        // the moved walls of both pieces meet this far from the crease. Behind the outside of a
        // crease the wall goes around it instead, up to twice as far
        let near = wall * sine / (1.0 - sine * sine).max(0.1).sqrt();
        // so little is no more than a facet
        if near * sine <= 0.05 * WALL_SLACK {
            out.push(b);
            continue;
        }
        if k > 0 {
            let a = stops[k - 1];
            let back = (b.at - a.at).len();
            let free = back - a.miter_reach(&rows[k - 1], a.after, wall) - near;
            let fits = [2.0 * near, near]
                .into_iter()
                .filter(|&off| off < free.min(0.5 * back));
            out.extend(fits.map(|off| a.toward(b, 1.0 - off / back)));
        }
        out.push(b);
        if k < last {
            let c = stops[k + 1];
            let ahead = (c.at - b.at).len();
            let free = ahead - c.miter_reach(&rows[k + 1], c.before * -1.0, wall) - near;
            let fits = [near, 2.0 * near]
                .into_iter()
                .filter(|&off| off < free.min(0.5 * ahead));
            out.extend(fits.map(|off| b.toward(c, off / ahead)));
        }
    }
    out
}

/// The least that any point moves along the path from one ring to the next
fn ring_advance(low: &[V3], high: &[V3], way: V3) -> f64 {
    low.iter()
        .zip(high)
        .fold(f64::INFINITY, |least, (&a, &b)| least.min((b - a).dot(way)))
}

/// Takes out the rings that the slope of a mitered one reaches beyond
///
/// They stand on a straight piece beside a corner, where a twist or a change of size has put them. A
/// ring that was asked for stays, and `check_bends` refuses it
pub(super) fn clear_corners(stops: &mut Vec<Station>, rows: &mut Vec<Vec<V3>>) {
    let n = stops.len();
    let mut keep = vec![true; n];
    let is_straight = |a: V3, b: V3| a.dot(b) > 1.0 - 1e-12;
    // whether ring `j` stands clear of the miter `k`, or has to stay
    let stays = |k: usize, j: usize, way: V3, heading: V3, advance: f64| {
        // the path has to be straight from the corner to here
        !is_straight(heading, way)
            || j == 0
            || j + 1 == n
            || stops[j].cause != Cause::Split
            || advance > 0.1 * (stops[j].at - stops[k].at).len()
    };
    for k in (0..n).filter(|&k| stops[k].is_corner()) {
        for j in (0..k).rev() {
            let way = stops[k].before;
            let advance = ring_advance(&rows[j], &rows[k], way);
            if stays(k, j, way, stops[j].after, advance) {
                break;
            }
            keep[j] = false;
        }
        for j in k + 1..n {
            let way = stops[k].after;
            let advance = ring_advance(&rows[k], &rows[j], way);
            if stays(k, j, way, stops[j].before, advance) {
                break;
            }
            keep[j] = false;
        }
    }
    let mut kept = keep.iter();
    stops.retain(|_| kept.next().is_none_or(|&k| k));
    let mut kept = keep.iter();
    rows.retain(|_| kept.next().is_none_or(|&k| k));
}

/// Refuses rings that run back into the ring before them on the inside of a bend, and names the
/// worst place
pub(super) fn check_bends(
    rows: &[Vec<V3>],
    stops: &[Station],
    length: f64,
) -> Result<(), SweepError> {
    let mut worst = RING_ADVANCE;
    let mut at = None;
    for k in 1..rows.len() {
        let way = stops[k].at - stops[k - 1].at;
        let share = ring_advance(&rows[k - 1], &rows[k], way.unit()) / way.len();
        if share < worst {
            worst = share;
            at = Some(k);
        }
    }
    let Some(k) = at else {
        return Ok(());
    };
    let (a, b) = (stops[k - 1], stops[k]);
    let gap = (b.at - a.at).len();
    let along = in_hundredths((a.share + b.share) / 2.0 * length);
    // the chord of an arc turns by half of its angle at either end
    let turn = b.before - a.after;
    if turn.len() > 1e-6 {
        let radius = gap / turn.len();
        // seen from the ends of the chord, the inside of the bend is off by half of its angle
        let half = (1.0 - turn.dot(turn) / 4.0).max(0.0).sqrt().max(1e-9);
        let inward = turn.unit();
        let mut least = 0f64;
        for (hub, row) in [(a.at, &rows[k - 1]), (b.at, &rows[k])] {
            for &p in row {
                least = least.max((p - hub).dot(inward));
            }
        }
        if radius < 1.01 * least {
            return Err(SweepError::TightBend {
                along,
                radius: in_hundredths(radius),
                least: up_to_hundredths(least / half / (1.0 - RING_ADVANCE)),
            });
        }
    }
    Err(SweepError::ShortPiece {
        along,
        length: in_hundredths(gap),
        least: up_to_hundredths(gap - worst * gap),
    })
}
