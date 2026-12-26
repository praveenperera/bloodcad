//! Reads files that nobody vouches for. What comes out has been checked once and as a whole

mod folder;
mod listed;
mod stl;
mod threemf;

use std::fs::{File, metadata};
use std::io::Read as _;
use std::path::{Path, PathBuf};

pub use folder::PartsError;
pub(crate) use folder::{
    Corner, Files, PartFile, PartList, Role, Told, digest, listed_bytes, listed_corners, rigid,
};
pub(crate) use listed::{Listed, alone, load};
pub use listed::{Part, read_parts};
pub use stl::StlError;
pub(crate) use threemf::Placement;
pub use threemf::{Body, Item, Material, Plate, Project, Settings, ThreeMfError};

use crate::mesh::Mesh;

/// How much of a file is read, so that no file can fill the memory or keep the program busy for ever
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The most bytes of a file, and of all that a 3MF file unpacks to
    pub bytes: u64,
    /// The most triangles of all meshes, each counted as often as the file places it
    ///
    /// Each certificate separation witness can also visit at most three times this many corners,
    /// counting repeat visits by different planes.
    pub triangles: usize,
    /// The most objects of a 3MF file inside each other
    pub depth: usize,
    /// The most elements of an XML file inside each other
    pub nesting: usize,
}

impl Limits {
    /// 1.5 GB and 30 million triangles, which is all that such a binary STL file holds
    pub const USUAL: Self = Self {
        bytes: 1_500_000_000,
        triangles: 30_000_000,
        depth: 40,
        nesting: 256,
    };
}

/// Why nothing can be said about a file
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    /// The file or folder cannot be opened or read
    #[error("cannot read {}", path.display())]
    Io {
        /// The file or folder
        path: PathBuf,
        /// What the system says
        source: std::io::Error,
    },
    /// The file is larger than the limit
    #[error("{} has more than {limit} bytes, the most that is read", path.display())]
    TooLarge {
        /// The file
        path: PathBuf,
        /// The limit in bytes
        limit: u64,
    },
    /// An STL file that does not hold a mesh
    #[error("{name} {why}")]
    Stl {
        /// The name of the file
        name: String,
        /// What is wrong with it
        why: StlError,
    },
    /// A 3MF file that does not hold placed meshes
    #[error(transparent)]
    ThreeMf(#[from] ThreeMfError),
    /// A folder whose `parts.json` cannot be used
    #[error(transparent)]
    Parts(#[from] PartsError),
    /// A folder without anything to measure
    #[error("{} has no parts.json, and no STL or 3MF files", .0.display())]
    EmptyFolder(PathBuf),
    /// A mesh of which nothing is left without the triangles that are lines
    #[error("{0} has a mesh without any area")]
    NoArea(String),
}

/// A mesh with its name in the file
#[derive(Clone, Debug)]
pub struct NamedMesh {
    /// The name in a 3MF file, or that of the file
    pub name: String,
    /// The item of the build of a 3MF file that it belongs to. Meshes of one item are bodies of one part
    pub item: usize,
    /// The mesh where it lies, in mm
    pub mesh: Mesh,
}

/// Reads an STL file in either form, or the placed meshes of a 3MF file
pub fn read_file(path: &Path, limits: &Limits) -> Result<Vec<NamedMesh>, ReadError> {
    let data = bytes(path, limits)?;
    let name = file_name(path);
    read_bytes(&data, &name, limits)
}

/// Reads the bytes of a file with this name. Its ending tells a 3MF file from an STL file
pub fn read_bytes(data: &[u8], name: &str, limits: &Limits) -> Result<Vec<NamedMesh>, ReadError> {
    let stem = stem(name);
    if has_ending(name, ".3mf") {
        return placements(data, limits)?
            .into_iter()
            .map(|p| {
                let name = if p.name.is_empty() {
                    stem.to_owned()
                } else {
                    p.name
                };
                match Mesh::new(&p.corners) {
                    Some(mesh) => Ok(NamedMesh {
                        name,
                        item: p.item,
                        mesh,
                    }),
                    None => Err(ReadError::NoArea(name)),
                }
            })
            .collect();
    }
    let corners = corners_of(data, name, limits)?;
    let mesh = Mesh::new(&corners).ok_or_else(|| ReadError::Stl {
        name: name.to_owned(),
        why: StlError::Empty,
    })?;
    Ok(vec![NamedMesh {
        name: stem.to_owned(),
        item: 0,
        mesh,
    }])
}

/// Reads all that a slicer finds in a 3MF file, supports and modifiers included
pub fn read_project(path: &Path, limits: &Limits) -> Result<Project, ReadError> {
    threemf::read_project(&bytes(path, limits)?, limits)
}

/// The corners of each triangle of an STL file in either form
pub(crate) fn corners_of(
    data: &[u8],
    name: &str,
    limits: &Limits,
) -> Result<Vec<[crate::Point; 3]>, ReadError> {
    stl::read(data, limits.triangles).map_err(|why| ReadError::Stl {
        name: name.to_owned(),
        why,
    })
}

/// The corners of each triangle of a binary STL file
pub(crate) fn binary_corners(
    data: &[u8],
    limits: &Limits,
) -> Result<Vec<[crate::Point; 3]>, StlError> {
    stl::binary(data, limits.triangles)
}

/// The placed meshes of a 3MF file
pub(crate) fn placements(data: &[u8], limits: &Limits) -> Result<Vec<Placement>, ReadError> {
    Ok(threemf::read(data, limits)?)
}

/// All bytes of a file that is no larger than the limit
pub(crate) fn bytes(path: &Path, limits: &Limits) -> Result<Vec<u8>, ReadError> {
    let io = |source| ReadError::Io {
        path: path.to_owned(),
        source,
    };
    let too_large = || ReadError::TooLarge {
        path: path.to_owned(),
        limit: limits.bytes,
    };
    let about = metadata(path).map_err(io)?;
    if about.len() > limits.bytes {
        return Err(too_large());
    }
    let mut out = Vec::with_capacity(usize::try_from(about.len()).unwrap_or(0));
    // a pipe or a file that grows tells no length beforehand
    File::open(path)
        .map_err(io)?
        .take(limits.bytes.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(io)?;
    if out.len() as u64 > limits.bytes {
        Err(too_large())
    } else {
        Ok(out)
    }
}

/// Whether a name ends like this, in capitals or small letters, with something before it
pub(crate) fn has_ending(name: &str, ending: &str) -> bool {
    let (name, ending) = (name.as_bytes(), ending.as_bytes());
    name.len() > ending.len() && name[name.len() - ending.len()..].eq_ignore_ascii_case(ending)
}

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn stem(name: &str) -> &str {
    name.rfind('.').map_or(name, |dot| &name[..dot])
}
