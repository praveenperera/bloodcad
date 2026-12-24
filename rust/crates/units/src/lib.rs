//! Physical quantities, dimensions and units
//!
//! Values are stored in one consistent system: mm, tonne, second, newton, degree, kelvin. A force over an area is a
//! pressure in MPa without a factor, and a right angle is exactly 90. An angle has a dimension of its own, and turns into a
//! plain number only by name, as in [`Angle::radians`].
//!
//! ```
//! use bloodcad_units::{Angle, Area, Length, Quantity};
//!
//! let wall = Length::mm(2.5);
//! let face: Area = wall * Length::inches(1.0);
//! assert_eq!(face.in_mm2(), 63.5);
//! assert_eq!(Quantity::parse("2.5 mm").unwrap().typed::<Length>(), Ok(wall));
//! assert!(Quantity::parse("30deg").unwrap().typed::<Length>().is_err());
//! assert_eq!(Angle::degrees(90.0).cos(), 0.0);
//! ```
//!
//! Unlike quantities do not mix, and an angle is no number:
//!
//! ```compile_fail,E0308
//! # use bloodcad_units::{Length, Mass};
//! let sum = Length::mm(1.0) + Mass::kg(1.0);
//! ```
//!
//! ```compile_fail,E0308
//! # use bloodcad_units::Angle;
//! let count: f64 = Angle::degrees(1.0);
//! ```

mod bounded;
mod dimension;
mod kinds;
mod quantity;
mod text;
mod unit;

pub use bounded::{Clearance, NotPositive, Positive};
pub use dimension::{Dimension, TooManyPowers};
pub use kinds::{Angle, Area, Density, Force, Length, Mass, Pressure, Time, Torque, Typed, Volume};
pub use quantity::{Mismatch, Quantity, QuantityError};
pub use text::{NumberError, ParseError, Scanned, scan_number};
pub use unit::{UNITS, Unit};
