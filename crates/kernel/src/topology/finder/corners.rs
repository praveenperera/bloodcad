//! What a finder can ask of a corner

use std::fmt;

use super::words::{Away, Inside};
use super::{
    FaceFinder, Finder, Ordered, PLACE, Rule, Test, check_place, check_size, checked_box, fitting,
    is_in, own_ids,
};
use crate::inspect_error::InspectError;
use crate::topology::near::{Size, SizeGap};
use crate::topology::short::ShortPlace;
use crate::topology::{Edge, Found, Topology, Vertex};
use crate::vector::V3;

/// A description of corners
pub type VertexFinder = Finder<VertexRule>;

/// What a finder asks of a corner
#[derive(Clone, Debug)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum VertexRule {
    /// Its place
    At(V3),
    /// It is this far from a point
    Distance { size: f64, from: V3 },
    /// It lies in a box, given by any two opposite corners
    Within(V3, V3),
    /// It is a corner of a face that fits
    Beside(FaceFinder),
    /// It is one of these
    Among(Vec<Vertex>),
}

impl VertexFinder {
    /// The corner at a place, to within 0.0001 mm
    #[must_use]
    pub fn at(self, place: V3) -> Self {
        self.with(VertexRule::At(place))
    }

    /// Corners this far from a point
    #[must_use]
    pub fn at_distance(self, size: f64, from: V3) -> Self {
        self.with(VertexRule::Distance { size, from })
    }

    /// Corners in a box, given by any two opposite corners
    #[must_use]
    pub fn within(self, a: V3, b: V3) -> Self {
        self.with(VertexRule::Within(a, b))
    }

    /// Corners of a face that fits
    #[must_use]
    pub fn beside(self, face: FaceFinder) -> Self {
        self.with(VertexRule::Beside(face))
    }

    /// Corners of this list
    #[must_use]
    pub fn among<'a>(self, list: impl IntoIterator<Item = &'a Vertex>) -> Self {
        self.with(VertexRule::Among(list.into_iter().copied().collect()))
    }
}

impl Rule for VertexRule {
    type Part = Vertex;

    fn sizes(&self, _t: &Topology<'_>, c: &Vertex) -> Option<SizeGap> {
        let (from, wanted) = match *self {
            Self::At(place) => (place, 0.0),
            Self::Distance { size, from } => (from, size),
            _ => return None,
        };
        Some(SizeGap {
            found: Size::Length((c.at() - from).len()),
            wanted: Size::Length(wanted),
        })
    }

    fn test<'a>(&'a self, t: &'a Topology<'_>) -> Result<Test<'a, Vertex>, InspectError> {
        Ok(match *self {
            Self::At(place) => {
                check_place(place)?;
                Box::new(move |c| (c.at() - place).len() <= PLACE)
            }
            Self::Distance { size, from } => {
                check_size(size)?;
                check_place(from)?;
                Box::new(move |c| ((c.at() - from).len() - size).abs() <= PLACE)
            }
            Self::Within(a, b) => {
                let room = checked_box(a, b)?;
                Box::new(move |c| is_in(room, c.at()))
            }
            Self::Beside(ref face) => {
                let test = face.test(t)?;
                Box::new(move |c| {
                    t.edges_ending_at(c.id())
                        .flat_map(Edge::face_ids)
                        .any(|f| test(&t.faces()[f]))
                })
            }
            Self::Among(ref list) => {
                let ids = own_ids(list, |c| t.own_vertex(c))?;
                Box::new(move |c| ids.contains(&c.id()))
            }
        })
    }
}

/// What it asks for, to go behind "a corner that is"
impl fmt::Display for VertexRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::At(place) => write!(f, "at {}", ShortPlace(*place)),
            Self::Distance { size, from } => write!(f, "{}", Away(*size, *from)),
            Self::Within(a, b) => write!(f, "{}", Inside(*a, *b)),
            Self::Beside(face) => write!(f, "beside a face that is ({face})"),
            Self::Among(_) => f.write_str("one of the listed corners"),
        }
    }
}

impl Topology<'_> {
    /// The corners that fit, as none, one or many
    pub fn find_vertices(&self, finder: &VertexFinder) -> Result<Found<&Vertex>, InspectError> {
        let test = finder.test(self)?;
        Ok(fitting(self.vertices(), &test).collect())
    }

    /// The only corner that fits. Fails with `NotFound` or `Several`
    pub fn find_vertex(&self, finder: &VertexFinder) -> Result<&Vertex, InspectError> {
        self.find_vertices(finder)?.one()
    }

    /// The corner that fits and lies nearest to a place. Fails with `Several` when two are equally
    /// near
    pub fn nearest_vertex(
        &self,
        finder: &VertexFinder,
        place: V3,
    ) -> Result<&Vertex, InspectError> {
        check_place(place)?;
        let test = finder.test(self)?;
        let keyed = fitting(self.vertices(), &test).map(|c| ((c.at() - place).len(), c));
        Ordered::new(keyed.collect()).first()
    }

    /// Whether a corner fits
    pub fn vertex_matches(&self, c: &Vertex, finder: &VertexFinder) -> Result<bool, InspectError> {
        self.own_vertex(c)?;
        Ok(finder.test(self)?(c))
    }
}
