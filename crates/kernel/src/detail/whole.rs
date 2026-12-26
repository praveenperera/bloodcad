//! A skin over all of a turned face, from end to end

use super::LEAST_GAP;
use super::error::{DetailError, DetailErrorKind};
use crate::faces::FaceNumber;
use crate::ids::Table;
use crate::plane::Direction;
use crate::skin::turned::{Turned, bends_of, covered_around};
use crate::skin::{Base, LEAST_RADIUS, Skin, Span};
use crate::solid::Solid;
use crate::vector::V3;

/// A skin over the whole of a turned face and its smooth neighbors
#[derive(Clone, Debug, PartialEq)]
pub struct WholeSkin {
    /// Its place lies in the middle between both ends, right above or below the one that was asked
    /// for. On a curve that closes, such as a whole ring, it is that one
    pub skin: Skin,
    /// From end to end along the surface, or once around where the curve closes
    pub length: f64,
}

impl Solid {
    /// Lays a skin over all of a turned face, and over the faces that go on smoothly beyond its ends
    ///
    /// A texture of this height covers a vase, a ball or a ring from end to end. `at` and `up` pick
    /// the face, as in [`skin_at`](Self::skin_at). Works on faces that
    /// [`revolve`](crate::revolve) makes, also on cylinders, cones and balls
    pub fn whole_skin_at(&self, at: V3, up: Direction) -> Result<WholeSkin, DetailError> {
        if let Some(known) = self.known_at(at)? {
            return known.whole_skin_at(at, up);
        }
        let face = self.skin_face(at)?;
        let axis = self
            .skin_axis(face, up)
            .ok_or(DetailErrorKind::CannotClose.at(at))?;
        let (whole, faces) = self.turned_at(face, axis, at, up)?;
        let mut shape = whole.left_on(self, &faces);
        let (first, last) = (shape.first().s, shape.last().s);
        if shape.lap.is_none() {
            let middle = 0.5 * (first + last);
            shape.radius = shape.spot(middle).at.x;
            let is_off_axis = shape.radius > LEAST_RADIUS;
            if !is_off_axis {
                return Err(DetailErrorKind::TooDeep.at(shape.place(0.0, middle, 0.0)));
            }
            for p in &mut shape.line {
                p.s -= middle;
            }
            shape.own = shape.own.moved(-middle);
        }
        let sag = self.sag_of(|f| faces[f], |t| shape.sag(t));
        Ok(WholeSkin {
            skin: Skin {
                base: Base::Turned(Box::new(shape)),
                sag,
                wide: None,
            },
            length: last - first,
        })
    }
}

impl Turned {
    /// The surface as far as some faces of a part still reach along the curve around the place
    fn left_on(self, part: &Solid, faces: &Table<FaceNumber, bool>) -> Self {
        let axis = self.axis();
        let mut spans = Vec::new();
        for t in part.triangles().filter(|&t| faces[part.faces().of[t]]) {
            let corners = part.corners_beside(axis, t);
            let start = self.nearest(corners[0]).s;
            let reach = corners[1..].iter().fold(Span::at(start), |reach, &p| {
                let at = self.nearest(p).s;
                // the short way where the curve closes
                reach.with(match self.lap {
                    Some(lap) => at - lap * ((at - start) / lap).round(),
                    None => at,
                })
            });
            if let Some(lap) = self.lap {
                spans.extend([-1.0, 1.0].map(|turns| reach.moved(turns * lap)));
            }
            spans.push(reach);
        }
        let left = covered_around(spans, 0.0);
        let is_whole = match self.lap {
            Some(lap) => left.length() >= lap - LEAST_GAP,
            None => {
                left.low <= self.first().s + LEAST_GAP && left.high >= self.last().s - LEAST_GAP
            }
        };
        if is_whole {
            return self;
        }
        let line = self.between(left.low, left.high);
        Self {
            bends: bends_of(&line),
            line,
            own: Span {
                low: self.own.low.max(left.low),
                high: self.own.high.min(left.high),
            },
            lap: None,
            ..self
        }
    }
}
