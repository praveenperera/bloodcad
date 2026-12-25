//! What comes nearest to a face, an edge or a corner that is not there
//!
//! Nothing here picks a part for anybody. It gives a person or an agent the part that they may have
//! meant, for the message that says that theirs is missing

use std::fmt;

use super::{Edge, EdgeFinder, Face, FaceFinder, Topology, Vertex, VertexFinder};
use crate::faces::FaceName;
use crate::inspect_error::InspectError;
use crate::surface::Surface;
use crate::vector::V3;

/// A size of a part with its kind
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    /// In mm
    Length(f64),
    /// In mm2
    Area(f64),
    /// In degrees
    Angle(f64),
}

impl Size {
    fn value(self) -> f64 {
        match self {
            Self::Length(x) | Self::Area(x) | Self::Angle(x) => x,
        }
    }
}

/// The size that a part has and the one that was asked for
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizeGap {
    /// What the part has
    pub found: Size,
    /// The nearest size that would have fitted
    pub wanted: Size,
}

impl SizeGap {
    /// How far off it is, from 0 to almost 1. A size of zero has no share of its own, so 1 mm, mm2
    /// or degree more counts along
    pub(super) fn share(self) -> f64 {
        let off = (self.found.value() - self.wanted.value()).abs();
        off / (off + self.wanted.value().abs() + 1.0)
    }
}

/// One thing that was asked for and that a part does not have
#[derive(Clone, Debug, PartialEq)]
pub struct Miss {
    /// What was asked for, in words
    pub asked: String,
    /// The sizes, if it is about one
    pub sizes: Option<SizeGap>,
}

/// The part that comes nearest to a description that nothing fits
#[derive(Clone, Debug)]
pub struct NearMiss<'t, P> {
    /// The part, which fits everything else
    pub part: &'t P,
    /// What it lacks, at least one thing
    pub missing: Vec<Miss>,
}

/// What it is and what it lacks
impl<P: fmt::Display> fmt::Display for NearMiss<'_, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, which is not ", self.part)?;
        for (i, miss) in self.missing.iter().enumerate() {
            let before = if i == 0 { "" } else { " and not " };
            write!(f, "{before}{}", miss.asked)?;
        }
        Ok(())
    }
}

/// How well a face or an edge can stand in for a lost one. The smaller the better, and another
/// kind or an opposite direction comes last
type Likeness = (bool, f64);

fn nearest<P>(parts: impl Iterator<Item = P>, likeness: impl Fn(&P) -> Likeness) -> Option<P> {
    parts
        .map(|p| (likeness(&p), p))
        .reduce(|best, next| if next.0 < best.0 { next } else { best })
        .map(|(_, p)| p)
}

impl Topology<'_> {
    /// The face that comes nearest to a description. Nothing when a face fits
    pub fn near_miss_face(
        &self,
        finder: &FaceFinder,
    ) -> Result<Option<NearMiss<'_, Face>>, InspectError> {
        finder.near_miss(self, self.faces())
    }

    /// The edge that comes nearest to a description. Nothing when an edge fits
    pub fn near_miss_edge(
        &self,
        finder: &EdgeFinder,
    ) -> Result<Option<NearMiss<'_, Edge>>, InspectError> {
        finder.near_miss(self, self.edges())
    }

    /// The corner that comes nearest to a description. Nothing when a corner fits
    pub fn near_miss_vertex(
        &self,
        finder: &VertexFinder,
    ) -> Result<Option<NearMiss<'_, Vertex>>, InspectError> {
        finder.near_miss(self, self.vertices())
    }

    /// The face that is most like one that was picked on another solid
    pub fn face_like(&self, lost: &Face) -> Option<&Face> {
        nearest(self.faces().iter(), |f| {
            let (differs, gap) = self.likeness(f, lost.surface());
            (differs, gap + (f.center() - lost.center()).len())
        })
    }

    /// The edge that is most like one that was picked on another solid
    pub fn edge_like(&self, lost: &Edge) -> Option<&Edge> {
        nearest(self.edges().iter(), |e| {
            let differs = std::mem::discriminant(&e.kind()) != std::mem::discriminant(&lost.kind());
            let apart = (e.center() - lost.center()).len();
            (differs, apart + (e.length() - lost.length()).abs())
        })
    }

    /// The face nearest to where a face with this name was, when nothing is left of that one
    pub fn face_beside_gone(&self, name: &FaceName) -> Option<&Face> {
        let was = self.solid().gone_surface(name)?;
        nearest(self.faces().iter(), |f| self.likeness(f, was))
    }

    /// The edge of the faces with one name that is nearest to those with another one, when they do
    /// not meet
    pub fn edge_toward(&self, a: &FaceName, b: &FaceName) -> Option<&Edge> {
        let [a, b] = [a, b].map(|n| self.faces_under(n));
        let rims = a.iter().flat_map(|f| &self.rims()[f.id()]);
        nearest(rims.map(|&e| &self.edges()[e]), |e| {
            let far = |p: V3| {
                let gaps = b.iter().map(|f| self.face_distance(f, p));
                gaps.fold(f64::INFINITY, f64::min)
            };
            (
                false,
                e.points().iter().map(|&p| far(p)).sum::<f64>() / e.points().len() as f64,
            )
        })
    }

    fn faces_under(&self, name: &FaceName) -> Vec<&Face> {
        let found = self.find_faces(&FaceFinder::new().named(name.clone()));
        found.map_or(Vec::new(), |all| all.as_slice().to_vec())
    }

    fn likeness(&self, f: &Face, was: Surface) -> Likeness {
        let differs = match (f.surface(), was) {
            (Surface::Flat { outward: a, .. }, Surface::Flat { outward: b, .. }) => {
                a.vector().dot(b.vector()) < 0.5
            }
            (a, b) => {
                std::mem::discriminant(&a) != std::mem::discriminant(&b)
                    || a.is_hollow() != b.is_hollow()
            }
        };
        let gaps = self
            .corners_of(f)
            .map(|p| was.round_gap(p).map_or(0.0, |gap| gap.off.abs()));
        let sum: f64 = gaps.sum();
        (differs, sum / (3 * f.triangles().len()) as f64)
    }
}
