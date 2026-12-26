//! The gap of a clearance on each side that the design asks for

use feruscad_kernel::{
    Affine, Direction, MotionError, ORIGIN, PartMove, Plane, ShapeError, Solid, in_parallel,
    play_of,
};

use super::super::{Outcome, about, mm, unclear};
use super::bodies::Both;
use super::{Wanted, cannot_compare, slid};
use crate::checks::file::Filed;
use crate::printer::Printer;
use crate::report::{Answer, Basis, Detail, Limits, Subject, Verdict};
use crate::require::{FitRule, PartFit, Sides};
use crate::text::{place_text, plain, point_text, settled, way_text};

impl Sides {
    /// The ways in which the gap is measured, besides the place where the parts are closest
    fn ways(self) -> Result<Vec<Direction>, ShapeError> {
        Ok(match self {
            Self::Closest => Vec::new(),
            Self::Along(way) => vec![way.0, way.0.reversed()],
            Self::Around(axis) => {
                let across = Plane::facing(ORIGIN, axis.0)?;
                let (x, y) = (across.x(), across.y());
                vec![x, x.reversed(), y, y.reversed()]
            }
        })
    }
}

/// One answer for each side that a clearance asks about. A clearance whose sides nobody can measure
/// has one that says so
pub(super) fn check(
    filed: &[Filed<'_>],
    fits: &[&PartFit],
    printer: &Printer,
    answers: &mut Vec<Answer>,
) {
    let mut asked = Vec::new();
    for &fit in fits {
        let FitRule::Clearance { sides, .. } = fit.rule else {
            continue;
        };
        if sides != Sides::Closest {
            match Asked::of(filed, fit, sides, printer) {
                Ok(own) => asked.push(own),
                Err(answer) => answers.push(Answer {
                    detail: fit.detail(),
                    ..*answer
                }),
            }
        }
    }
    let todo: Vec<(&Asked<'_>, Direction)> = asked
        .iter()
        .flat_map(|own| own.ways.iter().map(move |&way| (own, way)))
        .collect();
    answers.extend(in_parallel(&todo, |(own, way)| own.check(*way)));
}

/// A clearance that asks about sides
struct Asked<'a> {
    fit: &'a PartFit,
    both: Both<'a>,
    /// The second part, with the move that comes before the measure
    pulled: Solid,
    ways: Vec<Direction>,
    wanted: Wanted,
}

impl<'a> Asked<'a> {
    /// Fails with the answer for all of its sides
    fn of(
        filed: &'a [Filed<'_>],
        fit: &'a PartFit,
        sides: Sides,
        printer: &Printer,
    ) -> Result<Self, Box<Answer>> {
        let both = Both::of(filed, fit, Subject::SideGap)?;
        let parts = both.parts;
        let fails = |why| {
            let answer = Answer::new(Subject::SideGap, Verdict::NotClear, why);
            Box::new(about(answer, &parts))
        };
        let wanted =
            Wanted::of(filed, fit, printer).map_err(|fault| fails(fault.reason.clone()))?;
        let wanted = wanted.ok_or_else(|| fails("it asks for no gap".into()))?;
        let unlike = |e| Box::new(cannot_compare(Subject::SideGap, parts, e));
        let [_, second] = both.solids();
        Ok(Self {
            fit,
            pulled: second.moved(Affine::shift(wanted.pull)).map_err(unlike)?,
            ways: sides.ways().map_err(unlike)?,
            both,
            wanted,
        })
    }

    /// Moves the second part this way until it meets the first one
    fn check(&self, way: Direction) -> Answer {
        let (parts, [first, second]) = (self.both.parts, &self.both.labels);
        let pulled = if self.wanted.pull.len() > 0.0 {
            let by = point_text(self.wanted.pull);
            format!(", with the second part moved by {by}")
        } else {
            String::new()
        };
        let towards = format!("from {second} towards {}", way_text(way));
        let going = PartMove::Slide {
            along: way,
            ratio: 1.0,
        };
        let [stands, _] = self.both.solids();
        // the proof covers the whole way, as a contact that is missed would make the gap look wider
        let play = match play_of(&self.pulled, &[(first.as_str(), stands)], going) {
            Ok(play) => play,
            Err(MotionError::Shape(e)) => {
                return Answer {
                    detail: self.detail(way),
                    ..cannot_compare(Subject::SideGap, parts, e)
                };
            }
            Err(e) => {
                let why = match e {
                    MotionError::Unproven { value, .. } => format!(
                        "nothing is proven from {} mm on, as it stays too close to {first} for too long. Leave a wider gap between them",
                        plain(settled(value))
                    ),
                    _ => "it would leave the reach".into(),
                };
                let text = format!("{towards}{pulled}, {why}");
                return self.within_limits(way, unclear(Subject::SideGap, &parts, text));
            }
        };
        let Some(stop) = play.stop else {
            let text = format!(
                "{towards}, it meets no more than 0.02 mm of {first}, so there is no gap on that side{pulled}"
            );
            return self.within_limits(
                way,
                Outcome::Failed.answer(Basis::Bounded, Subject::SideGap, &parts, text),
            );
        };
        let gap = slid(play.travel);
        let is_good = (self.wanted.least..=self.wanted.most).contains(&gap);
        let outcome = if is_good {
            Outcome::Passed
        } else {
            Outcome::Failed
        };
        let at = place_text(stop.place);
        let text = format!("{towards}, where they would meet at {at}{pulled}");
        Answer {
            measured: Some(mm(gap)),
            place: Some(stop.place.into()),
            ..self.within_limits(
                way,
                outcome.answer(Basis::Bounded, Subject::SideGap, &parts, text),
            )
        }
    }

    fn detail(&self, way: Direction) -> Option<Detail> {
        self.fit.detail_with_way(Some(crate::place::Direction(way)))
    }

    fn within_limits(&self, way: Direction, answer: Answer) -> Answer {
        let Wanted { least, most, .. } = self.wanted;
        Answer {
            detail: self.detail(way),
            limits: Some(Limits::Between(mm(least), mm(most))),
            ..answer
        }
    }
}
