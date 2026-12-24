//! Walls that are cut in two, with a tongue on one piece that lies under or over the other one

mod cover;
mod layer;
#[cfg(test)]
mod tests;

use std::fmt;

use crate::budget::Limit;
use crate::chosen::ChosenFaces;
use crate::error::{ShapeError, ShapeErrorKind};
use crate::gap::Meeting;
use crate::ids::Triangle;
use crate::joint::{JOINT_GAP, JOINT_WALL, JointError, size_from};
use crate::order::by_size;
use crate::plane::Plane;
use crate::section::Halves;
use crate::solid::Solid;
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::V3;
use crate::walls::Taper;

/// The gaps between two pieces of a wall, in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LapGaps {
    /// Between the tongue and the wall over it, for glue
    pub clearance: f64,
    /// At the cut
    pub cut: f64,
    /// At the end of the tongue
    pub tip: f64,
}

impl LapGaps {
    /// 0.2 mm over the tongue, and 0.3 mm at the cut and at the end of the tongue
    pub const STANDARD: Self = Self {
        clearance: 0.2,
        cut: 0.3,
        tip: 0.3,
    };

    fn least(self) -> f64 {
        self.clearance.min(self.cut).min(self.tip)
    }
}

impl Default for LapGaps {
    fn default() -> Self {
        Self::STANDARD
    }
}

/// Where a wall is cut in two, and the tongue that joins both pieces
#[derive(Clone, Copy, Debug)]
pub struct LapSpec<'a> {
    /// The cut. The piece behind it keeps the tongue, and the normal points to the other piece
    pub at: Plane,
    /// Where the tongue stops. On a bent wall, both planes go through its axis
    pub end: Plane,
    /// The side of the wall on which the tongue lies
    pub faces: &'a ChosenFaces,
    /// How much of the wall the tongue has, from that side, in mm
    pub thickness: f64,
    /// The room around the tongue
    pub gaps: LapGaps,
    /// How exactly the tongue follows a round wall
    pub tolerance: Tolerance,
}

/// Both pieces of a wall, in place
///
/// They have no direction to print in, since only you know that
#[derive(Clone, Debug)]
pub struct LapPieces {
    /// Behind the cut, with the tongue
    pub back: Solid,
    /// In front of the cut, with the room for the tongue
    pub front: Solid,
}

/// Why a wall cannot be joined with a tongue there. Sizes are in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LapError {
    /// The engine refused a shape on the way
    Shape(ShapeError),
    /// A thickness, gap or length that does not work
    Size(JointError),
    /// None of the chosen faces is near the tongue
    FacesMissed,
    /// The plane of the cut has nothing of the wall on one side
    CutMissed,
    /// Nothing of the wall is left in front of the tongue and the gap at its end, or the chosen
    /// faces end before that
    EndMissed,
    /// Both planes meet in the wall, or the plane of the end lies behind the cut there
    PlanesMeet {
        /// A place between them
        at: V3,
    },
    /// The tongue cannot follow the wall at this place, because it bends too tightly
    CannotFollow {
        /// The place
        at: V3,
    },
    /// The tongue or the wall over it is thinner than a nozzle can print, or nothing is left there
    Thin {
        /// The thinnest place
        at: V3,
        /// How thick it is
        size: f64,
        /// What works
        least: f64,
    },
    /// The pieces come closer than they should. No wall should do this, and it is measured to be
    /// sure
    Tight {
        /// The nearest place
        at: V3,
        /// How far apart they are
        gap: f64,
        /// How far apart they should be
        least: f64,
    },
    /// A hole or an edge cuts something off, so that it hangs on neither piece
    Loose {
        /// The middle of the smallest body
        at: V3,
    },
}

impl From<Limit> for LapError {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<ShapeError> for LapError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<ShapeErrorKind> for LapError {
    fn from(e: ShapeErrorKind) -> Self {
        Self::Shape(e.into())
    }
}

impl From<JointError> for LapError {
    fn from(e: JointError) -> Self {
        Self::Size(e)
    }
}

impl fmt::Display for LapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape(e) => e.fmt(f),
            Self::Size(e) => e.fmt(f),
            Self::FacesMissed => f.write_str("none of the chosen faces is near the tongue"),
            Self::CutMissed => f.write_str("the cut has nothing of the wall on one side"),
            Self::EndMissed => {
                f.write_str("nothing of the wall is left in front of the tongue and its gap")
            }
            Self::PlanesMeet { at: V3 { x, y, z } } => write!(
                f,
                "the end of the tongue lies behind the cut at ({x}, {y}, {z})"
            ),
            Self::CannotFollow { at: V3 { x, y, z } } => write!(
                f,
                "the wall bends too tightly for the tongue at ({x}, {y}, {z})"
            ),
            Self::Thin {
                at: V3 { x, y, z },
                size,
                least,
            } => write!(
                f,
                "only {size:.3} mm are left at ({x}, {y}, {z}), and {least} mm are needed"
            ),
            Self::Tight {
                at: V3 { x, y, z },
                gap,
                least,
            } => write!(
                f,
                "the pieces are {gap:.3} mm apart at ({x}, {y}, {z}) and need {least} mm"
            ),
            Self::Loose { at: V3 { x, y, z } } => {
                write!(f, "a piece is cut off at ({x}, {y}, {z})")
            }
        }
    }
}

impl std::error::Error for LapError {}

impl Solid {
    /// Cuts a flat or bent wall in two, with a tongue on one piece that lies under or over the
    /// other one
    ///
    /// The tongue follows the faces that you choose, so it bends as the wall does. The gap to the
    /// wall over it is measured on the result, and so is the thickness of both. Glue holds the
    /// pieces together, as nothing else does
    pub fn split_lap(&self, spec: &LapSpec<'_>) -> Result<LapPieces, LapError> {
        spec.check_sizes()?;
        let lap = Lap::new(self, spec)?;
        let pieces = lap.cut_out()?;
        lap.check(&pieces)?;
        Ok(pieces)
    }
}

impl LapSpec<'_> {
    fn check_sizes(&self) -> Result<(), JointError> {
        size_from("clearance", self.gaps.clearance, JOINT_GAP)?;
        size_from("end gap", self.gaps.cut, JOINT_GAP)?;
        size_from("tip gap", self.gaps.tip, JOINT_GAP)?;
        size_from("thickness", self.thickness, JOINT_WALL)
    }

    /// From the chosen faces to the wall over the tongue
    fn room(&self) -> f64 {
        self.thickness + self.gaps.clearance
    }

    /// What a measured size may be off. A coarse tolerance must not hide a gap or a wall that is
    /// missing
    fn slack(&self) -> f64 {
        (2.0 * self.tolerance.chord)
            .min(self.gaps.clearance / 4.0)
            .min(JOINT_GAP)
            + 1e-3
    }
}

/// A wall and a tongue whose planes both cut it
struct Lap<'a> {
    wall: &'a Solid,
    spec: &'a LapSpec<'a>,
    /// The chosen triangles near the tongue and its room, at least one
    faces: Vec<Triangle>,
    /// How many shells the wall has behind the cut
    shells_behind: usize,
    /// Where the front piece starts
    start: Plane,
    /// The end of the room for the tongue
    stop: Plane,
}

impl<'a> Lap<'a> {
    fn new(wall: &'a Solid, spec: &'a LapSpec<'a>) -> Result<Self, LapError> {
        let Halves {
            front: Some(_),
            back: Some(behind),
        } = wall.halved(spec.at)?
        else {
            return Err(LapError::CutMissed);
        };
        let past = wall.halved(spec.end)?.front.ok_or(LapError::EndMissed)?;
        if let Some(cross) = past.halved(spec.at)?.back {
            return Err(LapError::PlanesMeet {
                at: cross.centroid(),
            });
        }
        Ok(Self {
            wall,
            spec,
            faces: layer::faces_near(wall, spec)?,
            shells_behind: behind.shell_count(),
            start: ahead(spec.at, spec.gaps.cut)?,
            stop: ahead(spec.end, spec.gaps.tip)?,
        })
    }

    fn cut_out(&self) -> Result<LapPieces, LapError> {
        let Self {
            wall, spec, stop, ..
        } = *self;
        let tongue = self.layer(spec.thickness)?;
        let room = self.layer(spec.room())?;
        // a room that is open at its far end would leave only the thin wall over it
        if wall.halved(stop)?.front.is_none() {
            return Err(LapError::EndMissed);
        }
        self.check_cover()?;
        // each piece is one cut with one tool, so no Boolean ends on the faces of an earlier one
        let tongue = tongue.cut(&wall.half_space(spec.end)?)?;
        let ahead_of_cut = wall.half_space(spec.at)?.cut(&tongue)?;
        let back = wall.cut(&ahead_of_cut)?.proven()?;
        let room = room.cut(&wall.half_space(stop)?)?;
        let behind_start = wall.half_space(turned(self.start)?)?.union(&room)?;
        let front = wall.cut(&behind_start)?.proven()?;
        Ok(LapPieces { back, front })
    }

    fn check(&self, LapPieces { back, front }: &LapPieces) -> Result<(), LapError> {
        let spec = self.spec;
        let slack = spec.slack();
        let LapGaps {
            clearance,
            cut,
            tip,
        } = spec.gaps;
        // so far from its ends, only the wall over the tongue can be near it
        let inset = (clearance - cut.min(tip)).max(0.0) + JOINT_GAP;
        // the tongue starts at the cut, and is nowhere shorter than it is thick at least
        let ends = back
            .points()
            .iter()
            .filter(|&&p| height(spec.end, p).abs() < 10.0 * SPECK);
        let short = ends
            .map(|&p| height(spec.at, p))
            .reduce(f64::min)
            .ok_or(LapError::EndMissed)?;
        size_from("end", short, JOINT_WALL + 2.0 * (cut + inset))?;
        if back.shell_count() > self.shells_behind {
            return Err(LapError::Loose {
                at: smallest(back)?,
            });
        }
        let whole = self
            .wall
            .halved(self.start)?
            .front
            .ok_or(LapError::CutMissed)?;
        if front.shell_count() > whole.shell_count() {
            return Err(LapError::Loose {
                at: smallest(front)?,
            });
        }
        let least = spec.gaps.least();
        let gap = match back.meeting(front)? {
            Meeting::Apart { gap } => gap,
            Meeting::Overlaps { .. } | Meeting::Unclear => 0.0,
        };
        if gap < least - slack {
            return Err(LapError::Tight {
                at: back.closest_points(front)?.first,
                gap,
                least,
            });
        }
        let middle = between(back, ahead(spec.at, inset)?, ahead(spec.end, -inset)?)?;
        let near = middle
            .ok_or(LapError::CannotFollow {
                at: spec.at.origin(),
            })?
            .closest_points(front)?;
        if near.distance < clearance - slack {
            return Err(LapError::Tight {
                at: near.first,
                gap: near.distance,
                least: clearance,
            });
        }
        check_thickness(back, spec.at, spec.end, GoesOn::Before, slack)?;
        check_thickness(front, self.start, self.stop, GoesOn::Behind, slack)
    }
}

/// Where a piece has more of the wall than between the two planes of a tongue
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GoesOn {
    /// Before the first plane, as the piece with the tongue does
    Before,
    /// Behind the second one, as the piece over the tongue does
    Behind,
}

/// Refuses a tongue, or a wall over it, that is too thin
///
/// The cut on the side where the piece goes on is none of the piece, so material between it and a
/// hole counts only if it is still thin with the cut elsewhere
fn check_thickness(
    piece: &Solid,
    from: Plane,
    to: Plane,
    goes_on: GoesOn,
    slack: f64,
) -> Result<(), LapError> {
    let mut thin = None;
    for more in [0.0, 0.7, 1.9] {
        let (low, high) = match goes_on {
            GoesOn::Before => (-more, 1.0),
            GoesOn::Behind => (-1.0, more),
        };
        let Some(part) = between(piece, ahead(from, low)?, ahead(to, high)?)? else {
            continue;
        };
        match part.thinnest(Taper::STANDARD)?.wall {
            Some(span) if span.size < JOINT_WALL - slack => thin = Some(span),
            _ => return Ok(()),
        }
    }
    thin.map_or(Ok(()), |span| {
        Err(LapError::Thin {
            at: span.from,
            size: span.size,
            least: JOINT_WALL,
        })
    })
}

/// The plane moved along its normal
fn ahead(p: Plane, by: f64) -> Result<Plane, ShapeError> {
    let along = p.normal().vector() * by;
    Plane::new(p.origin() + along, p.x(), p.normal())
}

/// The plane seen from its other side
fn turned(p: Plane) -> Result<Plane, ShapeError> {
    Plane::new(p.origin(), p.x(), p.normal().reversed())
}

/// How far a point is in front of the plane
fn height(p: Plane, at: V3) -> f64 {
    (at - p.origin()).dot(p.normal().vector())
}

/// What lies between two planes
fn between(s: &Solid, from: Plane, to: Plane) -> Result<Option<Solid>, ShapeError> {
    match s.halved(from)?.front {
        Some(front) => Ok(front.halved(to)?.back),
        None => Ok(None),
    }
}

/// The middle of the smallest body
fn smallest(s: &Solid) -> Result<V3, Limit> {
    let bodies = s.bodies()?;
    let least = bodies
        .iter()
        .min_by(|a, b| by_size(&a.volume(), &b.volume()));
    Ok(least.unwrap_or(s).centroid())
}
