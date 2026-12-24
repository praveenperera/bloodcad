//! How two parts sit in relation to each other

use bloodcad_kernel::{Affine, Bounds, ShapeError, Solid, check_budget, v3};
use bloodcad_units::Volume;

use super::{Outcome, TOUCH, inside, unclear};
use crate::name::Name;
use crate::report::{Answer, Limits, Subject};
use crate::text::settled;

/// How two parts sit in relation to each other
pub(super) enum Relation {
    /// Proven apart. Zero means that they rest on each other
    Apart { gap: f64 },
    /// They have this in common
    Share(Solid),
    /// They touch, and moving one by `TOUCH` in no direction frees it
    Stuck,
}

impl Relation {
    /// Compares two parts. An overlap less deep than `TOUCH` counts as contact
    pub(super) fn of(a: &Solid, b: &Solid) -> Result<Self, ShapeError> {
        if let Some(gap) = a.gap_to(b)? {
            return Ok(Self::Apart { gap });
        }
        let shared = match a.intersect(b) {
            Err(e) if e.is_over_budget() => return Err(e),
            shared => shared.ok(),
        };
        // a move of `TOUCH` frees nothing that is longer than it along the move, and such a shape
        // holds at most `TOUCH` times half of its surface. This saves many slow comparisons of
        // round parts
        let is_deep = |s: &Solid| s.volume() > TOUCH * s.area() / 2.0;
        if let Some(s) = shared.as_ref().filter(|s| is_deep(s)) {
            return Ok(Self::Share(s.clone()));
        }
        // parts that come free after such a small move cannot overlap by more than that
        for z in [1.0, -1.0, 0.0] {
            for x in [0.0, 1.0, -1.0] {
                for y in [0.0, 1.0, -1.0] {
                    let way = v3(x, y, z);
                    if way.len() == 0.0 {
                        continue;
                    }
                    check_budget()?;
                    let aside = b.moved(Affine::shift(way.unit() * TOUCH))?;
                    if a.gap_to(&aside)?.is_some() {
                        return Ok(Self::Apart { gap: 0.0 });
                    }
                }
            }
        }
        Ok(shared.map_or(Self::Stuck, Self::Share))
    }

    /// How deep two parts reach into each other in mm, zero for parts that only touch
    pub(super) fn depth(&self) -> f64 {
        let Self::Share(shared) = self else {
            return 0.0;
        };
        let ball = shared.widest_ball(0.0, f64::INFINITY);
        ball.map_or(0.0, |b| 2.0 * b.radius)
    }

    /// The answer for two parts that may not share material, and do or may do so. None for parts
    /// that are apart
    pub(super) fn fault(&self, subject: Subject, parts: [&Name; 2], place: &str) -> Option<Answer> {
        let (answer, space): (Answer, Option<Bounds>) = match self {
            Self::Apart { .. } => return None,
            Self::Share(s) => {
                let text = format!("of shared material {place}, {}", inside(s.bounds()));
                let volume = Volume::mm3(settled(s.volume()));
                let answer = Answer {
                    measured: Some(volume.into()),
                    ..Outcome::Failed.answer(subject, &parts, text)
                };
                (answer, Some(s.bounds()))
            }
            Self::Stuck => {
                let text = format!(
                    "they touch on several sides {place}, so an overlap cannot be ruled out. Leave a gap between them"
                );
                (unclear(subject, &parts, text), None)
            }
        };
        Some(Answer {
            limits: Some(Limits::AtMost(Volume::ZERO.into())),
            place: space.map(|b| b.center().into()),
            ..answer
        })
    }
}
