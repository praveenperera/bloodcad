//! How the parts of the finished object sit against each other

use bloodcad_kernel::{
    Affine, Direction, ORIGIN, ShapeError, Slide, SlideError, Solid, V3, in_parallel,
};
use bloodcad_units::Volume;

use super::file::Filed;
use super::relation::{Depth, Relation};
use super::{Outcome, box_gap, inside, mm, unclear};
use crate::fault::Result;
use crate::name::Name;
use crate::printer::{Fit, Gap, Printer};
use crate::report::{Answer, Limits, Subject, Verdict};
use crate::require::{FitRule, GAP_WITHIN, PartFit};
use crate::text::{place_text, plain, point_text, settled, tidy};

/// How far a part may still go down before it meets the one that it rests on, in mm
const REST_WITHIN: f64 = 0.05;

/// A slide is measured to this, in mm
const SLIDE_ERROR: f64 = 0.001;

/// A gap that the design asked for, for a printer
pub(super) struct Wanted {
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
    pub(super) fn of(fit: &PartFit, printer: &Printer) -> Result<Option<Self>> {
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
            (FitRule::Press, _) => {
                let gap = printer.gap(Fit::Press).in_mm();
                Some(Self {
                    gap,
                    allowance: 0.0,
                    least: tidy(gap - GAP_WITHIN),
                    most: tidy(gap + GAP_WITHIN),
                    is_pressed: true,
                    class: Some(Fit::Press),
                    pull: ORIGIN,
                })
            }
            (FitRule::Clearance { .. } | FitRule::RestsOn, _) => None,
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
        let pulled = if self.pull.len() > 0.0 {
            format!(", with the second part moved by {}", point_text(self.pull))
        } else {
            String::new()
        };
        format!("wanted {size}{class}{hole}{pulled}")
    }

    fn answer(&self, outcome: Outcome, parts: [&Name; 2], gap: f64, more: &str) -> Answer {
        Answer {
            measured: Some(mm(gap)),
            limits: Some(Limits::Between(mm(self.least), mm(self.most))),
            ..outcome.answer(Subject::Clearance, &parts, format!("{}{more}", self.told()))
        }
    }

    /// The answer for parts whose gap or overlap nobody knows
    fn unknown(&self, parts: [&Name; 2], why: &str, place: Option<V3>) -> Answer {
        Answer {
            place: place.map(Into::into),
            limits: Some(Limits::Between(mm(self.least), mm(self.most))),
            ..unclear(
                Subject::Clearance,
                &parts,
                format!("{}. Nothing is measured, as {why}", self.told()),
            )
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
        self.judge(parts, a, &other, &Relation::of(a, &other)?)
    }

    /// The answer for two parts, of which the second one is where the gap is measured
    pub(super) fn judge(
        &self,
        parts: [&Name; 2],
        a: &Solid,
        other: &Solid,
        relation: &Relation,
    ) -> std::result::Result<Answer, ShapeError> {
        if self.is_pressed {
            let sunk = self.sunk(relation)?;
            return self.judge_pressed(parts, a, other, &sunk);
        }
        match relation {
            Relation::Apart { gap } => self.judge_gap(parts, a, other, tidy(*gap)),
            Relation::Touch => self.judge_gap(parts, a, other, 0.0),
            Relation::Share(s) => {
                // shared material is no gap at all, wherever its surfaces are
                let text = format!(". They overlap there, {}", inside(s.bounds()));
                Ok(Answer {
                    place: Some(s.bounds().center().into()),
                    ..self.answer(Outcome::Failed, parts, 0.0, &text)
                })
            }
            Relation::Unknown(e) => Ok(self.unknown(parts, &no_overlap(e), None)),
        }
    }

    /// How deep pressed parts are in each other
    fn sunk(&self, relation: &Relation) -> std::result::Result<Sunk, ShapeError> {
        Ok(match relation {
            Relation::Apart { gap } => Sunk::Not { gap: *gap },
            Relation::Touch => Sunk::Not { gap: 0.0 },
            Relation::Share(shared) => Sunk::In(shared.depth(tidy(-self.least))?),
            Relation::Unknown(e) => Sunk::Unknown(no_overlap(e)),
        })
    }

    fn judge_pressed(
        &self,
        parts: [&Name; 2],
        a: &Solid,
        b: &Solid,
        sunk: &Sunk,
    ) -> std::result::Result<Answer, ShapeError> {
        match sunk {
            Sunk::Not { gap } => self.judge_gap(parts, a, b, tidy(*gap)),
            Sunk::In(Depth::Over { found }) => self.judge_gap(parts, a, b, tidy(-found)),
            Sunk::In(Depth::Within { found, corner }) => {
                let answer = self.judge_gap(parts, a, b, tidy(-found))?;
                Ok(match corner {
                    None => answer,
                    Some(corner) => Answer {
                        text: format!("{}{}", answer.text, corner.told()),
                        ..answer
                    },
                })
            }
            Sunk::In(Depth::Unclear { place }) => {
                Ok(self.unknown(parts, &no_depth(*place), Some(*place)))
            }
            Sunk::Unknown(why) => Ok(self.unknown(parts, why, None)),
        }
    }

    /// The answer for a gap that is known
    fn judge_gap(
        &self,
        parts: [&Name; 2],
        a: &Solid,
        other: &Solid,
        gap: f64,
    ) -> std::result::Result<Answer, ShapeError> {
        if (self.least..=self.most).contains(&gap) {
            return Ok(self.answer(Outcome::Passed, parts, gap, ""));
        }
        if gap > 0.0 {
            // two parts can be closer in another place than the one that was meant
            let at = a.closest_points(other)?.first;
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

/// How deep two pressed parts are in each other
pub(super) enum Sunk {
    /// Not at all, with this gap between them
    Not {
        gap: f64,
    },
    In(Depth),
    /// Nobody knows, and this is why
    Unknown(String),
}

/// Checks that no two parts share material, and then each fit
pub(super) fn check<'a>(
    filed: &[Filed<'_>],
    fits: impl Iterator<Item = &'a PartFit> + Clone,
    printer: &Printer,
    answers: &mut Vec<Answer>,
) {
    let pressed: Vec<Press<'_>> = fits
        .clone()
        .filter(|f| f.rule == FitRule::Press)
        .filter_map(|fit| {
            let wanted = Wanted::of(fit, printer).ok()??;
            Some(Press { fit, wanted })
        })
        .collect();
    let sunk = check_overlaps(filed, &pressed, answers);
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
        let found = match Wanted::of(fit, printer) {
            Ok(Some(wanted)) => match sunk.iter().find(|(f, _)| std::ptr::eq(*f, *fit)) {
                Some((_, sunk)) => wanted.judge_pressed(parts, a, b, sunk),
                None => wanted.measure(parts, a, b),
            },
            Ok(None) => check_rest(parts, a, b),
            Err(fault) => {
                return super::about(
                    Answer::new(subject, Verdict::Fails, fault.reason.clone()),
                    &parts,
                );
            }
        };
        found.unwrap_or_else(|e: ShapeError| cannot_compare(subject, parts, e))
    }));
}

fn cannot_compare(subject: Subject, parts: [&Name; 2], e: ShapeError) -> Answer {
    let text = format!("the two cannot be compared: {e}");
    unclear(subject, &parts, text)
}

/// A press fit of a design
struct Press<'f> {
    fit: &'f PartFit,
    wanted: Wanted,
}

/// Requires that no two parts of the finished object share material. Gives how deep pressed ones are
/// in each other, as their fits ask for the same and it takes the most time
fn check_overlaps<'f>(
    filed: &[Filed<'_>],
    pressed: &[Press<'f>],
    answers: &mut Vec<Answer>,
) -> Vec<(&'f PartFit, Sunk)> {
    let boxes: Vec<_> = filed.iter().map(|f| f.placed.bounds()).collect();
    let pairs = (0..filed.len()).flat_map(|i| (i + 1..filed.len()).map(move |j| (i, j)));
    let close: Vec<(usize, usize)> = pairs
        .filter(|&(i, j)| box_gap(boxes[i], boxes[j]) <= 0.0)
        .collect();
    let found = in_parallel(&close, |&(i, j)| {
        let (mut a, mut b) = (&filed[i], &filed[j]);
        let parts = [&a.piece.name, &b.piece.name];
        let turned = [parts[1], parts[0]];
        let press = pressed
            .iter()
            .find(|p| p.fit.parts() == parts || p.fit.parts() == turned);
        // in the order of the fit, so that both measure the same
        if press.is_some_and(|p| p.fit.parts() != parts) {
            (a, b) = (b, a);
        }
        Relation::of(&a.placed, &b.placed)
            .and_then(|r| judge_overlap(&r, press.map(|p| &p.wanted), parts))
            .map(|(fault, sunk)| (fault, press.map(|p| p.fit).zip(sunk)))
            .unwrap_or_else(|e| (Some(cannot_compare(Subject::Overlap, parts, e)), None))
    });
    let (faults, sunk): (Vec<_>, Vec<_>) = found.into_iter().unzip();
    let faults: Vec<Answer> = faults.into_iter().flatten().collect();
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
    sunk.into_iter().flatten().collect()
}

/// The answer for two parts that share more material than they may, and how deep pressed ones are in
/// each other. Only pressed parts may share any
pub(super) fn judge_overlap(
    found: &Relation,
    press: Option<&Wanted>,
    parts: [&Name; 2],
) -> std::result::Result<(Option<Answer>, Option<Sunk>), ShapeError> {
    let Some(wanted) = press else {
        let fault = found.fault(Subject::Overlap, parts, "in the finished object");
        return Ok((fault, None));
    };
    let sunk = wanted.sunk(found)?;
    Ok((too_deep(&sunk, wanted, parts), Some(sunk)))
}

/// Why nobody can tell how deep two parts are in each other, when the kernel refuses what they share
fn no_overlap(e: &ShapeError) -> String {
    format!("what the two share cannot be computed, so they may overlap by any depth: {e}")
}

/// The same when what they share is known, but not how deep it is
fn no_depth(place: V3) -> String {
    format!(
        "nobody can tell how deep the two are in each other near {}",
        point_text(place)
    )
}

/// The answer for pressed parts that overlap by more than they may
fn too_deep(sunk: &Sunk, wanted: &Wanted, parts: [&Name; 2]) -> Option<Answer> {
    let most = tidy(-wanted.least);
    let limits = Some(Limits::AtMost(mm(most)));
    let unknown = |why: &str, place: Option<V3>| {
        let text = format!("in the finished object, {why}. Pressed parts may overlap by so much");
        Some(Answer {
            limits,
            place: place.map(Into::into),
            ..unclear(Subject::Overlap, &parts, text)
        })
    };
    let deep = match sunk {
        Sunk::Not { .. } => 0.0,
        Sunk::In(Depth::Within { found, .. } | Depth::Over { found }) => tidy(*found),
        Sunk::In(Depth::Unclear { place }) => return unknown(&no_depth(*place), Some(*place)),
        Sunk::Unknown(why) => return unknown(why, None),
    };
    let text = "deep in the finished object, more than these pressed parts may overlap";
    (deep > most).then(|| Answer {
        measured: Some(mm(deep)),
        limits,
        ..Outcome::Failed.answer(Subject::Overlap, &parts, text.into())
    })
}

/// How far a part went, for a comparison with what the design asks for. A contact is found just
/// before it happens, and nothing should fail over that
fn slid(travel: f64) -> f64 {
    tidy((travel / SLIDE_ERROR).round() * SLIDE_ERROR)
}

/// Whether a part lies on another one: it goes down until the two meet, which has to happen at once
fn check_rest(
    parts: [&Name; 2],
    upper: &Solid,
    lower: &Solid,
) -> std::result::Result<Answer, ShapeError> {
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
