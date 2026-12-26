//! Measurements of a modeled design in its assembled coordinates

use feruscad_kernel::{V3, check_budget};
use feruscad_units::{Length, Volume};

use super::relation::Relation;
use crate::fault::InStep;
use crate::inexact::{Reach, volume_error};
use crate::{Design, Fault, FaultCode, Part, Point3, Result};

/// Lower and upper estimates of the measurements of modeled bodies.
///
/// Bounds are in assembled coordinates. The intervals account for recorded grid error.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Geometry {
    /// Total volume of the bodies, before print preparation.
    pub volume: [Volume; 2],
    /// Extent of the bounding box along each axis.
    pub size: [Point3; 2],
    /// Lowest coordinate along each axis.
    pub low: [Point3; 2],
    /// Highest coordinate along each axis.
    pub high: [Point3; 2],
}

/// The smallest gap between two modeled parts in the assembly.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum PartGap {
    /// A measured positive distance.
    Separate(Length),
    /// Contact within the overlap check's tolerance.
    Touching,
    /// The parts share material.
    Overlap,
}

impl Design {
    /// Measures one named part or, with `None`, the whole design before print preparation.
    ///
    /// For the whole design, volume is the sum of the part volumes.
    pub fn geometry(&self, part: Option<&str>) -> Result<Geometry> {
        let parts = match part {
            Some(name) => std::slice::from_ref(self.named_part(name, "measure geometry")?),
            None => self.parts(),
        };
        let mut reach = Reach::NONE;
        let mut volume = Volume::ZERO;
        let mut error = Volume::ZERO;
        for part in parts {
            let bodies = part.bodies();
            for body in &bodies {
                check_budget().step("measure geometry")?;
                let solid = body.solid();
                reach = reach.join(Reach::of(solid.kernel(), part.options().place.0));
                volume += solid.volume();
            }
            error += volume_error(&bodies);
        }
        let point = |v: V3| Point3::new(Length::mm(v.x), Length::mm(v.y), Length::mm(v.z));
        let size = |v: V3| {
            Point3::new(
                Length::mm(v.x.max(0.0)),
                Length::mm(v.y.max(0.0)),
                Length::mm(v.z.max(0.0)),
            )
        };
        Ok(Geometry {
            volume: [(volume - error).max(Volume::ZERO), volume + error],
            size: [size(reach.least.size()), size(reach.most.size())],
            low: [point(reach.most.low), point(reach.least.low)],
            high: [point(reach.least.high), point(reach.most.high)],
        })
    }

    /// Compares two named parts before print preparation, using their assembly placements.
    ///
    /// A surface with recorded grid error gives a fault. A proven overlap takes
    /// precedence over undecided comparisons between other bodies.
    pub fn part_gap(&self, first: &str, second: &str) -> Result<PartGap> {
        let first = self.named_part(first, "part gap")?;
        let second = self.named_part(second, "part gap")?;
        let placed = |part: &Part| {
            part.bodies()
                .iter()
                .map(|body| {
                    let solid = body.solid().kernel();
                    if solid.most_grid_error() > 0.0 {
                        return Err(Fault::new(
                            FaultCode::Undecided,
                            "part gap",
                            "a surface has recorded grid error",
                        ));
                    }
                    solid.moved(part.options().place.0).step("place part")
                })
                .collect::<Result<Vec<_>>>()
        };
        let (first, second) = (placed(first)?, placed(second)?);
        let mut gap = f64::INFINITY;
        let mut undecided = None;
        for a in &first {
            for b in &second {
                match Relation::of(a, b).step("part gap")? {
                    Relation::Apart { gap: found } => gap = gap.min(found),
                    Relation::Share(_) => return Ok(PartGap::Overlap),
                    Relation::Touch => {
                        undecided.get_or_insert_with(|| {
                            Fault::new(
                                FaultCode::Undecided,
                                "part gap",
                                "contact on several sides leaves the gap unclear",
                            )
                        });
                    }
                    Relation::Unknown(error) => {
                        undecided.get_or_insert_with(|| {
                            Fault::new(FaultCode::Undecided, "part gap", error.to_string())
                        });
                    }
                }
            }
        }
        if let Some(fault) = undecided {
            return Err(fault);
        }
        if gap == 0.0 {
            Ok(PartGap::Touching)
        } else {
            Ok(PartGap::Separate(Length::mm(gap)))
        }
    }

    fn named_part(&self, name: &str, step: &str) -> Result<&Part> {
        self.parts()
            .iter()
            .find(|part| part.name().as_str() == name)
            .ok_or_else(|| {
                Fault::new(
                    FaultCode::UnknownPart,
                    step,
                    format!("the design has no part {name:?}"),
                )
            })
    }
}
