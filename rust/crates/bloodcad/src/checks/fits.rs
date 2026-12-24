//! How the parts of the finished object sit against each other

use bloodcad_kernel::{Affine, Direction, ShapeError, Slide, SlideError, Solid, V3, in_parallel};
use bloodcad_units::Volume;

use super::file::Filed;
use super::relation::Relation;
use super::{Outcome, box_gap, inside, mm, unclear};
use crate::name::Name;
use crate::printer::{Fit, Gap, Printer};
use crate::report::{Answer, Limits, Subject, Verdict};
use crate::require::{FitRule, PartFit};
use crate::text::{place_text, plain, point_text, settled, tidy};

/// How far a press fit may be off, in mm, which facets of curves take up
const PRESS_WITHIN: f64 = 0.02;

/// How far a part may still go down before it meets the one that it rests on, in mm
const REST_WITHIN: f64 = 0.05;

/// A slide is measured to this, in mm
const SLIDE_ERROR: f64 = 0.001;

/// A gap that the design asked for, for a printer
struct Wanted {
    /// In mm. Below zero, the parts overlap by that much
    gap: f64,
    /// What of it is for a round hole that prints too small
    allowance: f64,
    within: f64,
    /// Whether the parts go together with force
    is_pressed: bool,
    /// The class of the fit, unless the design asked for a number
    class: Option<Fit>,
    /// Moves the second part before the gap is measured
    pull: V3,
}

impl Wanted {
    /// None for parts that rest on each other
    fn of(rule: FitRule, printer: &Printer) -> Option<Self> {
        match rule {
            FitRule::Clearance {
                gap,
                within,
                pull,
                in_round_hole,
            } => {
                let allowance = if in_round_hole {
                    printer.hole(bloodcad_units::Length::ZERO).in_mm() / 2.0
                } else {
                    0.0
                };
                Some(Self {
                    gap: printer.gap(gap).in_mm() + allowance,
                    allowance,
                    within: within.gap().in_mm(),
                    is_pressed: false,
                    class: match gap {
                        Gap::Fit(fit) => Some(fit),
                        Gap::Exact(_) => None,
                    },
                    pull: pull.into(),
                })
            }
            FitRule::Press => Some(Self {
                gap: printer.gap(Fit::Press).in_mm(),
                allowance: 0.0,
                within: PRESS_WITHIN,
                is_pressed: true,
                class: Some(Fit::Press),
                pull: V3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
            }),
            FitRule::RestsOn => None,
        }
    }

    /// The least and the most that may be measured, in mm
    fn range(&self) -> (f64, f64) {
        (tidy(self.gap - self.within), tidy(self.gap + self.within))
    }

    /// The wanted gap and where it comes from
    fn told(&self) -> String {
        let gap = self.gap - self.allowance;
        let size = if gap < 0.0 {
            format!("an overlap of {} mm", plain(-gap))
        } else {
            format!("{} mm", plain(gap))
        };
        let class = self
            .class
            .map_or(String::new(), |fit| format!(" for a {fit} fit"));
        let hole = if self.allowance == 0.0 {
            String::new()
        } else {
            let more = plain(self.allowance);
            format!(", and {more} mm for a hole that prints too small")
        };
        let pulled = if self.pull.len() > 0.0 {
            format!(", with the second part moved by {}", point_text(self.pull))
        } else {
            String::new()
        };
        format!("wanted {size}{class}{hole}{pulled}")
    }

    fn answer(&self, outcome: Outcome, parts: [&Name; 2], gap: f64, more: &str) -> Answer {
        let (low, high) = self.range();
        Answer {
            measured: Some(mm(gap)),
            limits: Some(Limits::Between(mm(low), mm(high))),
            ..outcome.answer(Subject::Clearance, &parts, format!("{}{more}", self.told()))
        }
    }

    /// Measures the gap between two parts of the finished object
    fn measure(&self, parts: [&Name; 2], a: &Solid, b: &Solid) -> Result<Answer, ShapeError> {
        let refused = |why: String| Ok(self.answer(Outcome::Failed, parts, 0.0, &why));
        if !self.is_pressed && self.gap <= 0.0 {
            return refused(
                ". The hole allowance of the printer leaves nothing of the gap. Ask for a wider one"
                    .into(),
            );
        }
        if !self.is_pressed && self.within >= self.gap {
            return refused(format!(
                ". A clearance of {} mm may only be off by less than that",
                plain(self.gap)
            ));
        }
        let other = b.moved(Affine::shift(self.pull))?;
        let relation = Relation::of(a, &other)?;
        let gap = match &relation {
            Relation::Apart { gap } => tidy(*gap),
            Relation::Share(_) if self.is_pressed => tidy(-relation.depth()),
            Relation::Share(s) => {
                // shared material is no gap at all, wherever its surfaces are
                let text = format!(". They overlap there, {}", inside(s.bounds()));
                return Ok(Answer {
                    place: Some(s.bounds().center().into()),
                    ..self.answer(Outcome::Failed, parts, 0.0, &text)
                });
            }
            Relation::Stuck => 0.0,
        };
        let (low, high) = self.range();
        if (low..=high).contains(&gap) {
            return Ok(self.answer(Outcome::Passed, parts, gap, ""));
        }
        if gap > 0.0 {
            // two parts can be closer in another place than the one that was meant
            let at = a.closest_points(&other).first;
            let text = format!(". The parts are closest at {}", point_text(at));
            return Ok(Answer {
                place: Some(at.into()),
                ..self.answer(Outcome::Failed, parts, gap, &text)
            });
        }
        let hint = if gap == 0.0 && !self.is_pressed {
            ". They touch. If they should rest on each other, `pulled` measures the gap after a move, and `rests_on` asks whether they do"
        } else {
            ""
        };
        Ok(self.answer(Outcome::Failed, parts, gap, hint))
    }
}

/// Checks that no two parts share material, and then each fit
pub(super) fn check<'a>(
    filed: &[Filed<'_>],
    fits: impl Iterator<Item = &'a PartFit> + Clone,
    printer: &Printer,
    answers: &mut Vec<Answer>,
) {
    let pressed: Vec<(&PartFit, Wanted)> = fits
        .clone()
        .filter_map(|f| Some((f, Wanted::of(f.rule, printer)?)))
        .filter(|(_, wanted)| wanted.is_pressed)
        .collect();
    check_overlaps(filed, &pressed, answers);
    let named = |name: &Name| filed.iter().find(|f| f.piece.name == *name);
    let fits: Vec<&PartFit> = fits.collect();
    answers.extend(in_parallel(&fits, |fit| {
        let parts = fit.parts();
        let subject = match fit.rule {
            FitRule::RestsOn => Subject::RestsOn,
            FitRule::Clearance { .. } | FitRule::Press => Subject::Clearance,
        };
        let [Some(first), Some(second)] = parts.map(named) else {
            let missing = parts.into_iter().find(|n| named(n).is_none());
            let text = format!(
                "{} is no single part of the finished object. It is cut into pieces, or could not be made, and no check looks at a fit with all of its pieces",
                missing.map_or("one of the two", Name::as_str)
            );
            let answer = Answer::new(subject, Verdict::NotSupported, text);
            return super::about(answer, &parts);
        };
        let (a, b) = (&first.placed, &second.placed);
        let found = match Wanted::of(fit.rule, printer) {
            Some(wanted) => wanted.measure(parts, a, b),
            None => check_rest(parts, a, b),
        };
        found.unwrap_or_else(|e: ShapeError| cannot_compare(subject, parts, e))
    }));
}

fn cannot_compare(subject: Subject, parts: [&Name; 2], e: ShapeError) -> Answer {
    let text = format!("the two cannot be compared: {e}");
    unclear(subject, &parts, text)
}

/// Requires that no two parts of the finished object share material
fn check_overlaps(filed: &[Filed<'_>], pressed: &[(&PartFit, Wanted)], answers: &mut Vec<Answer>) {
    let boxes: Vec<_> = filed.iter().map(|f| f.placed.bounds()).collect();
    let pairs = (0..filed.len()).flat_map(|i| (i + 1..filed.len()).map(move |j| (i, j)));
    let close: Vec<(usize, usize)> = pairs
        .filter(|&(i, j)| box_gap(boxes[i], boxes[j]) <= 0.0)
        .collect();
    let faults: Vec<Answer> = in_parallel(&close, |&(i, j)| {
        let (a, b) = (&filed[i], &filed[j]);
        let parts = [&a.piece.name, &b.piece.name];
        let is_between = |f: &PartFit| f.parts() == parts || f.parts() == [parts[1], parts[0]];
        let found = Relation::of(&a.placed, &b.placed);
        match (found, pressed.iter().find(|(f, _)| is_between(f))) {
            (Err(e), _) => Some(cannot_compare(Subject::Overlap, parts, e)),
            (Ok(found), Some((_, wanted))) => too_deep(&found, wanted, parts),
            (Ok(found), None) => found.fault(Subject::Overlap, parts, "in the finished object"),
        }
    })
    .into_iter()
    .flatten()
    .collect();
    let is_good = faults.is_empty();
    answers.extend(faults);
    if is_good && filed.len() > 1 {
        let parts: Vec<&Name> = filed.iter().map(|f| &f.piece.name).collect();
        let text =
            "no two parts share material in the finished object, except for pressed ones".into();
        answers.push(Answer {
            measured: Some(Volume::ZERO.into()),
            limits: Some(Limits::AtMost(Volume::ZERO.into())),
            ..Outcome::Passed.answer(Subject::Overlap, &parts, text)
        });
    }
}

/// The answer for pressed parts that overlap by more than they may
fn too_deep(found: &Relation, wanted: &Wanted, parts: [&Name; 2]) -> Option<Answer> {
    let deep = tidy(found.depth());
    let most = tidy(wanted.within - wanted.gap);
    let text = "deep in the finished object, more than these pressed parts may overlap";
    (deep > most).then(|| Answer {
        measured: Some(mm(deep)),
        limits: Some(Limits::AtMost(mm(most))),
        ..Outcome::Failed.answer(Subject::Overlap, &parts, text.into())
    })
}

/// How far a part went, for a comparison with what the design asks for. A contact is found just
/// before it happens, and nothing should fail over that
fn slid(travel: f64) -> f64 {
    tidy((travel / SLIDE_ERROR).round() * SLIDE_ERROR)
}

/// Whether a part lies on another one: it goes down until the two meet, which has to happen at once
fn check_rest(parts: [&Name; 2], upper: &Solid, lower: &Solid) -> Result<Answer, ShapeError> {
    let below = parts[1];
    let (outcome, gone, place, text) = match upper.slide_to(lower, Direction::Z.reversed()) {
        Ok(Slide::Stops { travel, place }) => {
            let gone = slid(travel);
            let (outcome, help) = if gone <= REST_WITHIN {
                (Outcome::Passed, "")
            } else {
                (
                    Outcome::Failed,
                    ". That much air is between them, so the part would drop. Move it, or make one of them longer",
                )
            };
            let at = place_text(place);
            let text = format!(" until the two meet at {at}{help}");
            (outcome, Some(gone), Some(place), text)
        }
        Ok(Slide::Free { .. }) => {
            let text =
                format!(", it meets no more than 0.02 mm of {below}, so nothing holds it there");
            (Outcome::Failed, None, None, text)
        }
        Err(SlideError::Shape(e)) => return Err(e),
        Err(e) => {
            let why = match e {
                SlideError::Unproven { from } => format!(
                    "nothing is proven from {} mm on, as it stays too close to {below} for too long. Leave a wider gap between them",
                    plain(settled(from))
                ),
                e => e.to_string(),
            };
            let text = format!("towards -z, {why}");
            return Ok(unclear(Subject::RestsOn, &parts, text));
        }
    };
    Ok(Answer {
        measured: gone.map(mm),
        limits: Some(Limits::AtMost(mm(REST_WITHIN))),
        place: place.map(Into::into),
        ..outcome.answer(Subject::RestsOn, &parts, format!("towards -z{text}"))
    })
}
