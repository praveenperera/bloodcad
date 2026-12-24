//! Rounds and chamfers on edges, and faces that go away again

use bloodcad_kernel::{
    self as kernel, EdgeError, EdgeTrouble, LargestEdge, NoEdgeRoom, RemoveError, Tolerance,
};
use bloodcad_units::{Angle, Length, Quantity};

use crate::face::{Edges, Faces};
use crate::fault::{Fault, FaultCode, FaultPlace, Result};
use crate::point::Point3;
use crate::solid::Solid;

/// The radius of a round at one place along each edge
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadiusAt {
    /// The part of the way along the edge, from 0 to 1
    ///
    /// It counts towards greater x, or towards greater y or z where both ends are level
    pub part: f64,
    /// The radius there
    pub radius: Length,
}

/// How far a chamfer goes on the other side of the edge
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Across {
    /// So far along the other face
    Far(Length),
    /// As far as this angle between the first face and the chamfer takes it
    Angle(Angle),
}

/// Whether a round has room on some edges
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RoundRoom {
    /// All of what was asked for
    Enough,
    /// Only up to a radius
    Limited {
        /// The largest that was found to work
        radius: Length,
        /// A place on the edge that stops it
        at: Point3,
    },
}

/// Work on edges, and what takes it back
impl Solid {
    /// Rounds edges with a ball of this radius
    ///
    /// Outer edges lose material and inner edges gain some. An edge that goes on smoothly is
    /// rounded as a whole, as around the rim of a hole, and the round goes around corners where
    /// all edges are chosen. A radius of 0 changes nothing. The fault of a round that does not fit
    /// says where, and which radius works
    pub fn fillet(&self, edges: &Edges, radius: Length) -> Result<Self> {
        let made = self.0.fillet(&edges.0, radius.in_mm(), Tolerance::STANDARD);
        made.map(Self::of).map_err(|e| Fault::of_edge("fillet", &e))
    }

    /// Rounds edges with radii of their own, all at once
    ///
    /// Two rounds that meet beside a sharp edge cross in a line, and at a corner of three a smooth
    /// patch joins them. An edge that goes on smoothly around a bend is one edge and has one radius
    pub fn fillet_each(&self, rounds: &[(Edges, Length)]) -> Result<Self> {
        let rounds: Vec<kernel::EdgeRound> = rounds
            .iter()
            .map(|(edges, radius)| kernel::EdgeRound {
                edges: (*edges.0).clone(),
                radius: radius.in_mm(),
            })
            .collect();
        let made = self.0.fillet_each(&rounds, Tolerance::STANDARD);
        made.map(Self::of)
            .map_err(|e| Fault::of_edge("fillet each", &e))
    }

    /// Rounds edges with a radius that changes evenly from stop to stop along each of them
    ///
    /// The stops rise from 0 to 1. An edge without an end, such as the rim of a hole, is refused
    pub fn fillet_varying(&self, edges: &Edges, stops: &[RadiusAt]) -> Result<Self> {
        let step = "varying fillet";
        let stops: Vec<kernel::FilletStop> = stops
            .iter()
            .map(|stop| kernel::FilletStop {
                share: stop.part,
                radius: stop.radius.in_mm(),
            })
            .collect();
        let made = self.0.fillet_varying(&edges.0, &stops, Tolerance::STANDARD);
        made.map(Self::of).map_err(|e| match e {
            EdgeError::Mismatch => Fault::new(
                FaultCode::BadOptions,
                step,
                "the stops have to rise, and to start at 0 and end at 1",
            ),
            e => Fault::of_edge(step, &e),
        })
    }

    /// The largest radius up to `most` that a round on these edges can have
    ///
    /// Tries many of them, so it takes about ten times as long as the round
    pub fn fillet_room(&self, edges: &Edges, most: Length) -> Result<RoundRoom> {
        let room = self
            .0
            .fillet_room(&edges.0, most.in_mm(), Tolerance::STANDARD);
        match room {
            Ok(kernel::FilletRoom::Enough) => Ok(RoundRoom::Enough),
            Ok(kernel::FilletRoom::Limited { radius, at }) => Ok(RoundRoom::Limited {
                radius: Length::mm(radius),
                at: at.into(),
            }),
            Err(e) => Err(Fault::of_edge("fillet room", &e)),
        }
    }

    /// Replaces edges by flats that go equally far along both faces
    ///
    /// Works where [`fillet`](Self::fillet) does. A size of 0 changes nothing
    pub fn chamfer(&self, edges: &Edges, size: Length) -> Result<Self> {
        self.chamfered(edges, kernel::ChamferSize::Even(size.in_mm()), None)
    }

    /// Replaces edges by flats that go `on` along these faces, and another way along the faces
    /// across
    ///
    /// Every edge needs one of the faces beside it
    pub fn chamfer_from(
        &self,
        edges: &Edges,
        faces: &Faces,
        on: Length,
        across: Across,
    ) -> Result<Self> {
        let on = on.in_mm();
        let size = match across {
            Across::Far(far) => kernel::ChamferSize::Uneven {
                on,
                across: far.in_mm(),
            },
            Across::Angle(angle) => kernel::ChamferSize::Angled {
                on,
                degrees: angle.in_degrees(),
            },
        };
        self.chamfered(edges, size, Some(faces))
    }

    fn chamfered(
        &self,
        edges: &Edges,
        size: kernel::ChamferSize,
        faces: Option<&Faces>,
    ) -> Result<Self> {
        let step = "chamfer";
        let made = self.0.chamfer(&edges.0, size, faces.map(|f| &*f.0));
        made.map(Self::of).map_err(|e| match e {
            EdgeError::Mismatch => Fault::new(
                FaultCode::BadOptions,
                step,
                "one of the edges has none of the given faces beside it",
            ),
            e => Fault::of_edge(step, &e),
        })
    }

    /// Takes faces away and closes the part without them: holes, pockets, bosses, rounds and
    /// chamfers
    ///
    /// Choose all faces of what has to go. The faces around it grow until they meet
    pub fn without_faces(&self, faces: &Faces) -> Result<Self> {
        let made = self.0.without_faces(&faces.0);
        made.map(Self::of)
            .map_err(|e| Fault::of_removal("remove faces", &e))
    }

    fn of(made: kernel::Solid) -> Self {
        Self(std::sync::Arc::new(made))
    }
}

impl Fault {
    pub(crate) fn of_edge(step: &str, e: &EdgeError) -> Self {
        let fault = |code| Self::new(code, step, e.to_string());
        match e {
            EdgeError::Shape(e) => Self::of_shape(step, *e),
            EdgeError::BadSize => fault(FaultCode::BadSize),
            EdgeError::BadAngle => fault(FaultCode::BadAngle),
            EdgeError::Mismatch => fault(FaultCode::BadOptions),
            EdgeError::BadEdge => fault(FaultCode::BadEdge)
                .hint("work on the outward edges and the inward ones in two steps"),
            EdgeError::NeverMeets => {
                fault(FaultCode::BadAngle).hint("use a smaller angle, or give both distances")
            }
            EdgeError::Tangled => fault(FaultCode::Tangled).hint("use another size"),
            EdgeError::NoRoom(room) => Self::of_no_room(step, room),
        }
    }

    fn of_no_room(step: &str, room: &NoEdgeRoom) -> Self {
        let reason = match room.why {
            EdgeTrouble::NotSeen => "it does not fit on the edges there".into(),
            why => format!("it does not fit on the edges: {why}"),
        };
        let fault =
            Self::new(FaultCode::NoEdgeRoom, step, reason).at(FaultPlace::Space(room.place.into()));
        let length = |mm: f64| Quantity::from(Length::mm(mm));
        match room.largest {
            LargestEdge::Radius { radius, asked } | LargestEdge::InPlaceOf { asked, radius } => {
                fault.measured(length(asked), length(radius))
            }
            LargestEdge::Chamfer {
                size: kernel::ChamferSize::Even(works),
                asked: kernel::ChamferSize::Even(asked),
            } => fault.measured(length(asked), length(works)),
            largest @ (LargestEdge::Chamfer { .. } | LargestEdge::Every(_)) => {
                fault.hint(format!("this works: {largest}"))
            }
            LargestEdge::NotFound => {
                fault.hint("no smaller size works either, so look at the edges")
            }
            LargestEdge::Unsure => fault.hint("use a smaller size"),
        }
    }

    pub(crate) fn of_removal(step: &str, e: &RemoveError) -> Self {
        match e {
            RemoveError::Shape(e) => Self::of_shape(step, *e),
            RemoveError::Inspect(e) => Self::of_inspect(step, *e),
            RemoveError::Everything => Self::new(FaultCode::NothingLeft, step, e.to_string()),
            RemoveError::NoEdge(at) => Self::new(
                FaultCode::CannotClose,
                step,
                "the faces around the opening do not meet",
            )
            .at(FaultPlace::Space((*at).into()))
            .hint("choose all faces of what has to go, and no others"),
        }
    }
}
