//! Holes, bosses, slots and the like of a solid

use std::fmt;
use std::sync::Arc;

use feruscad_kernel as kernel;
use feruscad_units::{Angle, Length};

use crate::face::Faces;
use crate::place::{Axis, Direction};
use crate::point::Point3;

/// What is at one end of a hole
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum HoleEnd {
    /// The hole opens there, with a sharp or a rounded edge
    Open,
    /// A flat step for the head of a cap screw
    Counterbore { radius: Length, depth: Length },
    /// A cone for a flat head screw, with the radius at its mouth and its full angle
    Countersink { radius: Length, angle: Angle },
    /// A flat floor at a right angle to the hole
    Flat,
    /// The tip that a drill leaves, with its full angle
    Pointed { angle: Angle },
    /// A floor like the inside of a ball
    Ball,
    /// A step or a cone that leads into a narrower hole on the same axis. It is `open` when a drill
    /// could leave through that one
    Narrower { radius: Length, open: bool },
    /// Closed by something else, such as a slope
    Closed,
}

impl From<kernel::HoleEnd> for HoleEnd {
    fn from(e: kernel::HoleEnd) -> Self {
        match e {
            kernel::HoleEnd::Open => Self::Open,
            kernel::HoleEnd::Counterbore { radius, depth } => Self::Counterbore {
                radius: Length::mm(radius),
                depth: Length::mm(depth),
            },
            kernel::HoleEnd::Countersink { radius, degrees } => Self::Countersink {
                radius: Length::mm(radius),
                angle: Angle::degrees(degrees),
            },
            kernel::HoleEnd::Flat => Self::Flat,
            kernel::HoleEnd::Pointed { degrees } => Self::Pointed {
                angle: Angle::degrees(degrees),
            },
            kernel::HoleEnd::Ball => Self::Ball,
            kernel::HoleEnd::Narrower { radius, open } => Self::Narrower {
                radius: Length::mm(radius),
                open,
            },
            kernel::HoleEnd::Closed => Self::Closed,
        }
    }
}

/// The outline of a pocket or a post
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum OutlineShape {
    /// Equal sides at equal angles, with the size from flat to flat. With an odd number of sides,
    /// that is twice the way from the middle to a side
    Regular { sides: usize, across: Length },
    /// The corners may be rounded, and `width` is the shorter side
    Rectangle { width: Length, length: Length },
    /// Anything else with so many flat sides, and the box along its longest side
    Other {
        sides: usize,
        width: Length,
        length: Length,
    },
}

impl From<kernel::OutlineShape> for OutlineShape {
    fn from(s: kernel::OutlineShape) -> Self {
        match s {
            kernel::OutlineShape::Regular { sides, across } => Self::Regular {
                sides,
                across: Length::mm(across),
            },
            kernel::OutlineShape::Rectangle { width, length } => Self::Rectangle {
                width: Length::mm(width),
                length: Length::mm(length),
            },
            kernel::OutlineShape::Other {
                sides,
                width,
                length,
            } => Self::Other {
                sides,
                width: Length::mm(width),
                length: Length::mm(length),
            },
        }
    }
}

/// What a workshop calls a part of the shape, with its sizes. `hollow` means that the material lies
/// around it
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum FeatureKind {
    /// A round hole. `depth` runs from the mouth to the floor without its tip, or to the other side
    Hole {
        radius: Length,
        depth: Length,
        mouth: HoleEnd,
        floor: HoleEnd,
    },
    /// A hole with two half circles as ends. `length` is all of it. An `open` one leaves the part
    /// on one side, and is as long as its shorter wall
    Slot {
        width: Length,
        length: Length,
        depth: Length,
        through: bool,
        open: bool,
    },
    /// Another hole with upright walls
    Pocket {
        shape: OutlineShape,
        depth: Length,
        through: bool,
    },
    /// A round pin, or a part that is round itself, without the rounds and chamfers at its ends
    Boss { radius: Length, height: Length },
    /// Another block with upright walls that stands on a flat face
    Post { shape: OutlineShape, height: Length },
    /// A rounded edge, or a chain of them with one radius. An `inner` one fills a corner between
    /// two walls
    Round {
        radius: Length,
        inner: bool,
        length: Length,
    },
    /// A flat or conical cut along an edge, `width` across. An `inner` one fills a corner
    Chamfer {
        width: Length,
        inner: bool,
        length: Length,
    },
    /// The side of a cone from the radius `from` at its place to the other one, for so much of a
    /// turn `around`
    Cone {
        from: Length,
        to: Length,
        height: Length,
        around: Angle,
        hollow: bool,
    },
    /// A ball or a part of one
    Ball { radius: Length, hollow: bool },
    /// A ring or a bent pipe, with the radius of its middle line and that of the tube
    Ring {
        ring: Length,
        tube: Length,
        hollow: bool,
    },
    /// A part of a cylinder that is neither a hole nor a rounded edge
    Arc {
        radius: Length,
        angle: Angle,
        height: Length,
        hollow: bool,
    },
}

impl From<kernel::FeatureKind> for FeatureKind {
    fn from(k: kernel::FeatureKind) -> Self {
        use kernel::FeatureKind as Kind;
        let mm = Length::mm;
        match k {
            Kind::Hole {
                radius,
                depth,
                mouth,
                floor,
            } => Self::Hole {
                radius: mm(radius),
                depth: mm(depth),
                mouth: mouth.into(),
                floor: floor.into(),
            },
            Kind::Slot {
                width,
                length,
                depth,
                through,
                open,
            } => Self::Slot {
                width: mm(width),
                length: mm(length),
                depth: mm(depth),
                through,
                open,
            },
            Kind::Pocket {
                shape,
                depth,
                through,
            } => Self::Pocket {
                shape: shape.into(),
                depth: mm(depth),
                through,
            },
            Kind::Boss { radius, height } => Self::Boss {
                radius: mm(radius),
                height: mm(height),
            },
            Kind::Post { shape, height } => Self::Post {
                shape: shape.into(),
                height: mm(height),
            },
            Kind::Round {
                radius,
                inner,
                length,
            } => Self::Round {
                radius: mm(radius),
                inner,
                length: mm(length),
            },
            Kind::Chamfer {
                width,
                inner,
                length,
            } => Self::Chamfer {
                width: mm(width),
                inner,
                length: mm(length),
            },
            Kind::Cone {
                from,
                to,
                height,
                around,
                hollow,
            } => Self::Cone {
                from: mm(from),
                to: mm(to),
                height: mm(height),
                around: Angle::degrees(around),
                hollow,
            },
            Kind::Ball { radius, hollow } => Self::Ball {
                radius: mm(radius),
                hollow,
            },
            Kind::Ring {
                ring_radius,
                tube_radius,
                hollow,
            } => Self::Ring {
                ring: mm(ring_radius),
                tube: mm(tube_radius),
                hollow,
            },
            Kind::Arc {
                radius,
                degrees,
                height,
                hollow,
            } => Self::Arc {
                radius: mm(radius),
                angle: Angle::degrees(degrees),
                height: mm(height),
                hollow,
            },
        }
    }
}

/// A piece of a hole or a shaft that has one width, or a cone from one width to another
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoreStep {
    /// The radius where it starts
    pub from: Length,
    /// The radius where it ends, which is the same one except on a cone
    pub to: Length,
    /// How long it is along the axis
    pub length: Length,
}

/// How a hole or a shaft ends
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoreEnd {
    /// At a right angle to the axis
    Level,
    /// On a slope, and it counts up to where the axis meets that
    Sloped,
    /// Somewhere else at each side, as where a hole runs into a round pin. It counts as far as any
    /// side of it goes
    Uneven,
}

/// A whole hole or shaft: all its widths, one behind the other on one axis
///
/// A hole with a counterbore over a narrower one can be two features. This is what they are
/// together
#[derive(Clone, Debug)]
pub struct Bore(kernel::RoundRow);

impl Bore {
    /// Where the axis meets the first end, which is the mouth of a hole or the free end of a shaft,
    /// and the way from there to the other end
    pub fn axis(&self) -> Axis {
        Axis {
            through: self.0.at.into(),
            direction: Direction(self.0.axis),
        }
    }

    /// Whether it is a hole and not a shaft
    pub fn is_hollow(&self) -> bool {
        self.0.hollow
    }

    /// The widths in the order of the way along the axis. At least one
    pub fn steps(&self) -> Vec<BoreStep> {
        let step = |s: &kernel::RoundStep| BoreStep {
            from: Length::mm(s.from),
            to: Length::mm(s.to),
            length: Length::mm(s.length),
        };
        self.0.steps.iter().map(step).collect()
    }

    /// How it ends at the start and at the end
    pub fn ends(&self) -> [BoreEnd; 2] {
        self.0.ends.map(|e| match e {
            kernel::RowEnd::Level => BoreEnd::Level,
            kernel::RowEnd::Sloped => BoreEnd::Sloped,
            kernel::RowEnd::Uneven => BoreEnd::Uneven,
        })
    }

    /// The length of all its steps
    pub fn length(&self) -> Length {
        Length::mm(self.0.length())
    }

    /// How much of the circle has a wall, for the step with the least
    pub fn around(&self) -> Angle {
        Angle::degrees(self.0.around)
    }

    /// The way out of a hole that is open along its whole side, such as half of a screw hole at the
    /// edge of a plate
    pub fn open_toward(&self) -> Option<Direction> {
        self.0.open.map(Direction)
    }

    /// The radius of a round core that stands in a hole from one end to the other. The hole is a
    /// groove around it then
    pub fn core(&self) -> Option<Length> {
        self.0.core.map(Length::mm)
    }

    /// The whole length of a slot and the way along it
    pub fn slot(&self) -> Option<(Length, Direction)> {
        let long = self.0.long?;
        Some((Length::mm(long.length), Direction(long.along)))
    }

    /// The same one told from its other end
    #[must_use]
    pub fn turned(self) -> Self {
        Self(self.0.turned())
    }
}

/// A flat face along a shaft, such as the one on the shaft of a motor, which a hub has to follow
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShaftFlat {
    /// How far it is from the axis
    pub off: Length,
    /// The way that it looks
    pub toward: Direction,
    /// Where it starts and ends along the axis, from the start of the [`Bore`]
    pub along: [Length; 2],
    /// How wide it is across the shaft
    pub width: Length,
    /// Whether it reaches from one round side to the other. Without that it is the bottom of a
    /// groove for a key, or a step
    pub whole: bool,
}

impl From<kernel::ShaftFlat> for ShaftFlat {
    fn from(f: kernel::ShaftFlat) -> Self {
        Self {
            off: Length::mm(f.off),
            toward: Direction(f.toward),
            along: [f.from, f.to].map(Length::mm),
            width: Length::mm(f.width),
            whole: f.whole,
        }
    }
}

/// A hole, boss, slot, pocket, rounded edge or the like of a solid
///
/// It belongs to the solid that it was found on, and every other one refuses it
#[derive(Clone, Debug)]
pub struct Feature(Arc<kernel::Feature>);

impl Feature {
    pub(crate) fn of_kernel(f: &kernel::Feature) -> Self {
        Self(Arc::new(f.clone()))
    }

    pub(crate) fn kernel(&self) -> &kernel::Feature {
        &self.0
    }

    /// What it is, with its sizes
    pub fn kind(&self) -> FeatureKind {
        self.0.kind().into()
    }

    /// The middle of the mouth of a hole or pocket, the middle of the foot of a boss or post, the
    /// center of a ball, or a point on a round or chamfer
    pub fn at(&self) -> Point3 {
        self.0.at().into()
    }

    /// The way that a drill goes into a hole, up a boss, or along a straight round. A ball or a
    /// chain of rounds has none
    pub fn axis(&self) -> Option<Direction> {
        self.0.axis().map(Direction)
    }

    /// The radius of a hole, boss, round, ball or arc, and half the width of a slot. Others have
    /// none
    pub fn radius(&self) -> Option<Length> {
        self.0.kind().radius().map(Length::mm)
    }

    /// Whether a hole, slot or pocket leads through the part. Others have no answer
    pub fn goes_through(&self) -> Option<bool> {
        self.0.kind().goes_through()
    }

    /// Its faces for a step that works on them: the walls with a flat floor or top, but not the
    /// rounds beside them, which are features of their own
    pub fn faces(&self) -> Faces {
        Faces(Arc::new(self.0.faces()))
    }

    /// The whole hole or shaft that it is a step of. Chamfers and posts have none, and rounds and
    /// pockets only when half of a circle is in them
    pub fn bore(&self) -> Option<Bore> {
        self.0.row().cloned().map(Bore)
    }

    /// Whether both are the same feature of equal solids
    pub fn is_same(&self, other: &Self) -> bool {
        self.0.is_same(&other.0)
    }
}

/// The feature in one line, such as `hole, 4.2 mm, through, 12 mm long, at (10, 5, 12) along -z`.
/// The width of a hole is its diameter, as on a drill
impl fmt::Display for Feature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A description of features, as `features().holes().with_radius(mm(2.1))`
///
/// Every call narrows it, so all conditions have to hold. It holds no solid, so a model can use it
/// at every size
#[derive(Clone, Debug, Default)]
pub struct FeatureFinder(pub(crate) kernel::FeatureFinder);

/// All features, to narrow down
pub fn features() -> FeatureFinder {
    FeatureFinder::default()
}

impl FeatureFinder {
    /// Round holes
    #[must_use]
    pub fn holes(self) -> Self {
        Self(self.0.holes())
    }

    /// Slots with round ends
    #[must_use]
    pub fn slots(self) -> Self {
        Self(self.0.slots())
    }

    /// Other holes with upright walls
    #[must_use]
    pub fn pockets(self) -> Self {
        Self(self.0.pockets())
    }

    /// Round pins
    #[must_use]
    pub fn bosses(self) -> Self {
        Self(self.0.bosses())
    }

    /// Other blocks on a flat face
    #[must_use]
    pub fn posts(self) -> Self {
        Self(self.0.posts())
    }

    /// Rounded edges, inner ones too
    #[must_use]
    pub fn rounds(self) -> Self {
        Self(self.0.rounds())
    }

    /// Edges that were cut off, inner ones too
    #[must_use]
    pub fn chamfers(self) -> Self {
        Self(self.0.chamfers())
    }

    /// Balls and parts of them
    #[must_use]
    pub fn balls(self) -> Self {
        Self(self.0.balls())
    }

    /// Holes, bosses, rounds, balls and arcs of this radius, and slots of twice that width, up to
    /// 0.01 mm off
    #[must_use]
    pub fn with_radius(self, radius: Length) -> Self {
        Self(self.0.with_radius(radius.in_mm()))
    }

    /// Those whose axis runs along a direction or against it
    #[must_use]
    pub fn along(self, way: Direction) -> Self {
        self.along_up_to(way, Angle::degrees(0.1))
    }

    /// Those whose axis runs along a direction or against it, up to an angle off
    #[must_use]
    pub fn along_up_to(self, way: Direction, off: Angle) -> Self {
        Self(self.0.along(way.0, off.in_degrees()))
    }

    /// The one at a place, up to 0.01 mm off. See [`Feature::at`] for the place of each kind
    #[must_use]
    pub fn at(self, place: impl Into<Point3>) -> Self {
        Self(self.0.at(place.into().into()))
    }

    /// Those whose place lies in a box between any two opposite corners
    #[must_use]
    pub fn within(self, a: impl Into<Point3>, b: impl Into<Point3>) -> Self {
        Self(self.0.within(a.into().into(), b.into().into()))
    }

    /// Holes, slots and pockets that go through the part
    #[must_use]
    pub fn through(self) -> Self {
        Self(self.0.through())
    }

    /// Holes, slots and pockets with a floor
    #[must_use]
    pub fn blind(self) -> Self {
        Self(self.0.blind())
    }

    /// What fits at least one of the finders too
    #[must_use]
    pub fn any_of(self, others: impl IntoIterator<Item = Self>) -> Self {
        Self(self.0.any_of(others.into_iter().map(|f| f.0).collect()))
    }

    /// What does not fit the other one
    #[must_use]
    pub fn not(self, other: Self) -> Self {
        Self(self.0.not(other.0))
    }

    /// What fits both
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        Self(self.0.and(other.0))
    }

    /// What fits this one or the other one
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        Self(self.0.or(other.0))
    }
}

/// What it asks for, in words
impl fmt::Display for FeatureFinder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
