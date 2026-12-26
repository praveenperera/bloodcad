//! Named parts on plates, and the files that slicers open
//!
//! A [`Project`] has everything that the files need, and each kind of file is made of it in memory.
//! Every step from a mesh to a project checks what a slicer or a printer would stumble over, so a
//! project can be written without looking again

mod disk;
mod extras;
mod file;
mod held;
mod listed;
mod manifest;
mod material;
mod mesh;
mod overlap;
mod paint;
mod pose;
mod project;
mod save;
mod stl;
mod threemf;
mod tuned;

pub use file::File;
pub use project::Project;
pub use save::{Leftovers, Saved, Skipped, save};

pub(crate) use disk::{hash, no_file, read_limited};
pub(crate) use extras::{Extras, MOST_BRIM, check_brim};
pub(crate) use listed::{Listed, Reading, State};
pub(crate) use manifest::asked_in;
pub(crate) use mesh::Mesh;
pub(crate) use pose::Pose;
pub(crate) use project::{
    Bed, Body, MOST_PLATES, Overlap, Part, PartId, Plate, Reference, is_free_name,
};
pub(crate) use save::{Lock, RECORD};
pub(crate) use tuned::{Settings, Tuned, TunedProject};

// they make links and folders without rights the way that Linux and macOS do
#[cfg(all(test, unix))]
mod tests;
