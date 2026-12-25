//! What a finder can ask of an edge

use std::fmt;

use super::words::{Away, InPlane, Inside, UpTo};
use super::{
    FaceFinder, Finder, FinderOrder, NearSize, Ordered, PLACE, Rule, SIZE_SLACK, Sizes, TILT, Test,
    angle_of_lines, check_place, check_size, checked_angle, checked_box, fitting, in_degrees,
    is_in, is_on, own_ids,
};
use crate::inspect_error::{InspectError, InspectErrorKind::BadNumber};
use crate::plane::{Direction, Plane};
use crate::topology::near::{Size, SizeGap};
use crate::topology::short::{Short, ShortPlace};
use crate::topology::{Edge, EdgeKind, Found, Topology};
use crate::vector::V3;

/// Edges this close to level, in degrees, are neither convex nor concave
const EDGE_LEVEL: f64 = 1e-4;

/// A description of edges
pub type EdgeFinder = Finder<EdgeRule>;

/// The kinds of edge without their sizes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeShape {
    /// On one line
    Straight,
    /// A circle or a part of one
    Round,
    /// Neither straight nor part of a circle
    Curved,
}

/// What a finder asks of an edge
#[derive(Clone, Debug)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum EdgeRule {
    /// Its kind
    Shape(EdgeShape),
    /// It runs along a direction or against it, up to `degrees` off
    Along { way: Direction, degrees: f64 },
    /// It runs at exactly this angle to a direction or its opposite
    Tilted { way: Direction, degrees: f64 },
    /// Its length in mm
    Length { size: f64, slack: f64 },
    /// The radius of its circle in mm
    Radius { size: f64, slack: f64 },
    /// The angle through the material lies between two values in degrees
    Angle { from: f64, to: f64 },
    /// It sticks out, as on a box
    Convex,
    /// It goes in, as between a wall and a floor
    Concave,
    /// Its nearest place is this far from a point
    Distance { size: f64, from: V3 },
    /// It lies in a plane
    OnPlane(Plane),
    /// It lies in a box, given by any two opposite corners
    Within(V3, V3),
    /// It has no ends
    Closed,
    /// It is an edge of a face that fits
    Beside(FaceFinder),
    /// The face on one side fits the first and the one on the other side the second
    Between(FaceFinder, FaceFinder),
    /// It is one of these
    Among(Vec<Edge>),
}

impl EdgeFinder {
    /// Straight edges
    #[must_use]
    pub fn straight(self) -> Self {
        self.with(EdgeRule::Shape(EdgeShape::Straight))
    }

    /// Circles and parts of circles
    #[must_use]
    pub fn round(self) -> Self {
        self.with(EdgeRule::Shape(EdgeShape::Round))
    }

    /// Edges that are neither straight nor part of a circle
    #[must_use]
    pub fn curved(self) -> Self {
        self.with(EdgeRule::Shape(EdgeShape::Curved))
    }

    /// Edges that run along a direction or against it, up to `degrees` off, measured at half their
    /// length
    #[must_use]
    pub fn in_direction(self, way: Direction, degrees: f64) -> Self {
        self.with(EdgeRule::Along { way, degrees })
    }

    /// Edges at exactly this angle to a direction or its opposite, in degrees and measured at half
    /// their length
    ///
    /// [`EdgeFinder::in_direction`] also takes every smaller angle
    #[must_use]
    pub fn at_angle(self, way: Direction, degrees: f64) -> Self {
        self.with(EdgeRule::Tilted { way, degrees })
    }

    /// Edges of this length in mm, up to [`SIZE_SLACK`] off
    #[must_use]
    pub fn with_length(self, size: f64) -> Self {
        self.with(EdgeRule::Length {
            size,
            slack: SIZE_SLACK,
        })
    }

    /// Parts of a circle with this radius in mm, up to [`SIZE_SLACK`] off
    #[must_use]
    pub fn with_radius(self, size: f64) -> Self {
        self.with(EdgeRule::Radius {
            size,
            slack: SIZE_SLACK,
        })
    }

    /// Edges where the angle through the material lies between two values in degrees, both included
    #[must_use]
    pub fn with_angle(self, from: f64, to: f64) -> Self {
        self.with(EdgeRule::Angle { from, to })
    }

    /// Edges that stick out, as on a box. An edge where the faces go on level is neither convex nor
    /// concave
    #[must_use]
    pub fn convex(self) -> Self {
        self.with(EdgeRule::Convex)
    }

    /// Inner edges, as between a wall and a floor
    #[must_use]
    pub fn concave(self) -> Self {
        self.with(EdgeRule::Concave)
    }

    /// Edges whose nearest place is this far from a point. A distance of 0 finds the edges through
    /// it
    #[must_use]
    pub fn at_distance(self, size: f64, from: V3) -> Self {
        self.with(EdgeRule::Distance { size, from })
    }

    /// Edges that lie in a plane
    #[must_use]
    pub fn on_plane(self, plane: Plane) -> Self {
        self.with(EdgeRule::OnPlane(plane))
    }

    /// Edges that lie wholly in a box, given by any two opposite corners
    #[must_use]
    pub fn within(self, a: V3, b: V3) -> Self {
        self.with(EdgeRule::Within(a, b))
    }

    /// Edges without ends, such as the rim of a cylinder
    #[must_use]
    pub fn closed(self) -> Self {
        self.with(EdgeRule::Closed)
    }

    /// Edges of a face that fits
    #[must_use]
    pub fn beside(self, face: FaceFinder) -> Self {
        self.with(EdgeRule::Beside(face))
    }

    /// Edges with a face that fits `one` on one side and a face that fits `other` on the other side
    #[must_use]
    pub fn between(self, one: FaceFinder, other: FaceFinder) -> Self {
        self.with(EdgeRule::Between(one, other))
    }

    /// Edges of this list
    #[must_use]
    pub fn among<'a>(self, list: impl IntoIterator<Item = &'a Edge>) -> Self {
        self.with(EdgeRule::Among(list.into_iter().cloned().collect()))
    }
}

impl Rule for EdgeRule {
    type Part = Edge;

    fn sizes(&self, _t: &Topology<'_>, e: &Edge) -> Option<SizeGap> {
        let turn = |way: Direction| {
            let own = e.tangent_at(0.5).ok()?;
            Some(in_degrees(angle_of_lines(own.vector(), way.vector())))
        };
        let (found, wanted) = match *self {
            Self::Along { way, degrees } | Self::Tilted { way, degrees } => {
                (Size::Angle(turn(way)?), Size::Angle(degrees))
            }
            Self::Length { size, .. } => (Size::Length(e.length()), Size::Length(size)),
            Self::Radius { size, .. } => match e.kind() {
                EdgeKind::Round { radius, .. } => (Size::Length(radius), Size::Length(size)),
                EdgeKind::Straight { .. } | EdgeKind::Curved => return None,
            },
            Self::Angle { from, to } => {
                let nearest = if e.angle() < from { from } else { to };
                (Size::Angle(e.angle()), Size::Angle(nearest))
            }
            Self::Convex => (Size::Angle(e.angle()), Size::Angle(180.0 - EDGE_LEVEL)),
            Self::Concave => (Size::Angle(e.angle()), Size::Angle(180.0 + EDGE_LEVEL)),
            Self::Distance { size, from } => {
                (Size::Length(e.distance_to(from)), Size::Length(size))
            }
            _ => return None,
        };
        Some(SizeGap { found, wanted })
    }

    fn test<'a>(&'a self, t: &'a Topology<'_>) -> Result<Test<'a, Edge>, InspectError> {
        // the way at half the length, which every edge has
        let way_of = |e: &Edge| e.tangent_at(0.5).map(Direction::vector);
        let faces = |e: &Edge| e.face_ids().map(|f| &t.faces()[f]);
        Ok(match *self {
            Self::Shape(shape) => Box::new(move |e| {
                let own = match e.kind() {
                    EdgeKind::Straight { .. } => EdgeShape::Straight,
                    EdgeKind::Round { .. } => EdgeShape::Round,
                    EdgeKind::Curved => EdgeShape::Curved,
                };
                own == shape
            }),
            Self::Along { way, degrees } => {
                let most = checked_angle(degrees)? + TILT;
                Box::new(move |e| way_of(e).is_ok_and(|v| angle_of_lines(v, way.vector()) <= most))
            }
            Self::Tilted { way, degrees } => {
                let wanted = checked_angle(degrees)?;
                Box::new(move |e| {
                    way_of(e)
                        .is_ok_and(|v| (angle_of_lines(v, way.vector()) - wanted).abs() <= TILT)
                })
            }
            Self::Length { size, slack } => {
                let wanted = NearSize::new(size, slack)?;
                Box::new(move |e| wanted.fits(e.length()))
            }
            Self::Radius { size, slack } => {
                let wanted = NearSize::new(size, slack)?;
                Box::new(
                    move |e| matches!(e.kind(), EdgeKind::Round { radius, .. } if wanted.fits(radius)),
                )
            }
            Self::Angle { from, to } => {
                let is_range = 0.0 <= from && from <= to && to <= 360.0;
                if !is_range {
                    return Err(BadNumber.into());
                }
                let range = from - EDGE_LEVEL..=to + EDGE_LEVEL;
                Box::new(move |e| range.contains(&e.angle()))
            }
            Self::Convex => Box::new(|e| e.angle() < 180.0 - EDGE_LEVEL),
            Self::Concave => Box::new(|e| e.angle() > 180.0 + EDGE_LEVEL),
            Self::Distance { size, from } => {
                check_size(size)?;
                check_place(from)?;
                Box::new(move |e| (e.distance_to(from) - size).abs() <= PLACE)
            }
            Self::OnPlane(plane) => Box::new(move |e| e.points().iter().all(|&p| is_on(plane, p))),
            Self::Within(a, b) => {
                let room = checked_box(a, b)?;
                Box::new(move |e| e.points().iter().all(|&p| is_in(room, p)))
            }
            Self::Closed => Box::new(Edge::is_closed),
            Self::Beside(ref face) => {
                let test = face.test(t)?;
                Box::new(move |e| faces(e).into_iter().any(&test))
            }
            Self::Between(ref one, ref other) => {
                let (one, other) = (one.test(t)?, other.test(t)?);
                Box::new(move |e| {
                    let [a, b] = faces(e);
                    one(a) && other(b) || one(b) && other(a)
                })
            }
            Self::Among(ref list) => {
                let ids = own_ids(list, |e| t.own_edge(e))?;
                Box::new(move |e| ids.contains(&e.id()))
            }
        })
    }
}

impl fmt::Display for EdgeShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Straight => "straight",
            Self::Round => "round",
            Self::Curved => "curved",
        })
    }
}

/// What it asks for, to go behind "an edge that is"
impl fmt::Display for EdgeRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape(shape) => shape.fmt(f),
            Self::Along { way, degrees } => {
                write!(f, "along {}{}", ShortPlace(way.vector()), UpTo(*degrees))
            }
            Self::Tilted { way, degrees } => {
                write!(
                    f,
                    "at {} degrees to {}",
                    Short(*degrees),
                    ShortPlace(way.vector())
                )
            }
            Self::Length { size, .. } => write!(f, "{} mm long", Short(*size)),
            Self::Radius { size, .. } => write!(f, "round with a radius of {} mm", Short(*size)),
            Self::Angle { from, to } => {
                let (from, to) = (Short(*from), Short(*to));
                write!(f, "at {from} to {to} degrees through the material")
            }
            Self::Convex => f.write_str("convex"),
            Self::Concave => f.write_str("concave"),
            Self::Distance { size, from } => write!(f, "{}", Away(*size, *from)),
            Self::OnPlane(plane) => write!(f, "in {}", InPlane(*plane)),
            Self::Within(a, b) => write!(f, "{}", Inside(*a, *b)),
            Self::Closed => f.write_str("without ends"),
            Self::Beside(face) => write!(f, "beside a face that is ({face})"),
            Self::Between(one, other) => {
                write!(
                    f,
                    "between a face that is ({one}) and one that is ({other})"
                )
            }
            Self::Among(_) => f.write_str("one of the listed edges"),
        }
    }
}

impl Topology<'_> {
    fn ordered_edges(
        &self,
        finder: &EdgeFinder,
        order: FinderOrder,
    ) -> Result<Ordered<&Edge>, InspectError> {
        order.check()?;
        let test = finder.test(self)?;
        let key = |e: &Edge| {
            order.key(&Sizes {
                size: e.length(),
                center: e.center(),
                distance_to: &|p| e.distance_to(p),
            })
        };
        let keyed = fitting(self.edges(), &test).map(|e| (key(e), e));
        Ok(Ordered::new(keyed.collect()))
    }

    /// The edges that fit, as none, one or many
    pub fn find_edges(&self, finder: &EdgeFinder) -> Result<Found<&Edge>, InspectError> {
        let test = finder.test(self)?;
        Ok(fitting(self.edges(), &test).collect())
    }

    /// The only edge that fits. Fails with `NotFound` or `Several`
    pub fn find_edge(&self, finder: &EdgeFinder) -> Result<&Edge, InspectError> {
        self.find_edges(finder)?.one()
    }

    /// The edges that fit, in order. Fails with `NotFound` when there are none
    pub fn sorted_edges(
        &self,
        finder: &EdgeFinder,
        order: FinderOrder,
    ) -> Result<Vec<&Edge>, InspectError> {
        self.ordered_edges(finder, order)?.all()
    }

    /// The first edge in order. Fails with `Several` when two are equally good
    pub fn first_edge(
        &self,
        finder: &EdgeFinder,
        order: FinderOrder,
    ) -> Result<&Edge, InspectError> {
        self.ordered_edges(finder, order)?.first()
    }

    /// Whether an edge fits
    pub fn edge_matches(&self, e: &Edge, finder: &EdgeFinder) -> Result<bool, InspectError> {
        self.own_edge(e)?;
        Ok(finder.test(self)?(e))
    }
}
