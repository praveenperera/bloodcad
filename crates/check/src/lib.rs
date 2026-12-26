//! Judges finished files without any code of the engine
//!
//! Everything here is written apart from the geometry engine, so that a mistake there cannot hide itself. It reads STL
//! and 3MF files as another program would, and says whether a surface is closed and clean, whether bodies overlap, how
//! far two surfaces are apart, and whether a part has what its request asks for. It also proves the claims of a
//! certificate again

mod certificate;
mod contact;
mod deviation;
mod double;
mod facts;
mod farthest;
mod mesh;
mod overlap;
mod overlay;
mod parts;
mod patch;
mod place;
mod pocket;
mod point;
mod read;
mod report;
mod shared;
mod text;
mod tree;
mod trig;

#[cfg(test)]
#[expect(clippy::disallowed_methods, reason = "a test needs no last bit")]
mod test_support;

pub use certificate::{
    Certificate, CertificateError, CertificateReport, ClaimVerdict, Flaw, JudgedClaim, PartFiles,
    Side, check_certificate,
};
pub use deviation::{Deviation, MOST_PLACES, TooFine};
pub use facts::{BadFact, BadFacts, Judged, Model, kinds};
pub use farthest::{Endless, Farthest};
pub use mesh::Mesh;
pub use overlap::overlapping;
pub use overlay::{Lay, Overlay, SAME};
pub use parts::{PartsReport, check_parts};
pub use point::{Bounds, Point};
pub use read::{
    Body, Item, Limits, Material, NamedMesh, Part, PartsError, Plate, Project, ReadError, Settings,
    StlError, ThreeMfError, read_bytes, read_file, read_parts, read_project,
};
pub use report::{Answer, Fault, InsideOut, Pairs, Report, Sound, USUAL_WORK, Unchecked, Verdict};
pub use text::fixed;
