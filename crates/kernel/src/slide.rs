//! How far a solid can slide before another one stops it
//!
//! Nothing slips between two positions: the search for the first contact looks at stretches of the
//! way and proves for each that the two stay apart, or cuts it in half

mod contact;
mod thin;
pub(crate) mod touch;

use std::fmt;

use crate::affine::Affine;
use crate::ball::{BALL_STEP, InnerBall};
use crate::budget::Limit;
use crate::error::{ShapeError, ShapeErrorKind::Nothing};
use crate::plane::Direction;
use crate::solid::Solid;
use crate::vector::{ORIGIN, V3};
use contact::{Contact, Way};
use thin::{ThinLooks, thin_looks};

/// How deep a part that slides along another one may go into it before that stops it, in mm. The
/// facets of round faces that touch reach into each other by about half as much
const DEEP: f64 = 0.02;

/// How far such a part moves between two looks, in mm, as long as that takes no more than so many
/// looks
const STRIDE: f64 = 0.2;
const LOOKS: usize = 720;

/// Parts that meet within this way were modeled in contact, in mm
const START: f64 = 1e-3;

/// How far a solid can slide one way
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slide {
    /// Until the other one stops it
    Stops {
        /// In mm
        travel: f64,
        /// Where the two meet
        place: V3,
    },
    /// The other one never stops it
    Free {
        /// It has left the other one behind after this many mm
        travel: f64,
    },
}

/// Why nobody knows how far a solid can slide
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SlideError {
    /// The search would take too long. Nothing is proven from this travel on, in mm, as the two
    /// stay too close for too long
    Unproven {
        /// In mm
        from: f64,
    },
    /// The way is longer than the space that the kernel works in
    OutOfReach,
    /// A solid could not be moved, or what two solids share could not be found
    Shape(ShapeError),
}

impl fmt::Display for SlideError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unproven { from } => write!(
                f,
                "nothing is known from {from} mm on, as the two stay too close for too long"
            ),
            Self::OutOfReach => f.write_str("it would leave the reach"),
            Self::Shape(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for SlideError {}

impl From<Limit> for SlideError {
    fn from(limit: Limit) -> Self {
        Self::Shape(limit.into())
    }
}

impl From<ShapeError> for SlideError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

/// A solid that slides, and the one that may be in its way
struct Pushed<'a> {
    part: &'a Solid,
    other: &'a Solid,
    along: Direction,
    way: Way,
}

impl Solid {
    /// How far it can slide before another solid stops it, or whether it comes free
    ///
    /// Until the two touch, nothing in the way is missed. From there on it may slide along the
    /// other one, which stops it when they reach 0.02 mm into each other anywhere. The two are
    /// compared every 0.2 mm then, or 720 times on a long way, and once more wherever a wall is so
    /// thin that the part would be through it between two looks. So what may be missed is only where
    /// the two share little more than that 0.02 mm across the way too, such as two rims that graze.
    /// Solids that share more than that from the start give a travel of 0
    pub fn slide_to(&self, other: &Self, along: Direction) -> Result<Slide, SlideError> {
        let toward = along.vector();
        // how far it has to go until all of it is past the other one
        let low = self
            .points()
            .iter()
            .fold(f64::INFINITY, |low, p| low.min(p.dot(toward)));
        let high = other
            .points()
            .iter()
            .fold(f64::NEG_INFINITY, |high, p| high.max(p.dot(toward)));
        let past = high - low;
        let free = Slide::Free {
            travel: past.max(0.0),
        };
        // what is behind the part is not in its way
        if past.is_nan() || past <= START {
            return Ok(free);
        }
        let way = Way::new(toward, past)?;
        let pushed = Pushed {
            part: self,
            other,
            along,
            way,
        };
        let Some(first) = pushed.way.first_contact(self, other)? else {
            return Ok(free);
        };
        Ok(pushed
            .stop(first)?
            .map_or(free, |(travel, place)| Slide::Stops { travel, place }))
    }
}

impl Pushed<'_> {
    /// How far the part gets that has touched the other one from `first` on, and where it stops.
    /// None when it slides along
    fn stop(&self, contact: Contact) -> Result<Option<(f64, V3)>, SlideError> {
        let first = if contact.travel > START {
            contact.travel
        } else {
            0.0
        };
        let enough = DEEP / 2.0;
        if first == 0.0
            && let Some(b) = self.sunk_after(0.0, enough - BALL_STEP, enough)?
        {
            return Ok(Some((0.0, b.center)));
        }
        let looks: Vec<f64> = self.looks().into_iter().filter(|&v| v > first).collect();
        let Some(&next) = looks.first() else {
            return Ok(None);
        };
        let radius_after = |value: f64| -> Result<f64, SlideError> {
            let ball = self.sunk_after(value, 0.0, enough)?;
            Ok(ball.map_or(0.0, |b| b.radius))
        };
        let early = [first + (next - first) / 4.0, first + (next - first) / 2.0];
        let mut all: Vec<f64> = early.into_iter().chain(looks).collect();
        let ThinLooks { at, cut_off } = thin_looks(self.part, self.other, self.along, first, &all)?;
        all.extend(at);
        all.sort_unstable_by(f64::total_cmp);
        let mut before = first;
        for value in all {
            if let Some(from) = cut_off
                && value >= from
            {
                return Err(SlideError::Unproven { from });
            }
            if self
                .sunk_after(value, enough - BALL_STEP, enough)?
                .is_none()
            {
                before = value;
                continue;
            }
            let (deep, place) = self.sinks_from(before, value, enough)?;
            // a look between the two may find the part a little way into what stops it
            if deep <= next || deep - first < 2.0 * DEEP {
                // it goes on sinking in from the first contact on, and that is known exactly
                let start = radius_after(first)?;
                let halfway = radius_after((first + deep) / 2.0)?;
                if halfway - start >= 0.3 * (enough - start) {
                    let at = if first > 0.0 { contact.place } else { place };
                    return Ok(Some((first, at)));
                }
            }
            // parts that slide along each other share a skin, which the stop adds to. How deep it
            // is grows evenly from the first contact on, so a place on the way there tells when
            // that was
            let skin = radius_after(before)?;
            let middle = (skin + enough) / 2.0;
            let (half, _) = self.sinks_from(before, deep, middle)?;
            let begin = if enough - middle < 0.1 * enough {
                half
            } else {
                first.max(deep - enough * (deep - half) / (enough - middle))
            };
            return Ok(Some((begin, place)));
        }
        Ok(None)
    }

    /// When a ball of a radius fits into what the two share, between two values, and where. It does
    /// at the second one
    fn sinks_from(&self, from: f64, to: f64, radius: f64) -> Result<(f64, V3), SlideError> {
        let (mut low, mut high) = (from, to);
        while high - low > START / 10.0 {
            let half = (low + high) / 2.0;
            if self.sunk_after(half, radius - BALL_STEP, radius)?.is_some() {
                high = half;
            } else {
                low = half;
            }
        }
        let ball = self.sunk_after(high, radius - BALL_STEP, radius)?;
        Ok((high, ball.map_or(ORIGIN, |b| b.center)))
    }

    /// The places on the way where the two are compared
    fn looks(&self) -> Vec<f64> {
        let mut stride = STRIDE;
        loop {
            // it gives nothing when they are far too many
            let values = self.way.positions(self.part, self.other, stride);
            match values {
                Some(values) if values.len() <= LOOKS || stride > 100.0 => return values,
                _ => stride *= 2.0,
            }
        }
    }

    /// The widest ball in what the two share after a move, if its radius is over `over`. Looks for
    /// none wider than `most`
    ///
    /// Its width is how deep they are in each other at the worst place, however much they touch
    /// elsewhere
    fn sunk_after(
        &self,
        value: f64,
        over: f64,
        most: f64,
    ) -> Result<Option<InnerBall>, SlideError> {
        let there = self.part.moved(Affine::shift(self.way.by(value)))?;
        if !there.bounds().touches(self.other.bounds()) {
            return Ok(None);
        }
        match there.intersect(self.other) {
            Ok(shared) => Ok(shared.widest_ball(over, most)),
            Err(e) if e.kind == Nothing => Ok(None),
            Err(e) if e.is_over_budget() => Err(e.into()),
            // nobody knows what they share, so this is no way that is free
            Err(_) => Err(SlideError::Unproven { from: value }),
        }
    }
}
