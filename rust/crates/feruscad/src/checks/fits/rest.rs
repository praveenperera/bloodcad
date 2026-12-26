//! Whether one part lies on another one

use feruscad_kernel::{ShapeError, Slide, SlideError};

use super::super::{Outcome, mm, unclear};
use super::bodies::Both;
use super::slid;
use crate::report::{Answer, Basis, Limits, Subject};
use crate::require::RestOptions;
use crate::text::{place_text, plain, settled, way_text};

/// The first part goes down until the two meet, which has to happen at once
pub(super) fn check(both: &Both<'_>, options: RestOptions) -> Result<Answer, ShapeError> {
    let ([upper, lower], parts) = (both.solids(), both.parts);
    let below = &both.labels[1];
    let down = options.down.0;
    let towards = format!("towards {}", way_text(down));
    let within = options.within.in_mm();
    let (outcome, gone, place, text) = match upper.slide_to(lower, down) {
        Ok(Slide::Stops { travel, place }) => {
            let gone = slid(travel);
            let (outcome, help) = if gone <= within {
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
            let text = format!("{towards}, {why}");
            return Ok(unclear(Subject::RestsOn, &parts, text));
        }
    };
    Ok(Answer {
        measured: gone.map(mm),
        limits: Some(Limits::AtMost(options.within.into())),
        place: place.map(Into::into),
        ..outcome.answer(
            Basis::Bounded,
            Subject::RestsOn,
            &parts,
            format!("{towards}{text}"),
        )
    })
}
