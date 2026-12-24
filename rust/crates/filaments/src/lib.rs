//! Which filament a part prints in, and what has really been measured on it
//!
//! Two datasets, each with a version of its own, and both inside the program, so nothing here needs a network:
//!
//! - [`Catalog`] is a snapshot of the [Open Filament Database](https://openfilamentdatabase.org): which products there
//!   are, and the values that their makers publish. They are values of a product line, and never tests of a color
//!
//! A product is chosen by its exact id. A search only lists what somebody may have meant:
//!
//! ```
//! use bloodcad_filaments::{Catalog, NoProduct};
//!
//! let catalog = Catalog::bundled()?;
//! let choice = catalog.choose("polylite/PLA/pla_pro", Some("black")).unwrap();
//! assert_eq!(choice.product().to_string(), "Polymaker PolyLite PLA Pro [polylite/PLA/pla_pro]");
//!
//! // several makers sell a "PLA Pro", so the name alone is refused, with the list
//! let Err(NoProduct::NotAnId { candidates, .. }) = catalog.choose("PLA Pro", None) else { panic!() };
//! assert!(candidates.len() > 1);
//! # Ok::<(), bloodcad_filaments::DataError>(())
//! ```

mod catalog;
mod contents;
mod digest;
mod fields;
mod published;
mod supplement;

pub use catalog::{
    ATTRIBUTION, Catalog, Choice, DataError, DatasetVersion, FORMAT, Header, LICENCE, Maker,
    NoProduct, Pin, Product, Sku, Temperatures, Variant,
};
pub use contents::Contents;
pub use digest::sha256;
pub use published::{Condition, Direction, Kind, Process, Published, SourceType, Specimen, Unit};
pub use supplement::{
    CatalogBars, Color, Counted, Document, Index, Loading, Made, Meaning, Measured, Reading,
    Record, Results, Settings, Size, SourceFile, SourceKind, Supplement, Tested, Whose,
};
