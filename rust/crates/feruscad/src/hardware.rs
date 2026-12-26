//! Standard hardware: screws, nuts, washers, inserts, motors, bearings and springs
//!
//! The sizes are those of the published tables, and each type names its standard. The solids are for
//! assemblies and pictures, the holes are for cutting, and [`FastenerInstall`] and [`SpringInstall`]
//! say in the report of a design whether the parts around the hardware are right

mod bearing;
mod fastener;
mod install;
mod lines;
mod motor;
mod nut;
mod size;
mod spring;

pub use bearing::BallBearing;
pub use fastener::{DriveTool, Fastener, FastenerKind, Head, HoleOptions};
pub use install::{FastenerInstall, FastenerRules, Medium};
pub use motor::{NemaFrame, NemaMotor};
pub use nut::{HeatSetInsert, HexNut, Washer};
pub use size::{HoleFit, MetricSize};
pub use spring::{SpringInstall, StandardSpring};
