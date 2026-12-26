//! Press fits, in which two parts share a skin that is as deep as the printer or the design wants

use feruscad_kernel::{Bounds, ORIGIN, ShapeError, Solid, V3};

use super::super::{Outcome, inside, mm, unclear};
use super::Wanted;
use crate::checks::relation::{Corner, Depth, Relation};
use crate::name::Name;
use crate::report::{Answer, Basis, Limits, Subject};
use crate::require::GapLimits;
use crate::text::{point_text, tidy};

/// How deep two pressed parts are in each other
pub(in crate::checks) enum Sunk {
    /// Not at all, with this gap between them
    Not { gap: f64 },
    /// They share material in this space
    In { space: Bounds, depth: Depth },
    /// Nobody knows, and this is why
    Unknown(String),
}

impl Sunk {
    /// The corner in which they are deeper in each other than on the walls beside it
    fn corner(&self) -> Option<&Corner> {
        match self {
            Self::In {
                depth: Depth::Within { corner, .. },
                ..
            } => corner.as_ref(),
            Self::In { .. } | Self::Not { .. } | Self::Unknown(_) => None,
        }
    }
}

impl Wanted {
    /// How deep the two may be in each other anywhere, in mm, once `sunk` was judged. A corner counts with
    /// what was proven about it
    pub(super) fn deepest(&self, sunk: Option<&Sunk>) -> f64 {
        let corner = sunk.and_then(Sunk::corner).map_or(0.0, Corner::most);
        tidy(-self.least).max(corner)
    }

    pub(super) fn overlap(limits: GapLimits) -> Self {
        Self {
            gap: limits.gap,
            allowance: limits.allowance,
            least: limits.least(),
            most: limits.most(),
            is_press: true,
            is_seat: false,
            class: None,
            bias: 0.0,
            pull: ORIGIN,
        }
    }

    /// Whether the two may share material in the model. A press fit in a hole that prints much
    /// smaller has a gap there
    pub(in crate::checks) fn may_overlap(&self) -> bool {
        self.is_press && self.least < 0.0
    }

    /// The minimum and maximum depth of the press fit in mm
    pub(super) fn depth_limits(&self) -> [f64; 2] {
        [tidy(-self.most), tidy(-self.least)]
    }

    /// How deep pressed parts are in each other
    pub(super) fn sunk(&self, relation: &Relation) -> Result<Sunk, ShapeError> {
        let [least, most] = self.depth_limits();
        Ok(match relation {
            Relation::Apart { gap } => Sunk::Not { gap: *gap },
            Relation::Touch => Sunk::Not { gap: 0.0 },
            Relation::Share(shared) => Sunk::In {
                space: shared.bounds(),
                depth: shared.depth(least, most)?,
            },
            Relation::Unknown(e) => Sunk::Unknown(super::no_overlap(e)),
        })
    }

    /// The answer for pressed parts, whose depth is below zero in it
    pub(super) fn judge_press(
        &self,
        parts: [&Name; 2],
        a: &Solid,
        b: &Solid,
        sunk: &Sunk,
    ) -> Result<Answer, ShapeError> {
        let (space, depth) = match sunk {
            Sunk::Not { gap } => return self.judge_gap(parts, a, b, tidy(*gap)),
            Sunk::Unknown(why) => return Ok(self.unknown(parts, why, None)),
            Sunk::In { space, depth } => (space, depth),
        };
        let (found, corner) = match depth {
            Depth::Unclear { place } => {
                return Ok(self.unknown(parts, &no_depth(*place), Some(*place)));
            }
            Depth::Over { found } => (found, None),
            Depth::Within { found, corner } => (found, corner.as_ref()),
        };
        let gap = tidy(-found);
        let walls = if self.is_seat {
            "the walls of the seat"
        } else {
            "pressed walls"
        };
        let more = corner.map_or(String::new(), |c| c.told(walls));
        if (self.least..=self.most).contains(&gap) {
            return Ok(self.answer(Outcome::Passed, parts, gap, &more));
        }
        let text = format!(". They overlap {}{more}", inside(*space));
        Ok(Answer {
            place: Some(space.center().into()),
            ..self.answer(Outcome::Failed, parts, gap, &text)
        })
    }
}

/// Why nobody can tell how deep two parts are in each other, when what they share is known
fn no_depth(place: V3) -> String {
    format!(
        "nobody can tell how deep the two are in each other near {}",
        point_text(place)
    )
}

/// The answer for pressed parts that overlap by more than they may
pub(super) fn too_deep(sunk: &Sunk, wanted: &Wanted, parts: [&Name; 2]) -> Option<Answer> {
    let most = tidy(-wanted.least);
    let limits = Some(Limits::AtMost(mm(most)));
    let unknown = |why: &str, place: Option<V3>| {
        let who = if wanted.is_seat {
            "A part in its seat"
        } else {
            "Pressed parts"
        };
        let text = format!("in the finished object, {why}. {who} may overlap by so much");
        Some(Answer {
            limits,
            place: place.map(Into::into),
            ..unclear(Subject::Overlap, &parts, text)
        })
    };
    let deep = match sunk {
        Sunk::Not { .. } => return None,
        Sunk::Unknown(why) => return unknown(why, None),
        Sunk::In { depth, .. } => match depth {
            Depth::Within { .. } => return None,
            Depth::Over { found } => tidy(*found),
            Depth::Unclear { place } => return unknown(&no_depth(*place), Some(*place)),
        },
    };
    let text = if wanted.is_seat {
        "deep in the finished object, more than a part in a seat of its size may be"
    } else {
        "deep in the finished object, more than these pressed parts may overlap"
    };
    Some(Answer {
        measured: Some(mm(deep)),
        limits,
        ..Outcome::Failed.answer(Basis::Bounded, Subject::Overlap, &parts, text.into())
    })
}

#[cfg(test)]
mod tests {
    use feruscad_kernel::{BoxPosition, block, v3};

    use super::*;
    use crate::report::Verdict;

    #[test]
    fn a_pulled_press_fit_measures_the_pulled_gap_not_touching_faces() {
        let names = ["back", "front"].map(|n| Name::new(n).unwrap());
        let parts = names.each_ref();
        // two blocks touching at x = 0, with a fixed pin on back sitting in a much wider hole in front
        let back_body = block(
            v3(20.0, 20.0, 20.0),
            BoxPosition::Center(v3(-10.0, 0.0, 0.0)),
        )
        .unwrap();
        let pin = block(v3(8.0, 4.0, 4.0), BoxPosition::Center(v3(4.0, 0.0, 0.0))).unwrap();
        let back = back_body.union(&pin).unwrap();
        let front_body = block(
            v3(20.0, 20.0, 20.0),
            BoxPosition::Center(v3(10.0, 0.0, 0.0)),
        )
        .unwrap();
        let wide_hole = block(v3(10.0, 5.0, 5.0), BoxPosition::Center(v3(4.5, 0.0, 0.0))).unwrap();
        let front = front_body.cut(&wide_hole).unwrap();
        let wanted = Wanted {
            pull: v3(4.0, 0.0, 0.0),
            ..Wanted::overlap(GapLimits {
                gap: 0.01,
                allowance: 0.1,
                within: 0.02,
            })
        };
        let answer = wanted.measure(parts, &back, &front).unwrap();
        assert_eq!(answer.verdict, Verdict::Fails(Basis::Bounded));
        assert_eq!(answer.measured, Some(mm(0.5)));
    }
}
