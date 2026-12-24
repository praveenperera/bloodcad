//! Joints between two halves

mod fault;
mod size;

pub use fault::JointFault;
pub use size::JointError;
pub(crate) use size::{
    JOINT_EIGHTH, JOINT_FACET, JOINT_GAP, JOINT_HOLD, JOINT_OPEN, JOINT_SLANT, JOINT_WALL, lathe,
    overlap, size_between, size_from,
};
