//! Why a detail cannot go on a surface

use std::fmt;

use crate::budget::Limit;
use crate::error::{Place, ShapeError, ShapeErrorKind};
use crate::skin::{SkinError, SkinErrorKind};
use crate::vector::V3;

/// Why a detail cannot go on a surface, and where, if that is known
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetailError {
    /// What is wrong
    pub kind: DetailErrorKind,
    /// The place that shows it
    pub place: Option<Place>,
    /// What would fit, where a size is what is wrong
    pub room: Option<Room>,
}

/// A size that does not fit, and the size where that begins
///
/// A little below `most` it fits, or a little above `least`
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    /// From end to end along the surface, around the part or along a curve that closes, or from one
    /// groove to the next, in mm
    Length {
        /// What the detail takes
        found: f64,
        /// Where it meets itself, or leaves too few grooves
        most: f64,
    },
    /// From the place on a ball to the farthest point of the drawing, in mm
    Reach {
        /// What the drawing takes
        found: f64,
        /// Where it stretches too much
        most: f64,
    },
    /// A height or a depth, in mm. It has to be larger than `least`, or facets hide it
    Depth {
        /// What the caller asks for
        found: f64,
        /// Where the detail begins to show
        least: f64,
    },
    /// Triangles of a texture
    Triangles {
        /// What it needs
        found: usize,
        /// What the caller allows
        most: usize,
    },
    /// How many times as long a line gets, or as short
    Stretch {
        /// What the surface does to the drawing
        found: f64,
        /// What the caller allows
        most: f64,
    },
}

/// What is wrong with a detail
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailErrorKind {
    /// No drawing can be laid at the place
    Skin(SkinErrorKind),
    /// The drawing or a solid made of it is refused
    Shape(ShapeErrorKind),
    /// A height or depth of 0.00002 mm or less, or one that is not a number
    BadDepth,
    /// The drawing goes all the way around the part, or around the tip of a cone
    OverlapsItself,
    /// The detail reaches the axis or the center of the part, where all lines meet, or folds into
    /// itself over a sharp bend. Or a free face ends too early for a floor of even depth
    TooDeep,
    /// Part of the drawing lies beyond the edge of the part, over a hole or under a step, or the cut
    /// comes out on the other side. In a coarse hole, also a height that stays below the facets
    OffFace,
    /// The part has more material over the place, which the cut would hit
    Blocked,
    /// The plane that a drawing falls from lies inside of the part, so it meets no surface on its way
    StartsInside,
    /// A piece of the part would fall off, as the lip of an inlay closes a hole around it
    Loose,
    /// The surface leans so much that the drawing would stretch more than allowed
    TooSteep,
    /// A texture that reaches over a sharp edge of a free surface
    Creased,
    /// Two areas of the drawing that overlap, or come so close to each other that they meet when
    /// they bend
    AreasMeet,
    /// A flat or a free face, which nothing can go around, or a free surface whose rows do not close
    CannotClose,
    /// A pitch that is zero, not a number, or leaves fewer than 6 grooves around the part
    BadPitch,
    /// A band that is zero, not a number, longer than once around a ring, or shorter than its ends
    /// need to run out. Or a diamond pattern on it that nowhere reaches its depth
    BadBand,
    /// Grooves that lean less than 5 or more than 85 degrees
    BadLean,
    /// A texture whose size, cell or fade is zero, not a number or does not fit the others, or that
    /// has no copies of its map
    BadTexture,
    /// A line that is not from 0.05 to 5 mm wide, or layers below 0.01 mm or higher than the line is
    /// wide
    BadNozzle,
    /// More triangles than the caller allows, curves that need too many facets, or points too close
    /// to each other to cut between them
    TooFine,
}

impl DetailErrorKind {
    /// The error at a point in space
    pub(crate) fn at(self, place: V3) -> DetailError {
        DetailError {
            kind: self,
            place: Some(Place::Space(place)),
            room: None,
        }
    }
}

impl DetailError {
    /// The same with what would fit
    pub(crate) fn with_room(mut self, room: Room) -> Self {
        self.room = Some(room);
        self
    }

    /// The place on the part, where one is known
    pub fn spot(&self) -> Option<V3> {
        match self.place {
            Some(Place::Space(p)) => Some(p),
            Some(Place::Sketch(_)) | None => None,
        }
    }
}

impl From<DetailErrorKind> for DetailError {
    fn from(kind: DetailErrorKind) -> Self {
        Self {
            kind,
            place: None,
            room: None,
        }
    }
}

impl From<ShapeError> for DetailError {
    fn from(e: ShapeError) -> Self {
        Self {
            kind: DetailErrorKind::Shape(e.kind),
            place: e.place,
            room: None,
        }
    }
}

impl From<Limit> for DetailError {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<SkinError> for DetailError {
    fn from(e: SkinError) -> Self {
        DetailErrorKind::Skin(e.kind).at(e.place)
    }
}

impl fmt::Display for DetailErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Skin(kind) => return kind.fmt(f),
            Self::Shape(kind) => return kind.fmt(f),
            Self::BadDepth => "the height or depth is too small to make, or not a number",
            Self::OverlapsItself => "the drawing goes all the way around and meets itself",
            Self::TooDeep => "the detail meets itself, as the surface bends too tightly for it",
            Self::OffFace => "part of the drawing has no surface, or nothing behind it",
            Self::Blocked => "the part has more material over the drawing",
            Self::StartsInside => "the plane that the drawing falls from lies inside of the part",
            Self::Loose => "the lip cuts a piece of the part loose",
            Self::TooSteep => "the surface leans too much for the drawing",
            Self::Creased => "the texture reaches over a sharp edge of the surface",
            Self::AreasMeet => "two areas of the drawing meet on the surface",
            Self::CannotClose => "nothing can go around the face",
            Self::BadPitch => "the pitch leaves fewer than 6 grooves around the part",
            Self::BadBand => "the band is too short for its ends, or longer than the face",
            Self::BadLean => "grooves can lean from 5 to 85 degrees",
            Self::BadTexture => "the sizes of the texture do not fit each other",
            Self::BadNozzle => {
                "a line is 0.05 to 5 mm wide, with layers from 0.01 mm up to its width"
            }
            Self::TooFine => "the detail needs too many facets",
        })
    }
}

impl fmt::Display for DetailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.kind.fmt(f)?;
        match self.place {
            Some(Place::Space(p)) => write!(f, ", near ({}, {}, {})", p.x, p.y, p.z),
            Some(Place::Sketch(p)) => write!(f, ", near ({}, {}) in the sketch", p.x, p.y),
            None => Ok(()),
        }
    }
}

impl std::error::Error for DetailError {}
