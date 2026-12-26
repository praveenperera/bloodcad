//! The list `parts.json`, and the STL files that it names
//!
//! Any program that has parts can write such a folder, and any that prints can read it, so the
//! list says no more than what a 3MF file needs

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::disk::{hash, read_limited, shown, why};
use super::extras::Extras;
use super::file::{File, is_plain_path};
use super::material::Material;
use super::mesh::{MOST_TRIANGLES, Traced};
use super::pose::Pose;
use super::project::{
    Bed, Body, Faces, MOST_BODIES, MOST_PARTS, Overlap, Part, PartId, Plate, Project, Reference,
};
use super::stl::{HEAD, TRIANGLE};
use super::tuned::Asked;
use crate::fault::{Fault, FaultCode, Result};
use crate::json::pretty;
use crate::part::{Brim, Supports};
use crate::text::cut;
use feruscad_units::Length;

const FORMAT: &str = "printable-parts";
const UNIT: &str = "mm";

/// The most bytes in `parts.json`
const MOST_BYTES: usize = 4_000_000;

/// The most triangles in all meshes that one `parts.json` names
const MOST_ALL_TRIANGLES: usize = 5_000_000;

/// The fields that tell whether the rest can be read
#[derive(Deserialize)]
struct RawKind {
    format: String,
    version: u64,
    unit: String,
}

#[derive(Serialize, Deserialize)]
struct RawBed {
    width: f64,
    depth: f64,
}

#[derive(Serialize, Deserialize)]
struct RawMaterial {
    slot: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<String>,
}

/// Triangles of the mesh with another filament than the body, by their place in its file
#[derive(Serialize, Deserialize)]
struct RawFaces {
    material: RawMaterial,
    first: u64,
    count: u64,
}

#[derive(Serialize, Deserialize)]
pub(super) struct RawBody {
    pub(super) id: String,
    #[serde(flatten)]
    pub(super) mesh: RawMesh,
}

/// What a part of one body and each of several bodies have
///
/// `assembled_mesh` is for people and their tools, and no reader here takes it, since it follows
/// from the mesh and `assembly_transform`
#[derive(Default, Serialize, Deserialize)]
pub(super) struct RawMesh {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) mesh: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) sha256: Option<String>,
    /// Left out for the 1 of a part with one body
    #[serde(skip_serializing_if = "Option::is_none")]
    pieces: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    assembled_mesh: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    material: Option<RawMaterial>,
    #[serde(skip_serializing_if = "Option::is_none")]
    faces: Option<Vec<RawFaces>>,
}

impl RawMesh {
    /// Whether it says nothing that a file is read by
    fn is_unsaid(&self) -> bool {
        let Self {
            mesh,
            sha256,
            pieces,
            assembled_mesh: _,
            material,
            faces,
        } = self;
        mesh.is_none()
            && sha256.is_none()
            && pieces.is_none()
            && material.is_none()
            && faces.is_none()
    }
}

/// Whether a part prints. A list that says nothing about it only has parts that do
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum RawRole {
    #[default]
    Printed,
    Reference,
}

/// How many parts of each role the design has, or the project if no design is known
#[derive(Serialize, Deserialize)]
struct RawCounts {
    printed: usize,
    reference: usize,
}

/// A part has either a mesh of its own, or bodies
///
/// One that nobody prints is on no plate and has no `print_transform`. Its mesh is the one in the
/// finished object, so its `assembly_transform` moves nothing
#[derive(Serialize, Deserialize)]
struct RawPart {
    id: String,
    #[serde(default)]
    role: RawRole,
    /// What a part that nobody prints looks like. The others have the colors of their materials
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<String>,
    #[serde(flatten)]
    mesh: RawMesh,
    #[serde(skip_serializing_if = "Option::is_none")]
    bodies: Option<Vec<RawBody>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    supports: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    brim: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    brim_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    print_transform: Option<Vec<f64>>,
    assembly_transform: Vec<f64>,
}

#[derive(Serialize, Deserialize)]
struct RawPlate {
    number: u64,
    name: String,
    parts: Vec<String>,
}

/// Two parts that may be in each other in the finished object, as a fit asks for it. Any other two may only
/// touch, so whoever checks the files needs this to tell a press fit from a mistake
#[derive(Serialize, Deserialize)]
struct RawOverlap {
    parts: [String; 2],
    /// The width of the widest ball that may fit into what the two share
    at_most_mm: f64,
}

/// The fields of the list that count. A reader skips all others
#[derive(Serialize, Deserialize)]
struct RawProject {
    format: String,
    version: u64,
    model: Option<String>,
    unit: String,
    bed_mm: RawBed,
    /// For people and their tools, as a reader counts the parts itself
    #[serde(skip_serializing_if = "Option::is_none")]
    part_counts: Option<RawCounts>,
    parts: Vec<RawPart>,
    plates: Vec<RawPlate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    overlaps: Vec<RawOverlap>,
}

/// How many triangles the meshes of a list may still have
pub(super) struct Room(pub(super) usize);

impl Room {
    fn take(&mut self, count: usize, subject: impl Into<String>) -> Result<()> {
        let Some(left) = self.0.checked_sub(count) else {
            let reason = format!("its meshes have more than {MOST_ALL_TRIANGLES} triangles");
            return Err(Fault::new(FaultCode::TooLarge, subject, reason));
        };
        self.0 = left;
        Ok(())
    }
}

impl Project {
    /// Writes `parts.json` and `parts/<part>.stl`, which [`Project::read`] reads back as the same
    /// project, and `assembled/<part>.stl`, which has the same part where it goes in the finished
    /// object. Parts that nobody prints are only in `assembled/`
    ///
    /// The bodies of a part with several ones are in `parts/<part>.<body>.stl`. Fails with
    /// [`FaultCode::TooLarge`] when [`Project::read`] would refuse the files for their size
    pub fn parts_files(&self) -> Result<Vec<File>> {
        self.parts_files_with_printed_count(self.parts().count())
    }

    /// Writes a design's manifest with one count per printed part, including split parts
    pub(crate) fn parts_files_with_printed_count(&self, printed: usize) -> Result<Vec<File>> {
        let subject = format!("project \"{}\"", self.name());
        let mut room = Room(MOST_ALL_TRIANGLES);
        let (mut files, mut finished) = (Vec::new(), Vec::new());
        let mut parts = Vec::new();
        for part in self.parts() {
            let mut bodies = Vec::new();
            for body in part.bodies() {
                room.take(body.mesh.triangles.len(), &subject)?;
                let name = file_name(&part.id, part.bodies(), body);
                let (mesh, assembled) = (format!("parts/{name}"), format!("assembled/{name}"));
                let there = body.mesh.placed(part.in_assembly).map_err(|e| {
                    let reason = format!("in its place in the finished object, {}", e.reason);
                    Fault::new(e.code, part.subject(), reason)
                })?;
                finished.push(File::new(&assembled, there.to_stl())?);
                let stl = body.mesh.to_stl();
                bodies.push(RawBody::new(body, &mesh, hash(&stl), assembled));
                files.push(File::new(mesh, stl)?);
            }
            parts.push(RawPart::new(part, bodies));
        }
        for part in self.references() {
            let mut bodies = Vec::new();
            for body in part.bodies() {
                room.take(body.mesh.triangles.len(), &subject)?;
                let path = format!("assembled/{}", file_name(&part.id, part.bodies(), body));
                let stl = body.mesh.to_stl();
                bodies.push(RawBody::new(body, &path, hash(&stl), path.clone()));
                finished.push(File::new(path, stl)?);
            }
            parts.push(RawPart::reference(part, bodies));
        }
        let plates = self.plates().iter().enumerate();
        let raw = RawProject {
            format: FORMAT.into(),
            version: 1,
            model: Some(self.name().into()),
            unit: UNIT.into(),
            bed_mm: RawBed {
                width: self.bed.width,
                depth: self.bed.depth,
            },
            part_counts: Some(RawCounts {
                printed,
                reference: self.references().len(),
            }),
            parts,
            plates: plates.map(|(i, plate)| RawPlate::new(i, plate)).collect(),
            overlaps: self.overlaps().iter().map(RawOverlap::of).collect(),
        };
        let text = pretty(&raw).map_err(|e| {
            Fault::new(
                FaultCode::BadFile,
                &subject,
                format!("its list has no text: {e}"),
            )
        })?;
        if text.len() > MOST_BYTES {
            let size = text.len();
            let reason = format!(
                "its parts.json would have {size} bytes, and at most {MOST_BYTES} are accepted"
            );
            return Err(Fault::new(FaultCode::TooLarge, subject, reason));
        }
        files.append(&mut finished);
        files.push(File::new("parts.json", text.into_bytes())?);
        Ok(files)
    }

    /// Reads a `parts.json` of any producer, and the STL files that it names, which must be in its
    /// folder
    ///
    /// The meshes are checked and measured here, so what the file says about them beyond its
    /// required fields is skipped
    pub fn read(path: &Path) -> Result<Self> {
        let broken = |reason: String| Fault::new(FaultCode::BadFile, shown(path), reason);
        let bytes = read_limited(path, MOST_BYTES)?;
        let text = str::from_utf8(&bytes)
            .map_err(|e| broken(format!("byte {} is not UTF-8 text", e.valid_up_to())))?;
        // a later version may have other fields, so its version comes first
        let kind: RawKind = decoded(path, text)?;
        if kind.format != FORMAT {
            let found = cut(&kind.format);
            let reason = format!("its format is \"{found}\" in place of \"{FORMAT}\"");
            return Err(broken(reason));
        }
        if kind.version != 1 {
            let found = kind.version;
            let reason = format!("its version is {found}, and only 1 is supported");
            return Err(broken(reason));
        }
        if kind.unit != UNIT {
            let found = cut(&kind.unit);
            let reason = format!("its unit is \"{found}\" in place of \"{UNIT}\"");
            return Err(broken(reason));
        }
        let raw: RawProject = decoded(path, text)?;
        if raw.parts.len() > MOST_PARTS {
            let reason = format!("it has more than {MOST_PARTS} parts");
            return Err(Fault::new(FaultCode::TooLarge, shown(path), reason));
        }
        // a path without a folder is in the current one
        let folder = path.parent().filter(|f| !f.as_os_str().is_empty());
        let folder = folder.unwrap_or(Path::new("."));
        let order: Vec<String> = raw.parts.iter().map(|p| p.id.clone()).collect();
        let mut left: HashMap<String, Part> = HashMap::new();
        let mut room = Room(MOST_ALL_TRIANGLES);
        let mut references: Vec<Reference> = Vec::new();
        for r in raw.parts {
            let name = r.id.clone();
            let id = PartId::new("part", &name)?;
            if left.contains_key(&name) || references.iter().any(|p| p.id == id) {
                let reason = "the id is used twice";
                return Err(Fault::new(FaultCode::NameTaken, named(&name), reason));
            }
            match r.role {
                RawRole::Printed => {
                    left.insert(name, read_part(folder, id, r, &mut room)?);
                }
                RawRole::Reference => references.push(read_reference(folder, id, r, &mut room)?),
            }
        }
        let mut plates = Vec::new();
        for (i, r) in raw.plates.into_iter().enumerate() {
            let number = i + 1;
            if r.number != number as u64 {
                let found = r.number;
                let reason = format!("plate {found} is listed where plate {number} belongs");
                return Err(broken(reason));
            }
            let mut parts = Vec::new();
            for id in &r.parts {
                let Some(part) = left.remove(id) else {
                    let reason = if references.iter().any(|p| p.id() == id) {
                        "it is on a plate, and a reference part is not printed".into()
                    } else if order.contains(id) {
                        "it is on two plates".into()
                    } else {
                        format!("plate {number} names it, but it is not in the list of parts")
                    };
                    return Err(Fault::new(FaultCode::BadFile, named(id), reason));
                };
                parts.push(part);
            }
            plates.push(Plate::new(&r.name, parts)?);
        }
        if let Some(stray) = order.iter().find(|id| left.contains_key(*id)) {
            let reason = "it is on no plate";
            return Err(Fault::new(FaultCode::BadFile, named(stray), reason));
        }
        let name = raw.model.as_deref().unwrap_or("project");
        let id = PartId::new("project", name)?;
        let bed = Bed::new(raw.bed_mm.width, raw.bed_mm.depth)?;
        let overlaps = raw.overlaps.into_iter().map(RawOverlap::checked);
        Self::new(id, bed, plates)?
            .with_references(references)?
            .with_overlaps(overlaps.collect::<Result<_>>()?)
    }
}

/// The name of the STL file of a body
fn file_name(part: &PartId, bodies: &[Body], body: &Body) -> String {
    match bodies {
        [_] => format!("{}.stl", part.as_str()),
        _ => format!("{}.{}.stl", part.as_str(), body.id.as_str()),
    }
}

fn named(id: &str) -> String {
    format!("part \"{}\"", cut(id))
}

impl RawMaterial {
    fn of(m: &Material) -> Self {
        Self {
            slot: m.slot.into(),
            name: m.name.clone(),
            color: m.color.map(|c| c.to_string()),
        }
    }

    /// The error tells which slot, color or name is wrong, as its caller only knows the body
    fn checked(self) -> Result<Material> {
        let color = self.color.map(|text| text.parse()).transpose();
        let checked = color.and_then(|color| Material::new(self.slot, self.name, color));
        checked.map_err(|e| {
            let reason = format!("{}: {}", e.subject, e.reason);
            Fault::new(e.code, e.subject.clone(), reason)
        })
    }
}

impl RawBody {
    fn new(body: &Body, mesh: &str, sha256: String, assembled: String) -> Self {
        let faces = body.faces.iter().map(|f| RawFaces {
            material: RawMaterial::of(&f.material),
            first: f.first as u64,
            count: f.count as u64,
        });
        let faces: Vec<RawFaces> = faces.collect();
        Self {
            id: body.id.as_str().into(),
            mesh: RawMesh {
                mesh: Some(mesh.into()),
                sha256: Some(sha256),
                pieces: body.pieces.map(|n| n.get() as u64),
                assembled_mesh: Some(assembled),
                material: body.material.as_ref().map(RawMaterial::of),
                faces: (!faces.is_empty()).then_some(faces),
            },
        }
    }
}

impl RawPart {
    /// The mesh of a part with one body, or the list of its bodies. One with a name of its own needs a
    /// list, even alone
    fn meshes(id: &PartId, mut bodies: Vec<RawBody>) -> (RawMesh, Option<Vec<RawBody>>) {
        if !matches!(&bodies[..], [b] if b.id == id.as_str()) {
            return (RawMesh::default(), Some(bodies));
        }
        let mut mesh = bodies.remove(0).mesh;
        mesh.pieces = mesh.pieces.filter(|&n| n != 1);
        (mesh, None)
    }

    fn reference(part: &Reference, bodies: Vec<RawBody>) -> Self {
        let (mesh, bodies) = Self::meshes(&part.id, bodies);
        Self {
            id: part.id.as_str().into(),
            role: RawRole::Reference,
            color: Some(part.color.to_string()),
            mesh,
            bodies,
            supports: None,
            brim: None,
            brim_mm: None,
            print_transform: None,
            assembly_transform: Pose::STILL.numbers().into(),
        }
    }

    fn new(part: &Part, bodies: Vec<RawBody>) -> Self {
        let supports = part.extras.supports().map(Supports::as_str);
        let (brim, brim_mm) = part.extras.brim().map(Brim::told).unzip();
        let (mesh, bodies) = Self::meshes(&part.id, bodies);
        Self {
            id: part.id.as_str().into(),
            role: RawRole::Printed,
            color: None,
            mesh,
            bodies,
            supports: supports.map(Into::into),
            brim: brim.map(Into::into),
            brim_mm: brim_mm.flatten(),
            print_transform: Some(part.on_plate.numbers().into()),
            assembly_transform: part.in_assembly.numbers().into(),
        }
    }
}

impl RawOverlap {
    fn of(own: &Overlap) -> Self {
        Self {
            parts: own.parts.each_ref().map(|id| id.as_str().into()),
            at_most_mm: own.most,
        }
    }

    fn checked(self) -> Result<Overlap> {
        let [one, two] = self.parts;
        let parts = [PartId::new("part", &one)?, PartId::new("part", &two)?];
        Overlap::new(parts, self.at_most_mm)
    }
}

impl RawPlate {
    fn new(place: usize, plate: &Plate) -> Self {
        let parts = plate.parts().iter();
        Self {
            number: place as u64 + 1,
            name: plate.name.clone(),
            parts: parts.map(|p| p.id.as_str().into()).collect(),
        }
    }
}

fn read_part(folder: &Path, id: PartId, mut r: RawPart, room: &mut Room) -> Result<Part> {
    let name = named(id.as_str());
    let refused = |reason: &str| Err(Fault::new(FaultCode::BadFile, &name, reason));
    let extras = read_extras(&name, &r);
    if r.color.is_some() {
        return refused("it prints, so its color belongs to its material");
    }
    let Some(print_transform) = r.print_transform.take() else {
        return refused("it prints, and it has no print_transform");
    };
    let bodies = read_bodies(folder, &id, r.mesh, r.bodies, Some(1), room)?;
    let on_plate = read_pose(&name, "print_transform", &print_transform)?;
    let in_assembly = read_pose(&name, "assembly_transform", &r.assembly_transform)?;
    Part::new(id, bodies, on_plate, in_assembly, extras?)
}

/// Reads a part that nobody prints. What only a part that prints has is refused, as it would be lost
fn read_reference(folder: &Path, id: PartId, r: RawPart, room: &mut Room) -> Result<Reference> {
    let name = named(id.as_str());
    let refused = |reason: &str| Err(Fault::new(FaultCode::BadFile, &name, reason));
    let is_printed = r.print_transform.is_some() || r.supports.is_some() || r.brim.is_some();
    if is_printed || r.brim_mm.is_some() {
        return refused("it is a reference part, which has no print_transform, supports or brim");
    }
    let Some(color) = r.color else {
        return refused("it is a reference part, and it has no color");
    };
    let color = color.parse().map_err(|e: Fault| e.about(&name))?;
    let place = read_pose(&name, "assembly_transform", &r.assembly_transform)?;
    let mut meshes = Vec::new();
    for body in read_bodies(folder, &id, r.mesh, r.bodies, None, room)? {
        if body.pieces.is_some() {
            return refused("it is a reference part, and nobody says how many pieces that has");
        }
        if body.material.is_some() || !body.faces.is_empty() {
            return refused("it is a reference part, which has no filament");
        }
        let there = body.mesh.placed(place).map_err(|e| e.about(&name))?;
        meshes.push((body.id, there));
    }
    Reference::new(id, meshes, color)
}

/// Reads the mesh of a part, or those of its bodies. `pieces` is how many a mesh alone has when the list
/// does not say it
fn read_bodies(
    folder: &Path,
    id: &PartId,
    mut mesh: RawMesh,
    bodies: Option<Vec<RawBody>>,
    pieces: Option<u64>,
    room: &mut Room,
) -> Result<Vec<Body>> {
    let name = named(id.as_str());
    let refused = |code, reason: &str| Err(Fault::new(code, &name, reason));
    match bodies {
        None => {
            mesh.pieces = mesh.pieces.or(pieces);
            let alone = RawBody {
                id: id.as_str().into(),
                mesh,
            };
            Ok(vec![
                read_body(folder, &name, alone, room).map_err(|e| e.about(&name))?,
            ])
        }
        Some(list) if mesh.is_unsaid() => {
            if list.len() > MOST_BODIES {
                let reason = format!("there are more than {MOST_BODIES} bodies");
                return refused(FaultCode::TooLarge, &reason);
            }
            let read = |body: RawBody| {
                let subject = format!("{name}, body \"{}\"", cut(&body.id));
                read_body(folder, &name, body, room).map_err(|e| e.about(subject))
            };
            list.into_iter().map(read).collect()
        }
        Some(_) => refused(FaultCode::BadFile, MESH_RULE),
    }
}

const MESH_RULE: &str = "a part has either mesh and sha256, or bodies that have them";

/// What the files in a folder ask of the slicer, by part. Empty for a folder whose list nobody can
/// read, as then nothing is known about it
pub(crate) fn asked_in(folder: &Path) -> BTreeMap<String, Asked> {
    let path = folder.join("parts.json");
    let read = || -> Result<RawProject> {
        let bytes = read_limited(&path, MOST_BYTES)?;
        decoded(&path, &String::from_utf8_lossy(&bytes))
    };
    let parts = read().map_or_else(|_| Vec::new(), |raw| raw.parts);
    let slot = |mesh: &RawMesh| mesh.material.as_ref().map(|m| m.slot);
    let asked = parts.iter().map(|part| {
        let bodies = part.bodies.iter().flatten();
        let own = Asked {
            extras: read_extras(&part.id, part).unwrap_or_default(),
            slot: slot(&part.mesh),
            bodies: bodies.map(|b| (b.id.clone(), slot(&b.mesh))).collect(),
        };
        (part.id.clone(), own)
    });
    asked.collect()
}

/// A word that nobody knows is refused, since a part without its supports fails on the printer
fn read_extras(name: &str, r: &RawPart) -> Result<Extras> {
    let refused = |reason: String| Err(Fault::new(FaultCode::BadFile, name, reason));
    let supports = match r.supports.as_deref() {
        None => None,
        Some("everywhere") => Some(Supports::Everywhere),
        Some("from-bed") => Some(Supports::FromBed),
        Some("off") => Some(Supports::Off),
        Some(other) => {
            return refused(format!(
                "supports is \"{}\" in place of everywhere, from-bed or off",
                cut(other)
            ));
        }
    };
    let brim = match (r.brim.as_deref(), r.brim_mm) {
        (None, None) => None,
        (Some("auto"), None) => Some(Brim::Auto),
        (Some("off"), None) => Some(Brim::Off),
        (Some("width"), Some(mm)) => Some(Brim::Width(Length::mm(mm))),
        _ => {
            return refused("brim is auto or off, or it is width together with brim_mm".into());
        }
    };
    Extras::new(supports, brim).or_else(|e| refused(e.reason.clone()))
}

/// Reads the mesh of a body. `part` names the part that it is in
pub(super) fn read_body(folder: &Path, part: &str, r: RawBody, room: &mut Room) -> Result<Body> {
    let refused = |code, reason: String| Err(Fault::new(code, "mesh", reason));
    let RawMesh {
        mesh: Some(mesh),
        sha256: Some(sha256),
        pieces,
        assembled_mesh: _,
        material,
        faces,
    } = r.mesh
    else {
        return refused(FaultCode::BadFile, MESH_RULE.into());
    };
    if !is_plain_path(&mesh) {
        let reason = format!(
            "\"{}\" is not a plain path inside the folder of parts.json",
            cut(&mesh)
        );
        return refused(FaultCode::BadFile, reason);
    }
    let path = folder.join(&mesh);
    // a link in the folder may lead out of it
    let ends = fs::canonicalize(&path).and_then(|end| Ok((end, fs::canonicalize(folder)?)));
    let (end, inside) = ends.map_err(|e| {
        let reason = format!("{mesh}: could not read it: {}", why(&e));
        Fault::new(FaultCode::File, "mesh", reason)
    })?;
    if !end.starts_with(inside) {
        let reason = format!("{mesh} leads out of the folder of parts.json");
        return refused(FaultCode::BadFile, reason);
    }
    let bytes = read_limited(&path, HEAD + TRIANGLE * MOST_TRIANGLES)
        .map_err(|e| Fault::new(e.code, "mesh", format!("{mesh}: {}", e.reason)))?;
    if hash(&bytes) != sha256 {
        let reason = format!(
            "{mesh} does not have the stated sha256. The run that wrote it may have been cut short"
        );
        return refused(FaultCode::BadFile, reason);
    }
    // before the mesh is made, so that a long list of bodies cannot fill the memory
    room.take(bytes.len().saturating_sub(HEAD) / TRIANGLE, "mesh")?;
    let material = material.map(RawMaterial::checked).transpose()?;
    let faces = faces.unwrap_or_default().into_iter().map(RawFaces::checked);
    let faces = faces.collect::<Result<Vec<Faces>>>()?;
    let id = PartId::new("body", &r.id)?;
    let pieces = pieces.map(|n| usize::try_from(n).ok().and_then(NonZeroUsize::new).ok_or(n));
    let pieces = pieces.transpose().map_err(|n| {
        let reason = format!(
            "the mesh of its body \"{}\" should have {n} pieces, and needs at least 1",
            id.as_str()
        );
        Fault::new(FaultCode::BadFile, part, reason)
    })?;
    Body::faced(id, Traced::read_stl(&bytes)?, material, faces, pieces)
}

impl RawFaces {
    /// A number that no list can have becomes one that is refused with the lists that are out of
    /// order
    fn checked(self) -> Result<Faces> {
        let number = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
        Ok(Faces {
            material: self.material.checked()?,
            first: number(self.first),
            count: number(self.count),
        })
    }
}

fn read_pose(name: &str, field: &str, numbers: &[f64]) -> Result<Pose> {
    let refused = |reason: String| Fault::new(FaultCode::BadPlace, name, reason);
    let twelve = <[f64; 12]>::try_from(numbers).map_err(|_| {
        let count = numbers.len();
        refused(format!("{field} has {count} numbers in place of 12"))
    })?;
    Pose::new(twelve).map_err(|e| refused(format!("{field} is refused: {}", e.reason)))
}

fn decoded<T: DeserializeOwned>(path: &Path, text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| {
        Fault::new(
            FaultCode::BadFile,
            shown(path),
            format!("it is not such a list: {e}"),
        )
    })
}
