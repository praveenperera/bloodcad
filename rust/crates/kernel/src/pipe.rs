//! Pipes with several arms and one passage through all of them

use std::f64::consts::TAU;
use std::iter::once;

use crate::curve::MEET;
use crate::edge::{FLAT_EDGE, midway};
use crate::field::Blend;
use crate::ids::{Side, Table};
use crate::path::Loop;
use crate::plane::Direction;
use crate::primitive::{RingOptions, sphere};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::{SweepError, SweepOptions, sweep};
use crate::tolerance::{REACH, SPECK, Tolerance};
use crate::trig::sin_cos;
use crate::vector::{V3, v3};
use crate::walls::Taper;
use crate::wire::{SpaceCurve, Wire};

/// How much a ball is wider than the arms that end in it, in mm. Otherwise the two surfaces would
/// only touch
const BALL_SPARE: f64 = 0.04;

/// The largest loose piece that a round may leave at an open end, in mm³. A printer cannot make one
/// like it
const CRUMB: f64 = 1e-3;

/// How far an edge may be from the surfaces of the two arms that cross in it, in mm
const CROTCH_GAP: f64 = 1e-5;

/// How much of the wall has to stay where a crotch is rounded
const WALL_LEFT: f64 = 0.8;

/// The same for crotches with fillets, which are exact
const WALL_LEFT_BY_FILLETS: f64 = 0.95;

/// Points around a passage at an open end that have to get out of all other arms
const RIM_PLACES: u32 = 24;

/// One arm of a branched pipe
///
/// It is open at both ends of its path, except where an end lies inside another arm. There it joins
/// that one
#[derive(Clone, Debug, PartialEq)]
pub struct PipeArm {
    /// The middle of the passage
    pub path: Wire,
    /// Diameter of the passage
    pub bore: f64,
}

/// How a branched pipe is made
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PipeOptions {
    /// Thickness of the wall around the passage
    pub wall: f64,
    /// How closely facets follow the surface
    pub tolerance: Tolerance,
}

/// Pipe with several arms and one open passage through all of them
///
/// A tee is a straight arm and one that starts on its middle line. A Y has three arms that end in
/// one place. All outsides are joined first and all passages are cut then, so no wall stays inside.
/// Arms that end together meet in a ball as wide as the widest one.
///
/// Fails with `Missed` if an arm does not reach the others, and with `TooLarge` if one is wider than
/// the arm that it starts in. An open end that does not get out of the wall of another arm fails
/// with `Buried`
pub fn branched_pipe(arms: &[PipeArm], options: PipeOptions) -> Result<Solid, SweepError> {
    let parts = PipeParts::new(arms, options)?;
    let outside = joined(&parts.outside.all())?;
    opened(&outside, &joined(&parts.passage.all())?, 0.0)
}

/// The same with rounded crotches, as if a ball of `radius` had been pressed along them from outside
///
/// The passage gets rounds that are wider by the wall, so the wall goes around the crotch as thick
/// as it is elsewhere. A little of it is lost where the rounds of several arms meet, and more where
/// a round reaches the open end of an arm.
///
/// Each crotch is a fillet, which keeps the tolerance. A blend from a grid takes its place where a
/// fillet is refused, as between two pipes of the same width, and where the ball would cut into its
/// own round, as in a sharp crotch. That one stays within about 0.04 mm of a round up to 12 mm, and
/// within a hundredth of the radius of a larger one. Only the tip of a sharp crotch, where the ball
/// does not fit, is further off
///
/// Fails like [`branched_pipe`], and with `TooLarge` if less than four fifths of the wall stay
/// somewhere. Longer arms or a smaller radius help
pub fn rounded_branched_pipe(
    arms: &[PipeArm],
    radius: f64,
    options: PipeOptions,
) -> Result<Solid, SweepError> {
    let is_radius = radius > SPECK && radius <= REACH;
    if !is_radius {
        return Err(SweepError::BadSize);
    }
    let PipeParts { outside, passage } = PipeParts::new(arms, options)?;
    let wall = options.wall;
    let on_outside = Crotch::of(radius, options.tolerance);
    let on_passage = Crotch::of(radius + wall, options.tolerance);
    let mut out = outside.rounded(on_outside, Way::FilletFirst)?;
    let mut inside = passage.rounded(on_passage, Way::FilletFirst)?;
    if !out.has_fillets && !inside.has_fillets {
        return walled(&out.solid, &inside.solid, WALL_LEFT * wall);
    }
    // fillets that do not leave the whole wall are no better than blends
    if let Ok(whole) = walled(&out.solid, &inside.solid, WALL_LEFT_BY_FILLETS * wall) {
        return Ok(whole);
    }
    if out.has_fillets {
        out = outside.rounded(on_outside, Way::Blend)?;
    }
    if inside.has_fillets {
        inside = passage.rounded(on_passage, Way::Blend)?;
    }
    walled(&out.solid, &inside.solid, WALL_LEFT * wall)
}

fn joined(solids: &[&Solid]) -> Result<Solid, SweepError> {
    Ok(Solid::join_all(solids)?)
}

/// Cuts the passage and fails with `TooLarge` if the wall is thinner than `least` somewhere
fn walled(outside: &Solid, passage: &Solid, least: f64) -> Result<Solid, SweepError> {
    let made = opened(outside, passage, CRUMB)?;
    match made.thinnest_wall(Taper::STANDARD)? {
        Some(wall) if wall.size < least => Err(SweepError::TooLarge),
        Some(_) | None => Ok(made),
    }
}

/// Cuts the passage out of the outside, and proves that there is one of each
///
/// Where a round of the passage reaches the open end of an arm, a crumb of the wall can come loose.
/// Pieces up to `crumb` mm³ go
fn opened(outside: &Solid, passage: &Solid, crumb: f64) -> Result<Solid, SweepError> {
    // passages that do not meet would be pipes of their own
    if passage.shell_count() != 1 {
        return Err(SweepError::Missed);
    }
    let made = outside.cut(passage)?.proven()?;
    if made.shell_count() == 1 {
        return Ok(made);
    }
    let mut pieces = made
        .bodies()?
        .into_iter()
        .filter(|piece| piece.volume() > crumb);
    match (pieces.next(), pieces.next()) {
        (Some(whole), None) if whole.shell_count() == 1 => Ok(whole),
        _ => Err(SweepError::Missed),
    }
}

/// How a crotch may be rounded
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// With a fillet where one fits
    FilletFirst,
    /// With a blend from a grid
    Blend,
}

/// The round that goes along a crotch
#[derive(Clone, Copy)]
struct Crotch {
    radius: f64,
    tolerance: Tolerance,
    /// The size of the cells where a blend makes it
    cell: f64,
}

impl Crotch {
    fn of(radius: f64, tolerance: Tolerance) -> Self {
        // a straight cell strays from a round by an eighth of its square over the radius. Half of
        // the tolerance is for that, and small rounds along wide pipes would take many times longer
        // with the cells that a blend picks
        let cell = (4.0 * radius * tolerance.chord)
            .sqrt()
            .clamp(radius / 20.0, radius / 5.0);
        Self {
            radius,
            tolerance,
            cell,
        }
    }

    fn blended(self, p: &Solid, q: &Solid) -> Result<Solid, SweepError> {
        let how = Blend {
            cell: Some(self.cell),
            ..Blend::of(self.radius)
        };
        Ok(p.blend(q, how)?)
    }

    /// Joins two solids and rounds the edges where they cross with a fillet, which is exact to the
    /// tolerance
    ///
    /// There is none for edges that end at a point, as those of two pipes of the same width do
    fn rolled(self, p: &Solid, q: &Solid) -> Option<Solid> {
        let whole = p.union(q).ok()?.proven_made().ok()?;
        let near = [p.nearby(), q.nearby()];
        let is_crotch = |h: Side| {
            if h > whole.pair()[h] || whole.bulge(h) > -FLAT_EDGE {
                return false;
            }
            // a corner in the path of one arm is no crotch
            let middle = midway(whole.corner(h), whole.corner(h.after()));
            near.iter()
                .all(|n| (n.nearest(middle) - middle).len() <= CROTCH_GAP)
        };
        let sides: Vec<Side> = whole.corners().ids().filter(|&h| is_crotch(h)).collect();
        // a crotch that fades out or splits up would only be rounded in part
        let mut meet = Table::filled(whole.points().len(), 0u32);
        for h in sides.iter().flat_map(|&h| [h, h.after()]) {
            meet[whole.corners()[h]] += 1;
        }
        if sides.is_empty() || meet.iter().any(|&n| n != 0 && n != 2) {
            return None;
        }
        whole.rounded_if_room(&sides, self.radius, self.tolerance)
    }
}

/// Joined solids, and whether any of their crotches has a fillet
struct Rounded {
    solid: Solid,
    has_fillets: bool,
}

/// The outsides of all arms, or their passages
#[derive(Default)]
struct PipeRow {
    /// Where arms end together
    balls: Vec<Solid>,
    arms: Vec<Solid>,
}

impl PipeRow {
    fn all(&self) -> Vec<&Solid> {
        self.balls.iter().chain(&self.arms).collect()
    }

    /// Joins them one after another. The balls take part in the first step, since their seams are no
    /// crotches
    fn rounded(&self, crotch: Crotch, way: Way) -> Result<Rounded, SweepError> {
        let all = self.all();
        let (first, others) = all.split_at(self.balls.len() + 1);
        let mut row = Rounded {
            solid: joined(first)?,
            has_fillets: false,
        };
        for &next in others {
            let rolled = match way {
                Way::FilletFirst => crotch.rolled(&row.solid, next),
                Way::Blend => None,
            };
            row = match rolled {
                Some(solid) => Rounded {
                    solid,
                    has_fillets: true,
                },
                None => Rounded {
                    solid: crotch.blended(&row.solid, next)?,
                    ..row
                },
            };
        }
        Ok(row)
    }
}

/// The full outsides and passages
struct PipeParts {
    outside: PipeRow,
    passage: PipeRow,
}

impl PipeParts {
    fn new(arms: &[PipeArm], options: PipeOptions) -> Result<Self, SweepError> {
        let PipeOptions { wall, tolerance } = options;
        if arms.is_empty() {
            return Err(SweepError::Mismatch);
        }
        let is_size = |x: f64| x > SPECK && x <= REACH;
        if !is_size(wall) {
            return Err(SweepError::BadSize);
        }
        for a in arms {
            if !is_size(a.bore) {
                return Err(SweepError::BadSize);
            }
            if a.path.is_closed() {
                return Err(SweepError::BadPath);
            }
        }
        let layout = Layout::new(arms, tolerance)?;
        let mut parts = Self {
            outside: PipeRow::default(),
            passage: PipeRow::default(),
        };
        for Ball { at, radius } in layout.balls()? {
            let ball = |radius| {
                let options = RingOptions {
                    at,
                    tolerance,
                    ..RingOptions::default()
                };
                sphere(radius, options)
            };
            parts.outside.balls.push(ball(radius + wall)?);
            parts.passage.balls.push(ball(radius)?);
        }
        let beyond = wall.min(1.0);
        let along = SweepOptions {
            tolerance,
            ..SweepOptions::default()
        };
        for (i, a) in arms.iter().enumerate() {
            let disc = |radius| Profile::new(Loop::circle(radius)?);
            let passage = layout.longer(i, beyond)?;
            let outside = sweep(&disc(a.bore / 2.0 + wall)?, &a.path, &along)?;
            parts.outside.arms.push(outside);
            let passage = sweep(&disc(a.bore / 2.0)?, &passage, &along)?;
            parts.passage.arms.push(passage);
        }
        // an end that does not get through the wall of another arm would be a passage without an
        // opening
        for (i, end) in layout.ends().filter(|&(i, end)| !layout.is_joined(i, end)) {
            let is_buried = |p: V3| {
                let mut all = parts.outside.balls.iter().chain(&parts.outside.arms);
                all.any(|o| o.winding_at(p).abs() > 0.5)
            };
            if arms[i].rim(end, beyond).any(is_buried) {
                return Err(SweepError::Buried);
            }
        }
        Ok(parts)
    }
}

/// One of the two ends of an arm
#[derive(Clone, Copy, PartialEq, Eq)]
enum ArmEnd {
    First,
    Last,
}

impl ArmEnd {
    const BOTH: [Self; 2] = [Self::First, Self::Last];
}

impl PipeArm {
    fn place(&self, end: ArmEnd) -> V3 {
        match end {
            ArmEnd::First => self.path.first_place(),
            ArmEnd::Last => self.path.last_place(),
        }
    }

    /// The way into the arm at one of its ends
    fn way_in(&self, end: ArmEnd) -> V3 {
        let curves = self.path.curves();
        match end {
            ArmEnd::First => curves[0].velocity(0.0).unit(),
            ArmEnd::Last => curves[curves.len() - 1].velocity(1.0).unit() * -1.0,
        }
    }

    /// Points around the passage at one of its ends, or this far beyond it
    fn rim(&self, end: ArmEnd, beyond: f64) -> impl Iterator<Item = V3> + use<> {
        let way = self.way_in(end);
        let at = self.place(end) - way * beyond;
        let other = if way.z.abs() < 0.9 {
            v3(0.0, 0.0, 1.0)
        } else {
            v3(1.0, 0.0, 0.0)
        };
        let side = way.cross(other).unit();
        let up = way.cross(side);
        let radius = self.bore / 2.0;
        (0..RIM_PLACES).map(move |t| {
            let (s, c) = sin_cos(f64::from(t) / f64::from(RIM_PLACES) * TAU);
            at + side * (c * radius) + up * (s * radius)
        })
    }
}

/// A round place at which arms end together
#[derive(Clone, Copy)]
struct Ball {
    at: V3,
    radius: f64,
}

/// The nearest place of a path to a point
#[derive(Clone, Copy)]
struct NearPath {
    share: f64,
    gap: f64,
}

impl NearPath {
    fn of(points: &[V3], p: V3) -> Self {
        let length = points
            .windows(2)
            .fold(0.0, |sum, w| sum + (w[1] - w[0]).len());
        let mut best = Self {
            share: 0.0,
            gap: f64::INFINITY,
        };
        let mut done = 0.0;
        for w in points.windows(2) {
            let way = w[1] - w[0];
            let t = ((p - w[0]).dot(way) / way.dot(way)).clamp(0.0, 1.0);
            let gap = (p - (w[0] + way * t)).len();
            if gap < best.gap {
                best = Self {
                    share: (done + t * way.len()) / length,
                    gap,
                };
            }
            done += way.len();
        }
        best
    }

    /// Whether the path goes past the point, and does not end beside it
    fn goes_past(self) -> bool {
        self.share > 1e-9 && self.share < 1.0 - 1e-9
    }

    /// The end of the path that is closer
    fn end(self) -> ArmEnd {
        if self.share > 0.5 {
            ArmEnd::Last
        } else {
            ArmEnd::First
        }
    }
}

/// How the arms of a pipe meet
struct Layout<'a> {
    arms: &'a [PipeArm],
    lines: Vec<Vec<V3>>,
    /// Whether the first and the last end of each arm join another one
    joined: Vec<[bool; 2]>,
}

impl<'a> Layout<'a> {
    fn new(arms: &'a [PipeArm], tolerance: Tolerance) -> Result<Self, SweepError> {
        let lines = arms
            .iter()
            .map(|a| a.path.points(tolerance))
            .collect::<Result<_, _>>()?;
        let mut layout = Self {
            arms,
            lines,
            joined: Vec::new(),
        };
        layout.joined = (0..arms.len())
            .map(|i| ArmEnd::BOTH.map(|end| layout.joins(i, end)))
            .collect();
        Ok(layout)
    }

    fn ends(&self) -> impl Iterator<Item = (usize, ArmEnd)> + use<> {
        (0..self.arms.len()).flat_map(|i| ArmEnd::BOTH.map(|end| (i, end)))
    }

    fn others(&self, i: usize) -> impl Iterator<Item = usize> + use<> {
        (0..self.arms.len()).filter(move |&k| k != i)
    }

    fn is_joined(&self, i: usize, end: ArmEnd) -> bool {
        self.joined[i][end as usize]
    }

    /// An end joins another arm if it lies in its passage. Two arms that start in one place and run
    /// the same way share an open end
    fn joins(&self, i: usize, end: ArmEnd) -> bool {
        let own = &self.arms[i];
        self.others(i).any(|k| {
            let other = &self.arms[k];
            let near = NearPath::of(&self.lines[k], own.place(end));
            near.gap < other.bore / 2.0
                && (near.goes_past()
                    || near.gap <= MEET
                        && own.way_in(end).dot(other.way_in(near.end())) < 1.0 - 1e-6)
        })
    }

    /// Whether the flat end of an arm lies in the passages of arms that go past it
    fn is_covered(&self, i: usize, end: ArmEnd) -> bool {
        self.arms[i].rim(end, 0.0).all(|p| {
            self.others(i).any(|k| {
                let near = NearPath::of(&self.lines[k], p);
                let bore = self.arms[k].bore;
                near.goes_past() && near.gap <= bore / 2.0 + 0.001 * bore
            })
        })
    }

    /// The places at which arms end together and no other arm closes them
    fn balls(&self) -> Result<Vec<Ball>, SweepError> {
        let mut balls: Vec<Ball> = Vec::new();
        for (i, end) in self.ends() {
            if !self.is_joined(i, end) || self.is_covered(i, end) {
                continue;
            }
            let at = self.arms[i].place(end);
            let ends_here = |k: &usize| {
                let mut ends = ArmEnd::BOTH.into_iter();
                ends.any(|end| (self.arms[*k].place(end) - at).len() <= MEET)
            };
            let beside: Vec<usize> = self.others(i).filter(ends_here).collect();
            if beside.is_empty() {
                return Err(SweepError::TooLarge);
            }
            if balls.iter().any(|b| (b.at - at).len() <= MEET) {
                continue;
            }
            // arms that end in one place share a ball
            let radius = once(i)
                .chain(beside)
                .fold(0.0, |most: f64, k| most.max(self.arms[k].bore / 2.0));
            balls.push(Ball {
                at,
                radius: radius + BALL_SPARE,
            });
        }
        Ok(balls)
    }

    /// The path of the passage, which goes on past the open ends
    fn longer(&self, i: usize, by: f64) -> Result<Wire, SweepError> {
        let path = &self.arms[i].path;
        let out = |share: f64| path.tangent(share).map(Direction::vector);
        let mut curves = Vec::with_capacity(path.curves().len() + 2);
        if !self.is_joined(i, ArmEnd::First) {
            let to = path.first_place();
            let from = to - out(0.0)? * by;
            curves.push(SpaceCurve::Line { from, to });
        }
        curves.extend_from_slice(path.curves());
        if !self.is_joined(i, ArmEnd::Last) {
            let from = path.last_place();
            let to = from + out(1.0)? * by;
            curves.push(SpaceCurve::Line { from, to });
        }
        Ok(Wire::chained(curves)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitive::{BoxPosition, RoundOptions, block, cylinder};

    #[test]
    fn a_crotch_without_room_for_its_ball_gets_no_fillet() {
        let rod = |radius, height, at, way| {
            let options = RoundOptions {
                at,
                axis: Direction::new(way).unwrap(),
                ..RoundOptions::default()
            };
            cylinder(radius, height, options).unwrap()
        };
        let main = rod(12.0, 120.0, v3(-60.0, 0.0, 0.0), v3(1.0, 0.0, 0.0));
        let square = rod(9.0, 50.0, V3::default(), v3(0.0, 0.0, 1.0));
        let crotch = |radius| Crotch::of(radius, Tolerance::STANDARD);
        let made = crotch(5.0).rolled(&main, &square).unwrap();
        assert!(made.volume() > main.union(&square).unwrap().volume());
        assert!(made.to_mesh().to_solid().is_ok());
        // in the sharp side of an arm that leans by 45 degrees a large ball comes back to where it
        // was
        let slanted = rod(9.0, 50.0, V3::default(), v3(1.0, 0.0, 1.0));
        let made = crotch(5.0).rolled(&main, &slanted).unwrap();
        assert!(made.to_mesh().to_solid().is_ok() && made.shell_count() == 1);
        // the same round as along the edge picked by hand, on both sides of the arm in the plane of
        // both axes
        let whole = main.union(&slanted).unwrap();
        let beside = 9.0 * 2.0_f64.sqrt();
        let places = [12.0 + beside, 12.0 - beside].map(|x| v3(x, 0.0, 12.0));
        let edges = whole.edges_at(&places).unwrap();
        let by_hand = whole.fillet(&edges, 5.0, Tolerance::STANDARD).unwrap();
        assert!((made.volume() - by_hand.volume()).abs() < 1e-3);
        assert!(crotch(7.0).rolled(&main, &slanted).is_none());
    }

    #[test]
    fn a_crumb_that_a_cut_leaves_goes_and_a_larger_piece_is_refused() {
        let cornered = |size, at| block(size, BoxPosition::Corner(at)).unwrap();
        for (size, stays) in [(0.05, true), (0.5, false)] {
            // the cut takes the neck that holds the small cube
            let arm = cornered(v3(2.6, size, size), v3(9.0, 4.0, 4.0));
            let outside = cornered(v3(10.0, 10.0, 10.0), V3::default())
                .union(&arm)
                .unwrap();
            let inside = cornered(v3(1.0, 2.0, 2.0), v3(10.5, 3.0, 3.0));
            let made = opened(&outside, &inside, CRUMB);
            if stays {
                assert_eq!(made.unwrap().shell_count(), 1);
            } else {
                assert_eq!(made.err(), Some(SweepError::Missed));
            }
        }
    }
}
