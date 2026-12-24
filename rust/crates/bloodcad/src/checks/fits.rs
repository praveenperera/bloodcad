//! How the parts of the finished object sit against each other

mod bodies;
mod pressed;
mod rest;
mod sides;

use bloodcad_kernel::{Affine, ShapeError, Solid, V3, in_parallel};
use bloodcad_units::Volume;

use self::bodies::Both;
use super::file::Filed;
use super::relation::Relation;
use super::{Outcome, box_gap, inside, mm, unclear};
use crate::fault::Result;
use crate::name::Name;
use crate::printer::{Fit, Gap, Printer};
use crate::report::{Answer, Limits, Subject, Verdict};
use crate::require::{FitRule, FitSide, PartFit, SLIDE_ERROR};
use crate::text::{plain, point_text, tidy};

/// A gap that the design asked for, for a printer
struct Wanted {
    /// In mm. Below zero, the parts overlap by that much
    gap: f64,
    /// What of it is for a round hole that prints too small
    allowance: f64,
    /// The least and the most that may be measured, in mm
    least: f64,
    most: f64,
    /// Whether the parts go together with force
    is_pressed: bool,
    /// The class of the fit, unless the design asked for a number
    class: Option<Fit>,
    /// Moves the second part before the gap is measured
    pull: V3,
}

impl Wanted {
    /// None for parts that rest on each other
    fn of(fit: &PartFit, printer: &Printer) -> Result<Option<Self>> {
        let limits = fit.limits(printer)?;
        Ok(match (fit.rule, limits) {
            (FitRule::Clearance { gap, pull, .. }, Some(limits)) => Some(Self {
                gap: limits.gap,
                allowance: limits.allowance,
                least: limits.least(),
                most: limits.most(),
                is_pressed: false,
                class: match gap {
                    Gap::Fit(fit) => Some(fit),
                    Gap::Exact(_) => None,
                },
                pull: pull.into(),
            }),
            (FitRule::Press { .. }, Some(limits)) => Some(Self {
                class: Some(Fit::Press),
                ..Self::overlap(limits)
            }),
            (FitRule::PressBy { .. }, Some(limits)) => Some(Self::overlap(limits)),
            (FitRule::RestsOn(_), _) | (_, None) => None,
        })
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
        // whoever asked for an overlap would look for it in the model
        let model = tidy(self.gap);
        let left = if self.allowance == 0.0 || gap > 0.0 {
            String::new()
        } else if model > 0.0 {
            format!(", so a gap of {} mm in the model", plain(model))
        } else if model < 0.0 {
            format!(", so an overlap of {} mm in the model", plain(-model))
        } else {
            ", so the two only touch in the model".into()
        };
        let pulled = if self.pull.len() > 0.0 {
            format!(", with the second part moved by {}", point_text(self.pull))
        } else {
            String::new()
        };
        format!("wanted {size}{class}{hole}{left}{pulled}")
    }

    fn answer(&self, outcome: Outcome, parts: [&Name; 2], gap: f64, more: &str) -> Answer {
        Answer {
            measured: Some(mm(gap)),
            limits: Some(Limits::Between(mm(self.least), mm(self.most))),
            ..outcome.answer(Subject::Clearance, &parts, format!("{}{more}", self.told()))
        }
    }

    /// Measures the gap between two parts of the finished object
    fn measure(
        &self,
        parts: [&Name; 2],
        a: &Solid,
        b: &Solid,
    ) -> std::result::Result<Answer, ShapeError> {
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
        if (self.least..=self.most).contains(&gap) {
            return Ok(self.answer(Outcome::Passed, parts, gap, ""));
        }
        if gap > 0.0 {
            // two parts can be closer in another place than the one that was meant
            let at = a.closest_points(&other)?.first;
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
        .filter(|f| matches!(f.rule, FitRule::Press { .. } | FitRule::PressBy { .. }))
        .filter_map(|f| Some((f, Wanted::of(f, printer).ok()??)))
        // a model with a gap in the hole has no overlap that could be too deep
        .filter(|(_, wanted)| wanted.is_pressed)
        .collect();
    check_overlaps(filed, &pressed, answers);
    let fits: Vec<&PartFit> = fits.collect();
    answers.extend(in_parallel(&fits, |fit| {
        let subject = match fit.rule {
            FitRule::RestsOn(_) => Subject::RestsOn,
            FitRule::Clearance { .. } | FitRule::Press { .. } | FitRule::PressBy { .. } => {
                Subject::Clearance
            }
        };
        let both = match Both::of(filed, fit, subject) {
            Ok(both) => both,
            Err(answer) => return *answer,
        };
        let ([a, b], parts) = (both.solids(), both.parts);
        if let FitRule::RestsOn(options) = fit.rule {
            let rests = rest::check(&both, options);
            return both.told(rests.unwrap_or_else(|e| cannot_compare(subject, parts, e)));
        }
        let found = match Wanted::of(fit, printer) {
            Ok(Some(wanted)) if measures_overlap(fit.rule) => wanted.measure_overlap(parts, a, b),
            Ok(Some(wanted)) => wanted.measure(parts, a, b),
            Ok(None) => Ok(unclear(subject, &parts, "it asks for no gap".into())),
            Err(fault) => {
                return super::about(
                    Answer::new(subject, Verdict::Fails, fault.reason.clone()),
                    &parts,
                );
            }
        };
        both.told(found.unwrap_or_else(|e: ShapeError| cannot_compare(subject, parts, e)))
    }));
    sides::check(filed, &fits, printer, answers);
}

/// Whether a fit is about an overlap that a gap of zero cannot stand for
fn measures_overlap(rule: FitRule) -> bool {
    matches!(
        rule,
        FitRule::PressBy { .. }
            | FitRule::Press {
                in_round_hole: true
            }
    )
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
        let items = [&a.piece.item, &b.piece.item];
        let is_between = |f: &PartFit| {
            let own = f.sides().map(FitSide::item);
            own == items || own == [items[1], items[0]]
        };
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
    let most = tidy(-wanted.least);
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
