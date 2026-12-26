//! The thinnest wall of what prints, for a person who looks at the report

use std::fmt;
use std::sync::LazyLock;
use std::time::Duration;

use feruscad_kernel::{self as kernel, Limit, Span, Taper};
use feruscad_units::Length;

use crate::point::Point3;
use crate::report::Evidence;
use crate::text::{place_text, plain, settled};

/// How long the optional wall summary may spend on one piece before leaving it unknown
pub(crate) const WALL_TIME: Duration = Duration::from_secs(15);

/// What a search through all walls of a piece found
///
/// It comes from the exact search of the kernel, so it is about every place, and not only about
/// those that [`Subject::BodyWidth`](crate::Subject::BodyWidth) looks at. It is no answer with a
/// limit: a thin wall may be what somebody wants
#[derive(Clone, Debug, PartialEq)]
pub enum Walls {
    /// All of them were measured
    Measured(Thinnest),
    /// The search ended before it knew, for this reason. The walls may be of any size
    NotKnown(String),
}

/// The thinnest place of a piece, told apart by whether two faces meet there
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thinnest {
    /// The thinnest wall between faces that do not meet in a sharp edge. None when no two faces lie
    /// across from each other within 30 degrees of parallel, as in a pyramid
    pub wall: Option<Wall>,
    /// A place where two faces meet at less than 30 degrees, as on a wedge. The material runs out to
    /// nothing there, which is no wall that is too thin
    pub sharp_edge: Option<Point3>,
}

/// A wall between two faces
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    /// The way through it, straight from one face to the other
    pub size: Length,
    /// Its middle, on the piece the way it prints, before it moves to its place on a plate
    pub at: Point3,
}

fn middle(span: &Span) -> Point3 {
    ((span.from + span.to) * 0.5).into()
}

impl Walls {
    /// The completed search covers all wall candidates of the modeled solid.
    /// An interrupted search provides no evidence.
    pub const fn evidence(&self) -> Evidence {
        match self {
            Self::Measured(_) => Evidence::Exhaustive,
            Self::NotKnown(_) => Evidence::None,
        }
    }

    /// Looks through all walls under an inner time limit while still honoring any active outer
    /// budget's deadline or stop signal. Inner expiry never trips the outer budget
    pub(crate) fn of_within(lying: &kernel::Solid, time: Duration) -> Result<Self, Limit> {
        if let Err(err) = kernel::check_budget()
            && let kernel::ShapeErrorKind::OverBudget(limit) = err.kind
        {
            return Err(limit);
        }
        let budget = kernel::Budget {
            time: Some(time),
            ..kernel::Budget::default()
        };
        let found = match budget.run(|| lying.thinnest(Taper::STANDARD)) {
            Ok(Ok(found)) => found,
            Ok(Err(limit)) | Err(limit) => return Err(limit),
        };
        Ok(Self::Measured(Thinnest {
            wall: found.wall.map(|span| Wall {
                size: Length::mm(span.size),
                at: middle(&span),
            }),
            sharp_edge: found.edge.map(|span| middle(&span)),
        }))
    }

    pub(crate) fn not_known(limit: Limit) -> Self {
        Self::NotKnown(format!("the search ended before it knew: {limit}"))
    }

    /// Uncached fallback for an outer-budget stop so a transient cancellation never poisons a
    /// piece's cached measurement
    pub(crate) fn from_limit(limit: Limit) -> &'static Self {
        static TIME: LazyLock<Walls> = LazyLock::new(|| Walls::not_known(Limit::Time));
        static TRIANGLES: LazyLock<Walls> = LazyLock::new(|| Walls::not_known(Limit::Triangles));
        static STOPPED: LazyLock<Walls> = LazyLock::new(|| Walls::not_known(Limit::Stopped));
        match limit {
            Limit::Time => &TIME,
            Limit::Triangles => &TRIANGLES,
            Limit::Stopped => &STOPPED,
        }
    }
}

/// As words for a line about the piece
impl fmt::Display for Walls {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Thinnest { wall, sharp_edge } = match self {
            Self::Measured(found) => found,
            Self::NotKnown(why) => return write!(f, "thinnest wall not known, as {why}"),
        };
        match wall {
            Some(Wall { size, at }) => {
                let (size, at) = (plain(settled(size.in_mm())), place_text((*at).into()));
                write!(f, "thinnest wall {size} mm at {at}")?;
            }
            None => f.write_str("no two faces that make a wall")?,
        }
        // an edge has no thickness, and a wall of nothing would read like a hole
        sharp_edge.map_or(Ok(()), |at| {
            write!(f, ", a sharp edge at {}", place_text(at.into()))
        })
    }
}

#[cfg(test)]
mod tests;
