//! The surface below a drawing, whatever its shape

use super::ball::Ball;
use super::turned::{Turned, space_blend};
use super::{Span, Unrolled};
use crate::gap::point_triangle_gap2;
use crate::vector::{V2, V3};

/// The surface below a drawing. Only one that unrolls has straight lines from end to end
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Base {
    Unrolls(Unrolled),
    Ball(Ball),
    Turned(Box<Turned>),
}

/// How often the search for the lowest place of a facet over a cone takes a third away
const THIRDS: usize = 40;

/// The least value between 0 and 1 of a function that falls and then rises
fn least_between(f: impl Fn(f64) -> f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    let mut best = f(0.0).min(f(1.0));
    for _ in 0..THIRDS {
        let (a, b) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
        let (at_a, at_b) = (f(a), f(b));
        best = best.min(at_a).min(at_b);
        if at_a < at_b {
            high = b;
        } else {
            low = a;
        }
    }
    best
}

impl Base {
    /// The place in space of a point of the drawing at a height over the surface
    pub(crate) fn over(&self, p: V2, height: f64) -> V3 {
        match self {
            Self::Unrolls(k) => k.over(p, height),
            Self::Ball(ball) => ball.over(p, height),
            Self::Turned(k) => k.over(p, height),
        }
    }

    /// How high a place in space lies over the surface
    pub(crate) fn height_of(&self, p: V3) -> f64 {
        match self {
            Self::Unrolls(k) => k.height_of(p),
            Self::Ball(ball) => ball.height_of(p),
            Self::Turned(k) => k.height_of(p),
        }
    }

    /// How far a facet can lie from the surface
    pub(super) fn sag(&self, corners: [V3; 3]) -> f64 {
        match self {
            Self::Unrolls(k) => k.sag(corners),
            Self::Ball(ball) => ball.sag(corners),
            Self::Turned(k) => k.sag(corners),
        }
    }

    /// The turn around the axis that leads to a point of the drawing. `None` where nothing turns
    /// around an axis
    pub(crate) fn sweep(&self, p: V2) -> Option<f64> {
        match self {
            Self::Unrolls(Unrolled::Flat(_)) | Self::Ball(_) => None,
            Self::Unrolls(k) => Some(k.sweep(k.unrolled(p))),
            Self::Turned(k) => Some(k.turn.vector(p).x / k.radius),
        }
    }

    pub(crate) fn is_flat(&self) -> bool {
        matches!(self, Self::Unrolls(Unrolled::Flat(_)))
    }

    /// The least and the greatest height of a triangle over the surface
    ///
    /// The distance from the surface away from its axis is a convex function, so the farthest place
    /// is a corner, but the nearest one can lie anywhere. Without a chance to get below `known`,
    /// only the corners count
    pub(crate) fn heights(&self, t: [V3; 3], known: f64) -> Span {
        let corners = || Span::of(t.iter().map(|&p| self.height_of(p)));
        // `near` is how far the place next to the axis lies outside of the surface
        let with_nearest = |near: f64, side: f64| {
            let c = corners();
            if side > 0.0 {
                Span { low: near, ..c }
            } else {
                Span { high: -near, ..c }
            }
        };
        match self {
            Self::Unrolls(Unrolled::Flat(_)) => corners(),
            Self::Turned(k) => k.heights(t, known),
            Self::Ball(ball) => with_nearest(
                point_triangle_gap2(ball.center, t).sqrt() - ball.radius,
                ball.side,
            ),
            Self::Unrolls(Unrolled::Cylinder {
                at,
                up,
                radius,
                side,
                ..
            }) => {
                let flat = t.map(|p| p - *up * (p - *at).dot(*up));
                with_nearest(point_triangle_gap2(*at, flat).sqrt() - radius, *side)
            }
            Self::Unrolls(Unrolled::Cone { side, .. }) => {
                let c = corners();
                // no place of the triangle is farther from a corner than its longest side
                let long = (t[1] - t[0])
                    .len()
                    .max((t[2] - t[1]).len())
                    .max((t[0] - t[2]).len());
                if *side > 0.0 && c.low - long >= known {
                    return c;
                }
                let least = side * self.lowest_place(t, *side);
                if *side > 0.0 {
                    Span { low: least, ..c }
                } else {
                    Span { high: least, ..c }
                }
            }
        }
    }

    /// The least distance of a triangle from the surface away from its axis, by thirds in both
    /// directions
    fn lowest_place(&self, [p, q, r]: [V3; 3], side: f64) -> f64 {
        least_between(|along| {
            let (a, b) = (space_blend(p, q, along), space_blend(p, r, along));
            least_between(|x| side * self.height_of(space_blend(a, b, x)))
        })
    }
}
