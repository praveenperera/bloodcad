//! A motion as something that a design has to hold

use std::fmt;

use bloodcad_kernel::{
    self as kernel, Direction as Way, MayTouch, MotionError, MotionReport, PartMove, PartTrack,
};
use bloodcad_units::{Angle, Length};

use super::sealed::Counted;
use super::{Drive, Motion, rough};
use crate::digest::{Digest, Digested, Digester};
use crate::fault::{Fault, FaultCode, FaultPlace, Result};
use crate::part::Part;
use crate::place::Direction;
use crate::point::Point3;
use crate::report::{Answer, Limits, Subject, Verdict};
use crate::require::Requirement;
use crate::solid::Solid;
use crate::text::tidy;

/// The smallest gap is told to within this, in mm
const TOLD: f64 = 0.01;

/// A motion with either drive
#[derive(Clone)]
pub enum AnyMotion {
    Turns(Motion<Angle>),
    Slides(Motion<Length>),
}

/// What has to hold over the whole range
#[derive(Clone, Debug, PartialEq)]
enum Asked {
    KeepsClear {
        gap: Length,
    },
    StaysDown {
        held: Vec<String>,
        up: Way,
        climb: Length,
    },
}

/// A motion with what has to hold in it
///
/// The proof is made when the design is verified, and with the solids that are in here. The design
/// compares these with its own parts, so that it is never about other shapes than those in the files
#[derive(Clone)]
pub(crate) struct MotionRule {
    motion: AnyMotion,
    asked: Asked,
}

/// Which parts of a design are in a motion, and what of the motion is not of the design
struct Cast<'a> {
    ours: Vec<&'a Part>,
    others: Vec<&'a str>,
    unseen: Vec<&'a str>,
}

impl<D: Drive> Motion<D> {
    /// Asks of a design that all parts that move against each other keep this gap over the whole
    /// range, as [`Motion::check`] proves it
    ///
    /// Give it to [`Design::new`](crate::Design::new) with the other requirements. The design proves
    /// it when it is verified, says the smallest gap in the report, and gives no files without it.
    /// The parts with the names of its own have to be its own to the last digit, so add them
    /// with [`Motion::with_part`]. Others may be in the motion too, such as a screw that you buy, and
    /// the report names them
    pub fn keeps_clear(&self, gap: Length) -> Result<Requirement> {
        let is_gap = (0.0..=kernel::REACH).contains(&gap.in_mm());
        if !is_gap {
            return Err(Fault::of_motion::<D>(MotionError::BadSize, gap));
        }
        self.asks(Asked::KeepsClear { gap })
    }

    /// Asks of a design that every loose part lies on another one over the whole range and climbs by
    /// no more than `climb`, as [`Motion::check_rest`] proves it
    ///
    /// The same holds for its parts as in [`Motion::keeps_clear`]
    pub fn stays_down(&self, held: &[&str], up: Direction, climb: Length) -> Result<Requirement> {
        let is_climb = (0.01..=10.0).contains(&climb.in_mm());
        if !is_climb {
            return Err(Fault::of_motion::<D>(MotionError::BadSize, climb));
        }
        let names: Vec<&str> = self.made.parts().map(|p| p.name).collect();
        if let Some(name) = held.iter().find(|n| !names.contains(n)) {
            let name = (*name).to_owned();
            return Err(Fault::of_motion::<D>(
                MotionError::NoSuchPart { name },
                climb,
            ));
        }
        if names.iter().all(|n| held.contains(n)) {
            let reason = "something holds every part, so none can sink or climb";
            return Err(Fault::new(FaultCode::BadCount, "motion", reason));
        }
        self.asks(Asked::StaysDown {
            held: held.iter().map(|&n| n.to_owned()).collect(),
            up: up.0,
            climb,
        })
    }

    fn asks(&self, asked: Asked) -> Result<Requirement> {
        if self.made.parts().count() < 2 {
            let reason = "a motion needs two parts at least, or nothing can be in the way";
            return Err(Fault::new(FaultCode::BadCount, "motion", reason));
        }
        let motion = D::any(self.clone());
        Ok(Requirement::of_motion(MotionRule { motion, asked }))
    }

    /// The answer for one motion, whose parts are known to be those of the design
    fn answers(&self, asked: &Asked, cast: &Cast<'_>) -> Answer {
        let subject = match asked {
            Asked::KeepsClear { .. } => Subject::Motion,
            Asked::StaysDown { .. } => Subject::Rest,
        };
        let found = match asked {
            Asked::KeepsClear { gap } => self.clear(*gap),
            Asked::StaysDown { held, up, climb } => self.down(held, *up, *climb),
        };
        let mut answer = found.unwrap_or_else(|(e, limit)| Self::refused(subject, e, limit));
        let [from, to] = self.range;
        answer.text = format!("from {from} to {to}, {}", answer.text);
        answer.parts = cast.ours.iter().map(|p| p.name().clone()).collect();
        answer.limits = Some(match asked {
            Asked::KeepsClear { gap } => Limits::AtLeast((*gap).into()),
            Asked::StaysDown { climb, .. } => Limits::AtMost((*climb).into()),
        });
        cast.tell(&mut answer);
        self.tell(asked, &mut answer.assumptions);
        answer
    }

    fn clear(&self, gap: Length) -> std::result::Result<Answer, (MotionError, Length)> {
        // a gap that is too small is told as well as one that is not
        let accuracy = (gap.in_mm() / 10.0).clamp(0.001, TOLD);
        let checked = self.made.check_clearance(gap.in_mm(), accuracy);
        checked.map_err(|e| (e, gap))?;
        // the gap is proven from here on, and this only tells how much more there is
        let nearest = match self.made.check(TOLD) {
            Ok(MotionReport::Clear { closest }) => Ok(closest),
            Ok(MotionReport::Collides(a)) => return Err((MotionError::Collision(a), gap)),
            Err(MotionError::Shape(e)) => return Err((MotionError::Shape(e), gap)),
            Err(e) => Err(e),
        };
        let holds = |text| Answer::new(Subject::Motion, Verdict::Holds, text);
        Ok(match nearest {
            Ok(Some(a)) => Answer {
                measured: Some(Length::mm(tidy(a.gap)).into()),
                place: Some(a.place.into()),
                ..holds(format!(
                    "{} and {} come closest at {}",
                    a.first,
                    a.second,
                    D::of_count(rough(a.value))
                ))
            },
            Ok(None) => holds("no parts move against each other but those that may touch".into()),
            Err(_) => {
                holds("the gap is proven, and how much larger it is could not be told".into())
            }
        })
    }

    fn down(
        &self,
        held: &[String],
        up: Way,
        climb: Length,
    ) -> std::result::Result<Answer, (MotionError, Length)> {
        let held: Vec<&str> = held.iter().map(String::as_str).collect();
        let rests = self.made.at_rest(&held, up, climb.in_mm());
        let rests = rests.map_err(|e| (e, climb))?;
        let highest = rests.iter().max_by(|a, b| a.climbs.total_cmp(&b.climbs));
        let top = highest.expect("a part of the motion is loose");
        let verdict = if top.climbs <= climb.in_mm() {
            Verdict::Holds
        } else {
            Verdict::Fails
        };
        let sunk: Vec<String> = rests
            .iter()
            .map(|r| {
                let deep = Length::mm(tidy(r.sinks));
                format!("{} sinks by up to {deep} onto {}", r.name, r.onto)
            })
            .collect();
        let text = format!(
            "{} climbs the most, over {} at {}. {}",
            top.name,
            top.over,
            D::of_count(rough(top.value)),
            sunk.join(", ")
        );
        Ok(Answer {
            measured: Some(Length::mm(tidy(top.climbs)).into()),
            place: Some(top.place.into()),
            ..Answer::new(Subject::Rest, verdict, text)
        })
    }

    /// The answer for what did not hold, or for what nobody can tell
    fn refused(subject: Subject, e: MotionError, limit: Length) -> Answer {
        let verdict = match e {
            // a search that ended early has seen nothing wrong
            MotionError::Unproven { .. }
            | MotionError::CloseClimb { .. }
            | MotionError::Shape(_) => Verdict::NotClear,
            _ => Verdict::Fails,
        };
        let meets = matches!(e, MotionError::Collision(_)) && subject == Subject::Motion;
        let fault = Fault::of_motion::<D>(e, limit);
        let place: Option<Point3> = fault.place.and_then(|p| match p {
            FaultPlace::Space(p) => Some(p),
            FaultPlace::Drawing(_) => None,
        });
        let hints = fault.hints.iter().map(|hint| format!(". {hint}"));
        Answer {
            measured: match fault.measured {
                None if meets => Some(Length::ZERO.into()),
                found => found,
            },
            place,
            ..Answer::new(
                subject,
                verdict,
                format!("{}{}", fault.reason, hints.collect::<String>()),
            )
        }
    }

    /// What the proof takes for granted
    fn tell(&self, asked: &Asked, assumptions: &mut Vec<String>) {
        for ([first, second], may) in self.made.touching() {
            assumptions.push(match may {
                MayTouch::UpTo(deep) => format!(
                    "{first} and {second} may touch, and be up to {} deep in each other",
                    Length::mm(deep)
                ),
                MayTouch::Joined => {
                    format!("{first} and {second} hold together, and are not compared")
                }
            });
        }
        for p in self.made.parts().filter(kernel::MotionPart::is_on_path) {
            assumptions.push(format!(
                "the path of {} is right between the 4,000 places where it was looked at",
                p.name
            ));
        }
        assumptions.push(match asked {
            Asked::KeepsClear { .. } => {
                "gaps are those of the facets that print, which lie up to 0.01 mm inside of round shapes".into()
            }
            Asked::StaysDown { .. } => {
                "loose parts go straight down, and do not tilt, roll or shift".into()
            }
        });
    }
}

impl AnyMotion {
    fn made(&self) -> &kernel::Motion {
        match self {
            Self::Turns(m) => &m.made,
            Self::Slides(m) => &m.made,
        }
    }
}

impl MotionRule {
    /// Refuses a design that has none of its parts, or that has another shape under the same name
    pub(crate) fn check_parts(&self, parts: &[Part]) -> Result<()> {
        let mut is_ours = false;
        for own in self.motion.made().parts() {
            let Some(part) = parts.iter().find(|p| p.name().as_str() == own.name) else {
                continue;
            };
            is_ours = true;
            let modeled = part.whole()?;
            let is_same = is_equal(own.solid, &modeled) || {
                let placed = part.placed_whole()?;
                is_equal(own.solid, &placed)
            };
            if !is_same {
                let reason = "a motion moves another solid than this part of the design, so its proof would be about another shape";
                return Err(Fault::new(
                    FaultCode::WrongSolid,
                    format!("part {}", part.name()),
                    reason,
                )
                .hint("make the motion with the same solid, before the part gets it"));
            }
        }
        if is_ours {
            return Ok(());
        }
        let names: Vec<&str> = self.motion.made().parts().map(|p| p.name).collect();
        let reason = "none of the parts of a motion is in the design";
        Err(Fault::new(FaultCode::UnknownPart, names.join(", "), reason)
            .hint("give the parts the same names in both"))
    }

    /// Proves it for the parts of a design, which passed [`MotionRule::check_parts`]
    pub(crate) fn answer(&self, parts: &[Part]) -> Answer {
        let cast = Cast::new(self.motion.made(), parts);
        match &self.motion {
            AnyMotion::Turns(m) => m.answers(&self.asked, &cast),
            AnyMotion::Slides(m) => m.answers(&self.asked, &cast),
        }
    }

    fn digest(&self) -> Digest {
        let mut d = Digester::default();
        self.digest_into(&mut d);
        d.end()
    }
}

impl Digested for MotionRule {
    fn digest_into(&self, d: &mut Digester) {
        let Self { motion, asked } = self;
        asked.digest_into(d);
        match motion {
            AnyMotion::Turns(m) => {
                d.text("turns");
                m.digest_into(d);
            }
            AnyMotion::Slides(m) => {
                d.text("slides");
                m.digest_into(d);
            }
        }
    }
}

impl Digested for Asked {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::KeepsClear { gap } => {
                d.text("keeps clear");
                gap.digest_into(d);
            }
            Self::StaysDown { held, up, climb } => {
                d.text("stays down");
                d.all(&[held, &up.vector(), climb]);
            }
        }
    }
}

impl<D: Drive> Digested for Motion<D> {
    fn digest_into(&self, d: &mut Digester) {
        let Self { made, range } = self;
        range.iter().for_each(|end| d.number(end.count()));
        d.count(made.parts().count());
        for kernel::MotionPart { name, solid, track } in made.parts() {
            d.text(name);
            d.all(&[&**solid, track]);
        }
        d.count(made.touching().count());
        for ([first, second], may) in made.touching() {
            d.text(first);
            d.text(second);
            match may {
                MayTouch::UpTo(deep) => {
                    d.text("up to");
                    d.number(deep);
                }
                MayTouch::Joined => d.text("joined"),
            }
        }
    }
}

impl Digested for PartTrack {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Moves(moves) => {
                d.text("moves");
                moves.digest_into(d);
            }
            Self::Path(path) => {
                d.text("path");
                // with the range of the motion, these are all that a path is
                path.middle().digest_into(d);
                d.count(path.places().count());
                for (value, place) in path.places() {
                    d.number(value);
                    place.map().digest_into(d);
                }
            }
        }
    }
}

impl Digested for PartMove {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Turn { around, ratio } => {
                d.text("turn");
                let kernel::Axis { through, direction } = around;
                d.all(&[through, &direction.vector()]);
                d.number(*ratio);
            }
            Self::Slide { along, ratio } => {
                d.text("slide");
                along.vector().digest_into(d);
                d.number(*ratio);
            }
        }
    }
}

/// Without the triangles, which would fill pages
impl fmt::Debug for MotionRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.motion.made().parts().map(|p| p.name).collect();
        write!(f, "{:?} of {}", self.asked, names.join(", "))
    }
}

impl PartialEq for MotionRule {
    fn eq(&self, other: &Self) -> bool {
        self.digest() == other.digest()
    }
}

/// Whether two solids have the same triangles to the last digit
fn is_equal(a: &kernel::Solid, b: &kernel::Solid) -> bool {
    let bits = |p: &kernel::V3| [p.x, p.y, p.z].map(f64::to_bits);
    std::ptr::eq(a, b)
        || a.corners() == b.corners() && a.points().iter().map(bits).eq(b.points().iter().map(bits))
}

impl<'a> Cast<'a> {
    fn new(motion: &'a kernel::Motion, parts: &'a [Part]) -> Self {
        let names: Vec<&str> = motion.parts().map(|p| p.name).collect();
        let (ours, unseen): (Vec<&Part>, Vec<&Part>) = parts
            .iter()
            .partition(|p| names.contains(&p.name().as_str()));
        let is_other = |n: &&str| !ours.iter().any(|p| p.name().as_str() == *n);
        Self {
            others: names.iter().copied().filter(is_other).collect(),
            unseen: unseen.iter().map(|p| p.name().as_str()).collect(),
            ours,
        }
    }

    /// What of both is not in the other one
    fn tell(&self, answer: &mut Answer) {
        let list = |names: &[&str]| names.join(", ");
        if !self.others.is_empty() {
            let text = format!(
                ". In the motion and not in the design: {}",
                list(&self.others)
            );
            answer.text += &text;
        }
        if !self.unseen.is_empty() {
            let text = format!(
                ". Not looked at, as the motion has none: {}",
                list(&self.unseen)
            );
            answer.text += &text;
        }
        for part in self.ours.iter().filter(|p| !p.seams().is_empty()) {
            answer.assumptions.push(format!(
                "the pieces of {} are together as it was modeled",
                part.name()
            ));
        }
    }
}

impl<D: Drive> Motion<D> {
    /// Adds a part of a design where it goes in the finished object, with all of its bodies
    ///
    /// It makes all of these moves, one after the other, and stays where it is without any. This is
    /// the same as [`Motion::with_moving`] with the solid and the name of the part, and
    /// the design knows the part again
    pub fn with_part(self, part: &Part, moves: &[D::Follow]) -> Result<Self> {
        let whole = Solid(part.placed_whole()?);
        self.with_moving(part.name().as_str(), &whole, moves)
    }
}
