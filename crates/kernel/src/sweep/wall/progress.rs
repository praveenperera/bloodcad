//! Rings behind a wall, and more of them where the wall between two is not even yet

use super::super::along::slide;
use super::super::error::{SweepError, in_hundredths};
use super::super::stations::Station;
use super::corner::{WallCorner, corner_ways};
use super::cuts::{Lean, wall_leans};
use super::moved::{Closed, Move, MovedRing, moved_ring, side_before};
use super::ring::{is_convex, level_ring, ring_area, rings_gap, side_has_room};
use super::skin::{Beside, WallSkin};
use super::{WALL_SLACK, WallSide};
use crate::budget::{CURVES, step};
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::V3;

/// The least cosine of a side against the path for which its lean alone gives the first guess
const WALL_LEANING: f64 = 0.9;

/// How much thicker the wall may be, as a share of it. Facets need that where a surface folds, and
/// beside a round that has no room left behind it
const WALL_SPARE: f64 = 0.1;

/// The same share between two rings, where more rings can make it better
const WALL_EVEN: f64 = 0.02;

/// The most that may stay of an error when a gap is halved. Otherwise the rings themselves are off,
/// and more of them do not help
const WALL_GAIN: f64 = 0.7;

/// How often sides move as a whole, until it is clear which ones have no room, and how often each
/// point then moves by itself
const WALL_ROUNDS: usize = 2;
const WALL_STEPS: usize = 8;

/// What earlier rounds have done. A ring that stands needs no moving, and so does a gap between two
/// of them
pub(super) struct Progress {
    rings: Vec<Option<WalledRing>>,
    gaps: Vec<WallGap>,
}

#[derive(Clone, Copy)]
enum WallGap {
    /// It stays as it is
    Done,
    /// It is new, and the one that it is half of was this far off
    Halved(f64),
}

impl Progress {
    /// Nothing is done yet
    pub(super) fn start(rings: usize) -> Self {
        Self {
            rings: (0..rings).map(|_| None).collect(),
            gaps: vec![WallGap::Halved(f64::INFINITY); rings - 1],
        }
    }
}

/// What there is of one side of a ring behind a wall, and of the point that it starts at
#[derive(Clone, Copy)]
struct WalledSide {
    /// The wall may be thicker beside the point
    loose: bool,
    /// The side has no room, and its points are one
    gone: bool,
    /// How much thicker the wall is in the middle of the side
    extra: f64,
    /// How far the wall reaches out from the point, if it goes around a sharp corner there. None at
    /// a miter, which lets every wall reach out further
    reach: Option<f64>,
}

/// A ring behind a wall
pub(super) struct WalledRing {
    pub(super) points: Vec<V3>,
    sides: Vec<WalledSide>,
}

impl WalledRing {
    /// The same ring, counted from its point `by`
    fn turned_on(&self, by: usize) -> Self {
        let mut points = self.points.clone();
        let mut sides = self.sides.clone();
        points.rotate_left(by);
        sides.rotate_left(by);
        Self { points, sides }
    }
}

/// How the wall is between two rings
#[derive(Clone, Copy)]
pub(super) struct WalledGap {
    /// How far it is from being even, if more rings would help
    coarse: Option<f64>,
    /// It cannot stay as it is
    pub(super) uneven: bool,
}

impl WalledGap {
    const EVEN: Self = Self {
        coarse: None,
        uneven: false,
    };
}

/// Rings behind a wall
pub(super) struct WalledSweep {
    pub(super) rings: Vec<WalledRing>,
    pub(super) gaps: Vec<WalledGap>,
}

impl WalledSweep {
    /// Halves the gaps that are too long, and keeps the rings that are not beside one. Gives the
    /// rings back if all gaps are fine, or if there would be more than `most` rings
    pub(super) fn finer(
        self,
        stops: &[Station],
        most: usize,
    ) -> Result<(Vec<Station>, Progress), Self> {
        let is_coarse = |k: usize| self.gaps.get(k).is_some_and(|g| g.coarse.is_some());
        let more = self.gaps.iter().filter(|g| g.coarse.is_some()).count();
        if more == 0 || stops.len() + more > most {
            return Err(self);
        }
        let moves: Vec<bool> = (0..stops.len())
            .map(|k| k.checked_sub(1).is_some_and(is_coarse) || is_coarse(k))
            .collect();
        let mut out = Vec::with_capacity(stops.len() + more);
        let (mut rings, mut gaps) = (Vec::new(), Vec::new());
        for (k, (ring, moves)) in self.rings.into_iter().zip(moves).enumerate() {
            out.push(stops[k]);
            rings.push((!moves).then_some(ring));
            let Some(gap) = self.gaps.get(k) else {
                break;
            };
            if let Some(off) = gap.coarse {
                out.push(stops[k].halfway(stops[k + 1]));
                rings.push(None);
                gaps.extend([WallGap::Halved(off); 2]);
            } else {
                gaps.push(WallGap::Done);
            }
        }
        // the first ring of a closed path is also its last one
        let last = rings.len() - 1;
        if rings[0].is_none() || rings[last].is_none() {
            rings[0] = None;
            rings[last] = None;
        }
        Ok((out, Progress { rings, gaps }))
    }
}

/// The rings of an outline along a path
#[derive(Clone, Copy)]
pub(super) struct OldRings<'a> {
    /// They end with the first ring again on a closed path, turned on by `seam` points
    pub(super) rows: &'a [Vec<V3>],
    pub(super) stops: &'a [Station],
    pub(super) seam: Option<usize>,
    pub(super) length: f64,
}

/// What one ring is moved by and measured with
struct Walling<'a> {
    old: OldRings<'a>,
    skin: WallSkin,
    side: WallSide,
    slack: f64,
}

impl OldRings<'_> {
    /// Moves every ring sideways, so that the surface through the new rings keeps its distance to
    /// the old one
    ///
    /// The new rings lie in the planes of the old ones and have as many points. Where a side has no
    /// room left, its points become one. `known` says what an earlier round has done
    pub(super) fn walled(
        self,
        known: Progress,
        side: WallSide,
        tolerance: Tolerance,
    ) -> Result<WalledSweep, SweepError> {
        let along = self.stops.iter().map(|s| s.share * self.length).collect();
        let walling = Walling {
            skin: WallSkin::new(self.rows, along, side, self.seam.is_some()),
            old: self,
            side,
            slack: WALL_SLACK + tolerance.chord,
        };
        let count = self.rows.len() - usize::from(self.seam.is_some());
        let mut rings = Vec::with_capacity(self.rows.len());
        for (k, ring) in known.rings.into_iter().enumerate().take(count) {
            rings.push(match ring {
                Some(ring) => ring,
                None => walling.ring(k)?,
            });
        }
        if let Some(by) = self.seam {
            rings.push(rings[0].turned_on(by));
        }
        let gaps = known
            .gaps
            .iter()
            .zip(rings.windows(2))
            .enumerate()
            .map(|(k, (gap, rings))| match gap {
                WallGap::Done => Ok(WalledGap::EVEN),
                WallGap::Halved(before) => walling.gap(k, &rings[0], &rings[1], *before),
            })
            .collect::<Result<_, _>>()?;
        Ok(WalledSweep { rings, gaps })
    }
}

/// A ring of the outline as its wall sees it, square to the path
struct Level {
    k: usize,
    row: Vec<V3>,
    normal: V3,
    corners: Vec<WallCorner>,
    leans: Vec<Lean>,
}

/// How much further or less far than its lean says each side of a ring moves, at its start and at
/// its end
#[derive(Clone, Copy)]
struct Factor {
    start: f64,
    end: f64,
}

impl Walling<'_> {
    fn along(&self, k: usize) -> f64 {
        in_hundredths(self.old.stops[k].share * self.old.length)
    }

    fn no_room(&self, k: usize) -> SweepError {
        SweepError::NoRoom {
            along: self.along(k),
            wall: self.side.wall(),
        }
    }

    fn uneven(&self, k: usize) -> SweepError {
        SweepError::UnevenWall {
            along: self.along(k),
            wall: self.side.wall(),
        }
    }

    /// Moves ring `k`
    fn ring(&self, k: usize) -> Result<WalledRing, SweepError> {
        let OldRings {
            rows, stops, seam, ..
        } = self.old;
        let (side, wall, slack) = (self.side, self.side.wall(), self.slack);
        // a mitered ring is moved where the piece before the corner goes on, and then slides back
        // into its plane
        let stop = stops[k];
        let turns = stop.is_corner();
        let (row, normal) = level_ring(&rows[k], &stop);
        let n = row.len();
        step(CURVES * n)?;
        let level = Level {
            corners: (0..n)
                .map(|i| WallCorner::new(&row, i, normal, side))
                .collect(),
            leans: wall_leans(rows, stops, seam, k),
            k,
            row,
            normal,
        };
        let mut ring = self.moved(&level).ok_or_else(|| self.no_room(k))?;
        let Level {
            row,
            corners,
            leans,
            ..
        } = &level;
        if turns {
            slide(&mut ring.points, stop.at, normal, normal + stop.after);
        } else {
            self.settle(&mut ring, &level)
                .map_err(|Closed| self.no_room(k))?;
        }
        // what is left has turned over
        let is_right_way = ring_area(&ring.points, normal) > 0.0;
        if !is_right_way {
            return Err(self.no_room(k));
        }
        if !is_convex(row, normal) {
            // each side has been measured to its own face only, and another one can be closer
            let mut level = ring.points.clone();
            if turns {
                slide(&mut level, stop.at, normal, normal);
            }
            if rings_gap(&level, row)? < wall - slack {
                return Err(self.no_room(k));
            }
            // where the wall parts the passage, one part of it vanishes
            let least = leans.iter().fold(1f64, |m, l| m.min(l.start).min(l.end));
            let far = wall / least + slack;
            let is_lost = |i: usize| ring.gone[i] && side_has_room(row, i, normal, side, far);
            if (0..n).any(is_lost) {
                return Err(self.no_room(k));
            }
        }
        if turns && let Some(ways) = corner_ways(rows, seam, k) {
            ring.mitre(&rows[k], &ways, corners, side);
        }
        let mut sides = Vec::with_capacity(n);
        for i in 0..n {
            let j = (i + 1) % n;
            let (from, to) = (ring.points[i], ring.points[j]);
            let gone = ring.gone[i];
            let mut extra = 0.0;
            if !gone && (to - from).len() > SPECK {
                let p = (from + to) * 0.5;
                extra = self.skin.gap(Beside { p, side: i, k }) - wall;
                let around = turns || corners[i].is_open() || corners[j].is_open();
                if extra < -slack || extra > slack + WALL_SPARE * wall && !around {
                    return Err(self.uneven(k));
                }
            }
            sides.push(WalledSide {
                loose: turns || gone || ring.gone[(i + n - 1) % n] || corners[i].is_open(),
                gone,
                extra,
                reach: (!turns && corners[i].is_open()).then(|| (from - rows[k][i]).len()),
            });
        }
        Ok(WalledRing {
            points: ring.points,
            sides,
        })
    }

    /// Moves the sides of ring `k` as a whole. None if nothing is left of it
    ///
    /// The first guess holds for a flat wall. A curved one needs a step or two more
    fn moved(&self, level: &Level) -> Option<MovedRing> {
        let signed = self.side.signed();
        // a side that leans a lot is curved, and would go too far
        let least = |lean: f64| (lean / WALL_LEANING).min(1.0);
        let mut factors: Vec<Factor> = level
            .leans
            .iter()
            .map(|l| Factor {
                start: least(l.start),
                end: least(l.end),
            })
            .collect();
        for round in 1.. {
            let far: Vec<Move> = factors
                .iter()
                .zip(&level.leans)
                .map(|(f, l)| Move {
                    start: signed * f.start / l.start,
                    end: signed * f.end / l.end,
                })
                .collect();
            let ring = moved_ring(&level.row, level.normal, &far)?;
            // past the corner there is no surface to measure to
            if round == WALL_ROUNDS || self.old.stops[level.k].is_corner() {
                return Some(ring);
            }
            let worst = self.corrected(&mut factors, &ring, &far, level);
            if worst <= 0.1 * WALL_SLACK {
                return Some(ring);
            }
        }
        None
    }

    /// Brings the factors closer to what gives the right distance. Gives the most that one was off
    fn corrected(
        &self,
        factors: &mut [Factor],
        ring: &MovedRing,
        far: &[Move],
        level: &Level,
    ) -> f64 {
        let Level {
            k,
            ref row,
            normal,
            ref corners,
            ..
        } = *level;
        let n = row.len();
        let wall = self.side.wall();
        let mut worst = 0f64;
        for i in 0..n {
            let a = (i + n - 1) % n;
            if ring.gone[a] || ring.gone[i] {
                continue;
            }
            let c = corners[i];
            let mut better = |factor: f64, p: V3, side: usize| {
                let gap = self.skin.gap(Beside { p, side, k });
                worst = worst.max((gap / c.further() - wall).abs());
                (factor * wall * c.further() / gap.max(1e-9)).clamp(0.3, 3.0)
            };
            // around the outside of a sharp corner the wall is measured straight out from the old
            // corner
            let place = |way: V3, by: f64| {
                if c.is_open() {
                    row[i] + normal.cross(way).unit() * by
                } else {
                    ring.points[i]
                }
            };
            factors[a].end = better(factors[a].end, place(row[i] - row[a], far[a].end), a);
            factors[i].start = if c.is_smooth() {
                // both sides of a curve move together
                factors[a].end
            } else {
                let p = place(row[(i + 1) % n] - row[i], far[i].start);
                better(factors[i].start, p, i)
            };
        }
        if worst > 0.1 * WALL_SLACK {
            // where sides are gone, the last one before and the first one after meet, and keep to
            // their other ends
            for i in (0..n).filter(|&i| !ring.gone[i]) {
                if ring.gone[(i + n - 1) % n] {
                    factors[i].start = factors[i].end;
                }
                if ring.gone[(i + 1) % n] {
                    factors[i].end = factors[i].start;
                }
            }
        }
        worst
    }

    /// Moves each point within the plane of the ring until it is as far from the old surface as the
    /// wall is thick
    ///
    /// It goes the way in which the distance grows fastest. Where two faces meet, both have a say.
    /// The outside of a sharp corner stays, since the wall there is measured straight out from the
    /// old one. Fails if the walls of two sides close the outline between them
    fn settle(&self, ring: &mut MovedRing, level: &Level) -> Result<(), Closed> {
        let Level {
            k,
            ref row,
            normal,
            ref corners,
            ..
        } = *level;
        let wall = self.side.wall();
        for (i, c) in corners.iter().enumerate() {
            if ring.gone[i] || c.is_open() {
                continue;
            }
            let e = side_before(&ring.gone, i);
            let far = wall * c.further();
            let mut p = ring.points[i];
            for _ in 0..WALL_STEPS {
                let pull = |side| self.skin.pull(Beside { p, side, k }, normal, far);
                let a = pull(i);
                let (step, most) = if self.skin.face_of[e] == self.skin.face_of[i] {
                    (a.alone(), a.miss.abs())
                } else {
                    let b = pull(e);
                    (a.with(b, normal), a.miss.abs().max(b.miss.abs()))
                };
                if most <= 0.1 * WALL_SLACK {
                    break;
                }
                p = p + step * (wall / step.len().max(1e-9)).min(1.0);
            }
            ring.gather(i, p);
        }
        ring.cut_loops(normal, self.side)?;
        ring.drop_turned(row);
        Ok(())
    }

    /// How even the wall is between ring `k` and the next one, where it was off by `before` with
    /// one ring less
    fn gap(
        &self,
        k: usize,
        r: &WalledRing,
        s: &WalledRing,
        before: f64,
    ) -> Result<WalledGap, SweepError> {
        let (wall, slack) = (self.side.wall(), self.slack);
        let n = r.points.len();
        step(CURVES * n)?;
        // how far the wall is from being even, and whether that is too far
        let mut off = 0f64;
        let mut uneven = false;
        for i in 0..n {
            let j = (i + 1) % n;
            let own = [r.sides[i], s.sides[i]];
            // no surface is left there
            if own.iter().all(|s| s.gone) {
                continue;
            }
            let (a, b, c, d) = (r.points[i], r.points[j], s.points[j], s.points[i]);
            let is_calm = !own
                .iter()
                .chain([&r.sides[j], &s.sides[j]])
                .any(|s| s.loose);
            // where a sharp corner grows blunt, the wall around it has to follow. It may stay as it
            // is, but more rings bring it closer
            if let [Some(from), Some(to)] = own.map(|s| s.reach) {
                off = off.max((from - to).abs() - slack - WALL_SPARE * wall);
            }
            let is_short = (a - c).len() <= (b - d).len();
            let centers = [
                a + (if is_short { c } else { b }) + d,
                c + (if is_short { a } else { d }) + b,
            ];
            for center in centers {
                let at = Beside {
                    p: center * (1.0 / 3.0),
                    side: i,
                    k: k + 1,
                };
                let miss = self.skin.gap(at) - wall;
                off = off.max(-slack - miss);
                uneven |= miss < -slack;
                if is_calm {
                    // more rings between two do not help against what is wrong at both
                    let least = (WALL_EVEN * wall).max(own[0].extra).max(own[1].extra);
                    off = off.max(miss - slack - least);
                    uneven |= miss > slack + WALL_SPARE * wall;
                }
            }
        }
        let is_coarse = off > 0.0 && off < WALL_GAIN * before;
        if uneven && !is_coarse {
            return Err(self.uneven(k));
        }
        Ok(WalledGap {
            coarse: is_coarse.then_some(off),
            uneven,
        })
    }
}
