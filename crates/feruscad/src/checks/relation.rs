//! How two parts sit in relation to each other

use feruscad_kernel::{
    Affine, BallOver, Bounds, InnerBall, PressedCorners, ShapeError, ShapeErrorKind, Solid, V3,
    check_budget, v3,
};
use feruscad_units::Volume;

use super::{Outcome, TOUCH, inside, unclear};
use crate::name::Name;
use crate::report::{Answer, Basis, Limits, Subject};
use crate::text::{plain, point_text, settled, tidy};

/// How two parts sit in relation to each other
pub(super) enum Relation {
    /// Proven apart. Zero means that they rest on each other
    Apart { gap: f64 },
    /// They have this in common
    Share(Shared),
    /// They share nothing thicker than a speck, and moving one by `TOUCH` in no direction frees it,
    /// as for a plug of the size of its hole
    Touch,
    /// They are not apart, and the kernel could not compute what they share. They may be in each other
    /// by any depth
    Unknown(ShapeError),
}

/// The material that two parts have in common
pub(super) struct Shared(Solid);

impl Shared {
    /// Where it lies
    pub(super) fn bounds(&self) -> Bounds {
        self.0.bounds()
    }

    /// How deep the two parts reach into each other there, against the least and the most that they
    /// should
    ///
    /// What is found is a lower end. That it is no more than the most is proven on its own, and so is
    /// that it is less than the least
    pub(super) fn depth(&self, least: f64, most: f64) -> Result<Depth, ShapeError> {
        let wide = |ball: Option<InnerBall>| ball.map_or(0.0, |b| 2.0 * b.radius);
        // in a hole that prints much smaller, a press fit may have no overlap at all
        let most = most.max(0.0);
        let over = |deep: f64| self.0.ball_over(deep / 2.0, PressedCorners::LeaveOut);
        // this comes first, as only the proof can tell whether a ball lies in a corner
        let (elsewhere, corner) = match over(most)? {
            BallOver::Nowhere { most } => (most, None),
            BallOver::OnlyInCorners {
                elsewhere,
                most,
                corner,
            } => {
                let most = 2.0 * most;
                (
                    elsewhere,
                    Some(Corner {
                        most,
                        place: corner,
                    }),
                )
            }
            BallOver::Found(ball) => {
                // the proof ends at the first ball that is too wide, and there may be a wider one
                let widest = wide(self.0.widest_ball(ball.radius, f64::INFINITY));
                return Ok(Depth::Over {
                    found: widest.max(2.0 * ball.radius),
                });
            }
            BallOver::Unclear(place) => return Ok(Depth::Unclear { place }),
        };
        // the proof rounds up, and the answer does not have to
        let found = wide(self.0.widest_ball_within(elsewhere)).min(most);
        if tidy(found) >= least {
            return Ok(Depth::Within { found, corner });
        }
        Ok(match over(least)? {
            BallOver::Nowhere { .. } | BallOver::OnlyInCorners { .. } => {
                Depth::Within { found, corner }
            }
            BallOver::Found(ball) => Depth::Within {
                found: (2.0 * ball.radius).min(most),
                corner,
            },
            BallOver::Unclear(place) => Depth::Unclear { place },
        })
    }
}

/// How deep two pressed parts are in each other in mm, against the most that they may
pub(super) enum Depth {
    /// Proven to be no more than that, but for a corner that is told on its own. They are at least
    /// as deep as what was found. When that is less than they should be, no place is deep enough
    Within { found: f64, corner: Option<Corner> },
    /// At least as deep as this, which is more
    Over { found: f64 },
    /// The search ended before it knew, with this place left
    Unclear { place: V3 },
}

/// A corner where walls meet that are in the other part, each of them within the limit
pub(super) struct Corner {
    /// The parts are no deeper in each other there, in mm
    most: f64,
    place: V3,
}

impl Corner {
    /// How deep the parts are in each other there at most, in mm, rounded up as a report has it
    pub(super) fn most(&self) -> f64 {
        (self.most * 1e4).ceil() / 1e4
    }

    /// `walls` is what to call those that meet there
    pub(super) fn told(&self, walls: &str) -> String {
        format!(
            ". In a corner where {walls} meet, near {}, they may be up to {} mm deep in each other",
            point_text(self.place),
            plain(self.most())
        )
    }
}

impl Relation {
    /// Compares two parts. An overlap less deep than `TOUCH` counts as contact
    pub(super) fn of(a: &Solid, b: &Solid) -> Result<Self, ShapeError> {
        if let Some(gap) = a.gap_to(b)? {
            return Ok(Self::Apart { gap });
        }
        Self::of_shared(a, b, a.intersect(b))
    }

    /// The relation of two parts that nobody has proven apart, from what the kernel says that they
    /// share
    pub(super) fn of_shared(
        a: &Solid,
        b: &Solid,
        shared: Result<Solid, ShapeError>,
    ) -> Result<Self, ShapeError> {
        let met = match shared {
            Ok(shared) => Self::Share(Shared(shared)),
            Err(e) if e.is_over_budget() => return Err(e),
            Err(e) if e.kind == ShapeErrorKind::Nothing => Self::Touch,
            Err(e) => Self::Unknown(e),
        };
        // a move of `TOUCH` frees nothing that is longer than it along the move, and such a shape
        // holds at most `TOUCH` times half of its surface. This saves many slow comparisons of
        // round parts
        let is_deep = |s: &Solid| s.volume() > TOUCH * s.area() / 2.0;
        if matches!(&met, Self::Share(Shared(s)) if is_deep(s)) {
            return Ok(met);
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
        Ok(met)
    }

    /// The answer for two parts that may not share material, and do or may do so. None for parts
    /// that are apart
    pub(super) fn fault(&self, subject: Subject, parts: [&Name; 2], place: &str) -> Option<Answer> {
        let (answer, space): (Answer, Option<Bounds>) = match self {
            Self::Apart { .. } => return None,
            Self::Share(Shared(s)) => {
                let text = format!("of shared material {place}, {}", inside(s.bounds()));
                let volume = Volume::mm3(settled(s.volume()));
                let answer = Answer {
                    measured: Some(volume.into()),
                    ..Outcome::Failed.answer(Basis::Bounded, subject, &parts, text)
                };
                (answer, Some(s.bounds()))
            }
            Self::Touch => {
                let text = format!(
                    "they touch on several sides {place}, so an overlap cannot be ruled out. Leave a gap between them"
                );
                (unclear(subject, &parts, text), None)
            }
            Self::Unknown(e) => {
                let text = format!(
                    "what they share cannot be computed {place}, so they may overlap by any depth: {e}. Leave a gap between them"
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
