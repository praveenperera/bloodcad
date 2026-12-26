//! How far a rigid group goes, and what stops which of its parts

use std::collections::HashSet;

use feruscad_kernel::{MotionError, PartMove};
use feruscad_units::{Angle, Length};

use super::{Missed, PartPlay, Reach, Way};
use crate::fault::{Fault, FaultCode, Result};
use crate::gears::Follow;
use crate::group::RigidGroup;
use crate::motion::{Drive, Pushed, sealed};
use crate::name::Name;
use crate::part::Part;
use crate::place::{Axis, Direction};
use crate::point::Point3;

/// How far a [`RigidGroup`] can go one way
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct GroupPlay<D> {
    /// Until something stops a part of it, and with that all of it. Without a stop, a slide has left all
    /// others behind after so much, and a turn has gone all around
    pub travel: D,
    /// What stops it. None if it comes free
    pub stop: Option<GroupStop>,
}

/// What a [`RigidGroup`] ran into
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct GroupStop {
    /// The name of the part of the group that is stopped first
    pub member: String,
    /// The name of the part that stops it
    pub part: String,
    /// Where the two meet
    pub place: Point3,
}

impl RigidGroup {
    /// How far the group can slide as one before one of the others stops any part of it, such as a carriage
    /// whose pin meets the end of its slot
    ///
    /// Everything starts where it is, and the others stay there. Each part is looked at as in
    /// [`Solid::play_along`](crate::Solid::play_along)
    pub fn play_along(&self, others: &[&Part], way: Direction) -> Result<GroupPlay<Length>> {
        let asked = PartPlay::group_along(self, way, Reach::Free)?;
        self.play(&asked, others, Pushed::along(way))
    }

    /// How far the group can turn as one around an axis before one of the others stops any part of it,
    /// counterclockwise as seen from the tip of the axis
    pub fn play_around(&self, others: &[&Part], axis: impl Into<Axis>) -> Result<GroupPlay<Angle>> {
        let axis = axis.into();
        let asked = PartPlay::group_around(self, axis, Reach::Free)?;
        self.play(&asked, others, Follow::around(axis))
    }

    fn play<D: Drive>(
        &self,
        asked: &PartPlay,
        others: &[&Part],
        way: D::Follow,
    ) -> Result<GroupPlay<D>> {
        let mut parts = self.parts()?;
        parts.extend(others.iter().map(|&part| part.clone()));
        let mut names = HashSet::new();
        if let Some(twice) = parts.iter().find(|part| !names.insert(part.name())) {
            return Err(Fault::new(
                FaultCode::NameTaken,
                format!("part {}", twice.name()),
                format!(
                    "two parts have this name around the rigid group {}",
                    self.name()
                ),
            )
            .hint("leave the parts of the group out of the others"));
        }
        let step = sealed::PerCount::per_count(way);
        let went = asked.went(step, &parts, &[]).map_err(|e| match e {
            Missed::Part(e) => e,
            Missed::Motion(e) => {
                let e = match e {
                    MotionError::Unproven { second, value, .. } => MotionError::Unproven {
                        first: self.name().to_string(),
                        second,
                        value,
                    },
                    e => e,
                };
                Fault::of_motion::<D>(e, Length::ZERO)
            }
        })?;
        // where there is nothing to pass, a slide is free at once and a turn still goes around
        let free = match step {
            PartMove::Slide { .. } => 0.0,
            PartMove::Turn { .. } => 360.0,
        };
        Ok(GroupPlay {
            travel: D::of_count(went.travel.unwrap_or(free)),
            stop: went.stopped.map(|s| GroupStop {
                member: s.who.to_string(),
                part: s.by.to_string(),
                place: s
                    .place
                    .expect("only a press fit stops a part without a place")
                    .into(),
            }),
        })
    }
}

impl PartPlay {
    /// Slides all of a rigid group one way. What stops one of its parts stops all of it
    pub fn group_along(group: &RigidGroup, way: Direction, reach: Reach<Length>) -> Result<Self> {
        Self::of_group(group, |first| Self::along(first, way, reach))
    }

    /// Turns all of a rigid group around an axis, counterclockwise as seen from its tip
    pub fn group_around(
        group: &RigidGroup,
        axis: impl Into<Axis>,
        reach: Reach<Angle>,
    ) -> Result<Self> {
        Self::of_group(group, |first| Self::around(first, axis, reach))
    }

    fn of_group(group: &RigidGroup, of: impl FnOnce(&Part) -> Result<Self>) -> Result<Self> {
        let parts = parts_of(group)?;
        let (first, rest) = parts.split_first().expect("a placed group has a part");
        of(first)?.with(rest)
    }

    /// The same with a rigid group that goes along as a whole
    pub fn with_group(self, group: &RigidGroup) -> Result<Self> {
        self.with(&parts_of(group)?)
    }

    /// The same without a rigid group that was taken out before
    pub fn without_group(self, group: &RigidGroup) -> Result<Self> {
        self.without(&parts_of(group)?)
    }

    /// Fails unless a rigid group goes as a whole, is taken out as a whole or stays as a whole
    pub(crate) fn check_bound(&self, group: &RigidGroup) -> Result<()> {
        let names: Vec<&Name> = group.part_names().collect();
        let state = |name: &Name| (self.going.contains(name), self.taken.contains(name));
        let Some((first, rest)) = names.split_first() else {
            return Ok(());
        };
        let Some(other) = rest.iter().find(|name| state(name) != state(first)) else {
            return Ok(());
        };
        let goes = names.iter().any(|name| self.going.contains(name));
        let (torn, hint) = match self.way {
            _ if !goes => (
                "with only some parts taken out",
                "take out the whole group, with `without_group`",
            ),
            Way::Along(..) => (
                "without all",
                "ask it of the whole group, with `PartPlay::group_along` or `with_group`",
            ),
            Way::Around(..) => (
                "without all",
                "ask it of the whole group, with `PartPlay::group_around` or `with_group`",
            ),
        };
        Err(Fault::new(
            FaultCode::Torn,
            format!("{first}, {other}"),
            format!(
                "how far {} goes is asked {torn} of the rigid group {}, which binds these two together",
                self.part(),
                group.name()
            ),
        )
        .hint(hint))
    }
}

/// The parts of a group as they went in, for whoever only wants to know which they are
fn parts_of(group: &RigidGroup) -> Result<Vec<&Part>> {
    let placed = group.placed()?;
    Ok(placed.into_iter().filter_map(|own| own.part).collect())
}
