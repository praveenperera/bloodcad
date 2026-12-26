//! What some edges are to get, in the words of the caller

use std::f64::consts::PI;
use std::fmt;

use crate::edge::error::{EdgeError, Flaw, LargestEdge};
use crate::edge::order::worked_edges;
use crate::edge::work::{EdgeForm, EdgeShape, FilletStop};
use crate::ids::{Side, Table};
use crate::solid::Solid;
use crate::tolerance::{REACH, SPECK, Tolerance};
use crate::trig::{atan2, sin, tan};

/// The size of a chamfer on both sides of the edge
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChamferSize {
    /// The same distance along both faces, in mm
    Even(f64),
    /// One distance along the reference face and another along the face on the other side, in mm
    Uneven {
        /// Along the reference face
        on: f64,
        /// Along the other face
        across: f64,
    },
    /// A distance along the reference face, and the angle between that face and the chamfer
    Angled {
        /// Along the reference face, in mm
        on: f64,
        /// The angle in degrees
        degrees: f64,
    },
}

impl ChamferSize {
    /// How wide it is along the reference face
    pub(super) fn on(self) -> f64 {
        match self {
            Self::Even(on) | Self::Uneven { on, .. } | Self::Angled { on, .. } => on,
        }
    }

    /// A chamfer of the same shape with another width along the reference face
    fn with(self, width: f64) -> Self {
        match self {
            Self::Even(_) => Self::Even(width),
            Self::Uneven { on, across } => Self::Uneven {
                on: width,
                across: thousandths(across * width / on),
            },
            Self::Angled { degrees, .. } => Self::Angled { on: width, degrees },
        }
    }
}

impl fmt::Display for ChamferSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Even(on) => write!(f, "{on} mm on both faces"),
            Self::Uneven { on, across } => {
                write!(f, "{on} mm on the reference face and {across} mm across")
            }
            Self::Angled { on, degrees } => {
                write!(f, "{on} mm on the reference face at {degrees} degrees")
            }
        }
    }
}

/// A length that is short enough to read
pub(super) fn thousandths(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0 + 0.0
}

/// Whether a round can have this radius at all
fn is_size(r: f64) -> bool {
    r > SPECK && r <= REACH
}

/// What some edges are to get. It stays the same while other sizes are tried
#[derive(Clone, Debug)]
pub(super) enum EdgeWish {
    Round(f64),
    Stops(Vec<FilletStop>),
    /// The radius of every chosen side
    Each(Table<Side, Option<f64>>),
    Flat(ChamferSize),
}

/// What a search makes smaller, with the size that did not work
#[derive(Clone, Copy, Debug)]
pub(super) enum Measure {
    Radius {
        asked: f64,
    },
    Chamfer {
        asked: ChamferSize,
    },
    /// Only the edges with this radius change
    InPlaceOf {
        asked: f64,
    },
    /// All of them, by the same part
    Every,
}

impl Measure {
    /// The size that did not work, in mm or as a part
    pub(super) fn asked(self) -> f64 {
        match self {
            Self::Radius { asked } | Self::InPlaceOf { asked } => asked,
            Self::Chamfer { asked } => asked.on(),
            Self::Every => 1.0,
        }
    }

    pub(super) fn largest(self, size: f64) -> LargestEdge {
        match self {
            Self::Radius { asked } => LargestEdge::Radius {
                radius: size,
                asked,
            },
            Self::Chamfer { asked } => LargestEdge::Chamfer {
                size: asked.with(size),
                asked,
            },
            Self::InPlaceOf { asked } => LargestEdge::InPlaceOf {
                asked,
                radius: size,
            },
            Self::Every => LargestEdge::Every(size),
        }
    }
}

impl EdgeWish {
    /// The wish with another size
    pub(super) fn with(&self, measure: Measure, size: f64) -> Self {
        match (self, measure) {
            (_, Measure::Radius { .. }) => Self::Round(size),
            (_, Measure::Chamfer { asked }) => Self::Flat(asked.with(size)),
            (Self::Stops(stops), Measure::Every) => Self::Stops(
                stops
                    .iter()
                    .map(|x| FilletStop {
                        radius: x.radius * size,
                        ..*x
                    })
                    .collect(),
            ),
            (Self::Each(radii), Measure::Every) => Self::Each(radii.map(|r| r.map(|r| r * size))),
            (Self::Each(radii), Measure::InPlaceOf { asked }) => {
                Self::Each(radii.map(|&r| if r == Some(asked) { Some(size) } else { r }))
            }
            _ => self.clone(),
        }
    }

    /// The work that this is on these sides
    pub(super) fn form(&self, s: &Solid, sides: &[Side]) -> Result<EdgeForm, EdgeError> {
        let is_right = match self {
            Self::Round(radius) => return Ok(EdgeForm::All(EdgeShape::even(*radius))),
            Self::Flat(size) => return Ok(EdgeForm::All(s.flat_shape(sides, *size)?)),
            Self::Stops(stops) => stops.iter().all(|x| is_size(x.radius)),
            Self::Each(radii) => radii.iter().flatten().all(|&r| is_size(r)),
        };
        if !is_right {
            return Err(EdgeError::BadSize);
        }
        Ok(match self {
            Self::Stops(stops) => EdgeForm::All(EdgeShape::Round(stops.clone())),
            Self::Each(radii) => EdgeForm::Each(radii.clone()),
            Self::Round(_) | Self::Flat(_) => unreachable!("both have returned"),
        })
    }

    /// How far a size reaches along the face to the left of side `h`, if that is flat. `leads`
    /// tells whether the chain runs along the side, and not back
    pub(super) fn reach(&self, s: &Solid, h: Side, chain: &[Side], leads: bool) -> f64 {
        let radius = match self {
            Self::Round(r) => *r,
            // the radius at a place comes later
            Self::Stops(_) => 1.0,
            Self::Each(radii) => chain.iter().filter_map(|&k| radii[k]).fold(0.0, f64::max),
            // the chain has the reference face on its left
            Self::Flat(size) => {
                return match s.flat_shape(chain, *size) {
                    Ok(EdgeShape::Flat { left, right }) => {
                        if leads {
                            left
                        } else {
                            right
                        }
                    }
                    _ => 0.0,
                };
            }
        };
        let (a, b) = (s.unit_normal(h), s.unit_normal(s.pair()[h]));
        radius * tan(0.5 * atan2(a.cross(b).len(), a.dot(b)))
    }
}

impl EdgeForm {
    /// The edges with this work done, also for a flat that would reach farther than any part
    pub(super) fn built(
        &self,
        s: &Solid,
        sides: &[Side],
        tolerance: Tolerance,
    ) -> Result<Solid, Flaw> {
        if let Self::All(EdgeShape::Flat { left, right }) = self
            && left.max(*right) > REACH
        {
            return Err(Flaw::TooLarge);
        }
        worked_edges(s, sides, self, tolerance)
    }
}

impl Solid {
    /// The flat of a chamfer on these sides, which have the reference face on their left
    fn flat_shape(&self, sides: &[Side], size: ChamferSize) -> Result<EdgeShape, EdgeError> {
        let (on, across) = match size {
            ChamferSize::Even(d) => (d, d),
            ChamferSize::Uneven { on, across } => (on, across),
            ChamferSize::Angled { on, degrees } => {
                if !is_size(on) {
                    return Err(EdgeError::BadSize);
                }
                return self.angled_shape(sides, on, degrees);
            }
        };
        if !is_size(on) || !is_size(across) {
            return Err(EdgeError::BadSize);
        }
        Ok(EdgeShape::Flat {
            left: on,
            right: across,
        })
    }

    fn angled_shape(&self, sides: &[Side], on: f64, degrees: f64) -> Result<EdgeShape, EdgeError> {
        if !(degrees > 0.0 && degrees < 90.0) {
            return Err(EdgeError::BadAngle);
        }
        let beside = |h: Side| (self.unit_normal(h), self.unit_normal(self.pair()[h]));
        // the law of sines in the triangle of edge and both contacts, for the angle at the first
        // edge
        let (na, nb) = beside(*sides.first().ok_or(EdgeError::BadEdge)?);
        let wedge = PI - atan2(na.cross(nb).len(), na.dot(nb));
        let angle = degrees * PI / 180.0;
        let rest = PI - wedge - angle;
        if rest <= 0.0 {
            return Err(EdgeError::NeverMeets);
        }
        let is_like_first = |&h: &Side| {
            let (a, b) = beside(h);
            (a.dot(b) - na.dot(nb)).abs() <= 1e-3
        };
        if !sides.iter().all(is_like_first) {
            return Err(EdgeError::BadEdge);
        }
        Ok(EdgeShape::Flat {
            left: on,
            right: on * sin(angle) / sin(rest),
        })
    }
}
