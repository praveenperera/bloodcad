//! What a check with play found out, and how sure that is

use std::fmt;

use feruscad_kernel::{Affine, V3};
use feruscad_units::{Angle, Length, Quantity, Volume};

use super::offset::turn_of;
use crate::fault::{Fault, FaultCode, FaultPlace};
use crate::motion::rough;
use crate::place::{Direction, Move};
use crate::point::Point3;
use crate::report::{Answer, Basis, Limits, Subject, Verdict};
use crate::text::{place_text, tidy, way_text};

/// Shifts below this are rounding, in mm
const SPECK: f64 = 1e-9;

/// How one part is off in an [`OffCenterPose`]
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PartOffset {
    /// The name of the part
    pub part: String,
    /// How far the middle of its box is off
    pub shift: Point3,
    /// The direction that it turned around, counterclockwise as seen from the tip
    pub turn_axis: Option<Direction>,
    /// How far it turned
    pub turn: Angle,
    /// The move that takes the part from where the drive alone has it to where it is
    pub place: Move,
}

/// Where the parts with play are, against where they are modeled
///
/// All of it is in the coordinates of the finished object at the same place of the drive. A part that
/// is not in the list is right where it is modeled
#[derive(Clone, Debug, PartialEq, Default)]
#[non_exhaustive]
pub struct OffCenterPose {
    /// The parts that are off
    pub parts: Vec<PartOffset>,
}

impl OffCenterPose {
    /// Whether every part is right where it is modeled, so that play has nothing to do with it
    pub fn is_as_modeled(&self) -> bool {
        self.parts.is_empty()
    }

    /// Adds a part, unless it is where it was modeled
    pub(super) fn add(&mut self, name: &str, by: Affine, middle: V3) {
        let shift = by.point(middle) - middle;
        let turned = turn_of(by);
        if shift.len() <= SPECK && turned.is_none() {
            return;
        }
        self.parts.push(PartOffset {
            part: name.to_owned(),
            shift: shift.into(),
            turn_axis: turned.map(|(way, _)| Direction(way)),
            turn: Angle::degrees(turned.map_or(0.0, |(_, degrees)| degrees)),
            place: Move(by),
        });
    }
}

impl fmt::Display for OffCenterPose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_as_modeled() {
            return write!(f, "all parts where they are modeled");
        }
        let parts: Vec<String> = self.parts.iter().map(ToString::to_string).collect();
        write!(f, "{}", parts.join(" and "))
    }
}

impl fmt::Display for PartOffset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} shifted by {} mm",
            self.part,
            place_text(self.shift.into())
        )?;
        self.turn_axis.map_or(Ok(()), |axis| {
            let turn = Angle::degrees(tidy(self.turn.in_degrees()));
            write!(f, " and turned by {turn} around {}", way_text(axis.0))
        })
    }
}

/// How a clearance with play came out, and what that rests on
///
/// Only [`Proven`](Self::Proven) says that the gap holds. A list of places that all have room is never
/// taken for a proof
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum PlayEvidence {
    /// The gap holds for every place that the play allows, over the whole range of the drive
    #[non_exhaustive]
    Proven {
        /// One part of the pair with the least room left
        first: String,
        /// The other one
        second: String,
        /// No smaller gap is between the two where they are modeled, over the whole range
        nominal_min_gap: Length,
        /// The most that the play of both together takes from it
        max_displacement_margin: Length,
        /// How far the facets of the two can lie inside of their round shapes. It is zero where
        /// neither of them moves against the other by play
        shape_error: Length,
        /// How far the two can be off the paths that they follow. It is zero for parts that follow none,
        /// and where the one above is
        path_error: Length,
        /// What is left, which is what the first one is without the other three
        proven_min_gap: Length,
    },
    /// Every place that was looked at has room, and the bound on all others is too wide to tell. This
    /// is no proof
    #[non_exhaustive]
    Sampled {
        /// One part of the pair that came closest
        first: String,
        /// The other one
        second: String,
        /// The smallest gap between the two where they are modeled, over the whole range. None where it
        /// is only known to be no less than what was asked for
        nominal_min_gap: Option<Length>,
        /// The smallest gap at any of the places, as far as it could be told. Where it could not, it is
        /// no less than what was asked for
        worst_sampled_gap: Length,
        /// How many places were looked at, for all pairs that have no proof
        poses_checked: usize,
        /// Where the parts are at the smallest gap
        worst_pose: OffCenterPose,
        /// Where the drive is then, if the parts have one
        at_drive: Option<Quantity>,
        /// The middle between the two nearest points there
        place: Point3,
    },
    /// Here the parts meet, or come closer than they may. The play allows it, so the gap does not hold
    #[non_exhaustive]
    Collides {
        /// One of the two parts
        first: String,
        /// The other one
        second: String,
        /// Where the drive is, if the parts have one
        at_drive: Option<Quantity>,
        /// Where the parts are
        off_center_pose: OffCenterPose,
        /// The gap that is left between them, and zero where they meet
        penetration_or_gap: Length,
        /// What they share, where that is known
        shared: Option<Volume>,
        /// The middle between their nearest points, or a place where they meet
        place: Point3,
    },
    /// Nobody can tell
    #[non_exhaustive]
    NotProven {
        /// What was in the way, for a person to read
        reason: String,
    },
}

impl PlayEvidence {
    /// What it means for the gap. [`Verdict::Holds`] is only for what is proven
    pub fn verdict(&self) -> Verdict {
        match self {
            Self::Proven { .. } => Verdict::Holds(Basis::Proof),
            Self::Collides { .. } => Verdict::Fails(Basis::Sampled),
            Self::Sampled { .. } | Self::NotProven { .. } => Verdict::NotClear,
        }
    }

    /// The name of its kind in reports: `proven`, `sampled`, `collides` or `not-proven`
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Proven { .. } => "proven",
            Self::Sampled { .. } => "sampled",
            Self::Collides { .. } => "collides",
            Self::NotProven { .. } => "not-proven",
        }
    }

    /// The gap that it is about
    pub fn gap(&self) -> Option<Length> {
        match self {
            Self::Proven { proven_min_gap, .. } => Some(*proven_min_gap),
            Self::Sampled {
                worst_sampled_gap, ..
            } => Some(*worst_sampled_gap),
            Self::Collides {
                penetration_or_gap, ..
            } => Some(*penetration_or_gap),
            Self::NotProven { .. } => None,
        }
    }

    /// The place that shows it
    pub fn place(&self) -> Option<Point3> {
        match self {
            Self::Sampled { place, .. } | Self::Collides { place, .. } => Some(*place),
            Self::Proven { .. } | Self::NotProven { .. } => None,
        }
    }

    /// Nothing for a proof, and what is wrong for all else
    pub(super) fn into_fault(self, wanted: Length) -> Option<Fault> {
        let reason = self.to_string();
        let subject = |a: &str, b: &str| format!("{a}, {b}");
        Some(match self {
            Self::Proven { .. } => return None,
            Self::NotProven { .. } => Fault::new(FaultCode::Undecided, "play", reason),
            Self::Sampled {
                first,
                second,
                worst_sampled_gap,
                place,
                ..
            } => Fault::new(FaultCode::Undecided, subject(&first, &second), reason)
                .at(FaultPlace::Space(place))
                .measured(worst_sampled_gap, wanted)
                .hint("leave a wider gap between them, or take play away"),
            Self::Collides {
                first,
                second,
                off_center_pose,
                penetration_or_gap,
                place,
                ..
            } => {
                let is_met = penetration_or_gap <= Length::ZERO;
                let code = if is_met {
                    FaultCode::Collides
                } else {
                    FaultCode::TooClose
                };
                let hint = if off_center_pose.is_as_modeled() {
                    "make room there, or name the pair as touching if it is meant to touch"
                } else {
                    "make room there, or take play away"
                };
                Fault::new(code, subject(&first, &second), reason)
                    .at(FaultPlace::Space(place))
                    .measured(penetration_or_gap, wanted)
                    .hint(hint)
            }
        })
    }

    /// The answer of a report, without its parts
    pub(super) fn into_answer(self, wanted: Length) -> Answer {
        Answer {
            measured: self.gap().map(|gap| Length::mm(tidy(gap.in_mm())).into()),
            limits: Some(Limits::AtLeast(wanted.into())),
            place: self.place(),
            text: self.to_string(),
            evidence: Some(self.clone()),
            ..Answer::new(Subject::PlayClearance, self.verdict(), String::new())
        }
    }
}

fn told(length: Length) -> Length {
    Length::mm(tidy(length.in_mm()))
}

/// The place of the drive as a message has it
fn drive_text(at: Option<Quantity>) -> String {
    at.map_or_else(String::new, |at| {
        let near = Quantity::new(rough(at.value) + 0.0, at.dimension);
        format!(" when the drive is at {near}")
    })
}

impl fmt::Display for PlayEvidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Proven {
                first,
                second,
                nominal_min_gap,
                max_displacement_margin,
                shape_error,
                path_error,
                proven_min_gap,
            } => {
                write!(
                    f,
                    "proven: {first} and {second} keep {} wherever the play lets them go. They are at least {} apart as modeled, play takes at most {} of it, and the facets of round shapes {}",
                    told(*proven_min_gap),
                    told(*nominal_min_gap),
                    told(*max_displacement_margin),
                    told(*shape_error)
                )?;
                if *path_error > Length::ZERO {
                    write!(f, ", and the paths {}", told(*path_error))?;
                }
                Ok(())
            }
            Self::Sampled {
                first,
                second,
                nominal_min_gap,
                worst_sampled_gap,
                poses_checked,
                worst_pose,
                at_drive,
                ..
            } => {
                let from = nominal_min_gap
                    .map_or_else(String::new, |gap| format!(" from {} as modeled", told(gap)));
                write!(
                    f,
                    "not proven: {poses_checked} extreme poses have room, and there are others between them. {first} and {second} come closest, to {}{from}, with {worst_pose}{}",
                    told(*worst_sampled_gap),
                    drive_text(*at_drive)
                )
            }
            Self::Collides {
                first,
                second,
                at_drive,
                off_center_pose,
                penetration_or_gap,
                shared,
                ..
            } => {
                write!(f, "{first} and {second} ")?;
                match shared {
                    _ if *penetration_or_gap > Length::ZERO => {
                        write!(f, "are only {} apart", told(*penetration_or_gap))?;
                    }
                    Some(both) => {
                        let both = Volume::mm3(tidy(both.in_mm3()));
                        write!(f, "are in each other and share {both}")?;
                    }
                    None => write!(f, "meet")?,
                }
                write!(f, " with {off_center_pose}{}", drive_text(*at_drive))
            }
            Self::NotProven { reason } => write!(f, "not proven: {reason}"),
        }
    }
}
