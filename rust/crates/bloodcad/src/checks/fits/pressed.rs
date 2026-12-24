//! Press fits with an overlap that the design chose, or in a round hole

use bloodcad_kernel::{ORIGIN, ShapeError, ShapeErrorKind::Nothing, Solid, check_budget};

use super::super::{Outcome, inside, mm, unclear};
use super::Wanted;
use crate::checks::relation::Relation;
use crate::name::Name;
use crate::report::{Answer, Limits, Subject, Verdict};
use crate::require::GapLimits;
use crate::text::{place_text, tidy};

impl Wanted {
    pub(super) fn overlap(limits: GapLimits) -> Self {
        Self {
            gap: limits.gap,
            allowance: limits.allowance,
            least: limits.least(),
            most: limits.most(),
            is_pressed: limits.least() < 0.0,
            class: None,
            pull: ORIGIN,
        }
    }

    /// Measures how deep two parts reach into each other, below zero, or the gap between them
    pub(super) fn measure_overlap(
        &self,
        parts: [&Name; 2],
        a: &Solid,
        b: &Solid,
    ) -> Result<Answer, ShapeError> {
        let relation = match Relation::of(a, b)? {
            // a peg as wide as its hole comes free in no direction, and still shares nothing with it
            Relation::Stuck => match a.intersect(b) {
                Err(e) if e.kind == Nothing => Relation::Apart { gap: 0.0 },
                Err(e) if e.is_over_budget() => return Err(e),
                _ => Relation::Stuck,
            },
            known => known,
        };
        let told = self.told_overlap(parts, &relation, tidy(relation.depth()));
        // the search for the depth finds less when it is stopped
        check_budget()?;
        if let Relation::Apart { .. } = relation
            && told.verdict != Verdict::Holds
        {
            // two parts can be closer in another place than the one that was meant
            let at = a.closest_points(b)?.first;
            let text = format!("{}. The parts are closest at {}", told.text, place_text(at));
            return Ok(Answer {
                place: Some(at.into()),
                text,
                ..told
            });
        }
        Ok(told)
    }

    /// The answer for parts that sit like this, and are so deep in each other
    fn told_overlap(&self, parts: [&Name; 2], relation: &Relation, deep: f64) -> Answer {
        let not_known = |more: &str| Answer {
            limits: Some(Limits::Between(mm(self.least), mm(self.most))),
            ..unclear(Subject::Clearance, &parts, format!("{}{more}", self.told()))
        };
        let outcome = |gap: f64| match (self.least..=self.most).contains(&gap) {
            true => Outcome::Passed,
            false => Outcome::Failed,
        };
        match relation {
            Relation::Apart { gap } => {
                let gap = tidy(*gap);
                self.answer(outcome(gap), parts, gap, "")
            }
            Relation::Share(shared) => {
                let place = Some(shared.bounds().center().into());
                if deep <= 0.0 {
                    // what they share is there, so no depth at all only means that none was found
                    let text = format!(
                        ". They overlap {}, and how deep is not known",
                        inside(shared.bounds())
                    );
                    return Answer {
                        place,
                        ..not_known(&text)
                    };
                }
                let outcome = outcome(-deep);
                let text = match outcome {
                    Outcome::Passed => String::new(),
                    _ => format!(". They overlap {}", inside(shared.bounds())),
                };
                Answer {
                    place,
                    ..self.answer(outcome, parts, -deep, &text)
                }
            }
            Relation::Stuck => {
                not_known(". They touch on several sides, and whether they overlap is not known")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bloodcad_kernel::{BoxPosition, block, v3};

    use super::*;

    #[test]
    fn an_overlap_that_cannot_be_measured_does_not_pass() {
        let names = ["plate", "pin"].map(|n| Name::new(n).unwrap());
        let parts = names.each_ref();
        // a hole that prints smaller, so that no overlap in the model is what it asks for
        let wanted = Wanted::overlap(GapLimits {
            gap: 0.0,
            allowance: 0.1,
            within: 0.02,
        });
        let told = |relation: Relation, deep: f64| {
            let answer = wanted.told_overlap(parts, &relation, deep);
            (answer.verdict, answer.measured.is_some())
        };
        let touching = Relation::Apart { gap: 0.0 };
        assert_eq!(told(touching, 0.0), (Verdict::Holds, true));
        assert_eq!(told(Relation::Stuck, 0.0), (Verdict::NotClear, false));
        let sheet =
            || Relation::Share(block(v3(9.0, 9.0, 0.01), BoxPosition::Center(ORIGIN)).unwrap());
        assert_eq!(told(sheet(), 0.01), (Verdict::Holds, true));
        // no ball was found inside, which says nothing about how wide one could be
        assert_eq!(told(sheet(), 0.0), (Verdict::NotClear, false));
    }
}
