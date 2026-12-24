//! What the reference tests about files, on parts that need no design

mod designs;
mod drawn;
mod folder;
mod listed_steps;
mod lists;
mod mesh;
mod model;
mod moves;
mod overlap;
mod parts;
mod reference;
mod replays;
mod room;
mod save;
mod steps;
mod there;

use std::fmt::Debug;
use std::io::{Cursor, Read};

use bloodcad_kernel::{Affine, BoxPosition, V3, block as solid_block, v3};

use super::extras::Extras;
use super::file::File;
use super::mesh::Mesh;
use super::pose::Pose;
use super::project::{Bed, Body, Part, PartId, Plate, Project};
use crate::fault::{FaultCode, Result};
use crate::filament::Color;

const BLOCK: [[u32; 3]; 12] = [
    [0, 2, 1],
    [0, 3, 2],
    [4, 5, 6],
    [4, 6, 7],
    [0, 1, 5],
    [0, 5, 4],
    [1, 2, 6],
    [1, 6, 5],
    [2, 3, 7],
    [2, 7, 6],
    [3, 0, 4],
    [3, 4, 7],
];

/// The corners of a block, counterclockwise from its lowest corner, first below and then above
fn corners(low: V3, high: V3) -> Vec<V3> {
    let around = [
        (low.x, low.y),
        (high.x, low.y),
        (high.x, high.y),
        (low.x, high.y),
    ];
    let at = |z: f64| around.map(|(x, y)| v3(x, y, z));
    [at(low.z), at(high.z)].concat()
}

/// A block between two corners
fn between(low: V3, high: V3) -> Mesh {
    Mesh::new(&corners(low, high), &BLOCK).unwrap()
}

/// A block that stands on z = 0 around the z axis
fn block(x: f64, y: f64, z: f64) -> Mesh {
    between(v3(-x / 2.0, -y / 2.0, 0.0), v3(x / 2.0, y / 2.0, z))
}

/// Two blocks in one mesh, the first one of 10 mm. `inner` has the corners of the second one
fn two(inner: Vec<V3>, inner_faces: &[[u32; 3]]) -> Result<Mesh> {
    let mut points = corners(v3(0.0, 0.0, 0.0), v3(10.0, 10.0, 10.0));
    points.extend(inner);
    let mut all = BLOCK.to_vec();
    all.extend(inner_faces.iter().map(|t| t.map(|p| p + 8)));
    Mesh::new(&points, &all)
}

/// The same surface, facing the other way
fn reversed(faces: &[[u32; 3]]) -> Vec<[u32; 3]> {
    faces.iter().map(|&[a, b, c]| [a, c, b]).collect()
}

fn said<T>(made: Result<T>) -> String {
    match made {
        Ok(_) => "accepted".into(),
        Err(e) => format!("{}: {}", e.subject, e.reason),
    }
}

fn code<T: Debug>(made: Result<T>) -> FaultCode {
    made.unwrap_err().code
}

fn id(text: &str) -> PartId {
    PartId::new("part", text).unwrap()
}

fn pose(m: Affine) -> Pose {
    Pose::of(m).unwrap()
}

fn moved(x: f64, y: f64, z: f64) -> Pose {
    Pose::moved(x, y, z).unwrap()
}

fn color(text: &str) -> Color {
    text.parse().unwrap()
}

/// A part of one body without a filament
fn part(name: &str, mesh: Mesh, on_plate: Pose) -> Result<Part> {
    let body = Body::new(id(name), mesh, None, 1.try_into().ok());
    of_bodies(name, vec![body], on_plate, Pose::STILL)
}

fn of_bodies(name: &str, bodies: Vec<Body>, on_plate: Pose, in_assembly: Pose) -> Result<Part> {
    Part::new(id(name), bodies, on_plate, in_assembly, Extras::default())
}

fn plate(name: &str, parts: Vec<Part>) -> Plate {
    Plate::new(name, parts).unwrap()
}

fn project(name: &str, bed: (f64, f64), plates: Vec<Plate>) -> Result<Project> {
    Project::new(id(name), Bed::new(bed.0, bed.1)?, plates)
}

/// A base of a chosen width on plate 1, and a lid and a pin on plate 2
fn sample(width: f64) -> Project {
    let base = part("base", block(width, 40.0, 10.0), Pose::STILL).unwrap();
    let body = Body::new(id("lid"), block(width, 40.0, 4.0), None, 1.try_into().ok());
    let turned = pose(Affine::turn_z(90.0));
    let lid = of_bodies("lid", vec![body], turned, moved(0.0, 0.0, 10.0)).unwrap();
    let pin = part("pin-left", block(5.0, 5.0, 20.0), moved(60.0, -30.0, 0.0)).unwrap();
    let plates = vec![
        plate("base", vec![base]),
        plate("lid & \"pin\"", vec![lid, pin]),
    ];
    project("box", (256.0, 200.0), plates).unwrap()
}

fn paths(files: &[File]) -> Vec<&str> {
    files.iter().map(File::path).collect()
}

/// The names of the entries of an archive with their contents
fn entries(file: &File) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file.bytes())).unwrap();
    let all = 0..archive.len();
    all.map(|i| {
        let mut entry = archive.by_index(i).unwrap();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        (entry.name().unwrap().into_owned(), bytes)
    })
    .collect()
}

fn text_in(file: &File, name: &str) -> String {
    let all = entries(file);
    let (_, bytes) = all.into_iter().find(|(n, _)| n == name).unwrap();
    String::from_utf8(bytes).unwrap()
}

const MODEL: &str = "3D/3dmodel.model";
const SETTINGS: &str = "Metadata/model_settings.config";

/// A box with its lowest corner at a place
fn brick(size: V3, low: V3) -> bloodcad_kernel::Solid {
    solid_block(size, BoxPosition::Corner(low)).unwrap()
}
