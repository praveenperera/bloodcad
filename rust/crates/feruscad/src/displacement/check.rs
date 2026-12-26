//! The search for a proof or a clash, for parts that stand still and for parts that follow a drive

use std::sync::Arc;

use feruscad_kernel::{
    self as kernel, Affine, Interference, MayTouch, MotionError, MotionReport, PartMove, PartTrack,
    REACH, Solid, Surface, V3, check_budget,
};
use feruscad_units::{Length, Quantity, Volume};

use super::envelope::PlayEnvelope;
use super::evidence::{OffCenterPose, PlayEvidence};
use super::look::Look;
use super::offset::{ALIKE, Offset, placement};
use super::reach::place_at;
use crate::fault::{Fault, FaultCode, Result};

/// Gaps are compared with what was asked for to within this, in mm, as everywhere else
const ROUNDING: f64 = 1e-6;

/// Moving parts that are nearer than this touch, in mm
const TOUCH: f64 = 1e-4;

/// The smallest gap of moving parts is told to within this, in mm
const TOLD: f64 = 0.001;

/// How far a path is off between its places, in mm
const PATH_OFF: f64 = 0.004;

/// How far facets lie inside of a cylinder or a cone, in mm
const ROUND_OFF: f64 = 0.01;

/// The same for shapes that curve both ways
const BALL_OFF: f64 = 0.02;

/// One part of a check
pub(super) struct Body<'a> {
    pub(super) name: &'a str,
    /// Where the drive has it at zero
    pub(super) solid: &'a Arc<Solid>,
    pub(super) track: PartTrack,
    /// The number of its envelope
    play: Option<usize>,
    /// The most that its play moves any of its points, in mm
    shift: f64,
    /// How far its facets are off from its shape, in mm
    shape: f64,
    /// How far the path that it follows is off between its places, in mm
    path: f64,
}

/// A drive with its two ends, and what it counts in
#[derive(Clone, Copy)]
pub(super) struct DriveRange {
    pub(super) ends: [f64; 2],
    pub(super) counted: fn(f64) -> Quantity,
}

/// Parts with play that have to stay apart
pub(super) struct Scene<'a> {
    bodies: Vec<Body<'a>>,
    /// None for parts that stand still
    drive: Option<DriveRange>,
    /// The pairs that may touch or hold together
    bonds: Vec<([usize; 2], MayTouch)>,
    envelopes: &'a [PlayEnvelope],
}

/// Two parts at the place where they come nearest
#[derive(Clone, Copy, Debug)]
pub(super) struct Near {
    /// In mm, and 0 where they meet
    pub(super) gap: f64,
    /// The volume in both, where it is known
    shared: Option<f64>,
    /// Where the drive is then
    pub(super) at: Option<f64>,
    place: V3,
    /// Whether the two move against each other, so that a search over the range found it
    is_moving: bool,
}

impl Near {
    /// The least that the smallest gap can be, in mm. One of parts that stand still is exact
    fn least(self) -> f64 {
        self.gap - if self.is_moving { TOLD } else { 0.0 }
    }

    /// Whether this one is closer, or shares more where both meet
    pub(super) fn is_worse(self, than: Self) -> bool {
        let deep = |near: Self| near.shared.unwrap_or(0.0);
        self.gap < than.gap || self.gap <= than.gap && deep(self) > deep(than)
    }
}

/// What came of two parts in one pose
pub(super) enum Judged {
    /// They keep their gap, and this is the smallest one
    Keeps(Near),
    /// They keep their gap, and nobody can tell how much larger it is
    KeepsSome,
    /// They do not
    Fails(Near),
    /// They go together, and nothing says that they must be apart
    Together,
    Unknown(String),
}

/// A pair without a proof
pub(super) struct Open {
    pub(super) pair: [usize; 2],
    /// As modeled, and none where nobody can tell how large the gap is, even if it is known to be enough
    pub(super) near: Option<Near>,
}

/// A part by its name, with its solid where it is when the drive is at zero, and how it moves
pub(super) type Named<'a> = (&'a str, &'a Arc<Solid>, PartTrack);

/// For each part the number of the envelope that names it. Refuses names that are not there, and a
/// part that is in two envelopes, as nobody knows which of them comes first
pub(super) fn owners(names: &[&str], envelopes: &[PlayEnvelope]) -> Result<Vec<Option<usize>>> {
    if envelopes.is_empty() {
        let reason = "nothing says which part has play";
        return Err(Fault::new(FaultCode::BadCount, "play", reason)
            .hint("check it without play instead, or add an envelope"));
    }
    for name in envelopes.iter().flat_map(PlayEnvelope::parts) {
        if !names.contains(&name) {
            let reason = "a play is about a part that is not there";
            return Err(
                Fault::new(FaultCode::UnknownPart, format!("part {name}"), reason)
                    .hint(format!("the parts are {}", names.join(", "))),
            );
        }
    }
    let owner = |name: &&str| {
        let mut own = (0..envelopes.len()).filter(|&i| envelopes[i].holds(name));
        let first = own.next();
        if own.next().is_some() {
            let reason = "two envelopes say how this part is off";
            return Err(
                Fault::new(FaultCode::NameTaken, format!("part {name}"), reason)
                    .hint("give one envelope both sources"),
            );
        }
        Ok(first)
    };
    names.iter().map(owner).collect()
}

/// How far the facets of a solid can be from its surfaces, in mm
fn shape_error(solid: &Solid) -> f64 {
    let mut is_seen = vec![false; solid.face_count()];
    let mut most = 0.0f64;
    for &face in solid.face_numbers().iter() {
        if std::mem::replace(&mut is_seen[face.index()], true) {
            continue;
        }
        let off = match solid.surface(face) {
            Some(Surface::Flat { .. }) => 0.0,
            Some(Surface::Cylinder { .. } | Surface::Cone { .. }) => ROUND_OFF,
            Some(Surface::Unknown { within, .. }) => within,
            _ => BALL_OFF,
        };
        most = most.max(off + solid.grid_error(face));
    }
    most
}

fn undecided(e: MotionError) -> Result<String> {
    match e {
        MotionError::Shape(e) => Err(Fault::of_shape("play", e)),
        MotionError::Unproven { first, second, .. } => Ok(format!(
            "{first} and {second} stay too close for too long to tell their gap"
        )),
        e => Err(Fault::of_motion::<Length>(e, Length::ZERO)),
    }
}

impl<'a> Scene<'a> {
    /// The parts with their moves. Refuses envelopes as [`owners`] does
    pub(super) fn new(
        parts: Vec<Named<'a>>,
        drive: Option<DriveRange>,
        bonds: Vec<([usize; 2], MayTouch)>,
        envelopes: &'a [PlayEnvelope],
    ) -> Result<Self> {
        let names: Vec<&str> = parts.iter().map(|(name, ..)| *name).collect();
        let owners = owners(&names, envelopes)?;
        let range = drive.map(|d| d.ends);
        let body = |((name, solid, track), play): (Named<'a>, Option<usize>)| {
            let shift = play.map_or(Ok(0.0), |i| {
                envelopes[i].most_shift(solid.points().as_slice(), &track, range)
            })?;
            let path = match track {
                PartTrack::Path(_) => PATH_OFF,
                PartTrack::Moves(_) => 0.0,
            };
            Ok(Body {
                name,
                solid,
                play,
                shift,
                shape: shape_error(solid),
                path,
                track,
            })
        };
        let bodies = parts.into_iter().zip(owners).map(body);
        Ok(Self {
            bodies: bodies.collect::<Result<_>>()?,
            drive,
            bonds,
            envelopes,
        })
    }

    /// Proves the gap for all that the play allows, or looks for a place where it does not hold
    pub(super) fn evidence(&self, gap: Length) -> Result<PlayEvidence> {
        let gap = gap.in_mm();
        let mut open: Vec<Open> = Vec::new();
        let mut least: Option<PlayEvidence> = None;
        let mut unknown: Option<String> = None;
        for pair in self.pairs() {
            in_budget()?;
            let as_modeled = [Offset::NONE; 2];
            let (near, why) = match self.judge(pair, as_modeled, gap)? {
                Judged::Fails(near) => return self.clash(pair, as_modeled, near),
                Judged::Together => continue,
                Judged::Keeps(near) => (Some(near), None),
                Judged::KeepsSome => (None, None),
                Judged::Unknown(why) => (None, Some(why)),
            };
            if why.is_some() && !self.has_play(pair) {
                unknown = unknown.or(why);
                continue;
            }
            match self.proof(pair, near, gap)? {
                None => {
                    unknown = unknown.or(why);
                    open.push(Open { pair, near });
                }
                Some(own) => {
                    if least.as_ref().is_none_or(|l| own.gap() < l.gap()) {
                        least = Some(own);
                    }
                }
            }
        }
        if open.is_empty() && unknown.is_none() {
            let nothing =
                "all of the parts may touch or go together, so there is no gap to compare";
            return Ok(least.unwrap_or_else(|| PlayEvidence::NotProven {
                reason: nothing.into(),
            }));
        }
        self.looked_at(&open, unknown, gap)
    }

    /// Looks at the extreme poses of all pairs without a proof. `unknown` is why nobody can tell about
    /// a pair, whatever its poses are
    pub(super) fn looked_at(
        &self,
        open: &[Open],
        unknown: Option<String>,
        gap: f64,
    ) -> Result<PlayEvidence> {
        // a clash of a pair without a proof says more than anything else
        let mut looks: Vec<Look<'_, '_>> = Vec::new();
        for pair in open {
            let look = Look::over(self, pair, gap)?;
            if let Some((pose, near)) = look.failed {
                return self.clash(pair.pair, pose, near);
            }
            looks.push(look);
        }
        let unknown = unknown.or_else(|| looks.iter_mut().find_map(|l| l.unknown.take()));
        if let Some(reason) = unknown {
            return Ok(PlayEvidence::NotProven { reason });
        }
        let poses_checked: usize = looks.iter().map(|look| look.poses).sum();
        let nearest = looks
            .iter()
            .filter_map(|look| look.worst.map(|(pose, near)| (look.open, pose, near)))
            .min_by(|a, b| a.2.gap.total_cmp(&b.2.gap));
        let Some((
            Open {
                pair,
                near: modeled,
            },
            pose,
            near,
        )) = nearest
        else {
            let reason = if poses_checked == 0 {
                "the play is so small that no pose differs from the model, and its bound takes more than the gap has left"
            } else {
                "the extreme poses have room, and nobody can tell how much"
            };
            return Ok(PlayEvidence::NotProven {
                reason: reason.into(),
            });
        };
        let [first, second] = self.names(*pair);
        Ok(PlayEvidence::Sampled {
            first,
            second,
            nominal_min_gap: modeled.map(|near| Length::mm(near.gap)),
            worst_sampled_gap: Length::mm(near.gap),
            poses_checked,
            worst_pose: self.pose_of(*pair, pose, near.at)?,
            at_drive: self.at_drive(near),
            place: near.place.into(),
        })
    }

    /// The least room that a pair has left for sure, unless that is less than the gap
    fn proof(
        &self,
        pair: [usize; 2],
        near: Option<Near>,
        gap: f64,
    ) -> Result<Option<PlayEvidence>> {
        let [a, b] = pair.map(|i| &self.bodies[i]);
        // without play this is the same question as in every other check, so facets take nothing. Poses
        // that differ by no more than this are one, so a play that small is none either
        let margin = a.shift + b.shift;
        let (margin, shape, path) = if self.has_play(pair) && margin > ALIKE {
            (margin, a.shape + b.shape, a.path + b.path)
        } else {
            (0.0, 0.0, 0.0)
        };
        // parts that move against each other may not even touch, and touch when they are as near as that
        let is_moving = near.map_or(self.drive.is_some(), |near| near.is_moving);
        let least = if is_moving { gap.max(TOUCH) } else { gap };
        let needed = least + margin + shape + path;
        let sure = near.map_or(0.0, Near::least);
        let is_far = near.is_none_or(|near| near.gap >= needed - ROUNDING);
        let nominal = if sure >= needed - ROUNDING {
            sure
        } else if is_far && self.keeps(pair, needed)? {
            needed
        } else {
            return Ok(None);
        };
        let [first, second] = self.names(pair);
        Ok(Some(PlayEvidence::Proven {
            first,
            second,
            nominal_min_gap: Length::mm(nominal),
            max_displacement_margin: Length::mm(margin),
            shape_error: Length::mm(shape),
            path_error: Length::mm(path),
            // the rounding that a gap is compared with can take it below nothing
            proven_min_gap: Length::mm((nominal - margin - shape - path).max(0.0)),
        }))
    }

    /// Whether two parts that move against each other are proven to keep a gap as modeled. One that is out
    /// of reach is not
    fn keeps(&self, pair: [usize; 2], gap: f64) -> Result<bool> {
        let Some(drive) = self.drive else {
            return Ok(false);
        };
        // the play of both can take more than any two places are apart
        if gap > REACH {
            return Ok(false);
        }
        let made = self.motion(drive, pair, [Offset::NONE; 2])?;
        let [a, b] = pair.map(|i| self.bodies[i].name);
        let is_moving = made
            .first_gap(a, b)
            .or_else(|e| undecided(e).map(|_| None))?;
        if is_moving.is_none() {
            return Ok(false);
        }
        match made.check_clearance(gap, TOLD) {
            Ok(()) => Ok(true),
            Err(MotionError::Collision(_) | MotionError::TooClose(_)) => Ok(false),
            Err(e) => undecided(e).map(|_| false),
        }
    }

    /// How two parts are to each other in one pose, over the whole range of the drive
    pub(super) fn judge(&self, pair: [usize; 2], pose: [Offset; 2], gap: f64) -> Result<Judged> {
        let may_touch = self.bond(pair).is_some();
        let Some(drive) = self.drive else {
            return self.judge_still(pair, pose, None, gap, may_touch);
        };
        let [a, b] = pair.map(|i| self.bodies[i].name);
        let mut made = self.motion(drive, pair, pose)?;
        if let Some(MayTouch::UpTo(deep)) = self.bond(pair) {
            made = made
                .with_touching(a, b, deep)
                .map_err(|e| Fault::of_motion::<Length>(e, Length::ZERO))?;
        }
        let is_compared = !may_touch && self.has_play(pair);
        let is_moving = made
            .first_gap(a, b)
            .or_else(|e| undecided(e).map(|_| None))?;
        if is_compared && is_moving.is_none() {
            return self.judge_still(pair, pose, Some(drive.ends[0]), gap, may_touch);
        }
        judge_moving(&made, gap)
    }

    /// The gap of two parts that do not move against each other, with the drive at this value
    fn judge_still(
        &self,
        pair: [usize; 2],
        pose: [Offset; 2],
        at: Option<f64>,
        gap: f64,
        may_touch: bool,
    ) -> Result<Judged> {
        let [a, b] = self.solids(pair, pose, at)?;
        let found = a
            .interference(&b, gap)
            .map_err(|e| Fault::of_inspect("play", e))?;
        let near = |closest: kernel::Closest| Near {
            gap: closest.distance,
            shared: None,
            at,
            place: (closest.first + closest.second) * 0.5,
            is_moving: false,
        };
        Ok(match found {
            Interference::Overlapping(volume) => {
                let closest = a
                    .closest_points(&b)
                    .map_err(|e| Fault::of_shape("play", e.into()))?;
                Judged::Fails(Near {
                    gap: 0.0,
                    shared: Some(volume),
                    ..near(closest)
                })
            }
            _ if may_touch => Judged::Together,
            Interference::Clear(closest) | Interference::Tight(closest) => {
                if closest.distance >= gap - ROUNDING {
                    Judged::Keeps(near(closest))
                } else {
                    Judged::Fails(near(closest))
                }
            }
            Interference::Touching(place) => Judged::Fails(Near {
                gap: 0.0,
                shared: None,
                at,
                place,
                is_moving: false,
            }),
            Interference::Unknown(_) => {
                let [first, second] = self.names(pair);
                Judged::Unknown(format!(
                    "nothing can tell whether {first} and {second} lie inside of each other"
                ))
            }
        })
    }

    /// Two parts of the scene in a pose, as a motion of their own
    pub(super) fn motion(
        &self,
        drive: DriveRange,
        pair: [usize; 2],
        pose: [Offset; 2],
    ) -> Result<kernel::Motion> {
        let of_motion = |e| Fault::of_motion::<Length>(e, Length::ZERO);
        let [from, to] = drive.ends;
        let mut made = kernel::Motion::new(from, to).map_err(of_motion)?;
        for (i, offset) in pair.into_iter().zip(pose) {
            let body = &self.bodies[i];
            // moves after the drive go around with what they move, so that the axes stay right
            let after = placement(offset.after)?;
            made = match &body.track {
                PartTrack::Moves(moves) => {
                    let solid = moved(body.solid, offset.before.then(offset.after))?;
                    let moves: Vec<PartMove> = moves
                        .iter()
                        .map(|m| match *m {
                            PartMove::Turn { around, ratio } => PartMove::Turn {
                                around: kernel::Axis {
                                    through: after.point(around.through),
                                    direction: after.direction(around.direction),
                                },
                                ratio,
                            },
                            PartMove::Slide { along, ratio } => PartMove::Slide {
                                along: after.direction(along),
                                ratio,
                            },
                        })
                        .collect();
                    made.with_part(body.name, solid, &moves)
                }
                PartTrack::Path(path) => {
                    let solid = moved(body.solid, offset.before)?;
                    made.with_path(body.name, solid, path.then(after))
                }
            }
            .map_err(of_motion)?;
        }
        Ok(made)
    }

    /// Two parts in a pose where the drive has them, or as modeled without a drive
    pub(super) fn solids(
        &self,
        pair: [usize; 2],
        pose: [Offset; 2],
        at: Option<f64>,
    ) -> Result<[Arc<Solid>; 2]> {
        let solid = |k: usize| {
            let place = self.place(pair[k], at)?;
            moved(self.bodies[pair[k]].solid, pose[k].around(place))
        };
        Ok([solid(0)?, solid(1)?])
    }

    /// Where the drive has a part
    pub(super) fn place(&self, body: usize, at: Option<f64>) -> Result<Affine> {
        at.map_or(Ok(Affine::IDENTITY), |at| {
            Ok(place_at(&self.bodies[body].track, at)?.map())
        })
    }

    /// The points of a part as it is modeled
    pub(super) fn points(&self, body: usize) -> &[V3] {
        self.bodies[body].solid.points().as_slice()
    }

    pub(super) fn envelope(&self, body: usize) -> Option<&PlayEnvelope> {
        self.bodies[body].play.map(|i| &self.envelopes[i])
    }

    pub(super) fn moves(&self) -> bool {
        self.drive.is_some()
    }

    /// The value from which the drive starts
    pub(super) fn start(&self) -> Option<f64> {
        self.drive.map(|d| d.ends[0])
    }

    /// Whether play moves the two against each other. The parts of one envelope go to the same place
    fn has_play(&self, [a, b]: [usize; 2]) -> bool {
        self.bodies[a].play != self.bodies[b].play
    }

    fn bond(&self, [a, b]: [usize; 2]) -> Option<MayTouch> {
        let own = self
            .bonds
            .iter()
            .find(|(pair, _)| *pair == [a, b] || *pair == [b, a]);
        own.map(|(_, may)| *may)
    }

    /// The pairs that nothing holds together
    fn pairs(&self) -> impl Iterator<Item = [usize; 2]> {
        let count = self.bodies.len();
        (0..count)
            .flat_map(move |i| (i + 1..count).map(move |j| [i, j]))
            .filter(|&pair| self.bond(pair) != Some(MayTouch::Joined))
    }

    fn names(&self, pair: [usize; 2]) -> [String; 2] {
        pair.map(|i| self.bodies[i].name.to_owned())
    }

    fn at_drive(&self, near: Near) -> Option<Quantity> {
        Some((self.drive?.counted)(near.at?))
    }

    fn clash(&self, pair: [usize; 2], pose: [Offset; 2], near: Near) -> Result<PlayEvidence> {
        let [first, second] = self.names(pair);
        Ok(PlayEvidence::Collides {
            first,
            second,
            at_drive: self.at_drive(near),
            off_center_pose: self.pose_of(pair, pose, near.at)?,
            penetration_or_gap: Length::mm(near.gap),
            shared: near.shared.map(Volume::mm3),
            place: near.place.into(),
        })
    }

    /// The pose as a move of each part from where the drive alone has it
    fn pose_of(
        &self,
        pair: [usize; 2],
        pose: [Offset; 2],
        at: Option<f64>,
    ) -> Result<OffCenterPose> {
        let mut told = OffCenterPose::default();
        for (i, offset) in pair.into_iter().zip(pose) {
            let place = self.place(i, at)?;
            let back = placement(place)?.inverse().map();
            let middle = place.point(self.bodies[i].solid.bounds().center());
            told.add(self.bodies[i].name, back.then(offset.around(place)), middle);
        }
        Ok(told)
    }
}

/// Over the whole range, for two parts that move against each other or that may touch
fn judge_moving(made: &kernel::Motion, gap: f64) -> Result<Judged> {
    let near = |a: kernel::Approach| Near {
        gap: a.gap,
        shared: None,
        at: Some(a.value),
        place: a.place,
        is_moving: true,
    };
    let closest = match made.check(TOLD) {
        Ok(MotionReport::Collides(a)) => return Ok(Judged::Fails(near(a))),
        Ok(MotionReport::Clear { closest: None }) => return Ok(Judged::Together),
        Ok(MotionReport::Clear { closest: Some(a) }) => Some(near(a)),
        Err(MotionError::Unproven { .. }) => None,
        Err(e) => return undecided(e).map(Judged::Unknown),
    };
    if let Some(near) = closest {
        if near.gap < gap - ROUNDING {
            return Ok(Judged::Fails(near));
        }
        if near.gap - TOLD >= gap {
            return Ok(Judged::Keeps(near));
        }
    }
    // the smallest gap is too near to the limit, or was not found, and the limit alone takes less
    Ok(match made.check_clearance(gap, TOLD) {
        Ok(()) => closest.map_or(Judged::KeepsSome, Judged::Keeps),
        Err(MotionError::Collision(a) | MotionError::TooClose(a)) => Judged::Fails(near(a)),
        Err(e) => Judged::Unknown(undecided(e)?),
    })
}

fn moved(solid: &Arc<Solid>, by: Affine) -> Result<Arc<Solid>> {
    if by == Affine::IDENTITY {
        return Ok(Arc::clone(solid));
    }
    let moved = solid.moved(by).map_err(|e| Fault::of_shape("play", e))?;
    Ok(Arc::new(moved))
}

/// Many poses can take long, so each of them asks whether there is time left
pub(super) fn in_budget() -> Result<()> {
    check_budget().map_err(|e| Fault::of_shape("play", e))
}
