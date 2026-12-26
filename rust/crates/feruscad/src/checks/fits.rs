//! How the parts of the finished object sit against each other

mod bodies;
mod pressed;
mod rest;
mod sides;

use feruscad_kernel::{Affine, ORIGIN, ShapeError, Solid, V3, in_parallel};
use feruscad_units::{Length, Volume};

use self::bodies::Both;
use self::pressed::{Sunk, too_deep};
use super::file::Filed;
use super::relation::Relation;
use super::{Outcome, box_gap, inside, mm, unclear};
use crate::fault::Result;
use crate::item::PartItem;
use crate::name::Name;
use crate::part::Body;
use crate::printer::{Fit, Gap, Printer};
use crate::report::{Answer, Basis, Limits, Subject, Verdict};
use crate::require::{FitRule, FitSide, PartFit, SLIDE_ERROR};
use crate::text::{plain, point_text, tidy};

/// A gap that the design asked for, for a printer
pub(super) struct Wanted {
    /// In mm. Below zero, the parts overlap by that much
    gap: f64,
    /// What of it is for a round hole that prints too small
    allowance: f64,
    /// The least and the most that may be measured, in mm
    least: f64,
    most: f64,
    /// Whether the parts may be in each other, down to the least gap
    is_press: bool,
    /// Whether they are in each other by no more than what a measure may be off, as one has the size of
    /// its seat
    is_seat: bool,
    /// The class of the fit, unless the design asked for a number
    class: Option<Fit>,
    /// How much wider the class is for the filaments of both parts, in mm
    bias: f64,
    /// Moves the second part before the gap is measured
    pull: V3,
}

impl Wanted {
    /// None for parts that rest on each other
    pub(super) fn of(
        filed: &[Filed<'_>],
        fit: &PartFit,
        printer: &Printer,
    ) -> Result<Option<Self>> {
        let sides = fit.sides();
        let bodies = filed
            .iter()
            .filter(|f| sides.iter().any(|side| *side.item() == f.piece.item))
            .flat_map(|f| &f.piece.bodies);
        let bias = printer.bias_for(bodies.map(Body::filament));
        let limits = fit.limits(printer, bias)?;
        Ok(match (fit.rule, limits) {
            (FitRule::Clearance { gap, pull, .. }, Some(limits)) => Some(Self {
                gap: limits.gap,
                allowance: limits.allowance,
                least: limits.least(),
                most: limits.most(),
                is_press: false,
                is_seat: false,
                class: match gap {
                    Gap::Fit(fit) => Some(fit),
                    Gap::Exact(_) => None,
                },
                bias: bias.in_mm(),
                pull: pull.into(),
            }),
            (FitRule::Press { pull, .. }, Some(limits)) => Some(Self {
                class: Some(Fit::Press),
                bias: bias.in_mm(),
                pull: pull.into(),
                ..Self::overlap(limits)
            }),
            (FitRule::PressBy { .. }, Some(limits)) => Some(Self::overlap(limits)),
            (FitRule::Seats, Some(limits)) => Some(Self {
                is_seat: true,
                ..Self::overlap(limits)
            }),
            (
                FitRule::Clearance { .. }
                | FitRule::Press { .. }
                | FitRule::PressBy { .. }
                | FitRule::RestsOn(_)
                | FitRule::Seats,
                _,
            ) => None,
        })
    }

    /// The wanted gap and where it comes from
    fn told(&self) -> String {
        if self.is_seat {
            return "wanted a part in a seat of its size, so that the two touch".into();
        }
        let gap = self.gap - self.allowance;
        let size = if gap < 0.0 {
            format!("an overlap of {} mm", plain(-gap))
        } else {
            format!("{} mm", plain(gap))
        };
        let class = self
            .class
            .map_or(String::new(), |fit| format!(" for a {fit} fit"));
        let filament = match self.bias {
            by if self.class.is_none() || by == 0.0 => String::new(),
            by if by > 0.0 => format!(", {} mm more than usual for the filament", plain(by)),
            by => format!(", {} mm less than usual for the filament", plain(-by)),
        };
        let hole = if self.allowance == 0.0 {
            String::new()
        } else {
            let more = plain(self.allowance);
            format!(", and {more} mm for a hole that prints too small")
        };
        // whoever asked for an overlap, or gets one in the model, would look for it there
        let model = tidy(self.gap);
        let left = if self.allowance == 0.0 || (gap > 0.0 && model > 0.0) {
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
        format!("wanted {size}{class}{filament}{hole}{left}{pulled}")
    }

    fn answer(&self, outcome: Outcome, parts: [&Name; 2], gap: f64, more: &str) -> Answer {
        Answer {
            measured: Some(mm(gap)),
            limits: Some(Limits::Between(mm(self.least), mm(self.most))),
            ..outcome.answer(
                Basis::Bounded,
                Subject::Clearance,
                &parts,
                format!("{}{more}", self.told()),
            )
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
        if self.is_press {
            return self.judge_press(parts, a, other, &self.sunk(relation)?);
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

    /// The answer for parts with this gap between them, which is 0 when they touch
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
        // parts that should press and only touch are as wrong as those with a gap
        if gap > 0.0 || self.is_press {
            // two parts can be closer in another place than the one that was meant
            let at = a.closest_points(other)?.first;
            let text = format!(". The parts are closest at {}", point_text(at));
            return Ok(Answer {
                place: Some(at.into()),
                ..self.answer(Outcome::Failed, parts, gap, &text)
            });
        }
        let hint = ". They touch. If they should rest on each other, `pulled` measures the gap after a move, and `rests_on` asks whether they do";
        Ok(self.answer(Outcome::Failed, parts, gap, hint))
    }
}

/// Two parts of the finished object that a fit lets into each other, and how deep. Whoever reads the files
/// cannot tell it from a mistake without that
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MayOverlap {
    pub(crate) parts: [Name; 2],
    /// The width of the widest ball that may fit into what the two share
    pub(crate) most: Length,
}

/// Checks that no two parts share material, and then each fit. Gives the overlaps that the fits allow
pub(super) fn check<'a>(
    filed: &[Filed<'_>],
    fits: impl Iterator<Item = &'a PartFit> + Clone,
    printer: &Printer,
    answers: &mut Vec<Answer>,
) -> Vec<MayOverlap> {
    let pressed: Vec<Press<'_>> = fits
        .clone()
        .filter(|f| f.is_press() || f.rule == FitRule::Seats)
        .filter_map(|fit| {
            let wanted = Wanted::of(filed, fit, printer).ok()??;
            Some(Press { fit, wanted })
        })
        // a model with a gap in the hole has no overlap that could be too deep
        .filter(|press| press.wanted.may_overlap())
        .collect();
    let sunk = check_overlaps(filed, &pressed, answers);
    let mut allowed: Vec<MayOverlap> = Vec::new();
    for press in &pressed {
        let items = press.fit.sides().map(FitSide::item);
        let is_there = |item: &PartItem| filed.iter().any(|f| f.piece.item == *item);
        if !items.into_iter().all(is_there) {
            continue;
        }
        let own = sunk.iter().find(|(pair, _, _)| same_pair(*pair, items));
        let parts = items.map(PartItem::name);
        let most = Length::mm(press.wanted.deepest(own.map(|(_, _, depth)| depth)));
        if let Some(overlap) = allowed
            .iter_mut()
            .find(|overlap| same_pair(overlap.parts.each_ref(), parts.each_ref()))
        {
            overlap.most = overlap.most.min(most);
        } else {
            allowed.push(MayOverlap { parts, most });
        }
    }
    let fits: Vec<&PartFit> = fits.collect();
    let told = in_parallel(&fits, |fit| {
        let subject = fit.subject();
        let both = match Both::of(filed, fit, subject) {
            Ok(both) => both,
            Err(answer) => return *answer,
        };
        let ([a, b], parts) = (both.solids(), both.parts);
        if let FitRule::RestsOn(options) = fit.rule {
            let rests = rest::check(&both, options);
            return both.told(rests.unwrap_or_else(|e| cannot_compare(subject, parts, e)));
        }
        let found = match Wanted::of(filed, fit, printer) {
            Ok(Some(wanted)) => {
                let items = fit.sides().map(FitSide::item);
                let measured = sunk.iter().find(|(pair, limits, _)| {
                    same_pair(*pair, items) && *limits == wanted.depth_limits()
                });
                match measured {
                    Some((_, _, depth)) if wanted.is_press && wanted.pull == ORIGIN => {
                        wanted.judge_press(parts, a, b, depth)
                    }
                    _ => wanted.measure(parts, a, b),
                }
            }
            Ok(None) => Ok(unclear(subject, &parts, "it asks for no gap".into())),
            Err(fault) => {
                return super::about(
                    Answer::new(subject, Verdict::NotClear, fault.reason.clone()),
                    &parts,
                );
            }
        };
        both.told(found.unwrap_or_else(|e: ShapeError| cannot_compare(subject, parts, e)))
    });
    answers.extend(fits.iter().zip(told).map(|(fit, answer)| Answer {
        detail: fit.detail(),
        ..answer
    }));
    sides::check(filed, &fits, printer, answers);
    allowed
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

fn same_pair<T: Eq>(one: [&T; 2], [a, b]: [&T; 2]) -> bool {
    one == [a, b] || one == [b, a]
}

/// A depth proof for the two items, made against these limits in mm
type PairDepth<'a> = ([&'a PartItem; 2], [f64; 2], Sunk);

/// Requires that no two parts of the finished object share material. Gives how deep pressed ones are
/// in each other, as their fits ask for the same and it takes the most time
fn check_overlaps<'f>(
    filed: &[Filed<'f>],
    pressed: &[Press<'_>],
    answers: &mut Vec<Answer>,
) -> Vec<PairDepth<'f>> {
    let boxes: Vec<_> = filed.iter().map(|f| f.placed.bounds()).collect();
    let pairs = (0..filed.len()).flat_map(|i| (i + 1..filed.len()).map(move |j| (i, j)));
    let close: Vec<(usize, usize)> = pairs
        .filter(|&(i, j)| box_gap(boxes[i], boxes[j]) <= 0.0)
        .collect();
    let found = in_parallel(&close, |&(i, j)| {
        let (mut a, mut b) = (&filed[i], &filed[j]);
        let items = [&a.piece.item, &b.piece.item];
        let parts = [&a.piece.name, &b.piece.name];
        let press = pressed
            .iter()
            .filter(|p| same_pair(p.fit.sides().map(FitSide::item), items))
            // Use the smallest allowed depth for the assembled pair.
            .min_by(|a, b| b.wanted.least.total_cmp(&a.wanted.least));
        // in the order of the fit, so that both measure the same
        if press.is_some_and(|p| p.fit.sides().map(FitSide::item) != items) {
            (a, b) = (b, a);
        }
        let wanted = press.map(|p| &p.wanted);
        Relation::of(&a.placed, &b.placed)
            .and_then(|r| judge_overlap(&r, wanted, parts))
            .map(|(fault, sunk)| {
                let measured = wanted
                    .zip(sunk)
                    .map(|(w, depth)| (items, w.depth_limits(), depth));
                (fault, measured)
            })
            .unwrap_or_else(|e| (Some(cannot_compare(Subject::Overlap, parts, e)), None))
    });
    let (faults, sunk): (Vec<_>, Vec<_>) = found.into_iter().unzip();
    let faults: Vec<Answer> = faults.into_iter().flatten().collect();
    let is_good = faults.is_empty();
    answers.extend(faults);
    if is_good && filed.len() > 1 {
        let parts: Vec<&Name> = filed.iter().map(|f| &f.piece.name).collect();
        let text = if pressed.iter().any(|p| p.wanted.is_seat) {
            "no two parts share material in the finished object, except for pressed ones and what facets take up in a seat"
        } else {
            "no two parts share material in the finished object, except for pressed ones"
        };
        answers.push(Answer {
            measured: Some(Volume::ZERO.into()),
            limits: Some(Limits::AtMost(Volume::ZERO.into())),
            ..Outcome::Passed.answer(Basis::Bounded, Subject::Overlap, &parts, text.into())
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

/// How far a part went, for a comparison with what the design asks for. A contact is found just
/// before it happens, and nothing should fail over that
fn slid(travel: f64) -> f64 {
    tidy((travel / SLIDE_ERROR).round() * SLIDE_ERROR)
}
