//! Whether the parts of an assembly keep their distance

use std::collections::HashMap;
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

/// What a check does with two parts that one rigid node binds together
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bound {
    /// They may touch, and not overlap
    MayTouch,
    /// Nobody looks at them
    Skipped,
}

impl Assembly {
    /// Compares every two solids whose boxes are within `reach` mm of each other, each in its place
    pub fn part_fits(&self, reach: f64) -> Result<Vec<PartFit>, ClearanceError> {
        self.fits_where(reach, |_| true)
    }

    /// The same for the pairs of names that are wanted
    fn fits_where(
        &self,
        reach: f64,
        is_wanted: impl Fn([&str; 2]) -> bool,
    ) -> Result<Vec<PartFit>, ClearanceError> {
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
            .filter(|(a, b)| is_wanted([&a.name, &b.name]))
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
    /// but not overlap. Printed parts that have to slide need about 0.2 to 0.4 mm. Two parts that one
    /// rigid node binds together may meet too, and not overlap either
    pub fn check_clearance(
        &self,
        clearance: f64,
        touching: &[[&str; 2]],
    ) -> Result<(), ClearanceError> {
        self.check_fits(clearance, touching, Bound::MayTouch)
    }

    /// The same without a look at two parts that one rigid node binds together, such as a pin that is
    /// pressed into its plate and overlaps it on purpose
    pub fn check_clearance_between_groups(
        &self,
        clearance: f64,
        touching: &[[&str; 2]],
    ) -> Result<(), ClearanceError> {
        self.check_fits(clearance, touching, Bound::Skipped)
    }

    fn check_fits(
        &self,
        clearance: f64,
        touching: &[[&str; 2]],
        bound: Bound,
    ) -> Result<(), ClearanceError> {
        for &name in touching.iter().flatten() {
            if self.find(name).and_then(Self::shape).is_none() {
                return Err(ClearanceError::NoSuchPart {
                    name: name.to_owned(),
                });
            }
        }
        let rigid: HashMap<&str, &str> = self
            .walk()
            .filter_map(|v| Some((v.node.name(), v.rigid?)))
            .collect();
        let are_bound = |[a, b]: [&str; 2]| {
            let own = rigid.get(a);
            own.is_some() && own == rigid.get(b)
        };
        let is_wanted = |pair: [&str; 2]| bound == Bound::MayTouch || !are_bound(pair);
        for PartFit {
            first,
            second,
            meeting,
        } in self.fits_where(clearance, is_wanted)?
        {
            let may_touch = are_bound([&first, &second])
                || touching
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
