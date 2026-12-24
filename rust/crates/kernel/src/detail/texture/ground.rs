//! The surface below a texture: how it bends, and where it ends

use std::f64::consts::{PI, TAU};

use super::super::error::{DetailError, DetailErrorKind, Room};
use super::super::lean::Upright;
use super::super::stretch::{LEAST_BEND, Stretch, Tips, chord_turn, half_chord};
use super::super::strips::Strips;
use super::super::{LEAST_GAP, most_turn};
use super::TextureScale;
use super::free::NetGround;
use crate::path::{Loop, RectanglePosition};
use crate::profile::Profile;
use crate::skin::turned::{CurveSpot, SMOOTH, Turned};
use crate::skin::{Base, LEAST_RADIUS, Span, Unrolled, segment_near};
use crate::surface::Surface;
use crate::tolerance::{JOIN, LEVEL, Tolerance};
use crate::trig::{atan2, sin};
use crate::vector::{V2, V3, v2};

/// How far from the tip of a dome the surface may be closer to the axis than [`LEAST_RADIUS`], in
/// mm
const TIP_REACH: f64 = 1.0;

/// How a surface bends below a texture
#[derive(Clone, Copy, Debug)]
pub(super) struct Bends {
    /// The longest cells that stay close enough to the surface
    pub(super) longest: V2,
    pub(super) scale: TextureScale,
}

/// How much narrower a cell on a ball is at the end of an arc than in its middle. The arc is in
/// radians
fn ball_shrink(arc: f64) -> f64 {
    sin(0.5 * arc) / (0.5 * arc)
}

/// The surface below a map
pub(super) enum Ground {
    /// One that a skin lies on
    Skin(Base),
    /// A free surface, by the corners of the cells on it
    Free(NetGround),
}

impl Ground {
    /// The place in space of a point of the map at a height over the surface
    pub(super) fn over(&self, p: V2, height: f64) -> V3 {
        match self {
            Self::Skin(base) => base.over(p, height),
            Self::Free(net) => net.over(p, height),
        }
    }

    /// The place on the surface at a height of the map, in its middle column
    pub(super) fn middle(&self, y: f64) -> V3 {
        self.over(v2(0.0, y), 0.0)
    }

    pub(super) fn is_flat(&self) -> bool {
        matches!(self, Self::Skin(base) if base.is_flat())
    }

    /// Whether the triangles of a tool cannot cross as long as those of its edge do not
    pub(super) fn is_even(&self) -> bool {
        matches!(
            self,
            Self::Skin(Base::Unrolls(Unrolled::Flat(_) | Unrolled::Cylinder { .. }))
        )
    }

    /// How far the surface leans at a height of the map, as a slope from the direction that stands
    /// upright
    pub(super) fn end_slope(&self, y: f64) -> f64 {
        match self {
            Self::Skin(base) => base.end_slope(y),
            Self::Free(net) => net.end_slope(y),
        }
    }

    /// Whether a tool can go on past the lower or the upper edge of a texture, `wide` across,
    /// without a fold
    pub(super) fn goes_past(&self, y: f64, away: f64, wide: f64, heights: Span) -> bool {
        match self {
            Self::Skin(base) => base.goes_past(y, away, wide, heights),
            Self::Free(net) => net.goes_past(y, away, heights),
        }
    }

    /// The smooth surface at a height below or above a texture that reaches over `along`. `above`
    /// tells that the material of the tool lies on the far side
    pub(super) fn surface_at(&self, height: f64, above: bool, along: Span) -> Surface {
        match self {
            Self::Skin(base) => base.surface_at(height, above, along),
            Self::Free(_) => Surface::Free,
        }
    }

    /// The direction that stands upright in a print, and how much the map rises along it
    ///
    /// That is the axis of a round surface, with the end up that the skin points to. A skin that
    /// points around the part leaves the end open. A flat face stands upright with the skin, and a
    /// free surface square to its ring
    pub(super) fn upright(&self) -> Upright {
        match self {
            Self::Skin(base) => base.upright(),
            Self::Free(net) => Upright {
                way: net.upright,
                rises: 1.0,
            },
        }
    }
}

impl Base {
    /// Looks at the surface below a piece of a map. Fails where a texture overlaps itself or
    /// reaches the axis
    pub(super) fn bends(
        &self,
        size: V2,
        heights: Span,
        tolerance: Tolerance,
    ) -> Result<Bends, DetailError> {
        // both directions share the gap
        let gap = half_chord(tolerance);
        let deep = heights.reach();
        match self {
            Self::Unrolls(Unrolled::Flat(_)) => Ok(Bends {
                longest: v2(f64::INFINITY, f64::INFINITY),
                scale: TextureScale::True,
            }),
            Self::Unrolls(k) => {
                let edge = Loop::rectangle(size.x, size.y, RectanglePosition::default())?;
                let corners: Vec<V2> = edge
                    .curves()
                    .iter()
                    .map(|c| k.unrolled(c.from_point()))
                    .collect();
                Strips::new(k, &Profile::new(edge)?, heights, Tolerance::STANDARD)?;
                let next = corners.iter().cycle().skip(1);
                let (narrow, wide) = corners.iter().zip(next).fold(
                    (f64::INFINITY, 0.0_f64),
                    |(narrow, wide), (&p, &q)| {
                        let nearest = k.radius_at(segment_near(p, q), 0.0);
                        (narrow.min(nearest), wide.max(k.radius_at(p, 0.0)))
                    },
                );
                let long = chord_turn(wide + deep, gap, tolerance.step) * narrow;
                Ok(Bends {
                    longest: v2(long, long),
                    scale: TextureScale::True,
                })
            }
            Self::Ball(b) => {
                b.check_reach(&[size * 0.5, v2(-0.5 * size.x, 0.5 * size.y)])?;
                let inner = if b.side > 0.0 {
                    heights.low
                } else {
                    heights.high
                };
                let has_room = b.radius + b.side * inner > LEAST_RADIUS;
                if !has_room {
                    return Err(DetailErrorKind::TooDeep.at(b.over(v2(0.0, 0.0), 0.0)));
                }
                let long = chord_turn(b.radius + deep, gap, tolerance.step) * b.radius;
                Ok(Bends {
                    longest: v2(long, long),
                    // the widths are least at the middle of the upper edge, and the heights at that
                    // of a side
                    scale: TextureScale::Ball {
                        least: v2(
                            ball_shrink(size.y / b.radius),
                            ball_shrink(size.x / b.radius),
                        ),
                    },
                })
            }
            Self::Turned(k) => k.patch_bends(size, heights, tolerance),
        }
    }

    /// How much wider the cells of each row are than those at the place. Rows that do not run
    /// around an axis count as even
    pub(super) fn row_widths(&self, rows: usize, height: f64) -> Vec<f64> {
        let width = |j: usize| match self {
            Self::Turned(k) if k.turn.y.x.abs() <= 1e-9 => {
                let s = k.turn.y.y * height * (j as f64 / rows as f64 - 0.5);
                (k.radius_at(s, 0.0) / k.radius).max(0.0)
            }
            Self::Unrolls(_) | Self::Ball(_) | Self::Turned(_) => 1.0,
        };
        (0..=rows).map(width).collect()
    }

    fn end_slope(&self, y: f64) -> f64 {
        match self {
            Self::Unrolls(Unrolled::Cone { sin, cos, .. }) => (sin / cos).abs(),
            Self::Unrolls(_) | Self::Ball(_) => 0.0,
            Self::Turned(k) => {
                let way = k.spot(k.turn.vector(v2(0.0, y)).y).way;
                way.x.abs() / way.y.abs().max(0.1)
            }
        }
    }

    fn goes_past(&self, y: f64, away: f64, wide: f64, heights: Span) -> bool {
        let end = if y < 0.0 { y - away } else { y + away };
        let (low, high) = (y.min(end), y.max(end));
        let (left, right) = (-0.5 * wide, 0.5 * wide);
        match self {
            Self::Unrolls(Unrolled::Flat(_)) | Self::Ball(_) => true,
            Self::Unrolls(k) => {
                let corners = [
                    v2(left, low),
                    v2(right, low),
                    v2(right, high),
                    v2(left, high),
                ];
                let strip = Loop::polygon(&corners).and_then(Profile::new);
                strip.is_ok_and(|p| Strips::new(k, &p, heights, Tolerance::STANDARD).is_ok())
            }
            Self::Turned(k) => {
                let corners = [v2(left, y), v2(right, y), v2(left, end), v2(right, end)];
                let reach = Span::of(corners.map(|p| k.turn.vector(p).y));
                k.check_folds(reach, heights, Tips::default()).is_ok()
            }
        }
    }

    fn surface_at(&self, height: f64, above: bool, along: Span) -> Surface {
        match self {
            Self::Unrolls(k) => k.surface_at(height, above),
            Self::Ball(b) => Surface::Sphere {
                center: b.center,
                radius: b.radius + b.side * height,
                hollow: above == (b.side > 0.0),
            },
            // a texture that goes on onto the next face has no single surface
            Self::Turned(k) if k.holds(along) => k.surface_at(height, above),
            Self::Turned(_) => Surface::Free,
        }
    }

    fn upright(&self) -> Upright {
        let (way, rises) = match self {
            Self::Unrolls(Unrolled::Flat(plane)) => {
                let way = plane.normal().vector().cross(plane.x().vector());
                (way, 1.0)
            }
            Self::Unrolls(Unrolled::Cylinder { up, turn, .. }) => (*up, turn.y.y),
            Self::Unrolls(Unrolled::Cone { axis, turn, .. }) => (*axis, turn.y.y),
            Self::Ball(b) => (b.axis.vector(), 1.0),
            Self::Turned(k) => (k.up, k.spot(0.0).way.y * k.turn.y.y),
        };
        Upright { way, rises }
    }
}

impl CurveSpot {
    /// Whether the curve ends at the axis, square to it, like the top of a dome
    pub(super) fn is_tip(self) -> bool {
        self.at.x <= LEVEL && self.way.y.abs() <= SMOOTH
    }
}

impl Turned {
    fn patch_bends(
        &self,
        size: V2,
        heights: Span,
        tolerance: Tolerance,
    ) -> Result<Bends, DetailError> {
        let half = size * 0.5;
        let corners = [
            half,
            v2(-half.x, half.y),
            v2(-half.x, -half.y),
            v2(half.x, -half.y),
        ];
        let (wide, tall) = corners
            .map(|p| self.turn.vector(p))
            .iter()
            .fold((0.0_f64, 0.0_f64), |(wide, tall), p| {
                (wide.max(p.x.abs()), tall.max(p.y.abs()))
            });
        let along = Span {
            low: -tall,
            high: tall,
        };
        let reach = self.check_folds(along, heights, Tips::default())?;
        let thinnest = reach.radii.low;
        let leaves_gap = (TAU - 2.0 * wide / self.radius) * thinnest > LEAST_GAP;
        if !leaves_gap {
            let end = self.place(wide / self.radius, 0.0, 0.0);
            let room = Room::Length {
                found: 2.0 * wide,
                most: most_turn(thinnest) * self.radius,
            };
            return Err(DetailErrorKind::OverlapsItself.at(end).with_room(room));
        }
        if let Some(lap) = self.lap {
            let stays_open = lap - 2.0 * tall > LEAST_GAP;
            if !stays_open {
                let end = self.place(0.0, tall, 0.0);
                let room = Room::Length {
                    found: 2.0 * tall,
                    most: lap - LEAST_GAP,
                };
                return Err(DetailErrorKind::OverlapsItself.at(end).with_room(room));
            }
        }
        let bends = self.bends_of(&reach, heights, tolerance);
        let long = bends.longest.x.min(bends.longest.y);
        Ok(Bends {
            longest: v2(long, long),
            ..bends
        })
    }

    /// How a stretch of the surface bends all the way around the axis
    pub(super) fn band_bends(
        &self,
        along: Span,
        heights: Span,
        tips: Tips,
        tolerance: Tolerance,
    ) -> Result<Bends, DetailError> {
        let reach = self.check_folds(along, heights, tips)?;
        Ok(self.bends_of(&reach, heights, tolerance))
    }

    fn bends_of(&self, reach: &Stretch, heights: Span, tolerance: Tolerance) -> Bends {
        let (gap, step) = (half_chord(tolerance), tolerance.step);
        Bends {
            longest: v2(
                chord_turn(reach.radii.high, gap, step) * self.radius,
                reach.row_step(heights.reach(), gap, step),
            ),
            scale: TextureScale::Around {
                least: reach.surface.low.max(0.0) / self.radius,
                largest: reach.surface.high / self.radius,
                turn: atan2(self.turn.y.x.abs(), self.turn.y.y.abs()) * 180.0 / PI,
            },
        }
    }

    /// The stretch of the surface below a texture. Refuses one that folds into itself at one of two
    /// heights, or meets the axis before a tip
    fn check_folds(&self, along: Span, heights: Span, tips: Tips) -> Result<Stretch, DetailError> {
        let too_deep = |s: f64| DetailErrorKind::TooDeep.at(self.place(0.0, s, 0.0));
        let from_zero = Span {
            low: f64::INFINITY,
            high: 0.0,
        };
        let mut out = Stretch {
            bends: Span::at(0.0),
            radii: from_zero,
            surface: from_zero,
        };
        let mut before: Option<CurveSpot> = None;
        for p in self.between(along.low, along.high) {
            let at_tip = (tips.low && p.s - along.low < TIP_REACH)
                || (tips.high && along.high - p.s < TIP_REACH);
            out.surface = out.surface.with(p.at.x);
            for h in heights.ends() {
                let r = p.at.x + h * p.way.y;
                // close to the tip of a dome everything gets narrower, but at no height faster than
                // it should
                let has_room = r > LEAST_RADIUS || (at_tip && r > LEAST_BEND * p.at.x - JOIN);
                if !has_room {
                    return Err(too_deep(p.s));
                }
                out.radii = out.radii.with(r);
            }
            let bend = before.replace(p).and_then(|b| b.bend_to(p));
            let Some(bend) = bend else { continue };
            out.bends = out.bends.with(bend);
            for h in heights.ends() {
                let stays_open = 1.0 + bend * h > LEAST_BEND;
                if !stays_open {
                    return Err(too_deep(p.s));
                }
            }
        }
        Ok(out)
    }
}
