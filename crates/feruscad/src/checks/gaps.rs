//! Whether the bodies of a part that prints in one piece come apart

use feruscad_kernel::{
    BoxPosition, Limit, ShapeError, ShapeErrorKind::Nothing, Solid, V3, block, v3,
};

use super::file::Filed;
use super::{Outcome, about, box_gap, mm, unclear};
use crate::printer::{Gap, LEAST_GAP, Printer};
use crate::report::{Answer, Basis, Limits, Subject, Verdict};
use crate::require::GapLimits;
use crate::text::{place_text, plain, settled, tidy};

/// So many pairs of bodies that are too close get an answer of their own
const PAIRS_SHOWN: usize = 8;

/// Two bodies of a part and the place between them where they come closest
#[derive(Clone, Copy)]
struct BodyPair {
    first: usize,
    second: usize,
    gap: f64,
    at: V3,
}

/// Every pair of bodies that is closer than `least`, the closest first. Without any, only the
/// closest pair of all
fn close_pairs(bodies: &[Solid], least: f64) -> Result<Vec<BodyPair>, Limit> {
    let boxes: Vec<_> = bodies.iter().map(Solid::bounds).collect();
    let mut found = Vec::new();
    let mut best = f64::INFINITY;
    for first in 0..bodies.len() {
        for second in first + 1..bodies.len() {
            if box_gap(boxes[first], boxes[second]) >= least.max(best) {
                continue;
            }
            let closest = bodies[first].closest_points(&bodies[second])?;
            best = best.min(closest.distance);
            found.push(BodyPair {
                first,
                second,
                gap: closest.distance,
                at: (closest.first + closest.second) * 0.5,
            });
        }
    }
    found.sort_by(|a, b| a.gap.total_cmp(&b.gap));
    let close = found.iter().take_while(|p| p.gap < least).count();
    found.truncate(close.max(1));
    Ok(found)
}

/// Says how many pairs are left out, after the last one that is shown
fn more(k: usize, pairs: &[BodyPair], what: &str) -> String {
    if k + 1 == PAIRS_SHOWN && pairs.len() > PAIRS_SHOWN {
        format!(
            ". {} more pairs of bodies {what}",
            pairs.len() - PAIRS_SHOWN
        )
    } else {
        String::new()
    }
}

/// What of a body is in the first layer. None for one that has nothing there that a printer could
/// lay down
fn in_first_layer(body: &Solid, layer: f64) -> Result<Option<Solid>, ShapeError> {
    let b = body.bounds();
    // a slicer looks at the middle of a layer
    if b.low.z >= layer / 2.0 {
        return Ok(None);
    }
    let (size, middle) = (b.size(), b.center());
    let slab = block(
        v3(size.x + 2.0, size.y + 2.0, layer / 2.0 + 1.0),
        BoxPosition::Center(v3(middle.x, middle.y, layer / 4.0 - 0.5)),
    )?;
    match body.intersect(&slab) {
        // it starts just below the middle
        Err(e) if e.kind == Nothing => Ok(None),
        shared => shared.map(Some),
    }
}

impl Filed<'_> {
    /// How far the bodies are from each other, and what is left of that in the first layer, which a
    /// printer squeezes wider
    pub(super) fn check_body_gaps(
        &self,
        printer: &Printer,
        answers: &mut Vec<Answer>,
    ) -> Result<(), Limit> {
        let piece = self.piece;
        let limits = piece.options.gap_apart(&piece.name, &piece.bodies, printer);
        let limits = match limits {
            Ok(Some(limits)) => limits,
            Ok(None) => return Ok(()),
            Err(fault) => {
                let failed = Answer::new(
                    Subject::BodyGap,
                    Verdict::Fails(Basis::Exhaustive),
                    fault.reason.clone(),
                );
                answers.push(about(failed, &[&piece.name]));
                return Ok(());
            }
        };
        let bodies = self.placed.bodies()?;
        let labels = self.body_labels(&bodies);
        answers.extend(self.check_apart(&bodies, &labels, limits)?);
        self.check_first_layer(&labels, printer, answers)
    }

    /// What each body is called, by where it is in the finished object
    pub(super) fn body_labels(&self, bodies: &[Solid]) -> Vec<String> {
        let name = &self.piece.name;
        let label = |(i, b): (usize, &Solid)| match bodies {
            [_] => name.to_string(),
            _ => {
                let at = place_text(b.bounds().center());
                format!("{name} body {} around {at}", i + 1)
            }
        };
        bodies.iter().enumerate().map(label).collect()
    }

    fn check_apart(
        &self,
        bodies: &[Solid],
        labels: &[String],
        limits: GapLimits,
    ) -> Result<Vec<Answer>, Limit> {
        let class = match self.piece.options.body_gap {
            Gap::Fit(fit) => format!(" for a {fit} fit"),
            Gap::Exact(_) => String::new(),
        };
        let (wanted, least) = (limits.gap, limits.least());
        let pairs = close_pairs(bodies, least)?;
        let answer = |(k, c): (usize, &BodyPair)| {
            let (outcome, help) = if tidy(c.gap) >= least {
                (Outcome::Passed, String::new())
            } else {
                let help = format!(
                    ". Wanted {} mm{class}, or they may print as one. Move them apart, or set `body_gap` of the part{}",
                    plain(wanted),
                    more(k, &pairs, "are too close")
                );
                (Outcome::Failed, help)
            };
            let text = format!(
                "between {} and {} at {}, where these bodies come closest{help}",
                labels[c.first],
                labels[c.second],
                place_text(c.at)
            );
            Answer {
                measured: Some(mm(settled(c.gap))),
                limits: Some(Limits::AtLeast(mm(least))),
                place: Some(c.at.into()),
                ..outcome.answer(Basis::Bounded, Subject::BodyGap, &[&self.piece.name], text)
            }
        };
        let shown = pairs.iter().enumerate().take(PAIRS_SHOWN);
        Ok(shown.map(answer).collect())
    }

    fn check_first_layer(
        &self,
        labels: &[String],
        printer: &Printer,
        answers: &mut Vec<Answer>,
    ) -> Result<(), Limit> {
        let (layer, spread) = (
            printer.first_layer().in_mm(),
            printer.first_layer_spread().in_mm(),
        );
        let parts = [&self.piece.name];
        let (mut low, mut owner) = (Vec::new(), Vec::new());
        for (i, body) in self.lying.bodies()?.iter().enumerate() {
            match in_first_layer(body, layer) {
                Ok(Some(there)) => {
                    low.push(there);
                    owner.push(i);
                }
                Ok(None) => {}
                Err(e) => {
                    let text = format!("the first layer of {} could not be cut: {e}", labels[i]);
                    answers.push(unclear(Subject::FirstLayer, &parts, text));
                    return Ok(());
                }
            }
        }
        let lost = 2.0 * spread;
        let met = close_pairs(&low, lost + LEAST_GAP)?;
        for (k, c) in met.iter().enumerate().take(PAIRS_SHOWN) {
            let left = settled((c.gap - lost).max(0.0));
            let at = self.piece.assemble.point(c.at);
            let (outcome, advice) = if left >= LEAST_GAP {
                (Outcome::Passed, String::new())
            } else {
                let help = if self.piece.before.is_some() {
                    "Bevel the edges on the bed"
                } else {
                    "Give the part a `relief`, bevel the edges on the bed"
                };
                let advice = format!(
                    ", so they may stick together. {help}, or let the slicer narrow the first layer{}",
                    more(k, &met, "come that close")
                );
                (Outcome::Warned, advice)
            };
            let text = format!(
                "left between {} and {} in the first layer at {}. They are {} mm apart there, and each side spreads by {} mm{advice}",
                labels[owner[c.first]],
                labels[owner[c.second]],
                place_text(at),
                plain(settled(c.gap)),
                plain(spread),
            );
            answers.push(Answer {
                measured: Some(mm(left)),
                limits: Some(Limits::AtLeast(mm(LEAST_GAP))),
                place: Some(at.into()),
                ..outcome.answer(Basis::Bounded, Subject::FirstLayer, &parts, text)
            });
        }
        Ok(())
    }
}
