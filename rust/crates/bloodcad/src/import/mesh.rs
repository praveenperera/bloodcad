//! Triangles of other programs

use std::num::NonZeroU8;
use std::sync::Arc;

use bloodcad_files::{self as files, ColoredMesh, FileUnit, PartName};
use bloodcad_kernel::{self as kernel, FileError, MeshFaults, ShapeError, ThinParts};

use super::refused;
use crate::bounds::Bounds3;
use crate::fault::{Fault, FaultCode, InStep, Result};
use crate::field::{InGridStep, Sampling};
use crate::filament::Color;
use crate::painted::Painted;
use crate::repair::{Repair, Repaired};
use crate::solid::Solid;

/// The meshes of an STL, OBJ, 3MF or GLB file, in millimeters and in place
///
/// A mesh is not a solid yet. [`ScannedPart::solids`] proves that it is closed, or says where not
///
/// Scale the part to millimeters before you cut it. A cut made at a thousandth of the size, as with a
/// file in meters, can move surfaces by a few tenths of a millimeter where the points lie closer than
/// 0.02 mm
#[derive(Clone, Debug)]
pub struct MeshFile {
    parts: Vec<ScannedPart>,
    skipped: usize,
}

/// One placed mesh of a file
#[derive(Clone, Debug)]
pub struct ScannedPart {
    format: &'static str,
    name: String,
    color: Option<Color>,
    material: Option<String>,
    slot: Option<NonZeroU8>,
    mesh: Arc<ColoredMesh>,
}

impl MeshFile {
    /// An STL file, binary or as text. The format has no unit, so `unit` says what its numbers mean
    pub fn stl(bytes: &[u8], unit: FileUnit) -> Result<Self> {
        let mesh = files::read_stl(bytes, unit).map_err(|e| refused("STL file", e))?;
        Ok(Self {
            parts: vec![ScannedPart::plain("STL file", String::new(), mesh)],
            skipped: 0,
        })
    }

    /// An OBJ file, with a part for each object that it names. The format has no unit, so `unit`
    /// says what its numbers mean
    pub fn obj(bytes: &[u8], unit: FileUnit) -> Result<Self> {
        let parts = files::read_obj(bytes, unit).map_err(|e| refused("OBJ file", e))?;
        let parts = parts.into_iter();
        Ok(Self {
            parts: parts
                .map(|p| ScannedPart::plain("OBJ file", p.name, p.mesh))
                .collect(),
            skipped: 0,
        })
    }

    /// A 3MF file with its unit, names, colors and filament slots. Supports and modifiers of a
    /// slicer count as [`MeshFile::skipped`]
    pub fn threemf(bytes: &[u8]) -> Result<Self> {
        let file = files::read_threemf(bytes).map_err(|e| refused("3MF file", e))?;
        let parts = file.parts.into_iter().map(|p| ScannedPart {
            format: "3MF file",
            name: p.name,
            color: p.color.map(Color::from),
            material: p.material,
            slot: p.slot,
            mesh: Arc::new(p.mesh),
        });
        Ok(Self {
            parts: parts.collect(),
            skipped: file.skipped,
        })
    }

    /// A GLB file, as scanners and modeling programs for pictures write it. The part stands upright,
    /// with z up
    ///
    /// The format is in meters. Hidden meshes, points and lines count as [`MeshFile::skipped`]
    pub fn glb(bytes: &[u8]) -> Result<Self> {
        Self::glb_in(bytes, FileUnit::Meter)
    }

    /// A GLB file of a program that wrote other lengths than the meters of the format
    pub fn glb_in(bytes: &[u8], unit: FileUnit) -> Result<Self> {
        let file = files::read_glb(bytes, unit).map_err(|e| refused("GLB file", e))?;
        let parts = file.parts.into_iter().map(|p| ScannedPart {
            format: "GLB file",
            name: p.name,
            color: p.color.map(Color::from),
            material: None,
            slot: None,
            mesh: Arc::new(p.mesh),
        });
        Ok(Self {
            parts: parts.collect(),
            skipped: file.skipped,
        })
    }

    /// Every placed mesh, in the order of the file. At least one, unless all were left out
    pub fn parts(&self) -> &[ScannedPart] {
        &self.parts
    }

    /// How many placed meshes are left out, because they are no solid material or show nothing
    pub fn skipped(&self) -> usize {
        self.skipped
    }

    /// The only body of the file. Fails with `several` when it has more
    pub fn solid(&self) -> Result<Solid> {
        let solids: Vec<Solid> = self
            .parts
            .iter()
            .map(ScannedPart::solids)
            .collect::<Result<Vec<_>>>()?
            .concat();
        only(solids, "file")
    }
}

/// The only one of some solids
fn only(mut solids: Vec<Solid>, whole: &str) -> Result<Solid> {
    match (solids.pop(), solids.len()) {
        (Some(one), 0) => Ok(one),
        (None, _) => Err(Fault::new(
            FaultCode::EmptyFile,
            whole,
            "it has no solid material",
        )),
        (Some(_), others) => Err(Fault::new(
            FaultCode::Several,
            whole,
            format!("it has {} bodies", others + 1),
        )
        .hint("take one of `solids`, or join them with `Solid::join_all`")),
    }
}

impl ScannedPart {
    fn plain(format: &'static str, name: String, mesh: kernel::Mesh) -> Self {
        Self {
            format,
            name,
            color: None,
            material: None,
            slot: None,
            mesh: Arc::new(mesh.into()),
        }
    }

    /// Its name in the file, or empty
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The color of its largest area, if it has a plain one
    pub fn color(&self) -> Option<Color> {
        self.color
    }

    /// The name of its material in a 3MF file
    pub fn material(&self) -> Option<&str> {
        self.material.as_deref()
    }

    /// The filament slot that a slicer gave it, from 1 to 32
    pub fn slot(&self) -> Option<u32> {
        self.slot.map(|n| n.get().into())
    }

    /// How many triangles it has
    pub fn triangle_count(&self) -> usize {
        self.mesh.colors().len()
    }

    /// The box around it, even if it is open
    pub fn bounds(&self) -> Result<Bounds3> {
        let bounds = self.mesh.mesh().bounds().step(self.format)?;
        Ok(Bounds3(bounds))
    }

    /// The only body of the part. Fails with `several` when it has more, as two loose pieces have
    pub fn solid(&self) -> Result<Solid> {
        only(self.solids()?, &self.subject())
    }

    /// The separate bodies of the part, each with its cavities. They may overlap
    ///
    /// Fails with the place where the surface is open, faces inward or passes through itself.
    /// Nothing is repaired in silence: [`ScannedPart::repaired`] says what it changed
    pub fn solids(&self) -> Result<Vec<Solid>> {
        let solids = self.mesh.mesh().clone().to_solids();
        let solids = solids.map_err(|e| self.damaged(e))?;
        Ok(solids.into_iter().map(Solid::from).collect())
    }

    /// What keeps the triangles from being a solid. Bodies that face inward or cross each other are
    /// not in it, as only [`ScannedPart::solids`] looks for them
    pub fn faults(&self) -> MeshFaults {
        self.mesh.mesh().faults()
    }

    /// One sound solid out of the triangles, with what was changed to get it
    ///
    /// Bodies that overlap become one, and colors are lost. Fails with the place where a surface
    /// cannot be saved, or where the repair would have to guess more than allowed
    pub fn repaired(&self, how: Repair) -> Result<Repaired> {
        how.of(self.mesh.mesh(), &self.subject())
    }

    /// A solid built anew from cells around the triangles, for what [`ScannedPart::repaired`] refuses
    ///
    /// Edges get as round as the cells are large, and [`Solid::grid_error`] says how far a face may be
    /// off. It closes a hole of any width without a word, so look at [`ScannedPart::faults`] first
    pub fn voxel_repaired(&self, sampling: Sampling, thin: ThinParts) -> Result<Solid> {
        let made = self.mesh.mesh().voxel_repair(sampling.0, thin);
        made.on_grid(&self.subject()).map(Solid::from)
    }

    /// The same bodies with the colors of their faces
    pub fn painted(&self) -> Result<Vec<Painted>> {
        let painted = self.mesh.to_painted();
        let painted = painted.map_err(|e| refused(self.format, e).about(self.subject()))?;
        Ok(painted.into_iter().map(Painted::from).collect())
    }

    fn subject(&self) -> String {
        if self.name.is_empty() {
            self.format.into()
        } else {
            format!("part {} of the {}", self.name, self.format)
        }
    }

    fn damaged(&self, e: ShapeError) -> Fault {
        refused(self.format, e.into()).about(self.subject())
    }
}

/// A name for text files
pub(super) fn name_of(name: &str) -> Result<PartName> {
    name.parse().map_err(|e: files::NameError| {
        Fault::new(FaultCode::BadName, format!("{name:?}"), e.to_string())
            .hint("use one line of up to 60 letters")
    })
}

fn unwritten(format: &str, e: FileError) -> Fault {
    let fault = Fault::new(FaultCode::File, format, e.to_string());
    match e {
        FileError::Empty => fault.hint("write at least one solid"),
        FileError::TooLarge => fault.hint("write the solids into several files"),
        FileError::FlatTriangle | FileError::FoldedTriangles | FileError::TouchingSurfaces => {
            fault.hint("make the part thicker there, or move it closer to the origin")
        }
        FileError::OverBudget(limit) => Fault::of_shape(format, limit.into()),
    }
}

/// The text of an OBJ file in millimeters with an object for each named solid
///
/// The format has no unit, so tell whoever reads it. For a slicer, export the design instead
pub fn write_obj(parts: &[(&str, Solid)]) -> Result<String> {
    let parts: Vec<(PartName, kernel::Solid)> = parts
        .iter()
        .map(|(name, s)| Ok((name_of(name)?, s.kernel().clone())))
        .collect::<Result<_>>()?;
    files::write_obj(&parts).map_err(|e| unwritten("OBJ file", e))
}

/// Solids as one STL file in text form, in millimeters, for tools that do not read the binary form
pub fn write_stl_text(solids: &[Solid], name: &str) -> Result<String> {
    let solids: Vec<kernel::Solid> = solids.iter().map(|s| s.kernel().clone()).collect();
    files::write_stl_text(&solids, &name_of(name)?).map_err(|e| unwritten("STL file", e))
}
