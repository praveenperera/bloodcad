//! Outlines that follow a path

use std::f64::consts::FRAC_PI_2;

use super::Section;
use super::error::{SweepError, in_hundredths};
use super::frames::{SweepFrame, frame_turns, sweep_frames};
use super::guides::{GuideFit, GuideLines, GuideStop, SweepGuides};
use super::joined::TurnedSections;
use super::laws::{
    GuideGrowth, SizeLaws, SweepLaw, SweepSize, SweepSizes, SweepTwist, check_shares,
};
use super::outline::{SweepChange, SweepOutline};
use super::rings::{RingEnds, Rings, check_walls, shift_of_cut};
use super::stations::{
    LEANING_WAYS, Station, SweepMotion, check_bends, crease_stations, leaning_stations,
    more_stations, pieces_between,
};
use super::wall::{SweepWall, WallSide, capped_ends, closing_ring, rough_wall, walled};
use crate::affine::Affine;
use crate::budget::{Limit, step};
use crate::curve::Curve;
use crate::plane::Direction;
use crate::profile::Profile;
use crate::solid::Solid;
use crate::tolerance::{JOIN, Tolerance};
use crate::vector::{V2, V3, v3};
use crate::wire::Wire;

/// How many places of an even path a guide is measured at, at least
const GUIDE_PLACES: usize = 64;

/// How many rings show whether an outline runs back into itself while its rings lean
const LEANING_PROOF: usize = 24;

/// Straight walls beside a sharp corner stay where they are no further than this many chords from
/// those of rings that lean
const CORNER_CHORDS: f64 = 2.0;

/// What `sweep` does along the path
#[derive(Clone, Debug, PartialEq)]
pub struct SweepOptions {
    /// How the profile turns with the path
    pub frame: SweepFrame,
    /// Sketch y points this way at the start, as nearly as the path allows. Sketch x then points to
    /// the left of the way, seen with this up
    pub up: Direction,
    /// How it turns on top of that
    pub twist: SweepTwist,
    /// How it grows on the way
    pub size: SweepSize,
    /// Leaves only a wall, for ducts and hoses
    pub wall: SweepWall,
    /// How closely facets follow the surface
    pub tolerance: Tolerance,
}

impl Default for SweepOptions {
    fn default() -> Self {
        Self {
            frame: SweepFrame::Steady,
            up: Direction::Z,
            twist: SweepTwist::None,
            size: SweepSize::Same,
            wall: SweepWall::Solid,
            tolerance: Tolerance::STANDARD,
        }
    }
}

/// Moves a profile along a path, with the sketch origin on the path and the profile square to it
///
/// Sharp corners of the path get a miter. A closed path gives a ring without ends. Then the profile
/// has to arrive the way it left, so its size is the same at both ends, and a twist turns it onto
/// itself: any number of full turns, or a third of one for a triangle.
///
/// A bend that is tighter than the profile is wide fails with `TightBend`, which says where it is
/// and which radius works. A wall works for a profile without holes
pub fn sweep(profile: &Profile, path: &Wire, options: &SweepOptions) -> Result<Solid, SweepError> {
    sweep_inner(profile, path, options, false)
}

/// Like [`sweep`], tagging round-wire sweeps with exact open rational NURBS tube halves
pub(crate) fn sweep_round_tube(
    profile: &Profile,
    path: &Wire,
    options: &SweepOptions,
) -> Result<Solid, SweepError> {
    sweep_inner(profile, path, options, true)
}

fn sweep_inner(
    profile: &Profile,
    path: &Wire,
    options: &SweepOptions,
    smooth_round_tube: bool,
) -> Result<Solid, SweepError> {
    let tolerance = options.tolerance;
    // the largest size decides how many facets a curve needs
    let mut laws = options.size.laws()?;
    let mut flat = profile.region(tolerance.shrunk(laws.most()))?;
    if let SizeLaws::Guided { guides, growth } = &laws {
        let sizes = SweepOutline::still(&flat).guided(path, options, guides, *growth)?;
        laws = SizeLaws::Known(sizes);
        flat = profile.region(tolerance.shrunk(laws.most()))?;
    }
    if let Some(outside) = options.wall.outside() {
        let reach = SweepOutline::still(&flat).reach;
        flat = profile.region(tolerance.shrunk(laws.most() + outside / reach))?;
    }
    SweepOutline::still(&flat).swept(
        path,
        options,
        smooth_round_tube && is_round_tube(profile, options),
    )
}

/// Whether `profile` and `options` sweep a centered 4-quarter circle/ellipse without wall, size or
/// twist changes, so its surface can be represented by exact open rational NURBS tube halves
fn is_round_tube(profile: &Profile, options: &SweepOptions) -> bool {
    if !matches!(options.wall, SweepWall::Solid)
        || !matches!(options.size, SweepSize::Same)
        || !matches!(options.twist, SweepTwist::None)
        || profile.loops().len() != 1
    {
        return false;
    }
    let curves = profile.loops()[0].curves();
    if curves.len() != 4 {
        return false;
    }
    let mut axes: Option<(V2, V2)> = None;
    for (i, &c) in curves.iter().enumerate() {
        let Curve::Arc {
            center,
            u,
            v,
            start,
            sweep,
            ..
        } = c
        else {
            return false;
        };
        if center.len() > JOIN
            || (sweep - FRAC_PI_2).abs() > 1e-9
            || (start - i as f64 * FRAC_PI_2).abs() > 1e-9
        {
            return false;
        }
        match axes {
            None => axes = Some((u, v)),
            Some((u0, v0)) if (u - u0).len() <= JOIN && (v - v0).len() <= JOIN => {}
            _ => return false,
        }
    }
    true
}

/// A profile at a share of the way along a path, from 0 to 1
#[derive(Clone, Debug, PartialEq)]
pub struct SweepStop {
    /// The outline and its holes there
    pub profile: Profile,
    /// The share of the way
    pub at: f64,
}

/// Moves along a path while the profile changes from stop to stop
///
/// The stops have to rise from 0 to 1. Outlines join as in [`loft_shaped`](crate::loft_shaped). The
/// path cannot be closed. Twist, size and wall come on top
pub fn sweep_between(
    stops: &[SweepStop],
    path: &Wire,
    change: SweepChange,
    options: &SweepOptions,
) -> Result<Solid, SweepError> {
    if path.is_closed() {
        return Err(SweepError::Mismatch);
    }
    let way: Vec<f64> = stops.iter().map(|s| s.at).collect();
    check_shares(&way)?;
    let allowed = match change {
        SweepChange::Smooth { bulge } => Some(bulge),
        SweepChange::Straight | SweepChange::Eased => None,
    };
    let is_usable = allowed.is_none_or(|bulge| bulge >= 0.0);
    if !is_usable {
        return Err(SweepError::BadSize);
    }
    let sections: Vec<Section> = stops
        .iter()
        .map(|s| Section::at_height(s.profile.clone(), 0.0))
        .collect();
    let mut laws = options.size.laws()?;
    let turned = TurnedSections::new(&sections)?;
    let matched = |size: f64| {
        let tolerance = options.tolerance.shrunk(size);
        let rings = turned.matched(tolerance)?;
        SweepOutline::between(rings, way.clone(), path.length(), change, tolerance)
    };
    let mut outline = matched(laws.most())?;
    if let SizeLaws::Guided { guides, growth } = &laws {
        laws = SizeLaws::Known(outline.guided(path, options, guides, *growth)?);
    }
    // the largest size decides how many facets a curve needs, and a wall around the outside makes
    // it larger
    let size = laws.most() + options.wall.outside().map_or(0.0, |w| w / outline.reach);
    if size > 1.0 {
        outline = matched(size)?;
    }
    let past = allowed.map_or(Ok(None), |bulge| outline.swing_past(bulge))?;
    if let Some(past) = past {
        return Err(SweepError::Bulges {
            at: path.at(past.share)?,
            by: past.by,
        });
    }
    outline.swept(path, options, false)
}

/// Rings along a path, how each stands and how much each has changed
struct Followed<'a> {
    outline: &'a SweepOutline,
    motion: &'a SweepMotion,
    options: &'a SweepOptions,
    closed: bool,
}

impl Followed<'_> {
    /// How the outline stands at every stop
    fn frames(&self, stops: &[Station]) -> Result<Vec<Affine>, SweepError> {
        let o = self.options;
        let mut frames = sweep_frames(stops, self.closed, &o.frame, o.up, o.tolerance)?;
        if self.closed {
            // the last ring is the first one again, so it looks along the way out
            let last = stops.len() - 1;
            let f = frames[last];
            let z = stops[last].after;
            let side = if f.z.dot(z) > 1.0 - 1e-15 {
                f.x
            } else {
                (f.x - z * f.x.dot(z)).unit()
            };
            frames[last] = Affine {
                x: side,
                y: z.cross(side),
                z,
                origin: stops[0].at,
            };
        }
        Ok(frames)
    }

    /// The outline in space at every stop
    fn rows(&self, stops: &[Station]) -> Result<Vec<Vec<V3>>, SweepError> {
        let frames = self.frames(stops)?;
        let SweepSizes { x, y, right, up } = &self.motion.sizes;
        let points = self.outline.point_count();
        let row = |(stop, frame): (&Station, &Affine)| {
            step(points)?;
            let share = stop.share;
            let size = Affine {
                x: v3(x.at(share), 0.0, 0.0),
                y: v3(0.0, y.at(share), 0.0),
                z: v3(0.0, 0.0, 1.0),
                origin: v3(right.at(share), up.at(share), 0.0),
            };
            let place = size
                .then(Affine::turn_z(self.motion.turn.at(share)))
                .then(*frame);
            let mut ring: Vec<V3> = self
                .outline
                .at(share)
                .into_iter()
                .map(|p| place.point(p))
                .collect();
            if stop.is_corner() || stop.leans() {
                slide(&mut ring, stop.at, frame.z, stop.normal());
            }
            Ok(ring)
        };
        stops.iter().zip(&frames).map(row).collect()
    }

    /// The rings of a path with sharp corners, which lean over beside them where the walls are bent
    fn around_corners(&self, square: &RingsAlong, length: f64) -> Result<RingsAlong, SweepError> {
        let chord = self.options.tolerance.chord;
        let (stops, rows) = square;
        let turns = frame_turns(stops, &self.frames(stops)?);
        let made = |clear: f64, leaning: Leaning| {
            let pieces = |a, b, turn| {
                let own = self.motion.leaning_pieces(
                    self.outline,
                    [a, b],
                    turn,
                    self.options.tolerance,
                )?;
                Ok(match leaning {
                    Leaning::Never => None,
                    Leaning::Enough => own,
                    Leaning::Proof => own.map(|n| n.max(LEANING_PROOF)),
                })
            };
            let stops = leaning_stations(stops, rows, &turns, clear, pieces)?;
            let rows = self.rows(&stops)?;
            Ok::<_, SweepError>((stops, rows))
        };
        // neither the tolerance nor a wall may decide where the rings begin to lean, as that would
        // change the outline
        let mut clear = LEANING_WAYS[0];
        let mut proof = made(clear, Leaning::Proof)?;
        for &longer in &LEANING_WAYS[1..] {
            if check_bends(&proof.1, &proof.0, length, 0.0).is_ok() {
                break;
            }
            clear = longer;
            proof = made(clear, Leaning::Proof)?;
        }
        let straight = made(clear, Leaning::Never)?;
        if most_apart(&proof, &straight)? <= CORNER_CHORDS * chord {
            Ok(straight)
        } else {
            made(clear, Leaning::Enough)
        }
    }
}

/// The stops of a path and the outline at each of them
type RingsAlong = (Vec<Station>, Vec<Vec<V3>>);

/// How the rings beside a sharp corner of a path stand
#[derive(Clone, Copy)]
enum Leaning {
    /// Square to the path, with straight walls from the last one to the miter
    Never,
    /// As many lean over as the tolerance asks for
    Enough,
    /// So many that they show all that happens between them
    Proof,
}

/// How far the points of an outline are on their way from where they are in other rings along the
/// same path, at most
fn most_apart((stops, rows): &RingsAlong, (others, places): &RingsAlong) -> Result<f64, Limit> {
    let last = others.len() - 1;
    let mut most = 0f64;
    for (stop, row) in stops.iter().zip(rows) {
        step(4 * row.len())?;
        // a ring that leans has points beside the rings before and after its own piece
        let next = others.partition_point(|s| s.share < stop.share);
        let near = next.saturating_sub(2)..(next + 2).min(last);
        for (i, &p) in row.iter().enumerate() {
            let gap = near.clone().fold(f64::INFINITY, |least, k| {
                let (from, way) = (places[k][i], places[k + 1][i] - places[k][i]);
                let t = ((p - from).dot(way) / way.dot(way)).clamp(0.0, 1.0);
                least.min((p - from - way * t).len())
            });
            most = most.max(gap);
        }
    }
    Ok(most)
}

/// Slides points along a direction into the plane through `at`
pub(super) fn slide(points: &mut [V3], at: V3, along: V3, normal: V3) {
    let slope = along.dot(normal);
    for p in points {
        *p = *p - along * ((*p - at).dot(normal) / slope);
    }
}

/// How many points further each loop of the last ring lies on the first one, if it does
fn seam_shift(outline: &[usize], first: &[V3], last: &[V3], reach: f64) -> Option<Vec<usize>> {
    let slack = JOIN.max(1e-8 * reach);
    let mut start = 0;
    outline
        .iter()
        .map(|&n| {
            let (own, other) = (&first[start..start + n], &last[start..start + n]);
            start += n;
            let fits = |by: &usize| (0..n).all(|i| (other[i] - own[(i + by) % n]).len() <= slack);
            (0..n).find(fits)
        })
        .collect()
}

impl SweepOutline {
    /// The size along the path that guides ask for
    pub(super) fn guided(
        &self,
        path: &Wire,
        o: &SweepOptions,
        guides: &SweepGuides,
        growth: GuideGrowth,
    ) -> Result<SweepSizes, SweepError> {
        let rough = path.stations(self.reach, o.tolerance)?;
        let lines = GuideLines::new(guides, o.tolerance)?;
        // the points of the guide say little about its straight pieces beside a bent path
        let mut even = vec![rough[0]];
        for w in rough.windows(2) {
            let (a, b) = (w[0], w[1]);
            let n = pieces_between(a.share, b.share, GUIDE_PLACES);
            even.extend((1..n).map(|j| a.toward(b, j as f64 / n as f64)));
            even.push(b);
        }
        let marked = lines.stops(&even)?;
        let stops: Vec<Station> = marked.iter().map(|m| m.stop).collect();
        let closed = path.is_closed();
        let frames = sweep_frames(&stops, closed, &o.frame, o.up, o.tolerance)?;
        let turn = o.twist.law(path.length())?;
        let own = lines.reaches(&marked, &frames, &turn, o.tolerance)?;
        let mut across = Vec::with_capacity(stops.len());
        let mut upward = Vec::with_capacity(stops.len());
        for (i, stop) in stops.iter().enumerate() {
            let row = self.at(stop.share);
            let range = |part: fn(&V3) -> f64| {
                let own = row.iter().map(part);
                [
                    own.clone().fold(f64::INFINITY, f64::min),
                    own.fold(f64::NEG_INFINITY, f64::max),
                ]
            };
            let at = |reaches: &Option<Vec<f64>>| reaches.as_ref().map(|r| r[i]);
            across.push(GuideFit::new(
                range(|p| p.x),
                at(&own.left),
                at(&own.right),
            )?);
            upward.push(GuideFit::new(
                range(|p| p.y),
                at(&own.bottom),
                at(&own.top),
            )?);
        }
        let shares: Vec<f64> = stops.iter().map(|s| s.share).collect();
        let law = |fits: &[GuideFit], part: fn(&GuideFit) -> f64| {
            let values: Vec<f64> = fits.iter().map(part).collect();
            guide_law(&shares, &values, &marked, closed)
        };
        let x = law(&across, |f| f.factor)?;
        Ok(SweepSizes {
            y: match growth {
                GuideGrowth::Even => x.clone(),
                GuideGrowth::PerAxis => law(&upward, |f| f.factor)?,
            },
            x,
            right: law(&across, |f| f.shift)?,
            up: law(&upward, |f| f.shift)?,
        })
    }

    /// Follows the path and proves the result
    fn swept(&self, path: &Wire, o: &SweepOptions, round_tube: bool) -> Result<Solid, SweepError> {
        let closed = path.is_closed();
        let length = path.length();
        let side = o.wall.side()?;
        // a hole would have no wall of its own
        if side.is_some() && self.outline.len() != 1 {
            return Err(SweepError::Mismatch);
        }
        let sizes = match o.size.laws()? {
            SizeLaws::Known(sizes) => sizes,
            SizeLaws::Guided { guides, growth } => self.guided(path, o, &guides, growth)?,
        };
        if closed
            && sizes
                .all()
                .iter()
                .any(|l| (l.at(0.0) - l.at(1.0)).abs() > 1e-9)
        {
            return Err(SweepError::BadSize);
        }
        let motion = SweepMotion {
            turn: o.twist.law(length)?,
            sizes,
            guided: o.size.is_guided(),
        };
        let followed = Followed {
            outline: self,
            motion: &motion,
            options: o,
            closed,
        };
        let mut stops = path.stations_with(self, &motion, length, o.tolerance)?;
        let points = self.point_count();
        check_walls(points, stops.len() - 1)?;
        let mut rows = followed.rows(&stops)?;
        let more = more_stations(&stops, &rows, &self.outline, o.tolerance);
        if more.len() > stops.len() {
            check_walls(points, more.len() - 1)?;
            stops = more;
            rows = followed.rows(&stops)?;
        }
        let shift = if closed {
            let found = seam_shift(&self.outline, &rows[0], &rows[rows.len() - 1], self.reach);
            Some(found.ok_or(SweepError::BadAngle)?)
        } else {
            None
        };
        // a wall has a single loop
        let seam = shift.as_ref().map(|by| by[0]);
        if let Some(side) = side {
            // the wall behind a crease leaves its piece here, and not at the far end of it
            let mut creases = motion.creases(closed);
            creases.extend(self.creases());
            let split = crease_stations(&stops, &rows, &creases, side.wall(), seam);
            if split.len() > stops.len() {
                stops = split;
                rows = followed.rows(&stops)?;
            }
        }
        // a wall around the outside needs a wider bend than its passage
        let around = match side {
            Some(WallSide::Outside(w)) => w,
            Some(WallSide::Inside(_)) | None => 0.0,
        };
        let proven = |stops: &[Station], rows: &[Vec<V3>]| {
            if around > 0.0 {
                check_bends(&rough_wall(rows, stops, around)?, stops, length, around)?;
            }
            check_bends(rows, stops, length, 0.0)
        };
        if stops.iter().any(|s| s.is_corner()) {
            (stops, rows) = followed.around_corners(&(stops, rows), length)?;
        }
        proven(&stops, &rows)?;
        let (rings, ends, stops, tube_cardinal) = match side {
            None => {
                let mut rings = Rings {
                    outline: self.outline.clone(),
                    places: rows,
                };
                let (ends, tube_cardinal) = match shift {
                    Some(by) => (joined_ends(&mut rings, &by, o.tolerance)?, None),
                    None => {
                        let n0 = rings.outline[0];
                        let pieces = rings.split_sides(o.tolerance)?;
                        let cardinal = (round_tube && n0 >= 4 && n0.is_multiple_of(4)).then(|| {
                            let q = n0 / 4;
                            [
                                0,
                                pieces[..q].iter().sum(),
                                pieces[..2 * q].iter().sum(),
                                pieces[..3 * q].iter().sum(),
                            ]
                        });
                        (
                            RingEnds::Capped {
                                first: self.first.triangles_split(&pieces)?,
                                last: self.last.triangles_split(&pieces)?,
                            },
                            cardinal,
                        )
                    }
                };
                (rings, ends, stops, tube_cardinal)
            }
            Some(side) => {
                let made = walled(rows, stops, seam, side, length, o.tolerance, |stops| {
                    followed.rows(stops)
                })?;
                let mut rings = made.rings;
                let ends = match made.shift {
                    Some(by) => joined_ends(&mut rings, &by, o.tolerance)?,
                    None => capped_ends(&mut rings, &made.stops, side, length, o.tolerance)?,
                };
                (rings, ends, made.stops, None)
            }
        };
        if let Some(cardinal) = tube_cardinal
            && let Some(solid) = rings
                .solid_round_tube(&ends, &stops, cardinal)
                .map_err(|e| refusal(e, &rings, &stops, side, length))?
        {
            return Ok(solid);
        }
        let ways = path.ways(&stops);
        rings
            .solid_along(&ends, |k| ways[k])
            .map_err(|e| refusal(e, &rings, &stops, side, length))
    }
}

/// Joins the last ring of a closed path to the first one, which it lies on so many points further
fn joined_ends(
    rings: &mut Rings,
    shift: &[usize],
    tolerance: Tolerance,
) -> Result<RingEnds, SweepError> {
    let outline = rings.outline.clone();
    let pieces = rings.split_joined_sides(tolerance, shift)?;
    rings.places.pop();
    let mut start = 0;
    let shift = outline
        .iter()
        .zip(shift)
        .map(|(&n, &by)| {
            let own = &pieces[start..start + n];
            start += n;
            shift_of_cut(own, by)
        })
        .collect();
    Ok(RingEnds::Joined { shift })
}

/// What to say in place of a surface that passes through itself
fn refusal(
    e: SweepError,
    rings: &Rings,
    stops: &[Station],
    side: Option<WallSide>,
    length: f64,
) -> SweepError {
    if !e.is_tangled() {
        return e;
    }
    // walls that meet in one ring leave no single passage
    let closing = side.and_then(|s| Some((s, closing_ring(rings, stops)?)));
    if let Some((side, k)) = closing {
        return SweepError::NoRoom {
            along: in_hundredths(stops[k].share * length),
            wall: side.wall(),
        };
    }
    let shares: Vec<f64> = stops.iter().map(|s| s.share).collect();
    let m = match rings.meeting(&shares) {
        Ok(Some(places)) => places,
        Ok(None) => return e,
        Err(limit) => return limit.into(),
    };
    let along = in_hundredths(m.near * length);
    if let Some(side) = side {
        // the inside of a wall that crosses itself in one place has no room there
        let between = shares.iter().filter(|&&s| s > m.near && s < m.far).count();
        if (m.far - m.near) * length <= side.wall() || between <= 1 {
            return SweepError::UnevenWall {
                along,
                wall: side.wall(),
            };
        }
    }
    SweepError::MeetsItself {
        along,
        other: in_hundredths(m.far * length),
    }
}

/// The law through the values that guides ask for at every stop
fn guide_law(
    shares: &[f64],
    values: &[f64],
    stops: &[GuideStop],
    closed: bool,
) -> Result<SweepLaw, SweepError> {
    let first = values[0];
    // a side without a guide stays as it is, also at the corners of the others
    if values.iter().all(|&v| v == first) {
        return Ok(SweepLaw::even(first, first));
    }
    let law = SweepLaw::with_corners(shares, values, |i| stops[i].corner);
    // the guide is closed as well when its ends agree
    if closed { law.closed() } else { Ok(law) }
}
