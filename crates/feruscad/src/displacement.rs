//! Clearance of parts that are not quite where they are modeled, because a bearing has play, a shaft
//! sits off the center of its bore or a load bends what carries them
//!
//! A [`PlayEnvelope`] says where parts can be. Its bound on how far any point of a part gets proves a
//! clearance for all of these places at once. Where that bound is too wide, the extreme places are
//! looked at one by one, which can find a clash and never proves that there is none

mod check;
mod envelope;
mod evidence;
mod look;
mod moving;
mod offset;
mod reach;
mod source;
mod still;

pub use envelope::{PlayEnvelope, PlayParts, PlaySources};
pub use evidence::{OffCenterPose, PartOffset, PlayEvidence};
pub use moving::MotionWithPlay;
pub use source::{BearingPlay, LoadDisplacement, PlayFrame, PlaySource, ShaftClearance};

pub(crate) use moving::{answer_moving, check_joined, refused_moving};
pub(crate) use still::{StillRule, detail};

#[cfg(test)]
mod tests;
