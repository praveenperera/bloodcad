//! What a finder can ask of a walk around a face

use std::fmt;

use super::{FaceFinder, Finder, NearSize, Rule, SIZE_SLACK, Test, own_ids};
use crate::ids::Side;
use crate::inspect_error::InspectError;
use crate::topology::short::Short;
use crate::topology::{FaceLoop, Found, Topology};

/// A description of the walks around faces. Every one is closed, so there is no condition for that
pub type LoopFinder = Finder<LoopRule>;

/// What a finder asks of a walk around a face
#[derive(Clone, Debug)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum LoopRule {
    /// How many edges it runs along
    EdgeCount(usize),
    /// Its length in mm
    Length { size: f64, slack: f64 },
    /// It goes around a face that fits
    Around(FaceFinder),
    /// It is one of these
    Among(Vec<FaceLoop>),
}

impl LoopFinder {
    /// Walks along this many edges
    #[must_use]
    pub fn with_edge_count(self, count: usize) -> Self {
        self.with(LoopRule::EdgeCount(count))
    }

    /// Walks of this length in mm, up to [`SIZE_SLACK`] off
    #[must_use]
    pub fn with_length(self, size: f64) -> Self {
        self.with(LoopRule::Length {
            size,
            slack: SIZE_SLACK,
        })
    }

    /// Walks around a face that fits
    #[must_use]
    pub fn around(self, face: FaceFinder) -> Self {
        self.with(LoopRule::Around(face))
    }

    /// Walks of this list
    #[must_use]
    pub fn among<'a>(self, list: impl IntoIterator<Item = &'a FaceLoop>) -> Self {
        self.with(LoopRule::Among(list.into_iter().cloned().collect()))
    }
}

impl Rule for LoopRule {
    type Part = FaceLoop;

    fn test<'a>(&'a self, t: &'a Topology<'_>) -> Result<Test<'a, FaceLoop>, InspectError> {
        Ok(match *self {
            Self::EdgeCount(count) => Box::new(move |l| l.edges().len() == count),
            Self::Length { size, slack } => {
                let wanted = NearSize::new(size, slack)?;
                Box::new(move |l| wanted.fits(l.length()))
            }
            Self::Around(ref face) => {
                let test = face.test(t)?;
                Box::new(move |l| test(&t.faces()[l.face()]))
            }
            Self::Among(ref list) => {
                let sides: Vec<Side> = own_ids(list, |l| t.own_loop(l).map(|_| l.side()))?;
                Box::new(move |l| sides.contains(&l.side()))
            }
        })
    }
}

/// What it asks for, to go behind "a walk that is"
impl fmt::Display for LoopRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EdgeCount(count) => write!(f, "along {count} edges"),
            Self::Length { size, .. } => write!(f, "{} mm long", Short(*size)),
            Self::Around(face) => write!(f, "around a face that is ({face})"),
            Self::Among(_) => f.write_str("one of the listed walks"),
        }
    }
}

impl Topology<'_> {
    /// The walks that fit, as none, one or many
    pub fn find_loops(&self, finder: &LoopFinder) -> Result<Found<FaceLoop>, InspectError> {
        let test = finder.test(self)?;
        Ok(self.loops().into_iter().filter(|l| test(l)).collect())
    }

    /// Whether a walk around a face fits
    pub fn loop_matches(&self, l: &FaceLoop, finder: &LoopFinder) -> Result<bool, InspectError> {
        self.own_loop(l)?;
        Ok(finder.test(self)?(l))
    }
}
