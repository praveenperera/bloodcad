//! The skin of a sweep as a smooth surface: rows around the outline and columns along the path

use super::Section;
use super::along::{SweepOptions, SweepStop};
use super::error::SweepError;
use super::frames::{SweepFrame, sweep_frames};
use super::joined::TurnedSections;
use super::laws::{SizeLaws, SweepSize, SweepSizes, SweepTwist, check_shares};
use super::outline::{SweepChange, SweepOutline};
use super::stations::{Station, SweepMotion};
use super::wall::SweepWall;
use crate::affine::Affine;
use crate::budget::{Limit, step};
use crate::bulge::LOFT_BULGE;
use crate::freeform::error::{FreeformError, FreeformErrorKind};
use crate::freeform::mesh::CREASE;
use crate::freeform::net::{Net, Pole, Shares};
use crate::freeform::{
    FreeSurface, GuidedLoftOptions, LineEnds, MOST_SPOTS, broken_poles, stops_after,
};
use crate::path::Loop;
use crate::plane::{Direction, Plane, PlaneName};
use crate::profile::Profile;
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::{V3, v3};
use crate::wire::{SpaceCurve, Wire};
use std::fmt;

/// Between two of its rows the surface leaves the outline by no more than this, in mm
const HOLD: f64 = 0.002;

/// Places closer together than this are one, as a share of the path
const SAME_PLACE: f64 = 1e-7;

/// Places closer than this are the same point from rounding, as a share of the path
const SAME_STOP: f64 = 1e-12;

/// How far before and after a place a bend is measured, as a share of a curve
const BEND_LOOK: f64 = 1e-4;

/// The degree of the columns
const DEGREE: usize = 3;

/// What the skin of a sweep does along the path: the [`SweepOptions`] that change its surface
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceSweepOptions {
    /// How the outline turns with the path
    pub frame: SweepFrame,
    /// Sketch y points this way at the start, as nearly as the path allows. Sketch x then points to
    /// the left of the way, seen with this up
    pub up: Direction,
    /// How it turns on top of that
    pub twist: SweepTwist,
    /// How it grows on the way
    pub size: SweepSize,
    /// How far the walls between different outlines may leave their range, in mm, before any size
    /// or twist
    pub bulge: f64,
    /// How closely a guide or a second path is followed
    pub tolerance: Tolerance,
}

impl Default for SurfaceSweepOptions {
    fn default() -> Self {
        Self {
            frame: SweepFrame::Steady,
            up: Direction::Z,
            twist: SweepTwist::None,
            size: SweepSize::Same,
            bulge: LOFT_BULGE,
            tolerance: Tolerance::STANDARD,
        }
    }
}

impl SurfaceSweepOptions {
    /// The options of the solid with the same surface
    pub fn solid(&self) -> SweepOptions {
        SweepOptions {
            frame: self.frame.clone(),
            up: self.up,
            twist: self.twist.clone(),
            size: self.size.clone(),
            wall: SweepWall::Solid,
            tolerance: self.tolerance,
        }
    }
}

/// Why an outline gives no smooth surface along a path
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SurfaceSweepError {
    /// The path, the stops or what the outline does on its way
    Sweep(SweepError),
    /// The surface through the outlines
    Surface(FreeformError),
}

impl From<SweepError> for SurfaceSweepError {
    fn from(e: SweepError) -> Self {
        Self::Sweep(e)
    }
}

impl From<FreeformError> for SurfaceSweepError {
    fn from(e: FreeformError) -> Self {
        Self::Surface(e)
    }
}

impl From<Limit> for SurfaceSweepError {
    fn from(limit: Limit) -> Self {
        Self::Sweep(limit.into())
    }
}

impl fmt::Display for SurfaceSweepError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sweep(e) => e.fmt(f),
            Self::Surface(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for SurfaceSweepError {}

impl FreeSurface {
    /// The skin of a [`sweep`](crate::sweep()): an outline that follows a path, as a smooth surface
    ///
    /// [`with_thickness`](Self::with_thickness) then makes a wall of it, and
    /// [`filled`](Self::filled) a solid. Rows run around the outline and columns along the path. The
    /// front is outside.
    ///
    /// The path has to be smooth, so give its corners a round with [`Wire::bent`]. A closed path
    /// makes a ring, and then the outline has to arrive as it left. `BadPath` also tells of a frame
    /// that jumps, as `Bending` does where a straight part goes over into a bend. A bend that is too
    /// tight shows when the surface becomes a solid
    pub fn sweep(
        outline: &Loop,
        path: &Wire,
        options: &SurfaceSweepOptions,
    ) -> Result<Self, SurfaceSweepError> {
        let profile = Profile::new(outline.clone()).map_err(SweepError::from)?;
        let stop = |at: f64| SweepStop {
            profile: profile.clone(),
            at,
        };
        swept(&[stop(0.0), stop(1.0)], path, options)
    }

    /// The skin of a [`sweep_between`](crate::sweep_between) with a smooth change: an outline that
    /// changes from stop to stop on its way along a path
    ///
    /// The outlines join as in [`loft`](Self::loft), and holes are left out. The path cannot be
    /// closed. The rest is as in [`sweep`](Self::sweep)
    pub fn sweep_between(
        stops: &[SweepStop],
        path: &Wire,
        options: &SurfaceSweepOptions,
    ) -> Result<Self, SurfaceSweepError> {
        if path.is_closed() {
            return Err(SweepError::Mismatch.into());
        }
        swept(stops, path, options)
    }
}

fn swept(
    stops: &[SweepStop],
    path: &Wire,
    options: &SurfaceSweepOptions,
) -> Result<FreeSurface, SurfaceSweepError> {
    let shares: Vec<f64> = stops.iter().map(|s| s.at).collect();
    check_shares(&shares)?;
    let length = path.length();
    let mut flat = Vec::with_capacity(stops.len());
    let mut sections = Vec::with_capacity(stops.len());
    for s in stops {
        let level = Plane::named(PlaneName::Xy, s.at * length).map_err(SweepError::from)?;
        flat.push(s.profile.loops()[0].on(level));
        sections.push(Section::at_height(s.profile.without_holes(), 0.0));
    }
    let tolerance = options.tolerance;
    let turned = TurnedSections::new(&sections)?;
    let rings = turned.matched(tolerance).map_err(SweepError::from)?;
    let change = SweepChange::Smooth {
        bulge: options.bulge,
    };
    let outline = SweepOutline::between(rings, shares, length, change, tolerance)?;
    let sizes = match options.size.laws()? {
        SizeLaws::Known(sizes) => sizes,
        SizeLaws::Guided { guides, growth } => {
            outline.guided(path, &options.solid(), &guides, growth)?
        }
    };
    let loft = GuidedLoftOptions {
        bulge: options.bulge,
        ..GuidedLoftOptions::default()
    };
    // the straight way that the outlines go here is one that the caller never sees
    let on_path = |e: FreeformError| {
        let share = e.place.map(|p| (p.z / length).clamp(0.0, 1.0));
        let place = share.map(|share| path.at(share)).transpose()?;
        Ok::<_, SweepError>(FreeformError { place, ..e })
    };
    let flat = match FreeSurface::loft(&flat, &loft) {
        Ok(flat) => flat,
        Err(e) => return Err(on_path(e)?.into()),
    };
    let skin = Skin {
        flat,
        path,
        ends: curve_ends(path),
        motion: SweepMotion {
            turn: options.twist.law(length)?,
            sizes,
            guided: options.size.is_guided(),
        },
        options,
    };
    skin.surface(skin.first_marks(&outline)?)
}

/// The length of a path to the end of each of its curves
fn curve_ends(path: &Wire) -> Vec<f64> {
    let mut way = 0.0;
    let ends = path.curves().iter().map(|c| {
        way += c.length();
        way
    });
    ends.collect()
}

/// Outlines that a sweep puts along its path
struct Skin<'a> {
    /// Runs through them as if the path was straight and upright. `motion` comes on top
    flat: FreeSurface,
    path: &'a Wire,
    /// The length of the path to the end of each of its curves
    ends: Vec<f64>,
    motion: SweepMotion,
    options: &'a SurfaceSweepOptions,
}

/// Why a place along the path counts. The later ones are stronger where two lie together
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Cause {
    /// It tests the surface between two rows
    Test,
    /// The surface has a row here, as at both ends and wherever an outline or a law has a stop
    Row,
    /// The same, and two curves of the path meet here
    Joint,
}

/// A place on one of the curves of a path, at `t` from 0 to 1
#[derive(Clone, Copy, Debug)]
struct OnCurve {
    curve: usize,
    t: f64,
}

/// A place along the path that counts for the skin
#[derive(Clone, Copy, Debug)]
struct Mark {
    stop: Station,
    /// On the curve that comes to it
    into: OnCurve,
    /// On the curve that goes on
    on: OnCurve,
    cause: Cause,
}

/// A place and why it counts, before it is found on the path
#[derive(Clone, Copy, Debug)]
struct Wish {
    share: f64,
    cause: Cause,
}

/// The numbers of the marks where the surface has a row
fn rows_of(marks: &[Mark]) -> Vec<usize> {
    (0..marks.len())
        .filter(|&i| marks[i].cause > Cause::Test)
        .collect()
}

/// The turn at a joint of a path, if it is one that a smooth surface can take
fn is_smooth(before: V3, after: V3) -> bool {
    before.dot(after) >= CREASE
}

impl Skin<'_> {
    /// The places to begin with: every stop, and the rings of the solid of the same sweep, so that
    /// nothing hides between two of them
    fn first_marks(&self, outline: &SweepOutline) -> Result<Vec<Mark>, SurfaceSweepError> {
        let curves = self.path.curves();
        for w in curves.windows(2) {
            if !is_smooth(w[0].tangent(1.0).vector(), w[1].tangent(0.0).vector()) {
                return Err(SweepError::BadPath.into());
            }
        }
        if self.path.is_closed() {
            let last = curves.len() - 1;
            if !is_smooth(
                curves[last].tangent(1.0).vector(),
                curves[0].tangent(0.0).vector(),
            ) {
                return Err(SweepError::BadPath.into());
            }
        }
        let length = self.path.length();
        let row = |share: f64| Wish {
            share,
            cause: Cause::Row,
        };
        let mut wishes = vec![row(0.0), row(1.0)];
        let (way, joints) = self.ends.split_last().ok_or(SweepError::BadPath)?;
        wishes.extend(joints.iter().map(|end| Wish {
            share: end / way,
            cause: Cause::Joint,
        }));
        wishes.extend(outline.way.iter().map(|&at| row(at)));
        wishes.extend(self.motion.turn.knots().iter().map(|k| row(k.at)));
        for law in self.motion.sizes.all() {
            // a guide has a knot at every place that was measured
            wishes.extend(law.knots().iter().map(|k| Wish {
                share: k.at,
                cause: if !self.motion.guided || k.is_corner() {
                    Cause::Row
                } else {
                    Cause::Test
                },
            }));
        }
        let own = self.options.tolerance;
        let fine = Tolerance {
            chord: own.chord.min(HOLD),
            step: own.step,
        };
        let rings = self
            .path
            .stations_with(outline, &self.motion, length, fine)?;
        wishes.extend(rings.iter().map(|s| Wish {
            share: s.share,
            cause: Cause::Test,
        }));
        let kept = keep_wishes(wishes, SAME_PLACE.min(0.5 * SPECK / length));
        if kept.len() > MOST_SPOTS / self.flat.net.along {
            return Err(FreeformError::from(FreeformErrorKind::TooFine).into());
        }
        let mut marks = kept
            .into_iter()
            .map(|w| self.mark(w))
            .collect::<Result<Vec<_>, _>>()?;
        if self.path.is_closed() {
            let last = marks.len() - 1;
            let (before, after) = (marks[last].stop.before, marks[0].stop.after);
            marks[0].stop.before = before;
            marks[last].stop.after = after;
        }
        Ok(marks)
    }

    /// Finds a place on the path
    fn mark(&self, wish: Wish) -> Result<Mark, SweepError> {
        step(1)?;
        let Wish { share, cause } = wish;
        let (curves, ends) = (self.path.curves(), &self.ends);
        let left = share * ends[ends.len() - 1];
        if cause == Cause::Joint {
            let mut next = 1;
            while next + 1 < ends.len() && (ends[next - 1] - left).abs() > (ends[next] - left).abs()
            {
                next += 1;
            }
            let before = curves[next - 1].tangent(1.0).vector();
            let after = curves[next].tangent(0.0).vector();
            if !is_smooth(before, after) {
                return Err(SweepError::BadPath);
            }
            return Ok(Mark {
                stop: Station::of_path(curves[next].from_point(), [before, after], share),
                into: OnCurve {
                    curve: next - 1,
                    t: 1.0,
                },
                on: OnCurve {
                    curve: next,
                    t: 0.0,
                },
                cause,
            });
        }
        let i = ends[..ends.len() - 1].partition_point(|&end| end < left);
        let start = if i > 0 { ends[i - 1] } else { 0.0 };
        let on = OnCurve {
            curve: i,
            t: share_of_length(curves[i], left - start, ends[i] - start),
        };
        Ok(Mark {
            stop: stop_at(curves[i], on.t, share),
            into: on,
            on,
            cause,
        })
    }

    /// The same marks with places near every quarter of the way between two rows. A smooth curve can
    /// swing out between two rings even where a straight one is right
    fn with_quarters(&self, marks: &[Mark]) -> Result<Vec<Mark>, SweepError> {
        let mut out = vec![marks[0]];
        let share = |i: usize| marks[i].stop.share;
        for w in rows_of(marks).windows(2) {
            let (from, to) = (w[0], w[1]);
            let (start, step) = (share(from), share(to) - share(from));
            let mut next = 1;
            for (i, &mark) in marks.iter().enumerate().take(to + 1).skip(from + 1) {
                // the quarters that no place came near to before this one
                while next < 4 {
                    let quarter = start + 0.25 * f64::from(next) * step;
                    if share(i) < quarter - step / 16.0 {
                        break;
                    }
                    if i == to || share(i) > quarter + step / 16.0 {
                        out.push(self.mark(Wish {
                            share: quarter,
                            cause: Cause::Test,
                        })?);
                    }
                    next += 1;
                }
                out.push(mark);
            }
        }
        Ok(out)
    }

    /// Puts rows along the path until the surface passes through the outline at every place that
    /// counts
    fn surface(&self, first: Vec<Mark>) -> Result<FreeSurface, SurfaceSweepError> {
        let (net, length) = (&self.flat.net, self.path.length());
        let mut marks = first;
        loop {
            marks = self.with_quarters(&marks)?;
            if marks.len() > MOST_SPOTS / net.along {
                return Err(FreeformError::from(FreeformErrorKind::TooFine).into());
            }
            step(marks.len() * net.along)?;
            let places = self.places(&marks)?;
            let wanted: Vec<Vec<V3>> = marks
                .iter()
                .zip(&places)
                .map(|(mark, place)| {
                    let row = level_poles(net, mark.stop.share * length);
                    row.into_iter().map(|p| place.point(p)).collect()
                })
                .collect();
            let rows = rows_of(&marks);
            let made = self.net(&marks, &rows, &wanted)?;
            let mut fits = true;
            for (piece, w) in rows.windows(2).enumerate() {
                let (from, to) = (w[0], w[1]);
                let start = marks[from].stop.share;
                let way = marks[to].stop.share - start;
                let share = |i: usize| (marks[i].stop.share - start) / way;
                let strays = (from + 1..to).any(|i| {
                    let line = made.line(&Shares::new(DEGREE, piece, share(i)));
                    let gaps = line.value.iter().zip(&wanted[i]);
                    gaps.into_iter().any(|(a, &b)| (a.at - b).len() > HOLD)
                });
                if !strays {
                    continue;
                }
                // no smooth surface goes through a jump
                if way * length < SPECK {
                    return Err(SweepError::BadPath.into());
                }
                let off = |&i: &usize| (share(i) - 0.5).abs();
                let middle = (from + 1..to).min_by(|a, b| off(a).total_cmp(&off(b)));
                if let Some(i) = middle {
                    marks[i].cause = Cause::Row;
                }
                fits = false;
            }
            if fits {
                let mut ends = self.flat.ends;
                if self.path.is_closed() {
                    ends.columns = LineEnds::Ring;
                }
                // columns start anew at each inner joint, so a rate jump there makes a real crease
                let same_place = SAME_PLACE.min(0.5 * SPECK / length);
                let has_creased_joint = rows[1..rows.len() - 1].iter().any(|&i| {
                    marks[i].cause == Cause::Joint
                        && self.has_law_corner_near(marks[i].stop.share, same_place)
                });
                return Ok(FreeSurface {
                    net: made,
                    ends,
                    may_crease: self.flat.may_crease || has_creased_joint,
                });
            }
        }
    }

    /// Whether any size or twist law changes its rate sharply near `share`
    fn has_law_corner_near(&self, share: f64, same_place: f64) -> bool {
        self.motion
            .sizes
            .all()
            .into_iter()
            .chain(std::iter::once(&self.motion.turn))
            .any(|law| {
                law.knots()
                    .iter()
                    .any(|k| k.is_corner() && (k.at - share).abs() <= same_place)
            })
    }

    /// Smooth columns through the rows, each a curve of its own from joint to joint
    fn net(
        &self,
        marks: &[Mark],
        rows: &[usize],
        wanted: &[Vec<V3>],
    ) -> Result<Net, FreeformError> {
        let (flat, length) = (&self.flat.net, self.path.length());
        let share = |i: usize| marks[i].stop.share;
        let steps: Vec<f64> = rows
            .windows(2)
            .map(|w| (share(w[1]) - share(w[0])) * length)
            .collect();
        let last = rows.len() - 1;
        let breaks: Vec<usize> = (0..=last)
            .filter(|&i| i == last || marks[rows[i]].cause == Cause::Joint)
            .collect();
        let up = DEGREE * steps.len() + 1;
        if up > MOST_SPOTS / flat.along {
            return Err(FreeformErrorKind::TooFine.into());
        }
        let mut poles = vec![Pole::NONE; flat.along * up];
        for c in 0..flat.along {
            let way: Vec<V3> = rows.iter().map(|&r| wanted[r][c]).collect();
            let column = broken_poles(&steps, &way, LineEnds::Open, &breaks);
            for (r, p) in column.into_iter().enumerate() {
                poles[r * flat.along + c] = Pole::plain(p);
            }
        }
        Ok(Net {
            poles,
            along: flat.along,
            up,
            degree_up: DEGREE,
            degree_along: flat.degree_along,
            stops_up: stops_after(&steps),
            stops_along: flat.stops_along.clone(),
        })
    }

    /// The frame at every mark
    ///
    /// `sweep_frames` takes a bend from the neighbors of a stop, which are far away and uneven here.
    /// So each stop gets two of its own for `Bending`, on the same curve
    fn frames(&self, marks: &[Mark]) -> Result<Vec<Affine>, SweepError> {
        let o = self.options;
        let framed = |stops: &[Station]| {
            sweep_frames(stops, self.path.is_closed(), &o.frame, o.up, o.tolerance)
        };
        if o.frame != SweepFrame::Bending {
            let stops: Vec<Station> = marks.iter().map(|m| m.stop).collect();
            return framed(&stops);
        }
        let curves = self.path.curves();
        let mut own = Vec::with_capacity(marks.len());
        let mut stops = Vec::with_capacity(3 * marks.len());
        for m in marks {
            let beside = |on: OnCurve, t: f64| stop_at(curves[on.curve], t, m.stop.share);
            if m.into.t > 0.0 {
                stops.push(beside(m.into, (m.into.t - BEND_LOOK).max(0.0)));
            }
            own.push(stops.len());
            stops.push(m.stop);
            if m.on.t < 1.0 {
                stops.push(beside(m.on, (m.on.t + BEND_LOOK).min(1.0)));
            }
        }
        let frames = framed(&stops)?;
        Ok(own.into_iter().map(|i| frames[i]).collect())
    }

    /// Where the flat outline goes at every mark
    fn places(&self, marks: &[Mark]) -> Result<Vec<Affine>, SweepError> {
        let SweepSizes { x, y, right, up } = &self.motion.sizes;
        let place = |(mark, frame): (&Mark, Affine)| {
            let share = mark.stop.share;
            let size = Affine {
                x: v3(x.at(share), 0.0, 0.0),
                y: v3(0.0, y.at(share), 0.0),
                z: v3(0.0, 0.0, 1.0),
                origin: v3(right.at(share), up.at(share), 0.0),
            };
            size.then(Affine::turn_z(self.motion.turn.at(share)))
                .then(frame)
        };
        let frames = self.frames(marks)?;
        let mut out: Vec<Affine> = marks.iter().zip(frames).map(place).collect();
        if self.path.is_closed() {
            let last = out.len() - 1;
            let (a, b) = (out[0], out[last]);
            let reach = self.flat.net.poles[..self.flat.net.along]
                .iter()
                .map(|p| v3(p.at.x, p.at.y, 0.0).len())
                .fold(1.0, f64::max);
            if (a.origin - b.origin).len() + (a.x - b.x).len().max((a.y - b.y).len()) * reach > HOLD
            {
                return Err(SweepError::Mismatch);
            }
            out[last] = a;
        }
        Ok(out)
    }
}

/// Keeps sorted wishes while pinning 0 and 1, spacing rows by at least `same_place`, and keeping
/// any closer stop as a test place so jumps and spikes are still caught
fn keep_wishes(mut wishes: Vec<Wish>, same_place: f64) -> Vec<Wish> {
    struct Kept {
        wish: Wish,
        // stops that came from a Row or Joint stay as test points even when too close to make a row
        must_keep: bool,
    }
    wishes.sort_by(|a, b| {
        a.share
            .total_cmp(&b.share)
            .then_with(|| a.cause.cmp(&b.cause))
    });
    let mut kept: Vec<Kept> = Vec::with_capacity(wishes.len());
    let mut last_row: Option<usize> = None;
    for wish in wishes {
        if wish.cause == Cause::Test {
            let near = kept
                .last()
                .is_some_and(|last| wish.share <= last.wish.share + same_place);
            if !near {
                kept.push(Kept {
                    wish,
                    must_keep: false,
                });
            }
            continue;
        }
        if let Some(r) = last_row {
            let row = kept[r].wish;
            if wish.share <= row.share + SAME_STOP {
                if wish.share == 1.0 {
                    kept[r].wish = wish;
                } else if wish.cause > row.cause {
                    kept[r].wish.cause = wish.cause;
                    if row.share > 0.0 {
                        kept[r].wish.share = wish.share;
                    }
                }
                continue;
            }
            if wish.share <= row.share + same_place {
                if wish.share == 1.0 {
                    // never drop the end of the path; test the stop just before it instead
                    kept[r].wish.cause = Cause::Test;
                    kept.push(Kept {
                        wish,
                        must_keep: true,
                    });
                    last_row = Some(kept.len() - 1);
                } else if kept
                    .last()
                    .is_none_or(|last| wish.share > last.wish.share + SAME_STOP)
                {
                    kept.push(Kept {
                        wish: Wish {
                            share: wish.share,
                            cause: Cause::Test,
                        },
                        must_keep: true,
                    });
                }
                continue;
            }
        }
        let replace = kept
            .last()
            .is_some_and(|last| !last.must_keep && wish.share <= last.wish.share + same_place);
        if replace {
            let last = kept.last_mut().unwrap();
            *last = Kept {
                wish,
                must_keep: true,
            };
        } else {
            kept.push(Kept {
                wish,
                must_keep: true,
            });
        }
        last_row = Some(kept.len() - 1);
    }
    kept.into_iter().map(|k| k.wish).collect()
}

/// The share of a curve at which so much of its length is behind
fn share_of_length(curve: SpaceCurve, behind: f64, length: f64) -> f64 {
    if curve.is_line() || behind <= 0.0 || behind >= length {
        return (behind / length).clamp(0.0, 1.0);
    }
    // the length grows steadily along the curve, so halving finds the place
    let (mut low, mut high) = (0.0, 1.0);
    while high - low > 1e-10 {
        let middle = 0.5 * (low + high);
        if curve.length_between(0.0, middle) < behind {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

fn stop_at(curve: SpaceCurve, t: f64, share: f64) -> Station {
    let heading = curve.tangent(t).vector();
    Station::of_path(curve.at(t), [heading; 2], share)
}

/// The poles of an outline at a height of the flat surface, moved down to the plane of the sketch
fn level_poles(n: &Net, z: f64) -> Vec<V3> {
    let height = |row: usize| n.pole(row, 0).at.z;
    let mut piece = 0;
    while piece + 1 < n.pieces_up() && height((piece + 1) * n.degree_up) <= z {
        piece += 1;
    }
    // rows of one shape stay exactly the same at both ends
    let shares = if z <= height(0) {
        Shares::new(n.degree_up, 0, 0.0)
    } else {
        let (mut low, mut high) = (0.0, 1.0);
        let mut shares = Shares::new(n.degree_up, piece, 0.0);
        for _ in 0..50 {
            let middle = 0.5 * (low + high);
            shares = Shares::new(n.degree_up, piece, middle);
            let at = (0..=n.degree_up).fold(0.0, |sum, i| {
                sum + shares.value[i] * height(piece * n.degree_up + i)
            });
            if at < z {
                low = middle;
            } else {
                high = middle;
            }
        }
        shares
    };
    let line = n.line(&shares).value;
    line.iter().map(|p| v3(p.at.x, p.at.y, 0.0)).collect()
}
