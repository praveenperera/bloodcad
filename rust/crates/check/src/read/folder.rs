//! Folders with a `parts.json`, which says where each mesh belongs

use std::fs::exists;
use std::path::{Component, Path};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::listed::Listed;
use super::{Limits, ReadError, StlError, binary_corners, bytes};
use crate::place::Place;
use crate::point::Point;

/// Why a `parts.json` cannot be used
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PartsError {
    /// Not text
    #[error("parts.json is no text")]
    NoText,
    /// Not the fields that it has to have
    #[error("parts.json does not fit at byte {at}. `check parts FOLDER` says more")]
    Unfit {
        /// Where, in bytes from the start
        at: usize,
        /// What the reader says
        why: String,
    },
    /// Another format, version or unit
    #[error("parts.json is not a version 1 list of printable parts in mm")]
    Format,
    /// Neither one mesh nor bodies
    #[error("{0} has neither one mesh with its sha256 nor bodies in parts.json")]
    NoBodies(String),
    /// A transform that bends the part
    #[error("{0} has an assembly_transform that is not a plain move and turn")]
    Transform(String),
    /// A mesh file that changed after the list was written
    #[error("{0} is not the file that parts.json describes. Make the folder anew")]
    Changed(String),
    /// A mesh file that is not a binary STL file
    #[error("{0} is no binary STL file with triangles")]
    NoMesh(String),
    /// A mesh file elsewhere, which a list has no business to name
    #[error("{0} is not a file inside of the folder")]
    Outside(String),
    /// No parts at all
    #[error("parts.json lists no parts")]
    Empty,
}

/// The fields of `parts.json` that a reader needs to place the parts
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct PartList {
    pub format: String,
    pub version: u64,
    pub unit: String,
    pub bed_mm: Bed,
    pub parts: Vec<PartFile>,
    pub plates: Vec<PlateFile>,
    /// Parts that are not here may only touch
    #[serde(default)]
    pub overlaps: Vec<OverlapFile>,
}

/// Two parts that may be in each other in the finished object, such as a bearing and the bore that it is pressed into
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct OverlapFile {
    pub parts: [String; 2],
    /// The width of the widest ball that may fit into what the two share
    pub at_most_mm: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct Bed {
    pub width: f64,
    pub depth: f64,
}

/// Whether a part prints. A list that says nothing about it only has parts that do
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Role {
    #[default]
    Printed,
    /// Bought or there already, so it is on no plate and only in the assembly
    Reference,
}

/// A part with what `parts.json` says about it. It has either a mesh of its own, or `bodies`
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct PartFile {
    pub id: String,
    #[serde(default)]
    pub role: Role,
    pub mesh: Option<String>,
    pub sha256: Option<String>,
    pub pieces: Option<u64>,
    #[serde(flatten)]
    pub told: Told,
    pub bodies: Option<Vec<BodyFile>>,
    /// Only a part that prints has one
    pub print_transform: Option<Vec<f64>>,
    pub assembly_transform: Vec<f64>,
}

/// Without `pieces`, a body of several ones may have any number, such as the letters of a word
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct BodyFile {
    pub id: String,
    pub mesh: String,
    pub sha256: String,
    pub pieces: Option<u64>,
    #[serde(flatten)]
    pub told: Told,
}

/// The measures that the list gives for a mesh or a part. Each may be left out
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub(crate) struct Told {
    pub triangles: Option<u64>,
    pub volume_mm3: Option<f64>,
    pub low_mm: Option<Corner>,
    pub high_mm: Option<Corner>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(crate) struct Corner {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Corner {
    pub(crate) fn point(self) -> Point {
        Point::new(self.x, self.y, self.z)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct PlateFile {
    pub number: u64,
    pub name: String,
    pub parts: Vec<String>,
    pub smallest_margin_mm: Option<f64>,
}

/// The mesh files of a part
#[derive(Debug)]
pub(crate) enum Files {
    /// One mesh, which is one piece unless the list says otherwise
    One(BodyFile),
    /// Bodies with names of their own, at least one
    Several(Vec<BodyFile>),
}

impl Files {
    pub(crate) fn all(&self) -> &[BodyFile] {
        match self {
            Self::One(b) => std::slice::from_ref(b),
            Self::Several(all) => all,
        }
    }
}

impl PartFile {
    /// The mesh files, or nothing when it has neither one mesh nor bodies, or both
    pub(crate) fn files(&self) -> Option<Files> {
        match (&self.mesh, &self.sha256, &self.bodies) {
            (Some(mesh), Some(sha256), None) => Some(Files::One(BodyFile {
                id: self.id.clone(),
                mesh: mesh.clone(),
                sha256: sha256.clone(),
                // nobody has to say how many pieces a bought part has
                pieces: match self.role {
                    Role::Printed => Some(self.pieces.unwrap_or(1)),
                    Role::Reference => self.pieces,
                },
                told: self.told,
            })),
            (None, None, Some(list)) if !list.is_empty() => Some(Files::Several(list.clone())),
            _ => None,
        }
    }
}

impl PartList {
    pub(crate) fn read(folder: &Path, limits: &Limits) -> Result<Self, ReadError> {
        let data = bytes(&folder.join("parts.json"), limits)?;
        let text = str::from_utf8(&data).map_err(|_| PartsError::NoText)?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        Ok(serde_json::from_str(text).map_err(|e| PartsError::Unfit {
            at: byte_of(text, &e),
            why: e.to_string(),
        })?)
    }

    /// Whether this is the format that is read here
    pub(crate) fn is_known(&self) -> bool {
        self.format == "printable-parts" && self.version == 1 && self.unit == "mm"
    }
}

fn byte_of(text: &str, e: &serde_json::Error) -> usize {
    let before: usize = text
        .split_inclusive('\n')
        .take(e.line().saturating_sub(1))
        .map(str::len)
        .sum();
    before + e.column().saturating_sub(1)
}

/// The bytes of a file that a list names, which has to lie in the folder
pub(crate) fn listed_bytes(
    folder: &Path,
    name: &str,
    limits: &Limits,
) -> Result<Vec<u8>, ReadError> {
    let is_inside = Path::new(name)
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !is_inside || name.is_empty() {
        return Err(PartsError::Outside(name.to_owned()).into());
    }
    bytes(&folder.join(name), limits)
}

/// Twelve numbers as a place, when it only turns and moves
pub(crate) fn rigid(numbers: &[f64]) -> Option<Place> {
    let n: [f64; 12] = numbers.try_into().ok()?;
    let place = Place::from_numbers(n);
    (place.is_rigid() && place.at.is_near()).then_some(place)
}

/// The sum by which a list knows a file
pub(crate) fn digest(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The corners of each triangle of a file that a list names, which is always a binary STL file
pub(crate) fn listed_corners(
    data: &[u8],
    name: &str,
    limits: &Limits,
) -> Result<Vec<[Point; 3]>, ReadError> {
    binary_corners(data, limits).map_err(|why| match why {
        StlError::TooMany(_) => ReadError::Stl {
            name: name.to_owned(),
            why,
        },
        _ => PartsError::NoMesh(name.to_owned()).into(),
    })
}

impl Listed {
    /// All parts of a folder with a `parts.json`, or nothing when there is none
    pub(crate) fn read_all(folder: &Path, limits: &Limits) -> Result<Option<Vec<Self>>, ReadError> {
        let list = folder.join("parts.json");
        if !exists(&list).map_err(|source| ReadError::Io {
            path: list.clone(),
            source,
        })? {
            return Ok(None);
        }
        let list = PartList::read(folder, limits)?;
        if !list.is_known() {
            return Err(PartsError::Format.into());
        }
        if list.parts.is_empty() {
            return Err(PartsError::Empty.into());
        }
        let mut left = Limits { ..*limits };
        list.parts
            .iter()
            .map(|p| Self::read(folder, p, &mut left))
            .collect::<Result<_, _>>()
            .map(Some)
    }

    fn read(folder: &Path, part: &PartFile, left: &mut Limits) -> Result<Self, ReadError> {
        let files = part
            .files()
            .ok_or_else(|| PartsError::NoBodies(part.id.clone()))?;
        let place = rigid(&part.assembly_transform)
            .ok_or_else(|| PartsError::Transform(part.id.clone()))?;
        let mut bodies = Vec::new();
        for b in files.all() {
            let data = listed_bytes(folder, &b.mesh, left)?;
            if digest(&data) != b.sha256 {
                return Err(PartsError::Changed(b.mesh.clone()).into());
            }
            let corners = listed_corners(&data, &b.mesh, left)?;
            left.triangles -= corners.len();
            bodies.push((
                b.id.clone(),
                corners.iter().map(|t| t.map(|p| place.point(p))).collect(),
            ));
        }
        // it prints as it lies in its file, with z up
        Ok(Self {
            name: part.id.clone(),
            bodies,
            up: place.z,
        })
    }
}
