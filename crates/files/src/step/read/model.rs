//! What a STEP file holds

use feruscad_kernel::{Bounds, Painted, Placement, Solid, TrimmedErrorKind};
use thiserror::Error;

use super::fault::StepFault;

/// Names that an error lists
const MOST_NAMES: usize = 20;

/// What a STEP file holds: every body once, with the places where it goes
///
/// A body that cannot be read is here too, with the reason, so nothing goes missing without a word
#[derive(Clone, Debug)]
pub struct StepModel {
    /// In the order of the assembly. There is at least one
    pub bodies: Vec<StepBody>,
    /// Millimeters in one unit of the file, as its first body with a unit says. All shapes are in
    /// millimeters already
    pub unit: Option<f64>,
}

/// One body of a STEP file
#[derive(Clone, Debug)]
pub struct StepBody {
    /// The name of the part in the file, with a number behind it where several bodies would have the
    /// same
    pub name: String,
    /// Where the assembly puts it, once for each copy. A file without an assembly has it at one place
    pub places: Vec<Placement>,
    /// The shape where it was drawn, or why there is none
    pub shape: Result<StepShape, StepFault>,
    /// The box around its edges where it was drawn, also for a body without a shape. A round side
    /// can reach beyond it, and `None` means that not all of its edges could be read
    pub span: Option<Bounds>,
}

/// The shape of a body in a STEP file
#[derive(Clone, Debug)]
pub struct StepShape {
    /// The solid with its color. Each plain face has its exact surface
    pub painted: Painted,
    /// How far the edges miss the surfaces beside them at most, in mm. The files of makers are often
    /// a little off
    pub off: f64,
}

/// A body that a program asked for and that is not there
#[derive(Clone, Debug, PartialEq, Error)]
pub enum StepMissing {
    /// The reader could not read it
    #[error("the body \"{name}\" cannot be read: {fault}")]
    Unread {
        /// Its name
        name: String,
        /// Why
        fault: StepFault,
    },
    /// No body has this name
    #[error("no body has this name. There are: {}", .names.join(", "))]
    NoBody {
        /// The names that there are, up to 20
        names: Vec<String>,
    },
}

impl StepModel {
    /// The body with a name
    pub fn body(&self, name: &str) -> Result<&StepBody, StepMissing> {
        let found = self.bodies.iter().find(|b| b.name == name);
        found.ok_or_else(|| StepMissing::NoBody {
            names: self
                .bodies
                .iter()
                .take(MOST_NAMES)
                .map(|b| b.name.clone())
                .collect(),
        })
    }

    /// Every body at every place
    ///
    /// Fails at the first one that could not be read, so nothing is left out in silence
    pub fn solids(&self) -> Result<Vec<Solid>, StepMissing> {
        let mut out = Vec::new();
        for body in &self.bodies {
            out.extend(body.placed()?);
        }
        Ok(out)
    }
}

impl StepBody {
    fn unread(&self, fault: StepFault) -> StepMissing {
        StepMissing::Unread {
            name: self.name.clone(),
            fault,
        }
    }

    /// The solid with its color, where it was drawn
    pub fn painted(&self) -> Result<&Painted, StepMissing> {
        match &self.shape {
            Ok(shape) => Ok(&shape.painted),
            Err(fault) => Err(self.unread(fault.clone())),
        }
    }

    /// The solid where it was drawn. [`placed`](Self::placed) has it where the assembly puts it
    pub fn solid(&self) -> Result<&Solid, StepMissing> {
        Ok(self.painted()?.solid())
    }

    /// The solid at each of its places
    pub fn placed(&self) -> Result<Vec<Solid>, StepMissing> {
        let solid = self.solid()?;
        let moved = self.places.iter().map(|place| {
            solid.moved(place.map()).map_err(|e| {
                let kind = TrimmedErrorKind::Shape(e.kind);
                self.unread(StepFault::Broken(kind.into()))
            })
        });
        moved.collect()
    }
}
