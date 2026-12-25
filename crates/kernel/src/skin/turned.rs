//! Faces that a curve makes when it runs around an axis, such as the side of a vase
//!
//! A drawing keeps its lengths along the curve. Those around the axis are true on the circle
//! through the place, and longer or shorter elsewhere

mod gather;
mod line;

use super::{Span, segment_near};
use crate::affine::Affine2;
use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::tolerance::LEVEL;
use crate::trig::sin_cos;
use crate::vector::{V2, V3};

pub(crate) use gather::{covered_around, seen_from};
pub(crate) use line::{CurveSpot, on_right, turn_to, turned_line};

/// The largest angle between two faces that a drawing may cross, in radians
pub(crate) const SMOOTH: f64 = 0.02;

/// Pieces that the search for the nearest place skips at once
const LOOK: usize = 12;

/// How close the least and the greatest height of a triangle are found, in mm
const SLACK: f64 = 0.001;

/// A turned surface with a drawing on it
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Turned {
    /// A point of the axis
    pub(crate) through: V3,
    /// From the axis to the place
    pub(crate) out: V3,
    /// The way that a turn by a positive angle moves the place
    pub(crate) around: V3,
    /// Along the axis
    pub(crate) up: V3,
    /// How far the place is from the axis
    pub(crate) radius: f64,
    /// Places on the curve close to each other, also of smooth neighbors of the face
    pub(crate) line: Vec<CurveSpot>,
    /// The least and the largest bend of the curve towards the material, in 1 / mm
    pub(crate) bends: Span,
    /// Where the face itself starts and ends
    pub(crate) own: Span,
    /// The length of a curve that closes, such as that of a whole ring
    pub(crate) lap: Option<f64>,
    pub(crate) surface: Surface,
    /// From the drawing to the surface with the curve upright
    pub(crate) turn: Affine2,
}

/// The nearest place on a curve
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CurveFoot {
    pub(crate) s: f64,
    /// How high the point lies over it, below zero in the material
    pub(crate) height: f64,
}

/// The least and the largest bend between places on a curve, and 0
pub(crate) fn bends_of(line: &[CurveSpot]) -> Span {
    line.windows(2)
        .filter_map(|w| w[0].bend_to(w[1]))
        .fold(Span::at(0.0), Span::with)
}

pub(crate) fn triangle_middle([a, b, c]: [V3; 3]) -> V3 {
    (a + b + c) * (1.0 / 3.0)
}

pub(crate) fn space_blend(a: V3, b: V3, share: f64) -> V3 {
    a * (1.0 - share) + b * share
}

impl Turned {
    pub(crate) fn axis(&self) -> Axis {
        Axis {
            through: self.through,
            direction: Direction::of_unit(self.up),
        }
    }

    pub(crate) fn first(&self) -> CurveSpot {
        self.line[0]
    }

    pub(crate) fn last(&self) -> CurveSpot {
        self.line[self.line.len() - 1]
    }

    /// The place `s` along the curve. Beyond its ends it goes on straight, or around again where it
    /// closes
    pub(crate) fn spot(&self, s: f64) -> CurveSpot {
        let (first, last) = (self.first(), self.last());
        if let Some(lap) = self.lap
            && (s < first.s || s > last.s)
        {
            let within = (s - ((s - first.s) / lap).floor() * lap).clamp(first.s, last.s);
            return CurveSpot {
                s,
                ..self.spot(within)
            };
        }
        for (end, is_past) in [(first, s <= first.s), (last, s >= last.s)] {
            if is_past {
                return CurveSpot {
                    s,
                    at: end.at + end.way * (s - end.s),
                    way: end.way,
                };
            }
        }
        // the last piece that starts at or before the place
        let inner = &self.line[1..self.line.len() - 1];
        let i = inner.partition_point(|p| p.s <= s);
        self.line[i].blend(self.line[i + 1], s)
    }

    /// The nearest place on the curve, and the height over it
    pub(crate) fn nearest(&self, p: V2) -> CurveFoot {
        let line = &self.line;
        let pieces = line.len() - 1;
        let (mut best, mut least) = (0, f64::INFINITY);
        // a rough look first, so that the second one can leave out most of the curve
        for step in [LOOK, 1] {
            let mut i = 0;
            while i < pieces {
                let (a, b) = (line[i], line[i + 1]);
                let gap = segment_near(a.at - p, b.at - p).len();
                if gap < least {
                    least = gap;
                    best = i;
                }
                i += step;
                if step == 1 {
                    // nothing closer lies less far along the curve than the way there is longer
                    let free = b.s + ((b.at - p).len() - least);
                    while i + LOOK < pieces && line[i + LOOK].s <= free {
                        i += LOOK;
                    }
                    while i < pieces && line[i + 1].s <= free {
                        i += 1;
                    }
                }
            }
        }
        let (a, b) = (line[best], line[best + 1]);
        let bend = turn_to(a.way, b.way) / (b.s - a.s);
        let mut s = (a.s + (p - a.at).dot(a.way)).clamp(a.s, b.s);
        for _ in 0..8 {
            let here = self.spot(s);
            let arm = p - here.at;
            // far from the curve, a step along it turns the way there
            let step = arm.dot(here.way) / (1.0 + bend * arm.dot(on_right(here.way))).max(0.1);
            s = (s + step).clamp(self.first().s, self.last().s);
            if step.abs() < 1e-11 {
                break;
            }
        }
        let here = self.spot(s);
        let arm = p - here.at;
        let side = arm.dot(on_right(here.way));
        // beyond an end the way there leans
        let height = if side < 0.0 { -arm.len() } else { arm.len() };
        CurveFoot { s, height }
    }

    pub(crate) fn seen(&self, p: V3) -> V2 {
        seen_from(self.axis(), p)
    }

    pub(crate) fn height_of(&self, p: V3) -> f64 {
        self.nearest(self.seen(p)).height
    }

    /// Distance from the axis at a height over a place on the curve
    pub(crate) fn radius_at(&self, s: f64, height: f64) -> f64 {
        let here = self.spot(s);
        here.at.x + height * here.way.y
    }

    /// The place in space at a turn around the axis, `s` along the curve and at a height over the
    /// surface
    pub(crate) fn place(&self, sweep: f64, s: f64, height: f64) -> V3 {
        let here = self.spot(s);
        let p = here.at + on_right(here.way) * height;
        let (sine, cosine) = sin_cos(sweep);
        self.through + (self.out * cosine + self.around * sine) * p.x + self.up * p.y
    }

    /// The place in space of a point of the drawing at a height over the surface
    pub(crate) fn over(&self, p: V2, height: f64) -> V3 {
        let q = self.turn.vector(p);
        self.place(q.x / self.radius, q.y, height)
    }

    /// How far a triangle lies from the surface at most, at its corners and between them
    ///
    /// Zero for one that lies past an end of the curve, such as on the far side of a groove, since
    /// it is no part of the surface
    pub(crate) fn sag(&self, t: [V3; 3]) -> f64 {
        let found = t.map(|p| self.nearest(self.seen(p)));
        let (first, last) = (self.first().s, self.last().s);
        let is_past =
            found.iter().all(|f| f.s <= first + LEVEL) || found.iter().all(|f| f.s >= last - LEVEL);
        if self.lap.is_none() && is_past {
            return 0.0;
        }
        let middle = self.height_of(triangle_middle(t)).abs();
        let off = (0..3).fold(middle, |off, i| {
            let side = space_blend(t[i], t[(i + 1) % 3], 0.5);
            off.max(found[i].height.abs())
                .max(self.height_of(side).abs())
        });
        // a little more than at the places that are looked at
        1.1 * off
    }

    /// The places on the curve between two others, with both, and with those where it is widest or
    /// narrowest
    pub(crate) fn between(&self, from: f64, to: f64) -> Vec<CurveSpot> {
        let mut places = vec![self.spot(from)];
        let (first, last) = (self.first().s, self.last().s);
        // a curve that closes comes by once more in each lap
        let mut shift = self
            .lap
            .map_or(0.0, |lap| ((from - first) / lap).floor() * lap);
        loop {
            places.extend(
                self.line
                    .iter()
                    .filter(|p| p.s + shift > from && p.s + shift < to)
                    .map(|p| CurveSpot {
                        s: p.s + shift,
                        ..*p
                    }),
            );
            match self.lap {
                Some(lap) if last + shift < to => shift += lap,
                _ => break,
            }
        }
        places.push(self.spot(to));
        let mut out = vec![places[0]];
        for w in places.windows(2) {
            let (a, b) = (w[0], w[1]);
            if a.way.x * b.way.x < 0.0 {
                out.push(self.spot(a.s + (b.s - a.s) * a.way.x / (a.way.x - b.way.x)));
            }
            out.push(b);
        }
        out
    }

    /// The sharpest bend of the surfaces at all heights within `reach` of a place, in 1 / mm.
    /// Endless near an axis
    fn sharpest_near(&self, radius: f64, height: f64, reach: f64) -> f64 {
        let around = if radius > reach {
            1.0 / (radius - reach)
        } else {
            f64::INFINITY
        };
        let mut sharpest = around;
        for bend in self.bends.ends() {
            for h in [height - reach, height + reach] {
                let left = 1.0 + bend * h;
                sharpest = sharpest.max(if left > 0.0 {
                    bend.abs() / left
                } else {
                    f64::INFINITY
                });
            }
        }
        sharpest
    }

    /// The least and the greatest height of a triangle over the surface
    ///
    /// The height changes by no more than the way, and it bends by no more than the surface at that
    /// height. So pieces that cannot matter are left out. Without a chance to get below `known`,
    /// the corners are good enough
    pub(super) fn heights(&self, t: [V3; 3], known: f64) -> Span {
        let mut all = Span::EMPTY;
        let mut open = vec![t];
        while let Some(piece) = open.pop() {
            let middle = triangle_middle(piece);
            let here = self.height_of(middle);
            let reach = piece
                .iter()
                .fold(0.0_f64, |reach, &p| reach.max((p - middle).len()));
            let own = piece
                .iter()
                .fold(Span::at(here), |own, &p| own.with(self.height_of(p)));
            all = all.join(own);
            let bow = self.sharpest_near(self.seen(middle).x, here, reach) * reach * reach / 2.0;
            let under = (own.low - bow).max(here - reach);
            let over = (own.high + bow).min(here + reach);
            if under < all.low.min(known) - SLACK || over > all.high + SLACK {
                let [p, q, r] = piece;
                let (a, b, c) = (
                    space_blend(p, q, 0.5),
                    space_blend(q, r, 0.5),
                    space_blend(r, p, 0.5),
                );
                open.extend([[p, a, c], [a, q, b], [c, b, r], [a, b, c]]);
            }
        }
        all
    }

    /// The largest angle that 1 mm of a drawing turns, around the axis or along the curve
    pub(crate) fn sharpest_turn(&self) -> f64 {
        (1.0 / self.radius)
            .max(self.bends.high)
            .max(-self.bends.low)
    }

    /// The surface at a height. `above` tells that the material lies on the far side
    pub(crate) fn surface_at(&self, height: f64, above: bool) -> Surface {
        let s = self.surface.grown(height);
        if above { s.flipped() } else { s }
    }
}
