//! Parts in 3MF files

mod archive;
mod build;
mod model;
mod names;
mod settings;

use std::collections::HashMap;
use std::num::NonZeroU8;
use std::str::from_utf8;
use std::sync::Arc;

use feruscad_kernel::Color;

use crate::colored::ColoredMesh;
use crate::error::{ImportError, ImportErrorKind};
use crate::text::{check_length, without_mark};
use crate::xml::{Element, Step, Walk};

use archive::Archive;
use build::Build;
use model::{Model, Reference, Room};
use names::Names;

pub use settings::{SlicerObject, SlicerPart, read_slicer_objects};

/// Most bytes in a name or path. Every placed mesh has its name, so a long one would fill the
/// memory
const LONGEST_NAME: usize = 1000;
/// The file in which slicers of the Orca and Bambu family keep names and filaments
const SLICER_NAMES: &str = "Metadata/model_settings.config";

/// What a 3MF file places on the bed
#[derive(Clone, Debug, PartialEq)]
pub struct ThreeMf {
    /// Every placed mesh, in the order of the build
    pub parts: Vec<ThreeMfPart>,
    /// Placed meshes that are no solid material, such as supports and the modifiers of a slicer, or
    /// that have no triangles
    pub skipped: usize,
}

/// One placed mesh of a 3MF file, in millimeters and at its place on the bed
///
/// Strokes that someone painted in a slicer are not read
#[derive(Clone, Debug, PartialEq)]
pub struct ThreeMfPart {
    /// The name in the file, or empty
    pub name: String,
    /// Which object of the build it belongs to, from 0. An object may have several meshes
    pub object: usize,
    /// The color of the largest area. How much light goes through is left out
    pub color: Option<Color>,
    /// The name of its material, if its color comes from a list that has names
    pub material: Option<String>,
    /// The number of its filament, from 1 to 32, if a slicer of the Orca and Bambu family can read
    /// one
    pub slot: Option<NonZeroU8>,
    /// Its triangles
    pub mesh: ColoredMesh,
}

/// Reads a 3MF file: units, names, colors, filament slots and the place of every object
///
/// Reads the files of slicers that keep each mesh in a file of its own too. Fails when an extension
/// that the file requires is unknown, since part of the shape would be lost
pub fn read_threemf(data: &[u8]) -> Result<ThreeMf, ImportError> {
    check_length(data)?;
    let mut archive = Archive::open(data)?;
    let start = start_of(&mut archive)?;
    let models = models(&mut archive, &start)?;
    let names = match archive.read(SLICER_NAMES)? {
        Some(data) => Names::read(text_of(&data)?).map_err(|e| e.in_file(SLICER_NAMES))?,
        None => Names::default(),
    };
    Build::new(&models, &names).place_all(&start)
}

/// Every model file that the first one leads to
fn models(
    archive: &mut Archive<'_>,
    start: &Arc<str>,
) -> Result<HashMap<Arc<str>, Model>, ImportError> {
    let mut models = HashMap::new();
    let mut room = Room::default();
    let missing = ImportErrorKind::Missing;
    let mut waiting = vec![(start.clone(), ImportError::from(missing))];
    while let Some((path, not_there)) = waiting.pop() {
        if models.contains_key(&path) {
            continue;
        }
        let data = archive.read(&path)?.ok_or(not_there)?;
        let model = text_of(&data)
            .and_then(|text| Model::read(text, &path, &mut room))
            .map_err(|e| e.in_file(&path))?;
        let fault = |r: &Reference| missing.on_line(r.line).in_file(&path);
        let others = model.references().filter(|r| !models.contains_key(&r.file));
        waiting.extend(others.map(|r| (r.file.clone(), fault(r))));
        models.insert(path, model);
    }
    Ok(models)
}

/// The path of the main model, which the list of relationships names
fn start_of(archive: &mut Archive<'_>) -> Result<Arc<str>, ImportError> {
    const LIST: &str = "_rels/.rels";
    let named = match archive.read(LIST)? {
        Some(data) => text_of(&data)
            .and_then(target)
            .map_err(|e| e.in_file(LIST))?,
        None => None,
    };
    Ok(named.unwrap_or_else(|| "3D/3dmodel.model".into()))
}

/// The target of the relationship with a model
fn target(text: &str) -> Result<Option<Arc<str>>, ImportError> {
    let mut walk = Walk::new(text);
    loop {
        match walk.next()? {
            Step::Open(e) => {
                let kind = e.text("Type")?;
                if kind.is_some_and(|kind| kind.ends_with("/3dmodel"))
                    && let Some(path) = e.text("Target")?
                {
                    return Ok(Some(path_in_archive(&path)));
                }
            }
            Step::Close { .. } => {}
            Step::End => return Ok(None),
        }
    }
}

/// Paths in a package begin with a slash, and names in its archive do not
fn path_in_archive(path: &str) -> Arc<str> {
    path.strip_prefix('/').unwrap_or(path).into()
}

/// The text of an XML file, which is UTF-8 here
fn text_of(data: &[u8]) -> Result<&str, ImportError> {
    let data = without_mark(data);
    from_utf8(data).map_err(|e| {
        let before = &data[..e.valid_up_to()];
        let line = 1 + before.iter().filter(|&&b| b == b'\n').count();
        ImportErrorKind::BadSyntax.on_line(line)
    })
}

/// The text of an attribute that names something, or nothing
fn name_in(e: &Element<'_>, key: &str) -> Result<String, ImportError> {
    let text = e.text(key)?.unwrap_or_default();
    if text.len() > LONGEST_NAME {
        let (bytes, most) = (text.len(), LONGEST_NAME);
        return Err(e.fault(ImportErrorKind::TooLong { bytes, most }));
    }
    Ok(text.trim().to_owned())
}
