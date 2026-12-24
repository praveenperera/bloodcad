//! Paths beside the way of a sweep that its profile reaches

use super::error::SweepError;
use super::laws::SweepLaw;
use super::stations::Station;
use crate::affine::Affine;
use crate::budget::{Limit, step};
use crate::error::{ShapeError, ShapeErrorKind::TooFine};
use crate::tolerance::{MOST_POINTS, MOST_TRIANGLES, SPECK, Tolerance};
use crate::trig::sin_cos_degrees;
use crate::vector::V3;
use crate::wire::Wire;

/// Paths beside the way of a sweep, each on its own side of it, that the profile reaches
///
/// Seen square to the way, as with `WidthTo`. Between two paths that face each other the profile is
/// stretched and moved to touch both. With one of them it is stretched away from the way, and
/// without any it keeps its size there
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SweepGuides {
    /// Where the largest sketch x goes
    pub right: Option<Wire>,
    /// Where the smallest sketch x goes
    pub left: Option<Wire>,
    /// Where the largest sketch y goes
    pub top: Option<Wire>,
    /// Where the smallest sketch y goes
    pub bottom: Option<Wire>,
}

/// Something for each side of a profile
#[derive(Clone, Debug, Default)]
pub(super) struct Sides<T> {
    pub(super) right: T,
    pub(super) left: T,
    pub(super) top: T,
    pub(super) bottom: T,
}

/// One side of a profile
#[derive(Clone, Copy)]
enum GuideSide {
    Right,
    Left,
    Top,
    Bottom,
}

impl GuideSide {
    /// The way to this side in a frame that has turned by `degrees`
    fn way(self, frame: &Affine, degrees: f64) -> V3 {
        let (s, c) = sin_cos_degrees(degrees);
        match self {
            Self::Right => frame.x * c + frame.y * s,
            Self::Left => frame.x * -c - frame.y * s,
            Self::Top => frame.y * c - frame.x * s,
            Self::Bottom => frame.x * s - frame.y * c,
        }
    }
}

/// The part of a curve that one piece of a line stands for
#[derive(Clone, Copy)]
struct Spot {
    curve: usize,
    from: f64,
    to: f64,
}

/// A guide as points, and which part of it each piece between two of them stands for
struct GuideLine<'a> {
    guide: &'a Wire,
    line: Vec<V3>,
    spots: Vec<Spot>,
}

impl<'a> GuideLine<'a> {
    fn new(guide: &'a Wire, tolerance: Tolerance) -> Result<Self, ShapeError> {
        let mut line = vec![guide.first_place()];
        let mut spots = Vec::new();
        for (curve, &c) in guide.curves().iter().enumerate() {
            let n = c.facets(tolerance);
            if n > MOST_POINTS || line.len() + n > MOST_TRIANGLES {
                return Err(TooFine.into());
            }
            for k in 1..=n {
                let (from, to) = ((k - 1) as f64 / n as f64, k as f64 / n as f64);
                line.push(c.at(to));
                spots.push(Spot { curve, from, to });
            }
        }
        Ok(Self { guide, line, spots })
    }

    /// The place where a piece of the line passes the plane, on the curve itself. `ahead` if it
    /// comes from behind the plane
    fn crossing(&self, piece: usize, at: V3, normal: V3, ahead: bool) -> V3 {
        let Spot {
            curve,
            from: mut low,
            to: mut high,
        } = self.spots[piece];
        let c = self.guide.curves()[curve];
        // the facets alone would leave steps in the size that look like sharp bends
        for _ in 0..60 {
            let middle = (low + high) / 2.0;
            if ((c.at(middle) - at).dot(normal) < 0.0) == ahead {
                low = middle;
            } else {
                high = middle;
            }
        }
        c.at((low + high) / 2.0) - at
    }

    /// How far the guide lies from the path on its side of the profile, at every stop
    fn reaches(
        &self,
        side: GuideSide,
        stops: &[GuideStop],
        frames: &[Affine],
        turn: &SweepLaw,
        tolerance: Tolerance,
    ) -> Result<Vec<f64>, SweepError> {
        let reach = |(&GuideStop { stop, .. }, frame): (&GuideStop, &Affine)| {
            step(self.line.len())?;
            // a corner of the path has two directions, and the plane between them goes on to both
            // sides
            let normal = stop.before + stop.after;
            let x = side.way(frame, turn.at(stop.share));
            let mut best: Option<V3> = None;
            for (k, w) in self.line.windows(2).enumerate() {
                let (a, b) = (w[0] - stop.at, w[1] - stop.at);
                let (p, q) = (a.dot(normal), b.dot(normal));
                // the ends of a guide may miss the end planes by a hair
                let slack = 1e-6 * normal.len();
                if p.min(q) > slack || p.max(q) < -slack {
                    continue;
                }
                // a guide that steps outward has two sizes in one place
                let lies_in = p.abs().max(q.abs()) <= slack;
                if lies_in && (a.dot(x) - b.dot(x)).abs() > tolerance.chord {
                    return Err(SweepError::BadPath);
                }
                let at = if p * q < 0.0 {
                    self.crossing(k, stop.at, normal, p < 0.0)
                } else {
                    let t = if p == q {
                        0.0
                    } else {
                        (p / (p - q)).clamp(0.0, 1.0)
                    };
                    a + (b - a) * t
                };
                // a guide that winds around crosses the plane again further away
                if at.dot(x) > 0.0 && best.is_none_or(|b| at.len() < b.len()) {
                    best = Some(at);
                }
            }
            best.map(|b| b.dot(x)).ok_or(SweepError::BadPath)
        };
        stops.iter().zip(frames).map(reach).collect()
    }
}

/// The guides as points
pub(super) struct GuideLines<'a> {
    sides: Sides<Option<GuideLine<'a>>>,
}

/// A place that a guide needs a value at. At a corner the size changes its rate at once
#[derive(Clone, Copy)]
pub(super) struct GuideStop {
    pub(super) stop: Station,
    pub(super) corner: bool,
}

/// The least that a place of a guide is from the last one, as a share of the way to the next one
const GUIDE_SPREAD: f64 = 0.3;

impl<'a> GuideLines<'a> {
    pub(super) fn new(guides: &'a SweepGuides, tolerance: Tolerance) -> Result<Self, SweepError> {
        let line = |guide: &'a Option<Wire>| {
            guide
                .as_ref()
                .map(|w| GuideLine::new(w, tolerance))
                .transpose()
        };
        let lines = Self {
            sides: Sides {
                right: line(&guides.right)?,
                left: line(&guides.left)?,
                top: line(&guides.top)?,
                bottom: line(&guides.bottom)?,
            },
        };
        if lines.all().next().is_some() {
            Ok(lines)
        } else {
            Err(SweepError::Mismatch)
        }
    }

    fn all(&self) -> impl Iterator<Item = &GuideLine<'a>> {
        let Sides {
            right,
            left,
            top,
            bottom,
        } = &self.sides;
        [right, left, top, bottom].into_iter().flatten()
    }

    /// How far each guide lies from the path on its side of the profile, at every stop
    pub(super) fn reaches(
        &self,
        stops: &[GuideStop],
        frames: &[Affine],
        turn: &SweepLaw,
        tolerance: Tolerance,
    ) -> Result<Sides<Option<Vec<f64>>>, SweepError> {
        let reaches = |line: &Option<GuideLine<'_>>, side: GuideSide| {
            line.as_ref()
                .map(|l| l.reaches(side, stops, frames, turn, tolerance))
                .transpose()
        };
        Ok(Sides {
            right: reaches(&self.sides.right, GuideSide::Right)?,
            left: reaches(&self.sides.left, GuideSide::Left)?,
            top: reaches(&self.sides.top, GuideSide::Top)?,
            bottom: reaches(&self.sides.bottom, GuideSide::Bottom)?,
        })
    }

    /// Every point of the guides, and whether it is a corner of one
    fn points(&self) -> Vec<(V3, bool)> {
        let mut out = Vec::new();
        for g in self.all() {
            // the line has the corners as well, but does not know which of its points they are
            out.extend(g.line.iter().map(|&p| (p, false)));
            for w in g.guide.curves().windows(2) {
                let (a, b) = (w[0].tangent(1.0).vector(), w[1].tangent(0.0).vector());
                if a.dot(b) < 1.0 - 1e-9 {
                    out.push((w[1].at(0.0), true));
                }
            }
        }
        out
    }

    /// The stops of a path, and between them every place beside a point of a guide
    pub(super) fn stops(&self, stops: &[Station]) -> Result<Vec<GuideStop>, Limit> {
        let points = self.points();
        let mut out = vec![GuideStop {
            stop: stops[0],
            corner: false,
        }];
        for w in stops.windows(2) {
            step(points.len())?;
            let (a, b) = (w[0], w[1]);
            let mut found: Vec<(f64, bool)> = points
                .iter()
                // the plane square to the path passes the point here
                .filter(|(p, _)| {
                    let is_before = (*p - a.at).dot(a.after) < 0.0;
                    let is_past = (*p - b.at).dot(b.before) >= 0.0;
                    !is_before && !is_past
                })
                .map(|&(p, corner)| (passing_share(a, b, p), corner))
                .collect();
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            for &(t, corner) in &found {
                let stop = a.toward(b, t);
                let last = out.len() - 1;
                if stop.share - out[last].stop.share <= 1e-9 {
                    out[last].corner |= corner;
                } else if b.share - stop.share > 1e-9 {
                    out.push(GuideStop { stop, corner });
                }
            }
            let ends_in_corner = found
                .last()
                .is_some_and(|&(t, corner)| corner && t > 1.0 - 1e-9);
            out.push(GuideStop {
                stop: b,
                corner: b.is_corner() || ends_in_corner,
            });
        }
        Ok(spread(&out))
    }
}

/// The share of the way between two stops at which the plane square to the path passes a point
fn passing_share(a: Station, b: Station, p: V3) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..50 {
        let middle = (low + high) / 2.0;
        let s = a.toward(b, middle);
        if (p - s.at).dot(s.after) < 0.0 {
            high = middle;
        } else {
            low = middle;
        }
    }
    low
}

/// Leaves out places close to the one before a long gap, as they say nothing sure about the bend of
/// the size there
fn spread(stops: &[GuideStop]) -> Vec<GuideStop> {
    let mut out = vec![stops[0]];
    for (i, &s) in stops.iter().enumerate().skip(1) {
        if let Some(next) = stops.get(i + 1).filter(|_| !s.corner) {
            let before = s.stop.share - out[out.len() - 1].stop.share;
            if before < GUIDE_SPREAD * (next.stop.share - s.stop.share) {
                continue;
            }
        }
        out.push(s);
    }
    out
}

/// What puts an outline onto its guides along one axis
#[derive(Clone, Copy)]
pub(super) struct GuideFit {
    pub(super) factor: f64,
    pub(super) shift: f64,
}

impl GuideFit {
    /// Stretches and moves an outline that goes from `low` to `high`, so that it reaches `below` on
    /// one side and `above` on the other
    pub(super) fn new(
        [low, high]: [f64; 2],
        below: Option<f64>,
        above: Option<f64>,
    ) -> Result<Self, SweepError> {
        let grown = |factor: f64| Self { factor, shift: 0.0 };
        let fit = match (below, above) {
            (None, None) => Some(grown(1.0)),
            (None, Some(b)) => (high > SPECK).then_some(grown(b / high)),
            (Some(a), None) => (low < -SPECK).then_some(grown(a / -low)),
            (Some(a), Some(b)) => (high - low > SPECK).then_some(Self {
                factor: (a + b) / (high - low),
                shift: (b * -low - a * high) / (high - low),
            }),
        };
        fit.filter(|f| f.factor > 1e-3 && f.factor <= 1e3)
            .ok_or(SweepError::BadSize)
    }
}
