//! What a workshop calls the parts of a shape, with their sizes, and how to say them in a line

use std::cmp::Ordering;
use std::f64::consts::PI;
use std::fmt;

use crate::plane::Direction;
use crate::trig::cos;
use crate::vector::V3;

/// What is at one end of a hole
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HoleEnd {
    /// The hole opens there, with a sharp or a rounded edge
    Open,
    /// A flat step for the head of a cap screw
    Counterbore {
        /// The radius of the wide part
        radius: f64,
        /// How deep it goes
        depth: f64,
    },
    /// A cone for a flat head screw
    Countersink {
        /// The radius at the mouth
        radius: f64,
        /// The full angle of the cone
        degrees: f64,
    },
    /// A flat floor at a right angle to the hole
    Flat,
    /// The tip that a drill leaves
    Pointed {
        /// The full angle of the tip
        degrees: f64,
    },
    /// A floor like the inside of a ball
    Ball,
    /// A step or a cone that leads into a narrower hole on the same axis
    Narrower {
        /// The radius where the narrower one begins
        radius: f64,
        /// Whether a drill could leave through that one
        open: bool,
    },
    /// Closed by something else, such as a slope
    Closed,
}

/// The outline of a pocket or a post
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OutlineShape {
    /// Equal sides at equal angles. A round hole of few facets looks the same
    Regular {
        /// How many sides it has
        sides: usize,
        /// From flat to flat. With an odd number of sides, twice the way from the middle to a side
        across: f64,
    },
    /// Its corners may be rounded
    Rectangle {
        /// The shorter side
        width: f64,
        /// The longer side
        length: f64,
    },
    /// Anything else, with the sizes of the box along its longest side
    Other {
        /// How many flat sides it has
        sides: usize,
        /// The shorter side of the box
        width: f64,
        /// The longer side of the box
        length: f64,
    },
}

/// A part of the shape that has a name in a workshop. Lengths are in mm
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum FeatureKind {
    /// `depth` runs from the edge at the mouth to the floor without the tip, or to the other side
    Hole {
        radius: f64,
        depth: f64,
        mouth: HoleEnd,
        floor: HoleEnd,
    },
    /// A round pin, or a part that is round itself. The rounds and chamfers at its ends do not
    /// count into its height
    Boss { radius: f64, height: f64 },
    /// A hole with two half circles as ends. `length` is all of it. An `open` one leaves the part
    /// on one side, and is as long as its shorter wall
    Slot {
        width: f64,
        length: f64,
        depth: f64,
        through: bool,
        open: bool,
    },
    /// A hole with upright walls
    Pocket {
        shape: OutlineShape,
        depth: f64,
        through: bool,
    },
    /// A block with upright walls that stands on a flat face
    Post { shape: OutlineShape, height: f64 },
    /// A rounded edge, or a chain of them with one radius. An `inner` one fills a corner between
    /// two walls
    Round {
        radius: f64,
        inner: bool,
        length: f64,
    },
    /// A flat or conical cut along an edge, `width` across. An `inner` one fills a corner
    Chamfer {
        width: f64,
        inner: bool,
        length: f64,
    },
    /// The side of a cone from the radius `from` at its place to the other one. `around` is 360 for
    /// a whole one, and less for a part of it, such as the rounded corner between two leaning walls
    Cone {
        from: f64,
        to: f64,
        height: f64,
        around: f64,
        hollow: bool,
    },
    /// A ball or a part of one
    Ball { radius: f64, hollow: bool },
    /// A ring or a bent pipe
    Ring {
        ring_radius: f64,
        tube_radius: f64,
        hollow: bool,
    },
    /// A part of a cylinder that is neither a hole nor a rounded edge
    Arc {
        radius: f64,
        degrees: f64,
        height: f64,
        hollow: bool,
    },
}

impl HoleEnd {
    /// Whether a drill could leave there
    pub fn is_open(self) -> bool {
        match self {
            Self::Open | Self::Counterbore { .. } | Self::Countersink { .. } => true,
            Self::Narrower { open, .. } => open,
            Self::Flat | Self::Pointed { .. } | Self::Ball | Self::Closed => false,
        }
    }

    /// Whether it is the seat of the head of a screw
    pub(super) fn is_head(self) -> bool {
        matches!(self, Self::Counterbore { .. } | Self::Countersink { .. })
    }
}

impl OutlineShape {
    pub(super) fn size(self) -> f64 {
        match self {
            Self::Regular { across, .. } => across,
            Self::Rectangle { width, .. } | Self::Other { width, .. } => width,
        }
    }
}

impl FeatureKind {
    /// Whether material is missing there, so that the part gets more without the feature
    pub fn is_hollow(self) -> bool {
        match self {
            Self::Hole { .. } | Self::Slot { .. } | Self::Pocket { .. } => true,
            Self::Boss { .. } | Self::Post { .. } => false,
            Self::Round { inner, .. } | Self::Chamfer { inner, .. } => !inner,
            Self::Cone { hollow, .. }
            | Self::Ball { hollow, .. }
            | Self::Ring { hollow, .. }
            | Self::Arc { hollow, .. } => hollow,
        }
    }

    /// Whether a hole, slot or pocket leads through the part. `None` for anything else
    pub fn goes_through(self) -> Option<bool> {
        match self {
            Self::Hole { mouth, floor, .. } => Some(mouth.is_open() && floor.is_open()),
            Self::Slot { through, .. } | Self::Pocket { through, .. } => Some(through),
            _ => None,
        }
    }

    /// Whether it is a wall of an opening or of something that stands on the part
    pub(super) fn is_opening(self) -> bool {
        matches!(
            self,
            Self::Hole { .. }
                | Self::Slot { .. }
                | Self::Boss { .. }
                | Self::Pocket { .. }
                | Self::Post { .. }
        )
    }

    /// The place of a kind in the list, and its main size
    fn rank(self) -> (u8, f64) {
        match self {
            Self::Hole { radius, .. } => (0, radius),
            Self::Slot { width, .. } => (1, width),
            Self::Pocket { shape, .. } => (2, shape.size()),
            Self::Boss { radius, .. } => (3, radius),
            Self::Post { shape, .. } => (4, shape.size()),
            Self::Round { radius, .. } => (5, radius),
            Self::Chamfer { width, .. } => (6, width),
            Self::Cone { from, .. } => (7, from),
            Self::Ball { radius, .. } => (8, radius),
            Self::Ring { ring_radius, .. } => (9, ring_radius),
            Self::Arc { radius, .. } => (10, radius),
        }
    }

    /// The order in the list of a part: by kind, then by size, then by place
    ///
    /// A file and the part itself differ in the last digits, which must not change the order
    pub(super) fn order(a: (Self, V3), b: (Self, V3)) -> Ordering {
        let key = |(kind, at): (Self, V3)| {
            let (rank, size) = kind.rank();
            let place = |x: f64| (x * 1e2).round();
            let rank = f64::from(rank);
            let size = (size * 1e3).round();
            [rank, size, place(at.x), place(at.y), place(at.z)]
        };
        key(a).partial_cmp(&key(b)).unwrap_or(Ordering::Equal)
    }
}

/// A length or an angle without the digits that mean nothing: three decimals
pub(super) struct Mm(pub(super) f64);

/// The same with one decimal, for what follows from the facets
struct About(f64);

fn rounded(f: &mut fmt::Formatter<'_>, x: f64, steps: f64) -> fmt::Result {
    // a rounded zero can have a sign, which would only confuse
    write!(f, "{}", (x * steps).round() / steps + 0.0)
}

impl fmt::Display for Mm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        rounded(f, self.0, 1e3)
    }
}

impl fmt::Display for About {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        rounded(f, self.0, 10.0)
    }
}

pub(super) struct Spot(pub(super) V3);

impl fmt::Display for Spot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let V3 { x, y, z } = self.0;
        write!(f, "({}, {}, {})", Mm(x), Mm(y), Mm(z))
    }
}

/// A direction by the name of its axis, where it has one
pub(super) struct Way(pub(super) Direction);

impl fmt::Display for Way {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = self.0.vector();
        for (part, name) in [(v.x, "x"), (v.y, "y"), (v.z, "z")] {
            if part.abs() > 1.0 - 1e-6 {
                return write!(f, "{}{name}", if part < 0.0 { "-" } else { "" });
            }
        }
        Spot(v).fmt(f)
    }
}

/// What a hole has at one end, to go on in a line about it. Nothing for an open one
impl fmt::Display for HoleEnd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Open => Ok(()),
            Self::Counterbore { radius, depth } => {
                let wide = Mm(2.0 * radius);
                write!(f, ", counterbore {wide} mm wide and {} mm deep", Mm(depth))
            }
            Self::Countersink { radius, degrees } => {
                let wide = Mm(2.0 * radius);
                write!(f, ", countersink {wide} mm wide at {} degrees", Mm(degrees))
            }
            Self::Flat => f.write_str(", flat floor"),
            Self::Pointed { degrees } => write!(f, ", pointed floor of {} degrees", Mm(degrees)),
            Self::Ball => f.write_str(", round floor"),
            Self::Narrower { radius, .. } => write!(f, ", narrows to {} mm", Mm(2.0 * radius)),
            Self::Closed => f.write_str(", closed"),
        }
    }
}

impl fmt::Display for OutlineShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Regular { sides, across } => {
                write!(f, "{sides} equal sides, {} mm across", Mm(across))?;
                if sides >= 8 {
                    let around = Mm(across / cos(PI / sides as f64));
                    write!(f, ", maybe a coarse circle of {around} mm")?;
                }
                Ok(())
            }
            Self::Rectangle { width, length } => write!(f, "{} x {} mm", Mm(width), Mm(length)),
            Self::Other {
                sides,
                width,
                length,
            } => write!(f, "{sides} flat sides, {} x {} mm", Mm(width), Mm(length)),
        }
    }
}

/// The feature with its sizes, such as `hole, 4.2 mm, through, 12 mm long`
///
/// Holes and bosses are given by their diameter, rounds by their radius
impl fmt::Display for FeatureKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let through = |yes: bool| if yes { "through, " } else { "" };
        match *self {
            Self::Hole {
                radius,
                depth,
                mouth,
                floor,
            } => {
                let (wide, deep) = (Mm(2.0 * radius), Mm(depth));
                write!(f, "hole, {wide} mm, ")?;
                if mouth.is_open() && floor.is_open() {
                    write!(f, "through, {deep} mm long")?;
                } else {
                    write!(f, "blind, {deep} mm deep")?;
                }
                match (mouth, floor) {
                    (HoleEnd::Closed, HoleEnd::Closed) => f.write_str(", closed at both ends"),
                    _ => write!(f, "{mouth}{floor}"),
                }
            }
            Self::Boss { radius, height } => {
                write!(f, "boss, {} mm, {} mm high", Mm(2.0 * radius), Mm(height))
            }
            Self::Slot {
                width,
                length,
                depth,
                through: out,
                open,
            } => {
                let name = if open { "open slot" } else { "slot" };
                let (out, deep) = (through(out), Mm(depth));
                write!(
                    f,
                    "{name}, {} x {} mm, {out}{deep} mm deep",
                    Mm(width),
                    Mm(length)
                )
            }
            Self::Pocket {
                shape,
                depth,
                through: out,
            } => write!(f, "pocket, {shape}, {}{} mm deep", through(out), Mm(depth)),
            Self::Post { shape, height } => write!(f, "post, {shape}, {} mm high", Mm(height)),
            Self::Round {
                radius,
                inner,
                length,
            } => {
                let name = if inner { "inner round" } else { "round" };
                let (radius, length) = (Mm(radius), About(length));
                write!(f, "{name}, radius {radius} mm, {length} mm long")
            }
            Self::Chamfer {
                width,
                inner,
                length,
            } => {
                let name = if inner { "inner chamfer" } else { "chamfer" };
                let (width, length) = (Mm(width), About(length));
                write!(f, "{name}, {width} mm wide, {length} mm long")
            }
            Self::Cone {
                from,
                to,
                height,
                around,
                hollow,
            } => {
                let is_part = around < 359.5;
                f.write_str(if is_part { "part of a " } else { "" })?;
                let name = if hollow { "hollow cone" } else { "cone" };
                write!(f, "{name}, {} to {} mm", Mm(2.0 * from), Mm(2.0 * to))?;
                if is_part {
                    write!(f, ", {} degrees", About(around))?;
                }
                write!(f, ", {} mm high", Mm(height))
            }
            Self::Ball { radius, hollow } => {
                let name = if hollow { "hollow ball" } else { "ball" };
                write!(f, "{name}, {} mm", Mm(2.0 * radius))
            }
            Self::Ring {
                ring_radius,
                tube_radius,
                hollow,
            } => {
                let name = if hollow { "hollow ring" } else { "ring" };
                let (ring, tube) = (Mm(2.0 * ring_radius), Mm(2.0 * tube_radius));
                write!(f, "{name}, {ring} mm, tube {tube} mm")
            }
            Self::Arc {
                radius,
                degrees,
                height,
                hollow,
            } => {
                let name = if hollow { "hollow arc" } else { "arc" };
                let (radius, degrees) = (Mm(radius), About(degrees));
                let height = Mm(height);
                write!(
                    f,
                    "{name}, radius {radius} mm, {degrees} degrees, {height} mm high"
                )
            }
        }
    }
}
