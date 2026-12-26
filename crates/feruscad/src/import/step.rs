//! Parts for CAD programs, as STEP files

use feruscad_files::{
    self as files, PartName, RoundFaces, StepChild, StepForm, StepGroup, StepPart, StepWriteError,
};
use feruscad_kernel::{Placement, PlacementError};
use feruscad_units::Length;

use super::mesh::name_of;
use crate::fault::{Fault, FaultCode, FaultPlace, Result};
use crate::painted::Painted;
use crate::place::Move;

/// Parts and groups of parts for a CAD program, with their names, colors and places
///
/// [`write`](Self::write) makes the file. For a slicer, export the design instead
#[derive(Clone, Debug)]
pub struct StepAssembly {
    name: PartName,
    children: Vec<Child>,
}

#[derive(Clone, Debug)]
enum Child {
    Part {
        name: PartName,
        shape: Painted,
        places: Vec<Placement>,
    },
    Group(StepAssembly, Placement),
}

/// A finished STEP file and what is in it
///
/// A cylinder, a cone, a ball or a ring is one exact face, so a CAD program reads the diameter of a
/// hole. [`faceted_curve_count`](Self::faceted_curve_count) says how many curved faces are flat
/// facets instead
#[derive(Clone, Debug)]
pub struct WrittenStep(files::StepFile);

impl WrittenStep {
    /// The contents, for a file that ends in `.step`
    pub fn text(&self) -> &str {
        self.0.text()
    }

    /// The same as [`text`](Self::text), without a copy
    pub fn into_text(self) -> String {
        self.0.into_text()
    }

    /// How many bodies there are. A part with several places counts once
    pub fn body_count(&self) -> usize {
        self.0.bodies
    }

    /// How many faces all bodies have. What lies in one plane and has one color is one face, and so
    /// is each flat facet of a curved face that is not exact
    pub fn face_count(&self) -> usize {
        self.0.faces
    }

    /// How many cylinders, cones, balls, rings and smooth spline surfaces are exact. One of two
    /// colors, or in several pieces, counts as that many
    pub fn exact_curve_count(&self) -> usize {
        self.0.curved.exact
    }

    /// How many curved faces are narrow flat facets in the file, as in the solid. No CAD program can
    /// read a diameter from them, so tell their sizes to whoever works on the file
    ///
    /// That is so for walls along drawn curves without an exact surface, and for a round face whose
    /// edge touches another one or nearly does. A solid from a mesh has only flat faces, which are
    /// not among them
    pub fn faceted_curve_count(&self) -> usize {
        self.0.curved.facets
    }

    /// How far a corner is from the faces and edges in the file at most
    pub fn off(&self) -> Length {
        Length::mm(self.0.off)
    }

    /// Whether any flat-only part lists only the corners of each face, which files above 45 MB do.
    /// Not every CAD program reads that
    pub fn is_short(&self) -> bool {
        self.0.form != StepForm::Edges
    }

    /// Whether the file mixes full B-Rep parts (preserving exact curved surfaces) with compacted
    /// flat-only corner-list parts
    pub fn is_mixed(&self) -> bool {
        self.0.form == StepForm::Mixed
    }

    /// Per-patch export outcomes across all curved surfaces in the file
    pub fn patch_exports(&self) -> &[files::PatchExport] {
        &self.0.patch_exports
    }
}

/// The place that a move leads to, or a fault for one that changes the part
fn place_of(name: &PartName, by: Move) -> Result<Placement> {
    Placement::new(by.0).map_err(|e| {
        let (code, hint) = match e {
            PlacementError::OutOfReach => (FaultCode::OutOfReach, "move it by less than 1 km"),
            PlacementError::NotRigid => (
                FaultCode::BadPlace,
                "stretch or mirror the solid itself, and then place it",
            ),
        };
        Fault::new(code, format!("place of {name}"), e.to_string()).hint(hint)
    })
}

fn refused(name: &PartName, e: StepWriteError) -> Fault {
    let fault = |code, reason: &str| Fault::new(code, format!("STEP file {name}"), reason);
    match e {
        StepWriteError::Empty => {
            fault(FaultCode::File, &e.to_string()).hint("add at least one part")
        }
        // the fault says the place itself
        StepWriteError::TooThin(place) => fault(
            FaultCode::BadMesh,
            "a wall, a slit or an edge is too thin for a STEP file",
        )
        .at(FaultPlace::Space(place.into()))
        .hint("make the wall or the slit there thicker, or close it"),
        StepWriteError::Faces(e) => Fault::of_inspect(&format!("STEP file {name}"), e),
        StepWriteError::OverBudget(limit) => {
            Fault::of_shape(&format!("STEP file {name}"), limit.into())
        }
    }
}

impl StepAssembly {
    /// An assembly without any parts yet. CAD programs show its name
    pub fn new(name: &str) -> Result<Self> {
        Ok(Self {
            name: name_of(name)?,
            children: Vec::new(),
        })
    }

    /// Adds a part that stays where it is. The same [`Painted`] under several names is in the file
    /// once, as copies with a name each
    pub fn with(self, name: &str, part: impl Into<Painted>) -> Result<Self> {
        self.with_copies(name, part, [Move::NONE])
    }

    /// Adds copies of a part, one at each place. The file has the part once
    pub fn with_copies<M: Into<Move>>(
        mut self,
        name: &str,
        part: impl Into<Painted>,
        places: impl IntoIterator<Item = M>,
    ) -> Result<Self> {
        let name = name_of(name)?;
        let places = places.into_iter().map(|by| place_of(&name, by.into()));
        self.children.push(Child::Part {
            shape: part.into(),
            places: places.collect::<Result<_>>()?,
            name,
        });
        Ok(self)
    }

    /// Adds another assembly as a group at a place
    pub fn with_group(mut self, group: Self, at: impl Into<Move>) -> Result<Self> {
        let place = place_of(&group.name, at.into())?;
        self.children.push(Child::Group(group, place));
        Ok(self)
    }

    /// The file in millimeters
    ///
    /// Every separate body is a solid of its own in it, and hollows stay hollow. Fails without any
    /// part, and with the place where a wall, a slit or an edge is thinner than 0.0000003 mm, as
    /// CAD programs take its two sides for one
    pub fn write(&self) -> Result<WrittenStep> {
        let written = files::write_step(&self.group(), RoundFaces::Exact);
        written.map(WrittenStep).map_err(|e| refused(&self.name, e))
    }

    fn group(&self) -> StepGroup<'_> {
        let children = self.children.iter().map(|child| match child {
            Child::Part {
                name,
                shape,
                places,
            } => StepChild::Part(StepPart {
                name: name.clone(),
                shape: shape.kernel(),
                places: places.clone(),
            }),
            Child::Group(group, place) => StepChild::Group(group.group(), *place),
        });
        StepGroup {
            name: self.name.clone(),
            children: children.collect(),
        }
    }
}

/// One solid as a STEP file in millimeters. [`StepAssembly`] takes several, or copies
pub fn write_step(name: &str, part: impl Into<Painted>) -> Result<WrittenStep> {
    StepAssembly::new(name)?.with(name, part)?.write()
}
