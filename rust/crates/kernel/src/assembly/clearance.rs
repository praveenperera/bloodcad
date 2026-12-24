//! Whether the parts of an assembly keep their distance

use std::fmt;

use super::Assembly;
use crate::budget::Limit;
use crate::error::ShapeError;
use crate::gap::Meeting;

/// How two parts of an assembly sit in relation to each other
#[derive(Clone, Debug, PartialEq)]
pub struct PartFit {
    /// The part that comes first in the tree
    pub first: String,
    /// The other part
    pub second: String,
    /// How they meet
    pub meeting: Meeting,
}

/// Two parts that do not fit together, or a request that makes no sense
#[derive(Clone, Debug, PartialEq)]
pub enum ClearanceError {
    /// The parts share this volume in mm³
    Collision {
        /// The part that comes first in the tree
        first: String,
        /// The other part
        second: String,
        /// In mm³
        volume: f64,
    },
    /// The parts are only `gap` mm apart
    TooClose {
        /// The part that comes first in the tree
        first: String,
        /// The other part
        second: String,
        /// In mm
        gap: f64,
    },
    /// The parts meet, or overlap too little to measure, and are not named as touching
    Contact {
        /// The part that comes first in the tree
        first: String,
        /// The other part
        second: String,
    },
    /// No part of the assembly has this name
    NoSuchPart {
        /// The name that was looked for
        name: String,
    },
    /// A clearance that is negative or not a number
    BadClearance {
        /// In mm
        clearance: f64,
    },
    /// A part cannot be put in its place, or the budget of the run is used up
    Shape(ShapeError),
}

impl From<ShapeError> for ClearanceError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<Limit> for ClearanceError {
    fn from(limit: Limit) -> Self {
        Self::Shape(limit.into())
    }
}

impl fmt::Display for ClearanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Collision {
                first,
                second,
                volume,
            } => write!(f, "{first} and {second} share {volume} mm³"),
            Self::TooClose { first, second, gap } => {
                write!(f, "{first} and {second} are only {gap} mm apart")
            }
            Self::Contact { first, second } => write!(f, "{first} and {second} touch"),
            Self::NoSuchPart { name } => write!(f, "no part has the name {name}"),
            Self::BadClearance { clearance } => write!(f, "{clearance} mm is no clearance"),
            Self::Shape(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ClearanceError {}

impl Assembly {
    /// Compares every two solids whose boxes are within `reach` mm of each other, each in its place
    pub fn part_fits(&self, reach: f64) -> Result<Vec<PartFit>, ClearanceError> {
        if reach.is_nan() || reach < 0.0 {
            return Err(ClearanceError::BadClearance { clearance: reach });
        }
        let parts = self.placed_parts()?;
        let pairs = parts
            .iter()
            .enumerate()
            .flat_map(|(i, a)| parts[i + 1..].iter().map(move |b| (a, b)));
        pairs
            .filter(|(a, b)| a.solid.bounds().gap2(b.solid.bounds()) <= reach * reach)
            .map(|(a, b)| {
                Ok(PartFit {
                    first: a.name.clone(),
                    second: b.name.clone(),
                    meeting: a.solid.meeting(&b.solid)?,
                })
            })
            .collect()
    }

    /// Proves that no two parts collide and that all keep `clearance` mm from each other
    ///
    /// Pairs named in `touching`, in any order, may meet or come closer, such as a lid on its rim,
    /// but not overlap. Printed parts that have to slide need about 0.2 to 0.4 mm
    pub fn check_clearance(
        &self,
        clearance: f64,
        touching: &[[&str; 2]],
    ) -> Result<(), ClearanceError> {
        for &name in touching.iter().flatten() {
            if self.find(name).and_then(Self::shape).is_none() {
                return Err(ClearanceError::NoSuchPart {
                    name: name.to_owned(),
                });
            }
        }
        for PartFit {
            first,
            second,
            meeting,
        } in self.part_fits(clearance)?
        {
            let may_touch = touching
                .iter()
                .any(|&[a, b]| (a == first && b == second) || (a == second && b == first));
            match meeting {
                Meeting::Overlaps { volume } => {
                    return Err(ClearanceError::Collision {
                        first,
                        second,
                        volume,
                    });
                }
                Meeting::Apart { gap } if gap < clearance && !may_touch => {
                    return Err(ClearanceError::TooClose { first, second, gap });
                }
                Meeting::Unclear if !may_touch => {
                    return Err(ClearanceError::Contact { first, second });
                }
                Meeting::Apart { .. } | Meeting::Unclear => {}
            }
        }
        Ok(())
    }
}
