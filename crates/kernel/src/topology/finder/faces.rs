//! What a finder can ask of a face

use std::fmt;

use super::words::{Away, InPlane, Inside, UpTo};
use super::{
    Finder, FinderOrder, NearSize, Ordered, PLACE, Rule, SIZE_SLACK, Sizes, TILT, Test,
    angle_of_lines, check_place, check_size, checked_angle, checked_box, fitting, in_degrees,
    is_in, is_on, own_ids,
};
use crate::faces::{FaceName, FaceNumber};
use crate::ids::Table;
use crate::inspect_error::{InspectError, InspectErrorKind::BadNumber};
use crate::plane::{Direction, Plane};
use crate::surface::Surface;
use crate::topology::near::{Size, SizeGap};
use crate::topology::short::{Short, ShortPlace};
use crate::topology::{Face, Found, Topology, angle_between};
use crate::vector::V3;

/// A description of faces
///
/// `FaceFinder::new().flat().facing(Direction::Z, 0.0)` describes the flat faces that look straight
/// up
pub type FaceFinder = Finder<FaceRule>;

/// The kinds of face without their sizes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceShape {
    /// In one plane
    Flat,
    /// Every kind but `Flat`
    Round,
    /// Part of a cylinder, such as the wall of a hole
    Cylinder,
    /// Part of a cone
    Cone,
    /// Part of a ball
    Sphere,
    /// Part of a ring with a round tube, such as a rounded rim
    Torus,
}

impl FaceShape {
    fn fits(self, surface: Surface) -> bool {
        let own = match surface {
            Surface::Flat { .. } => return self == Self::Flat,
            Surface::Cylinder { .. } => Self::Cylinder,
            Surface::Cone { .. } => Self::Cone,
            Surface::Sphere { .. } => Self::Sphere,
            Surface::Torus { .. } => Self::Torus,
            Surface::Turned { .. } | Surface::Free | Surface::Unknown { .. } => Self::Round,
        };
        self == own || self == Self::Round
    }
}

/// What a finder asks of a face
#[derive(Clone, Debug)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum FaceRule {
    /// Its kind
    Shape(FaceShape),
    /// A piece of the face with this number
    Numbered(FaceNumber),
    /// A piece of the faces with this name
    Named(FaceName),
    /// It looks along a direction, or `both` along it and against it, up to `degrees` off
    Facing {
        way: Direction,
        degrees: f64,
        both: bool,
    },
    /// Its direction is exactly this far from another one or its opposite
    Tilted { way: Direction, degrees: f64 },
    /// Its area in mm2
    Area { size: f64, slack: f64 },
    /// The radius of its cylinder or ball in mm
    Radius { size: f64, slack: f64 },
    /// Its nearest place is this far from a point
    Distance { size: f64, from: V3 },
    /// It lies in a plane
    OnPlane(Plane),
    /// It lies in a box, given by any two opposite corners
    Within(V3, V3),
    /// It shares an edge with a face that fits
    Beside(FaceFinder),
    /// It is one of these
    Among(Vec<Face>),
}

impl FaceFinder {
    /// Faces in one plane
    #[must_use]
    pub fn flat(self) -> Self {
        self.with(FaceRule::Shape(FaceShape::Flat))
    }

    /// Faces that are not flat
    #[must_use]
    pub fn round(self) -> Self {
        self.with(FaceRule::Shape(FaceShape::Round))
    }

    /// Parts of a cylinder, such as the wall of a hole
    #[must_use]
    pub fn cylinder(self) -> Self {
        self.with(FaceRule::Shape(FaceShape::Cylinder))
    }

    /// Parts of a cone
    #[must_use]
    pub fn cone(self) -> Self {
        self.with(FaceRule::Shape(FaceShape::Cone))
    }

    /// Parts of a ball
    #[must_use]
    pub fn sphere(self) -> Self {
        self.with(FaceRule::Shape(FaceShape::Sphere))
    }

    /// Parts of a ring with a round tube, such as a rounded rim
    #[must_use]
    pub fn torus(self) -> Self {
        self.with(FaceRule::Shape(FaceShape::Torus))
    }

    /// The pieces of the face with this number, as a sweep or a primitive gave it out. A search
    /// fails with `BadNumber` when the solid has no such number
    #[must_use]
    pub fn numbered(self, number: FaceNumber) -> Self {
        self.with(FaceRule::Numbered(number))
    }

    /// The pieces of the faces with this name
    ///
    /// Several names find the faces that have all of them. A search fails with `NoSuchName` when
    /// the solid does not know the name. A face that takes in a flush neighbor counts as well
    #[must_use]
    pub fn named(self, name: FaceName) -> Self {
        self.with(FaceRule::Named(name))
    }

    /// Faces that look along a direction, up to `degrees` off
    ///
    /// A round face counts by its mean direction. One that goes all the way around a line and
    /// leaves it free, such as the shoulder of a bottle or a rounded rim, has none and never fits
    #[must_use]
    pub fn facing(self, way: Direction, degrees: f64) -> Self {
        self.with(FaceRule::Facing {
            way,
            degrees,
            both: false,
        })
    }

    /// Faces that look along a direction or against it, up to `degrees` off
    #[must_use]
    pub fn in_direction(self, way: Direction, degrees: f64) -> Self {
        self.with(FaceRule::Facing {
            way,
            degrees,
            both: true,
        })
    }

    /// Flat faces whose direction is exactly this far from another one or its opposite, in degrees
    ///
    /// [`FaceFinder::in_direction`] also takes every smaller angle
    #[must_use]
    pub fn at_angle(self, way: Direction, degrees: f64) -> Self {
        self.flat().with(FaceRule::Tilted { way, degrees })
    }

    /// Faces of this area in mm2, up to [`SIZE_SLACK`] off
    #[must_use]
    pub fn with_area(self, size: f64) -> Self {
        self.with(FaceRule::Area {
            size,
            slack: SIZE_SLACK,
        })
    }

    /// Parts of a cylinder or ball of this radius in mm, up to [`SIZE_SLACK`] off
    #[must_use]
    pub fn with_radius(self, size: f64) -> Self {
        self.with(FaceRule::Radius {
            size,
            slack: SIZE_SLACK,
        })
    }

    /// Faces whose nearest place is this far from a point. A distance of 0 finds the faces through
    /// it
    #[must_use]
    pub fn at_distance(self, size: f64, from: V3) -> Self {
        self.with(FaceRule::Distance { size, from })
    }

    /// Faces that lie in a plane, whichever way they look
    #[must_use]
    pub fn on_plane(self, plane: Plane) -> Self {
        self.with(FaceRule::OnPlane(plane))
    }

    /// Faces that lie wholly in a box, given by any two opposite corners
    #[must_use]
    pub fn within(self, a: V3, b: V3) -> Self {
        self.with(FaceRule::Within(a, b))
    }

    /// Faces that share an edge with a face that fits the other finder
    #[must_use]
    pub fn beside(self, other: Self) -> Self {
        self.with(FaceRule::Beside(other))
    }

    /// Faces of this list
    #[must_use]
    pub fn among<'a>(self, list: impl IntoIterator<Item = &'a Face>) -> Self {
        self.with(FaceRule::Among(list.into_iter().cloned().collect()))
    }
}

impl Rule for FaceRule {
    type Part = Face;

    fn sizes(&self, t: &Topology<'_>, f: &Face) -> Option<SizeGap> {
        let turn = |way: Direction, both: bool| {
            let angle = if both { angle_of_lines } else { angle_between };
            f.outward()
                .map(|out| in_degrees(angle(out.vector(), way.vector())))
        };
        let (found, wanted) = match *self {
            Self::Facing { way, degrees, both } => {
                (Size::Angle(turn(way, both)?), Size::Angle(degrees))
            }
            Self::Tilted { way, degrees } => (Size::Angle(turn(way, true)?), Size::Angle(degrees)),
            Self::Area { size, .. } => (Size::Area(f.area()), Size::Area(size)),
            Self::Radius { size, .. } => match f.surface() {
                Surface::Cylinder { radius, .. } | Surface::Sphere { radius, .. } => {
                    (Size::Length(radius), Size::Length(size))
                }
                _ => return None,
            },
            Self::Distance { size, from } => {
                (Size::Length(t.face_distance(f, from)), Size::Length(size))
            }
            _ => return None,
        };
        Some(SizeGap { found, wanted })
    }

    fn test<'a>(&'a self, t: &'a Topology<'_>) -> Result<Test<'a, Face>, InspectError> {
        let number_of = &t.solid().faces().of;
        Ok(match *self {
            Self::Shape(shape) => Box::new(move |f| shape.fits(f.surface())),
            Self::Numbered(n) => {
                if n.index() >= t.solid().face_count() {
                    return Err(BadNumber.into());
                }
                Box::new(move |f| f.triangles().iter().any(|&k| number_of[k] == n))
            }
            Self::Named(ref name) => {
                let wanted: Table<FaceNumber, bool> = t.numbers_under(name)?;
                Box::new(move |f| f.triangles().iter().any(|&k| wanted[number_of[k]]))
            }
            Self::Facing { way, degrees, both } => {
                let most = checked_angle(degrees)? + TILT;
                let angle = if both { angle_of_lines } else { angle_between };
                Box::new(move |f| {
                    f.outward()
                        .is_some_and(|out| angle(out.vector(), way.vector()) <= most)
                })
            }
            Self::Tilted { way, degrees } => {
                let wanted = checked_angle(degrees)?;
                Box::new(move |f| {
                    f.outward().is_some_and(|out| {
                        (angle_of_lines(out.vector(), way.vector()) - wanted).abs() <= TILT
                    })
                })
            }
            Self::Area { size, slack } => {
                let wanted = NearSize::new(size, slack)?;
                Box::new(move |f| wanted.fits(f.area()))
            }
            Self::Radius { size, slack } => {
                let wanted = NearSize::new(size, slack)?;
                Box::new(move |f| match f.surface() {
                    Surface::Cylinder { radius, .. } | Surface::Sphere { radius, .. } => {
                        wanted.fits(radius)
                    }
                    _ => false,
                })
            }
            Self::Distance { size, from } => {
                check_size(size)?;
                check_place(from)?;
                Box::new(move |f| (t.face_distance(f, from) - size).abs() <= PLACE)
            }
            Self::OnPlane(plane) => Box::new(move |f| t.corners_of(f).all(|p| is_on(plane, p))),
            Self::Within(a, b) => {
                let room = checked_box(a, b)?;
                Box::new(move |f| t.corners_of(f).all(|p| is_in(room, p)))
            }
            Self::Beside(ref other) => {
                let test = other.test(t)?;
                Box::new(move |f| {
                    let mut rim = t.rims()[f.id()]
                        .iter()
                        .map(|&e| t.edges()[e].beyond(f.id()));
                    rim.any(|g| test(&t.faces()[g]))
                })
            }
            Self::Among(ref list) => {
                let ids = own_ids(list, |f| t.own_face(f))?;
                Box::new(move |f| ids.contains(&f.id()))
            }
        })
    }
}

impl fmt::Display for FaceShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Flat => "flat",
            Self::Round => "round",
            Self::Cylinder => "part of a cylinder",
            Self::Cone => "part of a cone",
            Self::Sphere => "part of a ball",
            Self::Torus => "part of a ring",
        })
    }
}

/// What it asks for, to go behind "a face that is"
impl fmt::Display for FaceRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape(shape) => shape.fmt(f),
            Self::Numbered(n) => write!(f, "number {}", n.index()),
            Self::Named(name) => write!(f, "named {name}"),
            Self::Facing { way, degrees, both } => {
                let or = if *both { " or away from it" } else { "" };
                write!(
                    f,
                    "facing {}{or}{}",
                    ShortPlace(way.vector()),
                    UpTo(*degrees)
                )
            }
            Self::Tilted { way, degrees } => {
                write!(
                    f,
                    "at {} degrees to {}",
                    Short(*degrees),
                    ShortPlace(way.vector())
                )
            }
            Self::Area { size, .. } => write!(f, "{} mm2 large", Short(*size)),
            Self::Radius { size, .. } => write!(f, "round with a radius of {} mm", Short(*size)),
            Self::Distance { size, from } => write!(f, "{}", Away(*size, *from)),
            Self::OnPlane(plane) => write!(f, "in {}", InPlane(*plane)),
            Self::Within(a, b) => write!(f, "{}", Inside(*a, *b)),
            Self::Beside(other) => write!(f, "beside a face that is ({other})"),
            Self::Among(_) => f.write_str("one of the listed faces"),
        }
    }
}

impl Topology<'_> {
    fn ordered_faces(
        &self,
        finder: &FaceFinder,
        order: FinderOrder,
    ) -> Result<Ordered<&Face>, InspectError> {
        order.check()?;
        let test = finder.test(self)?;
        let key = |f: &Face| {
            order.key(&Sizes {
                size: f.area(),
                center: f.center(),
                distance_to: &|p| self.face_distance(f, p),
            })
        };
        let keyed = fitting(self.faces(), &test).map(|f| (key(f), f));
        Ok(Ordered::new(keyed.collect()))
    }

    /// The faces that fit, as none, one or many
    pub fn find_faces(&self, finder: &FaceFinder) -> Result<Found<&Face>, InspectError> {
        let test = finder.test(self)?;
        Ok(fitting(self.faces(), &test).collect())
    }

    /// The only face that fits. Fails with `NotFound` or `Several`
    pub fn find_face(&self, finder: &FaceFinder) -> Result<&Face, InspectError> {
        self.find_faces(finder)?.one()
    }

    /// The faces that fit, in order. Fails with `NotFound` when there are none
    pub fn sorted_faces(
        &self,
        finder: &FaceFinder,
        order: FinderOrder,
    ) -> Result<Vec<&Face>, InspectError> {
        self.ordered_faces(finder, order)?.all()
    }

    /// The first face in order. Fails with `Several` when two are equally good
    pub fn first_face(
        &self,
        finder: &FaceFinder,
        order: FinderOrder,
    ) -> Result<&Face, InspectError> {
        self.ordered_faces(finder, order)?.first()
    }

    /// Whether a face fits
    pub fn face_matches(&self, f: &Face, finder: &FaceFinder) -> Result<bool, InspectError> {
        self.own_face(f)?;
        Ok(finder.test(self)?(f))
    }
}
