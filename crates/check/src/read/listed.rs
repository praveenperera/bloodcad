//! All parts of a file or a folder at their places in the finished object

use std::fs::{metadata, read_dir};
use std::path::Path;

use super::{Limits, ReadError, bytes, corners_of, file_name, has_ending, placements, stem};
use crate::mesh::Mesh;
use crate::point::{Point, axis};

/// A part with the meshes of its bodies, all where they belong in the finished object
#[derive(Clone, Debug)]
pub struct Part {
    /// The name in the list of the folder, in a 3MF file, or that of the file
    pub name: String,
    /// At least one. The only body of a part has its name
    pub bodies: Vec<(String, Mesh)>,
}

/// Reads all parts of an STL file, a 3MF file, a folder with `parts.json`, or a folder with a file for each part
pub fn read_parts(path: &Path, limits: &Limits) -> Result<Vec<Part>, ReadError> {
    load(path, limits)?
        .into_iter()
        .map(|l| {
            let mesh = |(name, corners): (String, Vec<[Point; 3]>)| match Mesh::new(&corners) {
                Some(mesh) => Ok((name, mesh)),
                None => Err(ReadError::NoArea(name)),
            };
            Ok(Part {
                bodies: l.bodies.into_iter().map(mesh).collect::<Result<_, _>>()?,
                name: l.name,
            })
        })
        .collect()
}

/// A part at its place in the finished object
pub(crate) struct Listed {
    pub name: String,
    pub bodies: Vec<(String, Vec<[Point; 3]>)>,
    /// Which way is up when it prints
    pub up: Point,
}

/// A part of one mesh, which prints as it lies in its file
pub(crate) fn alone(name: String, corners: Vec<[Point; 3]>) -> Listed {
    Listed {
        bodies: vec![(name.clone(), corners)],
        name,
        up: axis(2),
    }
}

/// The parts of an STL file, a 3MF file, a folder with `parts.json`, or a folder with one of these for each part
pub(crate) fn load(path: &Path, limits: &Limits) -> Result<Vec<Listed>, ReadError> {
    let mut left = *limits;
    let io = |source| ReadError::Io {
        path: path.to_owned(),
        source,
    };
    if !metadata(path).map_err(io)?.is_dir() {
        return load_file(path, &mut left);
    }
    if let Some(all) = Listed::read_all(path, limits)? {
        return Ok(all);
    }
    let mut names = Vec::new();
    for entry in read_dir(path).map_err(io)? {
        names.push(entry.map_err(io)?.file_name());
    }
    let of_kind = |ending: &str| {
        let mut own: Vec<_> = names
            .iter()
            .filter(|n| has_ending(&n.to_string_lossy(), ending))
            .collect();
        own.sort();
        (!own.is_empty()).then_some(own)
    };
    let own = of_kind(".stl")
        .or_else(|| of_kind(".3mf"))
        .ok_or_else(|| ReadError::EmptyFolder(path.to_owned()))?;
    let all: Result<Vec<Vec<Listed>>, ReadError> = own
        .into_iter()
        .map(|n| load_file(&path.join(n), &mut left))
        .collect();
    Ok(all?.into_iter().flatten().collect())
}

/// The parts of one file. What it takes of the limit is gone for the next one
fn load_file(path: &Path, left: &mut Limits) -> Result<Vec<Listed>, ReadError> {
    let data = bytes(path, left)?;
    let name = file_name(path);
    let stem = stem(&name).to_owned();
    let out = if has_ending(&name, ".3mf") {
        // each placed mesh is a part. An object with several of them has a name for all
        placements(&data, left)?
            .into_iter()
            .map(|p| {
                alone(
                    if p.name.is_empty() {
                        stem.clone()
                    } else {
                        p.name
                    },
                    p.corners,
                )
            })
            .collect()
    } else {
        vec![alone(stem, corners_of(&data, &name, left)?)]
    };
    let taken: usize = out
        .iter()
        .flat_map(|l| &l.bodies)
        .map(|(_, corners)| corners.len())
        .sum();
    left.triangles = left.triangles.saturating_sub(taken);
    Ok(out)
}
