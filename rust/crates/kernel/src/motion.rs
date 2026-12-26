//! Parts that move together, because one drive moves all of them
//!
//! Everything here holds for the whole range of the drive and not only for some places on it. What
//! cannot be proven is an error that says from where on nothing is known

mod drop;
mod error;
mod leg;
mod moves;
mod pair;
mod path;
mod play;
mod rest;
mod ring;
mod search;
mod skin;
mod support;

use std::fmt;
use std::sync::Arc;

use crate::affine::Affine;
use crate::solid::Solid;
use crate::tolerance::REACH;
use crate::vector::{ORIGIN, V3};
use pair::{PartNumber, Together};
use search::{EFFORT, Facets, Near, TOUCH};
use skin::Skin;

pub use error::MotionError;
pub(crate) use moves::map_of;
pub use moves::{PartMove, placement_at, screw_moves};
pub use path::PartPath;
pub use play::{Play, PlayStop, play_of};
pub use rest::PartRest;

/// The accuracy of a smallest gap may lie between these, in mm
const MOST_ACCURACY: f64 = 10.0;

/// Parts are never proven to be in each other by less than this, in mm. The facets of round parts
/// that touch reach into each other by about half as much
const LEAST_DEEP: f64 = 0.02;

/// Gaps are compared with what was asked for to within this, in mm, so that a gap that is modeled as
/// large as the one asked for is enough
const ROUNDING: f64 = 1e-6;

/// How far joined parts may move against each other, in mm. A path is only right to within 0.004 mm
const JOIN_SLIP: f64 = 0.02;

/// Joined parts are looked at in at most this many stretches of the range. Two that make the same
/// moves in the same order need none
const MOST_JOIN_LOOKS: u32 = 1_000_000;

/// How a part of a [`Motion`] follows the drive over the range
#[derive(Clone, Debug)]
pub enum PartTrack {
    /// By all of these, one after the other. Without any, it stays
    Moves(Vec<PartMove>),
    /// From one place to the next
    Path(PartPath),
}

#[derive(Clone, Debug)]
struct MovingPart {
    name: String,
    solid: Arc<Solid>,
    track: PartTrack,
    /// How far the part is from there on top of its moves
    sunk: V3,
}

/// How deep in two parts nothing may meet when they may be in each other by this much, in mm. A
/// little less than half of it, so that something exactly as thin still has something that deep
fn skin_depth(deep: f64) -> f64 {
    deep.max(LEAST_DEEP) * 0.495
}

/// Why two parts may touch
#[derive(Clone, Copy, Debug, PartialEq)]
enum Contact {
    /// They are meant to touch, and may reach so far into each other, in mm
    Touch { deep: f64 },
    /// Something holds them together
    Joined,
}

/// Two parts that may touch
#[derive(Clone, Copy, Debug)]
struct Bond {
    parts: [PartNumber; 2],
    contact: Contact,
}

/// Parts that move together, because one drive moves all of them
///
/// Add every part where it is when the drive is at 0. A hinge has one part that turns and one that
/// stays. For two gears, each turns at its own ratio. A screw turns and slides at once
#[derive(Clone, Debug)]
pub struct Motion {
    from: f64,
    to: f64,
    parts: Vec<MovingPart>,
    bonds: Vec<Bond>,
    /// Most pairs of triangles that one search looks at
    effort: u64,
}

/// One part of a [`Motion`] as it was added
#[derive(Clone, Copy)]
pub struct MotionPart<'a> {
    /// Its name
    pub name: &'a str,
    /// Its shape, where it is when the drive is at 0
    pub solid: &'a Arc<Solid>,
    /// How it moves
    pub track: &'a PartTrack,
}

impl MotionPart<'_> {
    /// Whether it goes along a [`PartPath`], which was only looked at in many places
    pub fn is_on_path(&self) -> bool {
        matches!(self.track, PartTrack::Path(_))
    }
}

/// Without the triangles, which would fill pages
impl fmt::Debug for MotionPart<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} {:?}", self.name, self.track)
    }
}

/// What two parts of a [`Motion`] may do besides staying apart
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MayTouch {
    /// They may be this deep in each other, in mm, which is never less than 0.02
    UpTo(f64),
    /// Something holds them together, and they are not compared
    Joined,
}

/// Where two parts are nearest to each other
#[derive(Clone, Debug, PartialEq)]
pub struct Approach {
    /// The name of one of them
    pub first: String,
    /// The name of the other one
    pub second: String,
    /// In mm, and 0 if they meet
    pub gap: f64,
    /// Where the drive is then
    pub value: f64,
    /// The middle between the two nearest points, with both parts where they are then
    pub place: V3,
}

/// What happens over the whole range of a motion
#[derive(Clone, Debug, PartialEq)]
pub enum MotionReport {
    /// Two parts meet, and this is the first time
    Collides(Approach),
    /// Proven for every position in the range: no parts meet, and none come closer than this by
    /// more than the accuracy. There is no nearest pair if no part moves against another
    Clear {
        /// The nearest pair
        closest: Option<Approach>,
    },
}

impl Motion {
    /// Moves the drive from one value to another, which may also be lower
    pub fn new(from: f64, to: f64) -> Result<Self, MotionError> {
        let is_range = from.abs() <= REACH && to.abs() <= REACH && from != to;
        if !is_range {
            return Err(MotionError::BadRange);
        }
        Ok(Self {
            from,
            to,
            parts: Vec::new(),
            bonds: Vec::new(),
            effort: EFFORT,
        })
    }

    /// Adds a part that follows the drive by all `moves`, one after the other. Without moves, it
    /// stays
    ///
    /// The axis of a later move does not follow the earlier ones. A planet of a gear train turns
    /// around its own axis first, and then around the sun
    pub fn with_part(
        self,
        name: &str,
        solid: impl Into<Arc<Solid>>,
        moves: &[PartMove],
    ) -> Result<Self, MotionError> {
        // a ratio that is no number is refused too
        let is_known = moves.iter().all(|m| m.ratio().abs() <= REACH);
        if !is_known {
            return Err(MotionError::BadRatio);
        }
        self.with(name, solid.into(), PartTrack::Moves(moves.to_vec()))
    }

    /// Adds a part that follows the drive along a path, such as a connecting rod
    ///
    /// The path has to be for the range of this motion. See [`PartPath::new`] for how short a bump
    /// of it may stay unseen
    pub fn with_path(
        self,
        name: &str,
        solid: impl Into<Arc<Solid>>,
        path: PartPath,
    ) -> Result<Self, MotionError> {
        if path.from != self.from || path.to != self.to {
            return Err(MotionError::BadRange);
        }
        self.with(name, solid.into(), PartTrack::Path(path))
    }

    fn with(
        mut self,
        name: &str,
        solid: Arc<Solid>,
        track: PartTrack,
    ) -> Result<Self, MotionError> {
        let name = name.to_owned();
        if self.parts.iter().any(|p| p.name == name) {
            return Err(MotionError::SameName { name });
        }
        self.parts.push(MovingPart {
            name,
            solid,
            track,
            sunk: ORIGIN,
        });
        Ok(self)
    }

    /// Allows two parts to touch or to press on each other
    ///
    /// `deep` is how far they may reach into each other then, in mm, by a press fit or by the
    /// facets of round faces. That is measured by the widest ball in what they share, so something
    /// thinner than `deep` never counts as too deep. Less than 0.02 mm counts as 0.02 mm
    pub fn with_touching(
        mut self,
        first: &str,
        second: &str,
        deep: f64,
    ) -> Result<Self, MotionError> {
        let parts = [self.number(first)?, self.number(second)?];
        let is_size = (0.0..=REACH).contains(&deep);
        if !is_size {
            return Err(MotionError::BadSize);
        }
        self.bonds.push(Bond {
            parts,
            contact: Contact::Touch { deep },
        });
        Ok(self)
    }

    /// Makes two parts one, because a press fit, a screw or glue holds them together
    ///
    /// They are not checked against each other. They have to move the same way to within 0.02 mm over
    /// the whole range, which is proven, and fail with [`MotionError::Torn`] if they do not. The same
    /// way written with other moves can be too long to follow, and is [`MotionError::Unproven`] then
    pub fn with_joined(mut self, first: &str, second: &str) -> Result<Self, MotionError> {
        let parts = [self.number(first)?, self.number(second)?];
        if self.slips(parts)? {
            return Err(MotionError::Torn {
                first: first.to_owned(),
                second: second.to_owned(),
            });
        }
        self.bonds.push(Bond {
            parts,
            contact: Contact::Joined,
        });
        Ok(self)
    }

    pub(crate) fn certification_range(&self) -> [f64; 2] {
        [self.from, self.to]
    }

    /// Its parts, in the order in which they were added
    pub fn parts(&self) -> impl Iterator<Item = MotionPart<'_>> {
        self.parts.iter().map(|p| MotionPart {
            name: &p.name,
            solid: &p.solid,
            track: &p.track,
        })
    }

    /// The pairs of parts that may touch
    pub fn touching(&self) -> impl Iterator<Item = ([&str; 2], MayTouch)> {
        self.pairs().filter_map(|pair| {
            let may = match self.contact(pair)? {
                Contact::Touch { deep } => MayTouch::UpTo(deep.max(LEAST_DEEP)),
                Contact::Joined => MayTouch::Joined,
            };
            Some((pair.map(|i| &*self.part(i).name), may))
        })
    }

    /// Whether a part leaves its place on another one at any time
    ///
    /// Between two looks no corner of the parts gets farther than its speed and the bend of its path
    /// allow, so nothing slips through, however often the parts turn
    fn slips(&self, [i, j]: [PartNumber; 2]) -> Result<bool, MotionError> {
        let both = self
            .part(i)
            .solid
            .bounds()
            .join(self.part(j).solid.bounds());
        let corners = both.corners();
        let (ends, legs) = self.legs(i, j);
        let first = legs.first().map(|leg| leg.frame(0.0, 0.0).map);
        let start = first.unwrap_or(Affine::IDENTITY);
        let mut left = MOST_JOIN_LOOKS;
        for (&[low, high], leg) in ends.array_windows::<2>().zip(&legs) {
            // the middle of each open stretch of the leg, and half of its length
            let mut open = vec![(0.5, if leg.moves() { 0.5 } else { 0.0 })];
            while let Some((middle, half)) = open.pop() {
                let frame = leg.frame(middle, half);
                let mut farthest = 0.0f64;
                for &p in &corners {
                    let there = frame.map.point(p);
                    let off = (there - start.point(p)).len();
                    if off > JOIN_SLIP {
                        return Ok(true);
                    }
                    farthest = farthest.max(off + frame.speed(there) * half + frame.bend(p, 0.0));
                }
                if farthest <= JOIN_SLIP {
                    continue;
                }
                left -= 1;
                if left == 0 {
                    let name = |i| self.part(i).name.clone();
                    return Err(MotionError::Unproven {
                        first: name(i),
                        second: name(j),
                        value: self.value(low + (high - low) * middle),
                    });
                }
                let half = half / 2.0;
                open.extend([(middle + half, half), (middle - half, half)]);
            }
        }
        Ok(false)
    }

    /// The gap between two parts where the drive starts, 0 if they meet or one is inside of the
    /// other, or `None` when they do not move against each other
    ///
    /// It takes far less than [`Motion::check`], whose smallest gap is never larger by more than
    /// the accuracy
    pub fn first_gap(&self, first: &str, second: &str) -> Result<Option<f64>, MotionError> {
        let (i, j) = (self.number(first)?, self.number(second)?);
        if !self.legs(i, j).1.iter().any(|l| l.moves()) {
            return Ok(None);
        }
        let one = self.part(i).solid.moved(self.pose(i, 0.0))?;
        let two = self.part(j).solid.moved(self.pose(j, 0.0))?;
        Ok(Some(one.gap_to(&two)?.unwrap_or(0.0)))
    }

    /// Finds the first collision, or else the smallest gap, over the whole range
    ///
    /// Nothing slips between two positions: the check bounds how far the parts can come towards
    /// each other between them, and looks closer until that is less than their gap. Parts that come
    /// nearer than 0.0001 mm touch, and touching counts as meeting. A gap within the last tenth of
    /// that may count as either. The gap is that of the facets, and is right to within `accuracy`
    /// mm, which has to be 0.0001 to 10
    ///
    /// Two parts that do not move against each other may touch, as they may be joined. They only
    /// meet if they share a volume. An overlap in which no ball of 0.02 mm fits may count as contact
    ///
    /// Two parts that may touch meet where they go deeper into each other than they may. That is
    /// proven for the whole range too, also when they stand still or move alike, and no gap is told
    /// for them
    pub fn check(&self, accuracy: f64) -> Result<MotionReport, MotionError> {
        self.closest(accuracy, f64::INFINITY)
    }

    /// Proves that all parts that move against each other keep `clearance` mm apart over the whole
    /// range, and that no others share a volume
    ///
    /// Only 0.000001 mm for rounding are left out of the clearance. One of 0.0001 mm or less asks
    /// that no parts touch, as in [`Motion::check`]. The facets of round parts lie up
    /// to 0.01 mm inside of them, and those of balls and rings up to 0.02 mm, so gaps around those are
    /// that much off. A gap that is too small is told to within `accuracy` mm
    pub fn check_clearance(&self, clearance: f64, accuracy: f64) -> Result<(), MotionError> {
        let is_size = (0.0..=REACH).contains(&clearance);
        if !is_size {
            return Err(MotionError::BadSize);
        }
        match self.closest(accuracy, (clearance - ROUNDING).max(0.0))? {
            MotionReport::Collides(a) => Err(MotionError::Collision(a)),
            MotionReport::Clear { closest: Some(a) } => Err(MotionError::TooClose(a)),
            MotionReport::Clear { closest: None } => Ok(()),
        }
    }

    /// Proves that all parts that move against each other keep `gap` mm apart over the whole range,
    /// and tells one that is too small to within a tenth of it
    pub fn check_gap(&self, gap: f64) -> Result<(), MotionError> {
        self.check_clearance(gap, (gap / 10.0).clamp(0.001, 1.0))
    }

    /// The first collision, or else the smallest gap if one is below `limit`. That limit is right to 1e-9 mm
    pub(crate) fn closest(&self, accuracy: f64, limit: f64) -> Result<MotionReport, MotionError> {
        let is_size = (TOUCH..=MOST_ACCURACY).contains(&accuracy);
        if !is_size {
            return Err(MotionError::BadSize);
        }
        let facets = self.facets();
        let mut collision = None;
        let mut closest: Option<Approach> = None;
        // a later pair only matters if it meets sooner, or if nothing meets and it comes closer
        let mut until = 1.0;
        for [i, j] in self.pairs() {
            let pair = self.together([i, j], [&facets[i.0], &facets[j.0]]);
            match self.contact([i, j]) {
                Some(Contact::Joined) => continue,
                Some(Contact::Touch { deep }) => {
                    if let Some(meets) = self.sink([i, j], &pair, deep, until)? {
                        until = meets.share;
                        collision = Some(self.approach([i, j], meets));
                    }
                    continue;
                }
                None => {}
            }
            let mut near = None;
            if collision.is_none() {
                near = pair.overlap()?;
                // no gap below that counts, only a contact does, and that has a search of its own
                if near.is_none() && limit > TOUCH {
                    let known = closest.as_ref().map_or(f64::INFINITY, |c| c.gap);
                    near = pair.nearest(accuracy, known, limit)?;
                    let Some(n) = near else { continue };
                    if !n.touches() {
                        closest = Some(self.approach([i, j], n));
                        continue;
                    }
                }
            }
            let mut first = pair.first_contact(until)?;
            // two parts that were seen to meet never count as clear
            if first.is_none() && collision.is_none() {
                first = near.map(|n| Near { gap: 0.0, ..n });
            }
            if let Some(meets) = first {
                until = meets.share;
                collision = Some(self.approach([i, j], meets));
            }
        }
        Ok(match collision {
            Some(c) => MotionReport::Collides(c),
            None => MotionReport::Clear { closest },
        })
    }

    /// Where two parts that move against each other are first in each other by more than their
    /// contact allows
    fn sink(
        &self,
        parts: [PartNumber; 2],
        pair: &Together<'_>,
        deep: f64,
        until: f64,
    ) -> Result<Option<Near>, MotionError> {
        let [mut one, mut two] = parts.map(|i| Skin::of(&self.part(i).solid, skin_depth(deep)));
        pair.first_sink([&mut one, &mut two], [0.0, until])
    }

    /// The first place at which two parts are in each other by more than `deep`, however much they
    /// touch, or a proof that they never are
    ///
    /// This is for parts that lie on each other or slide along each other, for which
    /// [`Motion::check`] only finds that they touch. `deep` is the diameter of a ball in what both
    /// share, in mm, from 0.02 on. One that is up to a tenth smaller can count too
    pub fn sinks(
        &self,
        first: &str,
        second: &str,
        deep: f64,
    ) -> Result<Option<Approach>, MotionError> {
        let parts = [self.number(first)?, self.number(second)?];
        let is_size = (LEAST_DEEP..=REACH).contains(&deep) && parts[0] != parts[1];
        if !is_size {
            return Err(MotionError::BadSize);
        }
        let facets = parts.map(|i| Facets::of(&self.part(i).solid));
        let pair = self.together(parts, [&facets[0], &facets[1]]);
        let sink = self.sink(parts, &pair, deep, 1.0)?;
        Ok(sink.map(|near| self.approach(parts, near)))
    }

    /// Every pair of parts that meets, with the first time that it does
    ///
    /// [`Motion::check`] stops at the first pair of all, and this one looks at each pair on its own
    pub fn collisions(&self) -> Result<Vec<Approach>, MotionError> {
        let facets = self.facets();
        let mut out = Vec::new();
        for [i, j] in self.pairs() {
            let pair = self.together([i, j], [&facets[i.0], &facets[j.0]]);
            let meets = match self.contact([i, j]) {
                Some(Contact::Joined) => continue,
                Some(Contact::Touch { deep }) => self.sink([i, j], &pair, deep, 1.0)?,
                None => pair.first_contact(1.0)?,
            };
            if let Some(meets) = meets {
                out.push(self.approach([i, j], meets));
            }
        }
        Ok(out)
    }

    fn facets(&self) -> Vec<Facets> {
        self.parts.iter().map(|p| Facets::of(&p.solid)).collect()
    }

    /// All pairs of parts
    fn pairs(&self) -> impl Iterator<Item = [PartNumber; 2]> + use<> {
        let count = self.parts.len();
        (0..count).flat_map(move |i| (i + 1..count).map(move |j| [i, j].map(PartNumber)))
    }

    fn part(&self, i: PartNumber) -> &MovingPart {
        &self.parts[i.0]
    }

    fn number(&self, name: &str) -> Result<PartNumber, MotionError> {
        let at = self.parts.iter().position(|p| p.name == name);
        at.map(PartNumber).ok_or_else(|| MotionError::NoSuchPart {
            name: name.to_owned(),
        })
    }

    fn may_touch(&self, parts: [PartNumber; 2]) -> bool {
        self.contact(parts).is_some()
    }

    /// Why two parts may touch, by the bond that allows the most
    fn contact(&self, parts: [PartNumber; 2]) -> Option<Contact> {
        let own = self.bonds.iter().filter(|b| b.is_of(parts));
        own.map(|b| b.contact).reduce(|a, b| match (a, b) {
            (Contact::Touch { deep }, Contact::Touch { deep: other }) => Contact::Touch {
                deep: deep.max(other),
            },
            _ => Contact::Joined,
        })
    }

    fn value(&self, share: f64) -> f64 {
        self.from + (self.to - self.from) * share
    }

    fn share(&self, value: f64) -> f64 {
        (value - self.from) / (self.to - self.from)
    }

    /// Where a part is at a share of the range
    fn pose(&self, i: PartNumber, share: f64) -> Affine {
        let p = self.part(i);
        let there = match &p.track {
            PartTrack::Moves(moves) => map_of(moves, self.value(share)),
            PartTrack::Path(path) => path.at(share),
        };
        there.then(Affine::shift(p.sunk))
    }

    fn approach(&self, [i, j]: [PartNumber; 2], near: Near) -> Approach {
        Approach {
            first: self.part(i).name.clone(),
            second: self.part(j).name.clone(),
            gap: near.gap,
            value: self.value(near.share),
            // the search looks at the first part from the second one
            place: self.pose(j, near.share).point(near.place),
        }
    }
}

impl Bond {
    fn is_of(self, [i, j]: [PartNumber; 2]) -> bool {
        self.parts == [i, j] || self.parts == [j, i]
    }
}

#[cfg(test)]
mod tests;
