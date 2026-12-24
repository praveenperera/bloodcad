//! The two things that meet in a fit, each one object that prints or one body of it

use std::sync::Arc;

use bloodcad_kernel::Solid;

use super::super::{about, unclear};
use super::cannot_compare;
use crate::checks::file::Filed;
use crate::item::{PartItem, Which};
use crate::name::Name;
use crate::report::{Answer, Subject, Verdict};
use crate::require::{FitSide, PartFit};
use crate::text::point_text;

/// Both sides of a fit in the finished object
pub(super) struct Both<'a> {
    /// Their names in the files
    pub(super) parts: [&'a Name; 2],
    solids: [Arc<Solid>; 2],
    /// What to call them, which tells two bodies of one part from each other
    pub(super) labels: [String; 2],
    has_bodies: bool,
}

impl<'a> Both<'a> {
    /// Fails with the answer for a fit whose parts are not whole, or have no such body
    pub(super) fn of(
        filed: &'a [Filed<'_>],
        fit: &PartFit,
        subject: Subject,
    ) -> Result<Self, Box<Answer>> {
        let sides = fit.sides();
        let named = |side: &FitSide| {
            let own = filed.iter().find(|f| f.piece.item == *side.item());
            own.ok_or_else(|| {
                let (verdict, text) = missing(filed, side.item());
                // with the number, so that an exception for one that is missing is about no other
                let called =
                    sides.map(|side| side.item().name().unwrap_or_else(|_| side.part().clone()));
                Box::new(about(
                    Answer::new(subject, verdict, text),
                    &called.each_ref(),
                ))
            })
        };
        let (first, second) = (named(sides[0])?, named(sides[1])?);
        let parts = [&first.piece.name, &second.piece.name];
        let seat = |filed: &Filed<'_>, side: &FitSide| {
            let Some(body) = side.body else {
                return Ok((filed.placed.clone(), side.item().to_string()));
            };
            let bodies = filed.placed.bodies();
            let bodies =
                bodies.map_err(|limit| Box::new(cannot_compare(subject, parts, limit.into())))?;
            let at = body.inside.into();
            let rows: Vec<usize> = (0..bodies.len())
                .filter(|&row| bodies[row].contains(at))
                .collect();
            // a file far from the origin rounds a body so much that the point may be outside
            let [row] = rows[..] else {
                let text = format!(
                    "{} bodies of {} have the point {} in them, as the files hold the part",
                    rows.len(),
                    side.part(),
                    point_text(at)
                );
                return Err(Box::new(unclear(subject, &parts, text)));
            };
            let label = filed.body_labels(&bodies).swap_remove(row);
            Ok((Arc::new(bodies[row].clone()), label))
        };
        let (a, one) = seat(first, sides[0])?;
        let (b, two) = seat(second, sides[1])?;
        Ok(Self {
            parts,
            solids: [a, b],
            labels: [one, two],
            has_bodies: sides.iter().any(|side| side.body.is_some()),
        })
    }

    pub(super) fn solids(&self) -> [&Solid; 2] {
        self.solids.each_ref().map(|s| &**s)
    }

    /// The same answer with the bodies that it is about, as the names of the parts do not tell them
    pub(super) fn told(&self, answer: Answer) -> Answer {
        if !self.has_bodies {
            return answer;
        }
        let [first, second] = &self.labels;
        Answer {
            text: format!("{}. It is about {first} and {second}", answer.text),
            ..answer
        }
    }
}

/// Why no object that prints is the one that a fit names. Its number may be too large, which is a mistake in
/// the design, and otherwise nobody can compare it
fn missing(filed: &[Filed<'_>], item: &PartItem) -> (Verdict, String) {
    let part = item.part();
    let own = || {
        let items = filed.iter().map(|f| &f.piece.item);
        items.filter(|i| i.part() == part).map(PartItem::which)
    };
    if own().next().is_none() {
        let text = format!(
            "{part} is no single part of the finished object. It could not be made, and an answer of its own says why"
        );
        return (Verdict::NotSupported, text);
    }
    let pieces = own().filter(|w| matches!(w, Which::Piece(_))).count();
    let pins = own().filter(|w| matches!(w, Which::Pin(_))).count();
    match item.which() {
        Which::Whole => {
            let text = format!(
                "{part} is no single part of the finished object. It is cut into {pieces} pieces, and no check looks at a fit with all of them. Name one of them with `piece`, or a loose pin with `pin`"
            );
            (Verdict::NotSupported, text)
        }
        Which::Piece(number) => {
            let text =
                format!("{part} is cut into {pieces} pieces, and there is no piece {number}");
            (Verdict::Fails, text)
        }
        Which::Pin(number) => {
            let text = format!("{part} has {pins} loose pins, and there is no pin {number}");
            (Verdict::Fails, text)
        }
    }
}
