//! The two things that meet in a fit, each a part or one body of it

use std::sync::Arc;

use feruscad_kernel::Solid;

use super::super::{about, unclear};
use super::cannot_compare;
use crate::checks::file::Filed;
use crate::name::Name;
use crate::report::{Answer, Subject, Verdict};
use crate::require::{FitSide, PartFit};
use crate::text::point_text;

/// Both sides of a fit in the finished object
pub(super) struct Both<'a> {
    pub(super) parts: [&'a Name; 2],
    solids: [Arc<Solid>; 2],
    /// What to call them, which tells two bodies of one part from each other
    pub(super) labels: [String; 2],
    has_bodies: bool,
}

impl<'a> Both<'a> {
    /// Fails with the answer for a fit whose parts are not whole, or have no such body
    pub(super) fn of(
        filed: &[Filed<'_>],
        fit: &'a PartFit,
        subject: Subject,
    ) -> Result<Self, Box<Answer>> {
        let (parts, sides) = (fit.parts(), fit.sides());
        let named = |side: &FitSide| filed.iter().find(|f| f.piece.name == side.part);
        let [Some(first), Some(second)] = sides.map(named) else {
            let missing = sides.into_iter().find(|side| named(side).is_none());
            let text = format!(
                "{} is no single part of the finished object. It is cut into pieces, or could not be made, and no check looks at a fit with all of its pieces",
                missing.map_or("one of the two", |side| side.part.as_str())
            );
            let answer = Answer::new(subject, Verdict::NotSupported, text);
            return Err(Box::new(about(answer, &parts)));
        };
        let seat = |filed: &Filed<'_>, side: &FitSide| {
            let Some(body) = side.body else {
                return Ok((filed.placed.clone(), side.part.to_string()));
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
                    side.part,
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
