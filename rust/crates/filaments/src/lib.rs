//! Which filament a part prints in, and what has really been measured on it
//!
//! Two datasets, each with a version of its own, and both inside the program, so nothing here needs a network:
//!
//! - [`Catalog`] is a snapshot of the [Open Filament Database](https://openfilamentdatabase.org): which products there
//!   are, and the values that their makers publish. They are values of a product line, and never tests of a color
//! - [`Supplement`] is what we read ourselves in papers and in the sheets behind the catalog: creep, fatigue, walls, wet
//!   nylon, and how the bars of the sheets were printed
//!
//! A [`Filament`] is a chosen product with everything that both of them, and files of a [user](UsersFile), know about
//! it. It becomes a profile for the strength solver and a [report](Filament::report) for the reader. `rust/docs/filaments.md`
//! is the guide
//!
//! A product is chosen by its exact id. A search only lists what somebody may have meant:
//!
//! ```
//! use feruscad_filaments::{Catalog, NoProduct};
//!
//! let catalog = Catalog::bundled()?;
//! let choice = catalog.choose("polylite/PLA/pla_pro", Some("black")).unwrap();
//! assert_eq!(choice.product().to_string(), "Polymaker PolyLite PLA Pro [polylite/PLA/pla_pro]");
//!
//! // several makers sell a "PLA Pro", so the name alone is refused, with the list
//! let Err(NoProduct::NotAnId { candidates, .. }) = catalog.choose("PLA Pro", None) else { panic!() };
//! assert!(candidates.len() > 1);
//! # Ok::<(), feruscad_filaments::DataError>(())
//! ```

mod catalog;
mod confirmed;
mod contents;
mod digest;
mod fields;
mod filament;
mod layers;
mod outlook;
mod published;
mod report;
mod state;
mod supplement;

pub use catalog::{
    ATTRIBUTION, Catalog, Choice, DataError, DatasetVersion, FORMAT, Header, LICENCE, Maker,
    NOTICES, NoProduct, Pin, Product, Sku, Temperatures, Variant,
};
pub use confirmed::{Compared, Comparisons, Confirmed, Current, values_from};
pub use contents::Contents;
pub use digest::sha256;
pub use filament::{Bars, Fact, Filament, FilamentError, Of, Selection, UsersFile, What};
pub use layers::{Layers, layers};
pub use outlook::{Lacks, Outlook, Question, Today, outlook, today};
pub use published::{Condition, Direction, Kind, Process, Published, SourceType, Specimen, Unit};
pub use report::{Conflict, Enough, Missing, Report, Standing, Totals, Way};
pub use supplement::{
    About, Age, BendBar, CatalogBars, Color, Counted, Document, Edition, EditionBars,
    EditionResult, Index, KeptCopy, LargerSpread, Loading, Made, Measured, MeltIndex, OtherSetting,
    PullBar, Reading, Record, Replaced, Results, SameSeries, Settings, Shapes, Size, SourceFile,
    SourceKind, Standards, Supplement, Tested, Together, Whose,
};
