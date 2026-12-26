//! Parts on plates, for one bed

use std::collections::HashSet;
use std::num::NonZeroUsize;

use feruscad_kernel::{Bounds, V3};

use super::extras::Extras;
use super::material::{Material, filaments};
use super::mesh::{MOST_DISTANCE, Mesh, Traced, box_of};
use super::overlap::check_apart;
use super::pose::Pose;
use super::tuned::Tuned;
use crate::fault::{Fault, FaultCode, Result};
use crate::filament::Color;
use crate::name::{Name, is_name};
use crate::text::{cut, short};

/// The most parts in a project
pub(super) const MOST_PARTS: usize = 1000;

/// The most plates in a project, which is what OrcaSlicer opens in one file
pub(crate) const MOST_PLATES: usize = 36;

/// The most bodies in a part
pub(super) const MOST_BODIES: usize = 1000;

/// The longest id, in bytes
const LONGEST_ID: usize = 64;

/// How far a part may be off its bed, which leaves room for the rounding in single precision files
const SLACK: f64 = 0.001;

/// The name of a part or body in files, which stays the same when the model changes
///
/// It has the form of a [`Name`], and may be a little longer, as other producers have such ones
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PartId(String);

impl PartId {
    /// Reads the id of a part, or of something else in the words of `what`
    pub(super) fn new(what: &str, text: &str) -> Result<Self> {
        if text.len() > LONGEST_ID || !is_name(text) {
            let subject = format!("{what} \"{}\"", cut(text));
            let reason = "an id has up to 64 lowercase letters, digits and single dashes, and starts with a letter";
            return Err(Fault::new(FaultCode::BadName, subject, reason));
        }
        Ok(Self(text.into()))
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&Name> for PartId {
    fn from(name: &Name) -> Self {
        Self(name.as_str().into())
    }
}

/// Triangles next to each other in the list of a mesh that have another filament than the body
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Faces {
    pub(super) material: Material,
    pub(super) first: usize,
    pub(super) count: usize,
}

impl Faces {
    /// The number after the last one, unless there is none so large
    fn end(&self) -> Option<usize> {
        self.first.checked_add(self.count)
    }
}

/// The material of a part that has one filament, such as raised letters in another color
#[derive(Clone, Debug)]
pub(crate) struct Body {
    pub(super) id: PartId,
    pub(super) mesh: Mesh,
    pub(super) material: Option<Material>,
    pub(super) faces: Vec<Faces>,
    pub(super) pieces: Option<NonZeroUsize>,
}

impl Body {
    /// `mesh` lies where it belongs in the part. Without a material, OrcaSlicer uses the filament
    /// of the part
    ///
    /// `pieces` is how many separate solids the mesh should have, which goes into `parts.json` and
    /// is not looked at here. A check of the files compares it. Without it, one of several bodies
    /// may have any number, and a body that is alone has 1
    pub(crate) fn new(
        id: PartId,
        mesh: Mesh,
        material: Option<Material>,
        pieces: Option<NonZeroUsize>,
    ) -> Self {
        Self {
            id,
            mesh,
            material,
            faces: Vec::new(),
            pieces,
        }
    }

    /// Its name in files
    pub(crate) fn id(&self) -> &str {
        self.id.as_str()
    }

    /// Its triangles, the way it prints
    pub(crate) fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// The slot of its filament, if somebody chose one
    pub(crate) fn slot(&self) -> Option<u32> {
        self.material.as_ref().map(Material::slot)
    }

    /// Checks the faces with a filament of their own, whose numbers count all triangles that the
    /// mesh was made from
    pub(super) fn faced(
        id: PartId,
        read: Traced,
        material: Option<Material>,
        faces: Vec<Faces>,
        pieces: Option<NonZeroUsize>,
    ) -> Result<Self> {
        let refused = |reason| {
            let subject = format!("body \"{}\"", id.as_str());
            Err(Fault::new(FaultCode::BadFile, subject, reason))
        };
        let Traced { mesh, kept, of } = read;
        let mut found = Vec::new();
        let mut last = 0;
        for f in faces {
            let end = f
                .end()
                .filter(|&end| f.count > 0 && f.first >= last && end <= of);
            let Some(end) = end else {
                return refused(
                    "its lists of faces are empty, out of order or longer than its mesh",
                );
            };
            last = end;
            let first = kept.partition_point(|&k| k < f.first);
            let count = kept.partition_point(|&k| k < end) - first;
            if count > 0 {
                found.push(Faces { first, count, ..f });
            }
        }
        // the 3MF standard wants a color for the whole object once a triangle has one
        let has_color = material.as_ref().is_some_and(|m| m.color.is_some())
            && found.iter().all(|f| f.material.color.is_some());
        if !found.is_empty() && !has_color {
            return refused("a body with several filaments needs a color for each");
        }
        Ok(Self {
            id,
            mesh,
            material,
            faces: found,
            pieces,
        })
    }
}

/// One or more bodies that print as one object, with a place on their plate and one in the finished
/// object
#[derive(Clone, Debug)]
pub(crate) struct Part {
    pub(super) id: PartId,
    bodies: Vec<Body>,
    pub(super) on_plate: Pose,
    pub(super) in_assembly: Pose,
    pub(super) extras: Extras,
    /// What somebody chose in the slicer, where the design says nothing
    pub(super) tuned: Tuned,
}

impl Part {
    /// Checks a part of one or more bodies, each with a filament of its own
    ///
    /// The meshes lie the way they print, and the lowest one lies at z = 0. The bodies may touch
    /// and may not overlap. `on_plate` puts the part on its plate, where x = y = 0 is the middle of
    /// the bed. It may turn around the z axis and move sideways. `in_assembly` puts it in its place
    /// in the finished object. Keep the meaning of the meshes' origin when sizes change, since
    /// slicers use it to exchange a mesh in a saved project
    pub(crate) fn new(
        id: PartId,
        bodies: Vec<Body>,
        on_plate: Pose,
        in_assembly: Pose,
        extras: Extras,
    ) -> Result<Self> {
        let part = Self {
            id,
            bodies,
            on_plate,
            in_assembly,
            extras,
            tuned: Tuned::default(),
        };
        let refused = |code, reason: String| Err(Fault::new(code, part.subject(), reason));
        let bodies = &part.bodies;
        if bodies.is_empty() {
            return refused(FaultCode::BadCount, "it has no bodies".into());
        }
        if bodies.len() > MOST_BODIES {
            let reason = format!("it has more than {MOST_BODIES} bodies");
            return refused(FaultCode::TooLarge, reason);
        }
        let mut names = HashSet::new();
        if let Some(twin) = bodies.iter().find(|b| !names.insert(&b.id)) {
            let reason = format!("two of its bodies are called \"{}\"", twin.id.as_str());
            return refused(FaultCode::NameTaken, reason);
        }
        let lows = bodies.iter().map(|b| b.mesh.bounds().low.z);
        let low = lows.fold(f64::INFINITY, f64::min);
        if low.abs() > SLACK {
            let reason = format!("its underside is at z = {} mm in place of 0", short(low));
            return refused(FaultCode::BadPlace, reason);
        }
        // measured on the points, since a turn too small to see still sinks one side of a wide part
        let is_tipped = |p: &V3| (on_plate.apply(*p).z - p.z).abs() > SLACK;
        if bodies.iter().flat_map(|b| &b.mesh.points).any(is_tipped) {
            let reason = "its print transform tips or lifts it off the bed";
            return refused(FaultCode::BadPlace, reason.into());
        }
        check_apart(bodies).map_err(|e| {
            let subject = format!("{}, {}", part.subject(), e.subject);
            e.about(subject)
        })?;
        Ok(part)
    }

    /// The same with settings that somebody chose for it in the slicer
    pub(crate) fn with_tuned(self, tuned: Tuned) -> Self {
        Self { tuned, ..self }
    }

    /// Its name in a message
    pub(super) fn subject(&self) -> String {
        format!("part \"{}\"", self.id.as_str())
    }

    /// Its name in files
    pub(crate) fn id(&self) -> &str {
        self.id.as_str()
    }

    /// The box around all bodies the way they print
    pub(crate) fn bounds(&self) -> Bounds {
        box_of(self.placed_corners(Pose::STILL))
    }

    /// The bodies in order, lying the way they print
    pub(crate) fn bodies(&self) -> &[Body] {
        &self.bodies
    }

    /// All corners of the bodies after a move
    pub(super) fn placed_corners(&self, by: Pose) -> impl Iterator<Item = V3> {
        let points = self.bodies.iter().flat_map(|b| &b.mesh.points);
        points.map(move |&p| by.apply(p))
    }
}

/// A part of the finished object that nobody prints, such as a motor
///
/// It has no plate and no way to print, and its bodies lie where they go in the finished object
#[derive(Clone, Debug)]
pub(crate) struct Reference {
    pub(super) id: PartId,
    bodies: Vec<Body>,
    pub(super) color: Color,
}

impl Reference {
    /// Its bodies may be in each other, as no slicer has to tell them apart. They have no filament, and
    /// nobody says how many pieces each has
    pub(crate) fn new(id: PartId, meshes: Vec<(PartId, Mesh)>, color: Color) -> Result<Self> {
        let bodies = meshes.into_iter();
        let bodies = bodies.map(|(id, mesh)| Body::new(id, mesh, None, None));
        let part = Self {
            id,
            bodies: bodies.collect(),
            color,
        };
        let refused = |code, reason: String| Err(Fault::new(code, part.subject(), reason));
        if part.bodies.is_empty() {
            return refused(FaultCode::BadCount, "it has no bodies".into());
        }
        if part.bodies.len() > MOST_BODIES {
            let reason = format!("it has more than {MOST_BODIES} bodies");
            return refused(FaultCode::TooLarge, reason);
        }
        let mut names = HashSet::new();
        if let Some(twin) = part.bodies.iter().find(|b| !names.insert(&b.id)) {
            let reason = format!("two of its bodies are called \"{}\"", twin.id.as_str());
            return refused(FaultCode::NameTaken, reason);
        }
        Ok(part)
    }

    pub(super) fn subject(&self) -> String {
        format!("part \"{}\"", self.id.as_str())
    }

    /// Its name in files
    pub(crate) fn id(&self) -> &str {
        self.id.as_str()
    }

    /// What all of it looks like
    pub(crate) fn color(&self) -> Color {
        self.color
    }

    /// The bodies in order, where they go in the finished object
    pub(crate) fn bodies(&self) -> &[Body] {
        &self.bodies
    }

    /// The box around all of it in the finished object
    pub(crate) fn bounds(&self) -> Bounds {
        box_of(self.corners())
    }

    /// All corners of the bodies
    pub(super) fn corners(&self) -> impl Iterator<Item = V3> {
        self.bodies.iter().flat_map(|b| &b.mesh.points).copied()
    }
}

/// Two parts that may be in each other in the finished object, such as a bearing and its bore. No others may
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Overlap {
    pub(super) parts: [PartId; 2],
    /// The width of the widest ball that may fit into what the two share, in mm
    pub(super) most: f64,
}

impl Overlap {
    pub(crate) fn new(parts: [PartId; 2], most: f64) -> Result<Self> {
        let own = Self { parts, most };
        if !(most > 0.0 && most <= MOST_DISTANCE) {
            let reason = format!(
                "how deep they may be in each other has to be above 0 mm, and not {} mm",
                short(most)
            );
            return Err(Fault::new(FaultCode::OutOfRange, own.subject(), reason));
        }
        if own.parts[0] == own.parts[1] {
            let reason = "an overlap is between two different parts";
            return Err(Fault::new(FaultCode::BadOptions, own.subject(), reason));
        }
        Ok(own)
    }

    fn subject(&self) -> String {
        let [one, two] = self.parts.each_ref().map(PartId::as_str);
        format!("overlap of \"{one}\" and \"{two}\"")
    }

    /// Whether both are about the same two parts
    fn is_like(&self, other: &Self) -> bool {
        let [one, two] = &other.parts;
        self.parts == other.parts || self.parts.each_ref() == [two, one]
    }
}

/// Parts that print together
#[derive(Clone, Debug)]
pub(crate) struct Plate {
    pub(super) name: String,
    parts: Vec<Part>,
}

/// What a name for people has to be
pub(super) const LABEL_RULE: &str = "a name has 1 to 64 bytes and no control characters";

pub(super) fn is_label(name: &str) -> bool {
    (1..=64).contains(&name.len()) && !name.bytes().any(|b| b.is_ascii_control())
}

impl Plate {
    /// Names a plate and takes its parts, in the order that files list them
    pub(super) fn new(name: &str, parts: Vec<Part>) -> Result<Self> {
        let subject = format!("plate \"{}\"", cut(name));
        if !is_label(name) {
            return Err(Fault::new(FaultCode::BadName, subject, LABEL_RULE));
        }
        if parts.is_empty() {
            return Err(Fault::new(FaultCode::BadCount, subject, "it has no parts"));
        }
        Ok(Self {
            name: name.into(),
            parts,
        })
    }

    /// The same with the names of its parts, or with its number when they take too much room
    pub(crate) fn of_parts(number: usize, parts: Vec<Part>) -> Result<Self> {
        let names: Vec<&str> = parts.iter().map(|p| p.id.as_str()).collect();
        let names = names.join(", ");
        if is_label(&names) {
            Self::new(&names, parts)
        } else {
            Self::new(&format!("plate {number}"), parts)
        }
    }

    /// The parts in order
    pub(crate) fn parts(&self) -> &[Part] {
        &self.parts
    }
}

/// The size of the printer's bed, in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bed {
    pub(super) width: f64,
    pub(super) depth: f64,
}

impl Bed {
    pub(crate) fn new(width: f64, depth: f64) -> Result<Self> {
        let is_size = |x: f64| x > 0.0 && x <= MOST_DISTANCE;
        if is_size(width) && is_size(depth) {
            Ok(Self { width, depth })
        } else {
            let reason = "its width and depth must be above 0 mm";
            Err(Fault::new(FaultCode::OutOfRange, "bed", reason))
        }
    }
}

/// Everything to print, checked and ready to be written. A part belongs to its plate, so it is on
/// exactly one. The parts of the finished object that nobody prints are beside them
///
/// [`Verified`](crate::Verified) makes one for its files, and [`Project::read`] takes that of any
/// folder with a `parts.json`
#[derive(Clone, Debug)]
pub struct Project {
    pub(super) id: PartId,
    pub(super) bed: Bed,
    plates: Vec<Plate>,
    references: Vec<Reference>,
    overlaps: Vec<Overlap>,
    filaments: Vec<Material>,
}

/// Whether a project can have this name, as its file with all plates is named by it
pub(crate) fn is_free_name(id: &str) -> bool {
    id != "assembly" && !id.starts_with("plate-")
}

impl Project {
    /// Checks that part ids are used once, that every part is on the bed and that a filament slot
    /// has one name and color. The first plate is number 1
    ///
    /// `id` names the file with all plates
    pub(crate) fn new(id: PartId, bed: Bed, plates: Vec<Plate>) -> Result<Self> {
        if !is_free_name(id.as_str()) {
            let subject = format!("project \"{}\"", id.as_str());
            let reason = "another file of the project has this name";
            return Err(Fault::new(FaultCode::BadName, subject, reason));
        }
        let refused = |code, reason: String| Err(Fault::new(code, "project", reason));
        if plates.is_empty() {
            return refused(FaultCode::BadCount, "it has no plates".into());
        }
        if plates.len() > MOST_PLATES {
            let reason = format!("it has more than {MOST_PLATES} plates");
            return refused(FaultCode::TooLarge, reason);
        }
        if plates.iter().map(|p| p.parts.len()).sum::<usize>() > MOST_PARTS {
            let reason = format!("it has more than {MOST_PARTS} parts");
            return refused(FaultCode::TooLarge, reason);
        }
        let mut seen = HashSet::new();
        for part in plates.iter().flat_map(Plate::parts) {
            if !seen.insert(&part.id) {
                let reason = "the id is used twice";
                return Err(Fault::new(FaultCode::NameTaken, part.subject(), reason));
            }
            let there = box_of(part.placed_corners(part.on_plate));
            let over_x = there.high.x.max(-there.low.x) - bed.width / 2.0;
            let over_y = there.high.y.max(-there.low.y) - bed.depth / 2.0;
            let over = over_x.max(over_y);
            if over > SLACK {
                let reason = format!("it is {} mm over the edge of the bed", short(over));
                return Err(Fault::new(FaultCode::BadPlace, part.subject(), reason));
            }
        }
        let filaments = filaments(&plates)?;
        Ok(Self {
            id,
            bed,
            plates,
            references: Vec::new(),
            overlaps: Vec::new(),
            filaments,
        })
    }

    /// The same with parts that nobody prints, whose ids are used once too
    pub(crate) fn with_references(self, references: Vec<Reference>) -> Result<Self> {
        if self.parts().count() + references.len() > MOST_PARTS {
            let reason = format!("it has more than {MOST_PARTS} parts");
            return Err(Fault::new(FaultCode::TooLarge, "project", reason));
        }
        let mut seen: HashSet<&PartId> = self.parts().map(|part| &part.id).collect();
        if let Some(twin) = references.iter().find(|part| !seen.insert(&part.id)) {
            let reason = "the id is used twice";
            return Err(Fault::new(FaultCode::NameTaken, twin.subject(), reason));
        }
        Ok(Self { references, ..self })
    }

    /// The same with the parts that may be in each other in the finished object. Each two are named once
    pub(crate) fn with_overlaps(self, overlaps: Vec<Overlap>) -> Result<Self> {
        let ids: HashSet<&PartId> = {
            let printed = self.parts().map(|part| &part.id);
            printed.chain(self.references.iter().map(|part| &part.id))
        }
        .collect();
        for (i, own) in overlaps.iter().enumerate() {
            if let Some(strange) = own.parts.iter().find(|id| !ids.contains(id)) {
                let reason = format!("there is no part \"{}\"", strange.as_str());
                return Err(Fault::new(FaultCode::UnknownPart, own.subject(), reason));
            }
            if overlaps[..i].iter().any(|other| own.is_like(other)) {
                let reason = "it is listed twice";
                return Err(Fault::new(FaultCode::NameTaken, own.subject(), reason));
            }
        }
        Ok(Self { overlaps, ..self })
    }

    /// Its name, which the file with all plates has too
    pub fn name(&self) -> &str {
        self.id.as_str()
    }

    /// The plates in order
    pub(crate) fn plates(&self) -> &[Plate] {
        &self.plates
    }

    /// The parts of the finished object that nobody prints, in order
    pub(crate) fn references(&self) -> &[Reference] {
        &self.references
    }

    /// The parts that may be in each other in the finished object
    pub(super) fn overlaps(&self) -> &[Overlap] {
        &self.overlaps
    }

    /// The filaments of all bodies by slot
    pub(crate) fn filaments(&self) -> &[Material] {
        &self.filaments
    }

    /// The parts of all plates in order
    pub(super) fn parts(&self) -> impl Iterator<Item = &Part> {
        self.plates.iter().flat_map(Plate::parts)
    }
}
