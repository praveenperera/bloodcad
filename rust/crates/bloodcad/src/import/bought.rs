//! Parts of other makers, from STEP files

use std::sync::Arc;

use bloodcad_files::{self as files, MOST_EDGE_GAP, NoSuchBody, StepFault, StepShape};
use bloodcad_kernel::{Tolerance, TrimmedError, TrimmedErrorKind};
use bloodcad_units::Length;

use super::refused;
use crate::bounds::Bounds3;
use crate::fault::{Fault, FaultCode, FaultPlace, InStep, Result, coded};
use crate::painted::Painted;
use crate::place::Move;
use crate::solid::Solid;

/// The bodies of a STEP file, such as a motor or a bearing that a part goes around
///
/// Lengths are in millimeters, whatever unit the file has. A plain face keeps its exact surface, so
/// a bore of 22 mm is found and measured as 22 mm
#[derive(Clone, Debug)]
pub struct StepFile(Arc<files::StepModel>);

/// One body of a STEP file. An assembly can have it at several places
///
/// A body that cannot be read is here too, and [`solid`](Self::solid) says why
#[derive(Clone, Debug)]
pub struct StepBody {
    model: Arc<files::StepModel>,
    row: usize,
}

impl StepFile {
    /// Reads AP203, AP214 and AP242
    ///
    /// Fails when the file itself is damaged or has no body. One bad body does not stop the others
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let model = files::read_step(bytes, Tolerance::STANDARD);
        Ok(Self(Arc::new(model.map_err(|e| refused("STEP file", e))?)))
    }

    /// Every body once, in the order of the assembly. There is at least one
    pub fn bodies(&self) -> impl ExactSizeIterator<Item = StepBody> {
        (0..self.0.bodies.len()).map(|row| self.at(row))
    }

    fn at(&self, row: usize) -> StepBody {
        StepBody {
            model: Arc::clone(&self.0),
            row,
        }
    }

    /// The body with this name, with this number in the [`listing`](Self::listing), or with this
    /// part of a name that no other body has
    pub fn body(&self, asked: &str) -> Result<StepBody> {
        Ok(self.at(self.find(asked)?.row()))
    }

    fn find(&self, asked: &str) -> Result<files::BodyNumber> {
        self.0.find_body(asked).map_err(|e| {
            let (code, hint) = match e {
                NoSuchBody::Unknown { .. } => (
                    FaultCode::NotFound,
                    "take one of the names that the file has",
                ),
                NoSuchBody::Several { .. } => (FaultCode::Several, "give the whole name"),
            };
            Fault::new(code, "STEP file", e.to_string()).hint(hint)
        })
    }

    /// Every body at each of its places
    ///
    /// Fails with the first one that cannot be read, so that nothing is left out in silence. Ask
    /// each of the [`bodies`](Self::bodies) to go on without it
    pub fn solids(&self) -> Result<Vec<Solid>> {
        let placed: Vec<Vec<Solid>> = self.bodies().map(|b| b.placed()).collect::<Result<_>>()?;
        Ok(placed.concat())
    }

    /// How long one unit of the file is, as its first body with a unit says. All that comes out is
    /// in millimeters already
    pub fn unit(&self) -> Option<Length> {
        self.0.unit.map(Length::mm)
    }

    /// What is in the file, in under 4,000 letters for a person or an agent: bodies with their
    /// sizes, holes, shafts and flats, the largest first
    ///
    /// Bodies that cannot be read come at the top, and what found no room is counted in the last
    /// line. `file` is the name in the first line
    pub fn listing(&self, file: &str) -> String {
        self.0.listing(file)
    }

    /// The same about one body, which [`body`](Self::body) would find, with more of its details
    pub fn listing_of(&self, file: &str, asked: &str) -> Result<String> {
        Ok(self.0.listing_of(file, self.find(asked)?))
    }
}

impl StepBody {
    fn own(&self) -> &files::StepBody {
        &self.model.bodies[self.row]
    }

    fn subject(&self) -> String {
        match self.name() {
            "" => format!("body {} of the STEP file", self.row + 1),
            name => format!("body {name} of the STEP file"),
        }
    }

    fn shape(&self) -> Result<&StepShape> {
        let shape = self.own().shape.as_ref();
        shape.map_err(|e| unread(e).about(self.subject()))
    }

    /// The name of the part in the file, with a number behind it where several bodies would have
    /// the same
    pub fn name(&self) -> &str {
        &self.own().name
    }

    /// The solid where it was drawn. [`placed`](Self::placed) has it where the assembly puts it
    pub fn solid(&self) -> Result<Solid> {
        Ok(self.painted()?.solid())
    }

    /// The solid with the color that the file gives it, where it was drawn
    pub fn painted(&self) -> Result<Painted> {
        Ok(self.shape()?.painted.clone().into())
    }

    /// Where the assembly puts it, once for each copy
    pub fn places(&self) -> Vec<Move> {
        self.own().places.iter().map(|p| Move(p.map())).collect()
    }

    /// The solid at each of its places
    pub fn placed(&self) -> Result<Vec<Solid>> {
        let solid = &self.shape()?.painted.solid();
        let moved = self.own().places.iter().map(|p| solid.moved(p.map()));
        moved
            .map(|s| s.map(Solid::from).step(&self.subject()))
            .collect()
    }

    /// How far its edges miss the surfaces beside them at most. The files of makers are often a
    /// little off
    pub fn off(&self) -> Result<Length> {
        Ok(Length::mm(self.shape()?.off))
    }

    /// The box around its edges where it was drawn, also for a body that cannot be read. A round
    /// side can reach beyond it. `None` when not all of its edges could be read
    pub fn span(&self) -> Option<Bounds3> {
        self.own().span.map(Bounds3)
    }
}

/// Says why there is no solid of a body, and what helps
fn unread(e: &StepFault) -> Fault {
    let new = |code| Fault::new(code, "body", e.to_string());
    match e {
        StepFault::Surface { .. } | StepFault::Curve { .. } => new(FaultCode::UnreadContent)
            .hint("leave room for the box around its edges, or ask the maker for a mesh"),
        StepFault::Loose { .. } => {
            new(FaultCode::UnreadContent).hint("export the part as a solid and not as surfaces")
        }
        StepFault::Apart { gap } => new(FaultCode::BadFile)
            .measured(Length::mm(*gap), Length::mm(MOST_EDGE_GAP))
            .hint("ask the maker for another export, since the file contradicts itself"),
        StepFault::BadPlace => new(FaultCode::BadPlace)
            .hint("export the stretched or mirrored body as a part of its own"),
        StepFault::Nested => new(FaultCode::Undecided)
            .hint("export the part as a solid, so that the file says which surface is a hollow"),
        StepFault::Broken(e) => broken(*e),
        StepFault::Damaged(e) => refused("body", e.clone()),
    }
}

fn broken(e: TrimmedError) -> Fault {
    let (code, hint) = match e.kind {
        TrimmedErrorKind::Shape(kind) => coded(kind),
        TrimmedErrorKind::Tangled => (FaultCode::Tangled, None),
        TrimmedErrorKind::OpenEdge => (FaultCode::OpenSurface, None),
        TrimmedErrorKind::EitherSide { .. } => (FaultCode::Undecided, None),
        _ => (FaultCode::BadFile, None),
    };
    let fault = Fault::new(
        code,
        "body",
        format!("its faces do not make a solid: {}", e.kind),
    );
    let fault = match e.place {
        Some(p) => fault.at(FaultPlace::Space(p.into())),
        None => fault,
    };
    fault.hint(
        hint.unwrap_or("repair the body in a CAD program, or ask the maker for another export"),
    )
}
