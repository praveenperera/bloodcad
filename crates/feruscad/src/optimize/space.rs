//! The bounded domains and deterministic exploration order

use std::collections::BTreeSet;

use serde::Serialize;

use super::{Problem, ProblemError};
use crate::part::Stock;
use crate::{Angle, Design, Direction, Fault, FaultCode, Move, Quantity, Result};

/// A parameter domain, with exact lower and upper bounds for numbers
#[derive(Clone, Debug)]
pub enum Parameter {
    /// Continuous quantity with bounds of the same dimension as the default
    Quantity {
        /// The input name
        name: String,
        /// The starting value
        default: Quantity,
        /// Inclusive lower and upper bounds
        bounds: [Quantity; 2],
    },
    /// Bounded whole number
    Integer {
        /// The input name
        name: String,
        /// The starting value
        default: i64,
        /// Inclusive lower and upper bounds
        bounds: [i64; 2],
    },
    /// A finite list of legal values, in search order
    Choice {
        /// The input name
        name: String,
        /// The starting value
        default: String,
        /// Legal values
        values: Vec<String>,
    },
    /// A value that the search leaves fixed
    Fixed {
        /// The input name
        name: String,
        /// The exact value as a caller would write it
        value: String,
    },
}

/// Which direction in the modeled part points up from the bed
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Orientation {
    /// Leave print options as declared
    #[default]
    Modeled,
    /// Positive x
    XUp,
    /// Negative x
    XDown,
    /// Positive y
    YUp,
    /// Negative y
    YDown,
    /// Positive z
    ZUp,
    /// Negative z
    ZDown,
}

impl Orientation {
    /// Six axis-aligned orientations, in search order
    pub const CARDINAL: [Self; 6] = [
        Self::ZUp,
        Self::ZDown,
        Self::XUp,
        Self::XDown,
        Self::YUp,
        Self::YDown,
    ];

    /// Text used by the command line
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Modeled => "modeled",
            Self::XUp => "x-up",
            Self::XDown => "x-down",
            Self::YUp => "y-up",
            Self::YDown => "y-down",
            Self::ZUp => "z-up",
            Self::ZDown => "z-down",
        }
    }

    pub(super) fn apply(self, design: &mut Design) -> Result<()> {
        let (degrees, axis) = match self {
            Self::Modeled => return Ok(()),
            Self::XUp => (-90.0, Direction::Y),
            Self::XDown => (90.0, Direction::Y),
            Self::YUp => (90.0, Direction::X),
            Self::YDown => (-90.0, Direction::X),
            Self::ZUp => (0.0, Direction::X),
            Self::ZDown => (180.0, Direction::X),
        };
        let turn = Move::turn(Angle::degrees(degrees), axis);
        design.parts = design
            .parts
            .iter()
            .map(|part| {
                let Stock::Printed(own) = part.stock() else {
                    return Ok(part.clone());
                };
                if own.options.bed.is_some() {
                    return Err(Fault::new(
                        FaultCode::BadOptions,
                        part.name().to_string(),
                        "the model requires a named bed face",
                    ));
                }
                part.with_print(turn)
            })
            .collect::<Result<_>>()?;
        Ok(())
    }
}

/// Exact input overrides and orientation of a build
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Candidate {
    /// Input names with values that can be passed to the model
    pub overrides: Vec<(String, String)>,
    /// The applied print orientation
    pub orientation: Orientation,
}

#[derive(Clone, Copy, PartialEq)]
enum Sample<'a> {
    Quantity(Quantity, &'a [Quantity; 2]),
    Integer(i64, &'a [i64; 2]),
    Text(&'a str),
}

impl Sample<'_> {
    fn override_text(self) -> String {
        match self {
            Self::Quantity(q, _) => q.to_string(),
            Self::Integer(n, _) => n.to_string(),
            Self::Text(value) => value.into(),
        }
    }

    fn step(self, sign: i32, divisor: i32) -> Option<Self> {
        let next = match self {
            Self::Quantity(origin, bounds @ [low, high]) if low != high => {
                let divisor = f64::from(divisor);
                let step = high.value / divisor - low.value / divisor;
                let next = (origin.value + f64::from(sign) * step).clamp(low.value, high.value);
                Self::Quantity(Quantity::new(next + 0.0, origin.dimension), bounds)
            }
            Self::Integer(origin, bounds @ [low, high])
                if i128::from(*high) - i128::from(*low) > 4 =>
            {
                let (low, high) = (i128::from(*low), i128::from(*high));
                let step = ((high - low) / i128::from(divisor)).max(1);
                let next = (i128::from(origin) + i128::from(sign) * step).clamp(low, high);
                Self::Integer(next as i64, bounds)
            }
            _ => return None,
        };
        (next != self).then_some(next)
    }
}

#[derive(Clone)]
pub(super) struct Point<'a> {
    samples: Vec<Sample<'a>>,
    orientation: Orientation,
}

impl Point<'_> {
    pub(super) fn neighbors(&self, divisor: i32) -> impl Iterator<Item = Self> + '_ {
        self.samples
            .iter()
            .enumerate()
            .flat_map(move |(index, &sample)| {
                [-1, 1].into_iter().filter_map(move |sign| {
                    let value = sample.step(sign, divisor)?;
                    let mut point = self.clone();
                    point.samples[index] = value;
                    Some(point)
                })
            })
    }
}

pub(super) struct Space<'a> {
    parameters: &'a [Parameter],
    axes: Vec<Vec<Sample<'a>>>,
    pub(super) orientations: Vec<Orientation>,
}

impl<'a> Space<'a> {
    pub(super) fn new(problem: &'a Problem) -> std::result::Result<Self, ProblemError> {
        let mut names = BTreeSet::new();
        let mut axes = Vec::new();
        for parameter in &problem.parameters {
            let (name, values) = parameter.grid();
            if name.is_empty() || !names.insert(name) || values.is_empty() {
                return Err(ProblemError::InvalidParameter(name.into()));
            }
            axes.push(values);
        }
        let mut orientations = problem.options.orientations.clone();
        if orientations.is_empty() {
            orientations.push(Orientation::Modeled);
        }
        let mut seen = BTreeSet::new();
        orientations.retain(|x| seen.insert(*x));
        Ok(Self {
            parameters: &problem.parameters,
            axes,
            orientations,
        })
    }

    pub(super) fn is_finite_grid(&self) -> bool {
        self.parameters.iter().all(|parameter| match parameter {
            Parameter::Quantity {
                bounds: [low, high],
                ..
            } => low == high,
            Parameter::Integer {
                bounds: [low, high],
                ..
            } => i128::from(*high) - i128::from(*low) <= 4,
            _ => true,
        })
    }

    fn point(&self, indices: &[usize]) -> Vec<Sample<'a>> {
        self.axes
            .iter()
            .zip(indices)
            .map(|(axis, &index)| axis[index])
            .collect()
    }

    pub(super) fn candidate(&self, point: &Point<'_>) -> Candidate {
        let overrides = self
            .parameters
            .iter()
            .zip(&point.samples)
            .map(|(parameter, value)| (parameter.name().into(), value.override_text()))
            .collect();
        Candidate {
            overrides,
            orientation: point.orientation,
        }
    }
}

impl Parameter {
    fn name(&self) -> &str {
        match self {
            Self::Quantity { name, .. }
            | Self::Integer { name, .. }
            | Self::Choice { name, .. }
            | Self::Fixed { name, .. } => name,
        }
    }

    fn grid(&self) -> (&str, Vec<Sample<'_>>) {
        // visit the two edges before interior samples. Add the baseline first on every axis
        const QUARTERS: [i32; 5] = [0, 4, 2, 1, 3];
        let values = match self {
            Self::Quantity {
                default,
                bounds: bounds @ [low, high],
                ..
            } if low.dimension == default.dimension
                && high.dimension == default.dimension
                && low.value.is_finite()
                && high.value.is_finite()
                && (low.value..=high.value).contains(&default.value) =>
            {
                let sample = |numerator| {
                    let f = f64::from(numerator) / 4.0;
                    let value =
                        (low.value * (1.0 - f) + high.value * f).clamp(low.value, high.value);
                    value + 0.0
                };
                let mut seen = BTreeSet::new();
                std::iter::once(default.value + 0.0)
                    .chain(QUARTERS.map(sample))
                    .filter(|value| seen.insert(value.to_bits()))
                    .map(|value| Sample::Quantity(Quantity::new(value, default.dimension), bounds))
                    .collect()
            }
            Self::Integer {
                default,
                bounds: bounds @ [low, high],
                ..
            } if (low..=high).contains(&default) => {
                let span = i128::from(*high) - i128::from(*low);
                let samples: Vec<i128> = if span <= 4 {
                    (0..=span).collect()
                } else {
                    QUARTERS.map(|n| span * i128::from(n) / 4).into()
                };
                std::iter::once(*default)
                    .chain(
                        samples
                            .into_iter()
                            .map(|offset| (i128::from(*low) + offset) as i64)
                            .filter(|n| n != default),
                    )
                    .map(|n| Sample::Integer(n, bounds))
                    .collect()
            }
            Self::Choice {
                default, values, ..
            } if values.contains(default) => {
                let mut seen = BTreeSet::new();
                std::iter::once(default)
                    .chain(values)
                    .filter(|&value| seen.insert(value))
                    .map(|value| Sample::Text(value))
                    .collect()
            }
            Self::Fixed { value, .. } => vec![Sample::Text(value)],
            _ => Vec::new(),
        };
        (self.name(), values)
    }
}

pub(super) fn grid<'a>(space: &'a Space<'_>) -> impl Iterator<Item = Point<'a>> + 'a {
    let baseline = vec![0; space.axes.len()];
    let defaults = std::iter::once(space.point(&baseline));
    let most = space.axes.iter().map(Vec::len).max().unwrap_or(0);
    let singles = (1..most).flat_map(move |sample| {
        space
            .axes
            .iter()
            .enumerate()
            .filter(move |(_, axis)| sample < axis.len())
            .map(move |(i, _)| {
                let mut indices = vec![0; space.axes.len()];
                indices[i] = sample;
                space.point(&indices)
            })
    });
    let mut indices = baseline;
    let combinations = std::iter::from_fn(move || {
        for i in (0..indices.len()).rev() {
            indices[i] += 1;
            if indices[i] < space.axes[i].len() {
                return Some(space.point(&indices));
            }
            indices[i] = 0;
        }
        None
    });
    defaults
        .chain(singles)
        .chain(combinations)
        .flat_map(move |samples| {
            space.orientations.iter().map(move |&orientation| Point {
                samples: samples.clone(),
                orientation,
            })
        })
}
