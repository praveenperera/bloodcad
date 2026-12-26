//! STEP files, which CAD programs exchange solids in

mod exact;
mod flat;
mod lines;
mod list;
mod read;
mod text;
mod write;

pub use list::{BodyNumber, NoSuchBody};
pub use read::{MOST_EDGE_GAP, StepBody, StepFault, StepMissing, StepModel, StepShape, read_step};
pub use write::{
    CurvedFaces, FacetReason, PatchExport, RoundFaces, StepChild, StepFile, StepForm, StepGroup,
    StepPart, StepWriteError, write_step,
};
