//! Why a joint does not work with the parts on it, and what would help

use bloodcad_kernel::{JointError, JointFault, JointHalf, LatchChange, V3};
use bloodcad_units::{Angle, Force, Length, Quantity};

use super::{JointPair, JointTravel};
use crate::fault::{Fault, FaultCode, FaultPlace};
use crate::motion::rough;

/// Where the drive of a movement is, in its own unit
fn drive(way: Option<&JointTravel>, value: f64) -> Quantity {
    let value = rough(value);
    match way {
        Some(JointTravel::Slides(_)) => Length::mm(value).into(),
        Some(JointTravel::Turns(_)) | None => Angle::degrees(value).into(),
    }
}

/// What two parts do with this gap between them
fn how_near(gap: f64) -> String {
    if gap > 0.0 {
        format!("come as near as {}", Length::mm(rough(gap)))
    } else {
        "meet".into()
    }
}

impl Fault {
    /// The fault for a size of a joint or a step drive
    pub(crate) fn of_joint(step: &str, e: JointError) -> Self {
        let reason = e.to_string();
        let plain = |code: FaultCode| Self::new(code, step, reason.clone());
        match e {
            JointError::BadSize { name } => {
                let fault = plain(FaultCode::BadSize);
                match name {
                    "allowed strain" => {
                        fault.hint("give it as a share, such as 0.02 for 2 percent")
                    }
                    "from" | "to" | "at" => fault.hint(
                        "stay between -180 and 180 degrees, start below the end, and print at an angle in between",
                    ),
                    "force" => fault.hint("ask for less at least than at most"),
                    "travel of the joint" => {
                        fault.hint("use a joint that moves, such as a hinge, as a latch holds the end of its way")
                    }
                    _ => fault,
                }
            }
            JointError::BadAngle {
                angle, least, most, ..
            } => plain(FaultCode::BadAngle).measured(
                Angle::degrees(angle),
                // the least also stands for what is no number
                Angle::degrees(angle.max(least).min(most)),
            ),
            JointError::BadCount {
                count,
                least,
                most,
                is_odd,
                ..
            } => {
                let near = count.clamp(least, most);
                let near = if is_odd { near | 1 } else { near };
                plain(FaultCode::BadCount).measured(
                    Quantity::number(count as f64),
                    Quantity::number(near as f64),
                )
            }
            JointError::TooSmall { name, size, least } => plain(FaultCode::OutOfRange)
                .at_least(Length::mm(size), Length::mm(least))
                .hint(match name {
                    // no size of its own
                    "opening of the neck" => "make the diameter larger, or the wall thinner".into(),
                    _ => format!("make the {name} larger"),
                }),
            JointError::TooLarge { name, size, most } => plain(FaultCode::OutOfRange)
                .at_most(Length::mm(size), Length::mm(most))
                .hint(format!("make the {name} smaller")),
            JointError::NoHold { overlap, least } => {
                plain(FaultCode::NoHold).at_least(Length::mm(overlap), Length::mm(least))
            }
            JointError::TooMuchStrain { strain, allowed } => plain(FaultCode::TooMuchStrain)
                .measured(Quantity::number(strain), Quantity::number(allowed)),
            JointError::WrongForce { force, least, most } => {
                let nearest = force.clamp(least, most);
                plain(FaultCode::WrongForce)
                    .measured(Force::newtons(force), Force::newtons(nearest))
            }
            JointError::Shape(e) => Self::of_shape(step, e),
            JointError::Thread(e) => Self::of_sweep(step, e, None),
        }
    }

    /// The fault that the check of a joint found. Places are in the half that stays
    pub(super) fn of_joint_check(pair: &JointPair, e: JointFault) -> Self {
        let plain = |code, reason: String| Self::new(code, pair.kind, reason);
        let at = |place: V3| FaultPlace::Space(place.into());
        let clearance = pair.clearance();
        let near = |fault: Self, gap: f64, place: V3| {
            fault.at(at(place)).measured(Length::mm(gap), clearance)
        };
        let travel = pair.travel();
        match e {
            JointFault::Blocked { step, gap, place } => {
                let ways = pair.way_in();
                let what = if step < ways.len() {
                    "the halves"
                } else {
                    "the third part and a half"
                };
                let reason = format!("{what} {} on the way in", how_near(gap));
                let fault = plain(FaultCode::CannotAssemble, reason);
                // halves that bend only have to pass
                let fault = if step < ways.len() && pair.forced().is_some() {
                    fault.at(at(place))
                } else {
                    near(fault, gap, place)
                };
                fault.hint("keep your own parts out of the way in, or cut them back at this place")
            }
            JointFault::Jams { value, gap, place } => {
                let reason = format!(
                    "the parts {} when the drive is at {}",
                    how_near(gap),
                    drive(travel.as_ref(), value)
                );
                let code = if gap > 0.0 {
                    FaultCode::TooClose
                } else {
                    FaultCode::Collides
                };
                near(plain(code, reason), gap, place).hint(
                    "cut your own parts back at this place, or keep them farther from the joint",
                )
            }
            JointFault::SwingJams { at, gap, place } => {
                let [lean, toward, turned] = [
                    at.lean,
                    at.toward.rem_euclid(360.0),
                    at.turned.rem_euclid(360.0),
                ]
                .map(|x| Angle::degrees(rough(x)));
                let reason = format!(
                    "the parts {} when the stem leans by {lean} to the side at {toward} from x, and has turned by {turned}",
                    how_near(gap)
                );
                let code = if gap > 0.0 {
                    FaultCode::TooClose
                } else {
                    FaultCode::Collides
                };
                near(plain(code, reason), gap, place).hint(
                    "cut your own parts back, or keep them out of all that the stem sweeps. It leans to every side and turns around itself",
                )
            }
            JointFault::SwingUnclear { at } => {
                let lean = Angle::degrees(rough(at.lean));
                let reason = format!(
                    "it is not known whether the parts keep their clearance when the stem leans by {lean}, as they stay so close to it"
                );
                plain(FaultCode::Undecided, reason)
                    .hint("give your own parts a little more room, or cut them back")
            }
            JointFault::Tight { gap, place } => {
                let reason = format!("the halves {} once they are together", how_near(gap));
                let code = if gap > 0.0 {
                    FaultCode::TooClose
                } else {
                    FaultCode::Collides
                };
                near(plain(code, reason), gap, place).hint("cut your own parts back at this place")
            }
            JointFault::Slips { hold } => {
                let way = pair.holds()[hold].along.0.vector();
                let reason = format!(
                    "nothing stops the second half along ({:.3}, {:.3}, {:.3})",
                    way.x, way.y, way.z
                );
                plain(FaultCode::NoHold, reason)
                    .hint("leave the parts of the joint whole that hold it there")
            }
            JointFault::Unlatched {
                value,
                place,
                change,
            } => {
                let open = drive(travel.as_ref(), value);
                let reason = format!("the latch lets go, and the joint opens up to {open}");
                let (hint, measured) = latch_hint(change);
                let fault = plain(FaultCode::NoHold, reason).at(at(place)).hint(hint);
                match measured {
                    Some((found, most)) => fault.at_most(found, most),
                    None => fault,
                }
            }
            JointFault::ArmLoose => plain(
                FaultCode::NoHold,
                "the arm of the latch does not hang on the half that stays".into(),
            )
            .hint("place the latch with its foot on the front wall, and leave its arm whole"),
            JointFault::SpringBlocked { gap, place } => {
                let reason = format!(
                    "what has to spring aside and a part beside it {}",
                    how_near(gap)
                );
                plain(FaultCode::SpringBlocked, reason)
                    .at(at(place))
                    .hint("leave room for the spring to bend, and join nothing to it")
            }
            JointFault::FallsOut => plain(
                FaultCode::NoHold,
                "nothing holds the third part, so it falls out".into(),
            )
            .hint("leave the material around both ends of it whole"),
            JointFault::InPieces { half } => {
                let half = match half {
                    JointHalf::First => "first",
                    JointHalf::Second => "second",
                };
                plain(
                    FaultCode::Apart,
                    format!("the {half} half is in more than one piece"),
                )
                .hint("let your own part overlap the half the way it prints, or cut away less")
            }
            JointFault::Motion(e) => {
                let fault = match travel {
                    Some(JointTravel::Slides(_)) => Self::of_motion::<Length>(e, clearance),
                    Some(JointTravel::Turns(_)) | None => Self::of_motion::<Angle>(e, clearance),
                };
                fault.about(pair.kind)
            }
        }
    }
}

/// What to do about a latch that lets go, with the way that the lid is off and the most it may be
fn latch_hint(change: LatchChange) -> (String, Option<(Length, Length)>) {
    let mm = Length::mm;
    let hint = match change {
        LatchChange::Height(height) => format!(
            "give the latch a height of {}, as the nose is not right above the lid",
            mm(height)
        ),
        LatchChange::Grip(grip) => format!(
            "give the latch a grip of {}, as the nose has to reach farther over the lid",
            mm(grip)
        ),
        LatchChange::Both { height, grip } => format!(
            "give the latch a height of {} and a grip of {}",
            mm(height),
            mm(grip)
        ),
        LatchChange::Lid { behind, play, most } => {
            let what = if behind > most {
                "bring the edge of the lid forward. A smaller clearance of the joint is not enough"
            } else if behind > 0.0 {
                "bring the edge of the lid forward, or make the clearance of the joint smaller"
            } else {
                "make the clearance of the joint smaller"
            };
            let hint = format!(
                "{what}. The edge is {} behind the front wall, and the joint lets the lid slide away by {} more",
                mm(behind),
                mm(play)
            );
            return (hint, Some((mm(behind + play), mm(most))));
        }
        LatchChange::OwnCut => {
            "do not cut into the nose of the latch. Then the check can tell the size that holds"
                .into()
        }
        LatchChange::NotFound => {
            "place the latch so that its nose is over the edge of the lid. No size of the latch alone helps"
                .into()
        }
    };
    (hint, None)
}
