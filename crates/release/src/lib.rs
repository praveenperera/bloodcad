//! The papers of a release: whether the licence of every dependency is allowed, the texts that have to go along with the programs,
//! and whether the version is the same everywhere

mod fault;
mod licence;
mod packages;
mod papers;
mod texts;
mod version;

pub use fault::Fault;
pub use packages::Packages;
pub use papers::{Release, check_licences, write_papers};
pub use version::{VERSION, check_version};
