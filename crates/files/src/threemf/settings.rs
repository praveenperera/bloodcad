//! What somebody chose for single objects in a slicer of the Orca and Bambu family

use super::archive::Archive;
use super::model::MOST_PLACED;
use super::{SLICER_NAMES, name_in, text_of};
use crate::error::{ImportError, ImportErrorKind};
use crate::text::check_length;
use crate::xml::{Element, Step, Walk};

/// An object of a slicer project, with everything that the slicer keeps about it
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlicerObject {
    /// Its name, or empty
    pub name: String,
    /// The other entries by their keys, in the order of the file
    pub settings: Vec<(String, String)>,
    /// The meshes of the object
    pub parts: Vec<SlicerPart>,
}

/// A mesh of an object in a slicer project
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SlicerPart {
    /// Its name, or empty
    pub name: String,
    /// Whether it is material, and no modifier or the like
    pub is_solid: bool,
    /// The other entries by their keys, in the order of the file
    pub settings: Vec<(String, String)>,
}

/// Reads what a project of a slicer of the Orca and Bambu family says about each object, without
/// the shapes. Empty for a 3MF file that says nothing
///
/// Besides settings such as `wall_loops`, this has what the slicer notes for itself, such as
/// `source_file`
pub fn read_slicer_objects(data: &[u8]) -> Result<Vec<SlicerObject>, ImportError> {
    check_length(data)?;
    let mut archive = Archive::open(data)?;
    match archive.read(SLICER_NAMES)? {
        Some(data) => objects(text_of(&data)?).map_err(|e| e.in_file(SLICER_NAMES)),
        None => Ok(Vec::new()),
    }
}

fn objects(text: &str) -> Result<Vec<SlicerObject>, ImportError> {
    let mut all: Vec<SlicerObject> = Vec::new();
    let mut walk = Walk::new(text);
    let mut count = 0;
    loop {
        let e = match walk.next()? {
            Step::Open(e) => e,
            Step::Close { .. } => continue,
            Step::End => return Ok(all),
        };
        let is_object = walk.is_inside(&["config", "object"]);
        let is_part = walk.is_inside(&["config", "object", "part"]);
        if is_object || is_part {
            count += 1;
            if count > MOST_PLACED {
                return Err(e.fault(ImportErrorKind::TooMany { most: MOST_PLACED }));
            }
        }
        if is_object {
            all.push(SlicerObject::default());
            continue;
        }
        let Some(object) = all.last_mut() else {
            continue;
        };
        if is_part {
            object.parts.push(SlicerPart {
                is_solid: e.text("subtype")?.is_none_or(|kind| kind == "normal_part"),
                ..SlicerPart::default()
            });
        } else if walk.is_inside(&["config", "object", "metadata"]) {
            take(&e, &mut object.name, &mut object.settings)?;
        } else if walk.is_inside(&["config", "object", "part", "metadata"])
            && let Some(part) = object.parts.last_mut()
        {
            take(&e, &mut part.name, &mut part.settings)?;
        }
    }
}

/// Takes in an entry, which is the name or a setting
fn take(
    e: &Element<'_>,
    name: &mut String,
    settings: &mut Vec<(String, String)>,
) -> Result<(), ImportError> {
    match e.text("key")? {
        Some(key) if key == "name" => *name = name_in(e, "value")?,
        Some(key) => {
            let value = e.text("value")?.unwrap_or_default();
            settings.push((key.into_owned(), value.into_owned()));
        }
        // such as a count of faces, which has no key
        None => {}
    }
    Ok(())
}
