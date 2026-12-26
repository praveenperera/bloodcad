//! Checks a folder of named parts with nothing but its files, the way another program would read it

use std::path::Path;

use rustc_hash::FxHashSet;

use crate::mesh::{Mesh, STEPS};
use crate::overlap::{Owner, ROUNDING, SHARED, Solid, clashes, clashes_beyond, touching};
use crate::place::Place;
use crate::point::{Bounds, Point};
use crate::read::{
    Corner, Files, Limits, PartFile, PartList, ReadError, Role, Told, digest, listed_bytes,
    listed_corners, rigid,
};
use crate::report::{Fault, InsideOut, Verdict};
use crate::text::{fixed, plain, spot_fixed};

/// What was found out about a folder of parts
#[derive(Clone, Debug)]
pub struct PartsReport {
    /// What there is, one line for each thing
    pub notes: Vec<String>,
    /// What is wrong, one line for each thing. Nothing is wrong when it is empty
    pub faults: Vec<String>,
}

impl PartsReport {
    /// Whether everything holds that the list says and that a slicer needs
    pub fn is_sound(&self) -> bool {
        self.faults.is_empty()
    }
}

/// The size of one mesh, or of all bodies of a part
#[derive(Clone, Copy)]
struct Measures {
    triangles: u64,
    volume: f64,
    area: f64,
    bounds: Bounds,
}

impl Measures {
    fn join(self, other: Self) -> Self {
        Self {
            triangles: self.triangles + other.triangles,
            volume: self.volume + other.volume,
            area: self.area + other.area,
            bounds: self.bounds.join(other.bounds),
        }
    }

    /// What the list says about a mesh or a whole part and does not hold
    fn differences(&self, told: &Told) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(n) = told.triangles.filter(|&n| n != self.triangles) {
            out.push(format!("has {} triangles, not {n}", self.triangles));
        }
        // rounding moves each face a little, and the volume by that times the area
        let slack =
            ROUNDING + self.area * self.bounds.low.len().max(self.bounds.high.len()) / STEPS;
        if let Some(v) = told
            .volume_mm3
            .filter(|v| !is_within(v - self.volume, slack))
        {
            out.push(format!(
                "has {} mm3, not {}",
                fixed(self.volume, 4),
                plain(v)
            ));
        }
        for (name, told, got) in [
            ("lowest", told.low_mm, self.bounds.low),
            ("highest", told.high_mm, self.bounds.high),
        ] {
            if let Some(Corner { x, y, z }) =
                told.filter(|c| !is_within((c.point() - got).reach(), ROUNDING))
            {
                let told = [x, y, z].map(plain).join(", ");
                out.push(format!(
                    "has its {name} corner at {}, not {told}",
                    spot_fixed(got, 4)
                ));
            }
        }
        out
    }
}

/// Whether a difference is small. One that is not a number is not
fn is_within(off: f64, slack: f64) -> bool {
    off.abs() <= slack
}

/// A part whose files were read and whose places are plain
struct Placed<'a> {
    part: &'a PartFile,
    bodies: Vec<Mesh>,
    /// None for a part that nobody prints
    on_plate: Option<Place>,
    in_place: Place,
}

/// How deep two parts may be in each other in the finished object, by their places in the list
struct MayOverlap {
    parts: [usize; 2],
    most: f64,
}

/// Checks the meshes of a folder with a `parts.json`, what the list says about them, the plates and the assembly
///
/// An error means that a file cannot be read at all, and nothing is known then
pub fn check_parts(folder: &Path, limits: &Limits) -> Result<PartsReport, ReadError> {
    let list = PartList::read(folder, limits)?;
    let mut out = PartsReport {
        notes: Vec::new(),
        faults: Vec::new(),
    };
    if !list.is_known() {
        out.faults
            .push("not a version 1 list of printable parts in mm".to_owned());
        return Ok(out);
    }
    if list.parts.is_empty() {
        out.faults.push("the list has no parts".to_owned());
        return Ok(out);
    }

    let mut names: FxHashSet<&str> = FxHashSet::default();
    let mut placed = Vec::new();
    let mut left = *limits;
    for part in &list.parts {
        if !names.insert(&part.id) {
            out.faults.push(format!("{} is listed twice", part.id));
        }
        placed.extend(out.part(folder, part, &mut left)?);
    }
    if !out.is_sound() {
        return Ok(out);
    }
    // the plates show the same parts again, so they have as much for themselves
    out.plates(folder, &list, &placed, *limits)?;
    let overlaps = out.overlaps(&list, &placed);
    out.assembly(&placed, &overlaps);
    Ok(out)
}

impl PartsReport {
    /// Everything about one part by itself. Nothing comes back when it cannot be placed, which is a fault then
    fn part<'a>(
        &mut self,
        folder: &Path,
        part: &'a PartFile,
        left: &mut Limits,
    ) -> Result<Option<Placed<'a>>, ReadError> {
        let id = &part.id;
        let is_printed = part.role == Role::Printed;
        let mut plain_place = |numbers: &[f64]| {
            let place = rigid(numbers);
            if place.is_none() {
                self.faults.push(format!(
                    "{id} has a transform that is not a plain move and turn"
                ));
            }
            place
        };
        let on_plate = part.print_transform.as_deref().map(&mut plain_place);
        let in_place = plain_place(&part.assembly_transform);
        if on_plate.is_some() != is_printed {
            self.faults.push(if is_printed {
                format!("{id} prints, and it has no print_transform")
            } else {
                format!("{id} is a reference part, which has no print_transform")
            });
        }
        let Some(files) = part.files() else {
            self.faults.push(format!(
                "{id} has neither one mesh with its sha256 nor bodies"
            ));
            return Ok(None);
        };
        let is_several = matches!(files, Files::Several(_));
        if is_several && part.pieces.is_some() {
            self.faults.push(format!(
                "{id} lists `pieces` beside its bodies, each of which has a number of its own"
            ));
        }

        let mut whole: Option<Measures> = None;
        let mut bodies = Vec::new();
        let mut ids: FxHashSet<&str> = FxHashSet::default();
        for b in files.all() {
            let name = if is_several {
                format!("{id}.{}", b.id)
            } else {
                id.clone()
            };
            if !ids.insert(&b.id) {
                self.faults.push(format!("{name} is listed twice"));
            }
            let data = listed_bytes(folder, &b.mesh, left)?;
            if digest(&data) != b.sha256 {
                self.faults.push(format!(
                    "{} is not the file that parts.json describes",
                    b.mesh
                ));
            }
            let corners = listed_corners(&data, &b.mesh, left)?;
            left.triangles -= corners.len();
            let mesh = Mesh::new(&corners).ok_or_else(|| ReadError::NoArea(b.mesh.clone()))?;
            let r = mesh.report();
            // the pieces of such a body can be counted, and what is wrong with them is told below
            let faults = r.faults();
            let is_upset = |f: &Fault| matches!(f, Fault::InsideOut(InsideOut::Pieces(_)));
            let shared = faults.iter().find(|f| matches!(f, Fault::Shared(_)));
            let is_countable = faults
                .iter()
                .all(|f| is_upset(f) || matches!(f, Fault::Shared(_)));
            match r.verdict() {
                Verdict::Faulty(all) if !is_countable => {
                    let all: Vec<String> = all.iter().map(ToString::to_string).collect();
                    self.faults
                        .push(format!("{name} is not a clean solid: {}", all.join(", ")));
                }
                Verdict::NotChecked(why) => self
                    .faults
                    .push(format!("{name} was not checked, as {why}")),
                Verdict::Clean(_) | Verdict::Faulty(_) => {
                    let pieces = r.pieces as u64;
                    if !is_several && pieces > 1 {
                        self.notes.push(format!("{name}: {pieces} separate pieces"));
                    }
                    if let Some(told) = b.pieces.filter(|&told| told != pieces) {
                        let why = if is_several || part.pieces.is_some() {
                            ""
                        } else {
                            ", which leaving out `pieces` means"
                        };
                        let noun = if pieces == 1 { "piece" } else { "pieces" };
                        self.faults.push(format!(
                            "{name} has {pieces} separate {noun}, and parts.json lists {told}{why}"
                        ));
                    }
                    if faults.iter().any(is_upset) || !mesh.is_nested() {
                        self.faults.push(format!(
                            "{name} has a piece that is inside out or inside another one"
                        ));
                    } else if let Some(shared) = shared {
                        self.faults
                            .push(format!("{name} is not a clean solid: {shared}"));
                    }
                }
            }
            let size = Measures {
                triangles: r.triangles as u64,
                volume: r.sum,
                area: mesh.area(),
                bounds: r.bounds,
            };
            self.faults.extend(
                size.differences(&b.told)
                    .into_iter()
                    .map(|w| format!("{name} {w}")),
            );
            whole = Some(whole.map_or(size, |w| w.join(size)));
            bodies.push(mesh);
        }
        if let Some(size) = whole {
            if is_printed && size.bounds.low.z.abs() > ROUNDING {
                self.faults.push(format!("{id} does not lie at z = 0"));
            }
            if is_several {
                self.faults.extend(
                    size.differences(&part.told)
                        .into_iter()
                        .map(|w| format!("{id} {w}")),
                );
            }
        }
        let solids: Vec<Solid> = bodies
            .iter()
            .map(|m| Solid::new(m.clone(), Owner::Nobody))
            .collect();
        let files = files.all();
        // the bodies of a bought part may be in each other, as no slicer has to tell them apart
        let shared = if is_printed {
            clashes(&solids, SHARED)
        } else {
            Vec::new()
        };
        for (i, j) in shared {
            self.faults.push(format!(
                "{id}.{} and {id}.{} share material",
                files[i].id, files[j].id
            ));
        }
        if is_several {
            let names: Vec<&str> = files.iter().map(|b| b.id.as_str()).collect();
            let names = if names.len() > 9 {
                String::new()
            } else {
                format!(", {}", names.join(", "))
            };
            self.notes
                .push(format!("{id}: {} bodies{names}", bodies.len()));
        }
        let on_plate = on_plate.flatten();
        if is_printed && on_plate.is_none() {
            return Ok(None);
        }
        Ok(in_place.map(|in_place| Placed {
            part,
            bodies,
            on_plate: on_plate.filter(|_| is_printed),
            in_place,
        }))
    }

    /// Every part rests on one plate, which has room for it
    fn plates(
        &mut self,
        folder: &Path,
        list: &PartList,
        parts: &[Placed],
        mut left: Limits,
    ) -> Result<(), ReadError> {
        let mut seen: FxHashSet<&str> = FxHashSet::default();
        for plate in &list.plates {
            let number = plate.number;
            let mut together: Vec<Solid> = Vec::new();
            for (owner, id) in plate.parts.iter().enumerate() {
                match parts.iter().find(|p| p.part.id == *id) {
                    Some(Placed {
                        part,
                        on_plate: None,
                        ..
                    }) => self.faults.push(format!(
                        "plate {number} has {}, which is a reference part and not printed",
                        part.id
                    )),
                    Some(
                        p @ Placed {
                            on_plate: Some(on_plate),
                            ..
                        },
                    ) => {
                        let place = |q| on_plate.point(q);
                        let here = p.bodies.iter();
                        let here: Vec<Solid> = here
                            .map(|m| Solid::moved(m, place, Owner::Part(owner)))
                            .collect();
                        let lowest = here
                            .iter()
                            .map(|s| s.bounds().low.z)
                            .fold(f64::INFINITY, f64::min);
                        // each part has to rest on the bed, as another one can hide it from the plate as a whole
                        if lowest.abs() > ROUNDING {
                            self.faults
                                .push(format!("{id} does not lie on plate {number}"));
                        }
                        together.extend(here);
                    }
                    None => self
                        .faults
                        .push(format!("plate {number} names {id}, which is not a part")),
                }
                if !seen.insert(id) {
                    self.faults.push(format!("{id} is placed twice"));
                }
            }
            if together.is_empty() {
                self.faults.push(format!("plate {number} is empty"));
                continue;
            }
            if !clashes(&together, 0.0).is_empty() || touching(&together) {
                self.faults
                    .push(format!("parts on plate {number} touch or overlap"));
            }
            let b = together
                .iter()
                .fold(Bounds::NOTHING, |all, s| all.join(s.bounds()));
            let (w, d) = (list.bed_mm.width / 2.0, list.bed_mm.depth / 2.0);
            let margin = (w + b.low.x)
                .min(w - b.high.x)
                .min(d + b.low.y)
                .min(d - b.high.y);
            if margin <= 0.0 || margin.is_nan() {
                self.faults.push(format!("plate {number} runs off the bed"));
            }
            if let Some(told) = plate
                .smallest_margin_mm
                .filter(|told| (margin - told).abs() > ROUNDING)
            {
                self.faults.push(format!(
                    "plate {number} has a margin of {} mm, not {}",
                    plain(margin),
                    plain(told)
                ));
            }
            self.printed_plate(folder, &plate.name, &together, &mut left)?;
            self.notes.push(format!(
                "plate {number}: {}, smallest margin {} mm",
                plate.parts.join(", "),
                fixed(margin, 4)
            ));
        }
        let printed = parts.iter().filter(|p| p.on_plate.is_some());
        for p in printed.filter(|p| !seen.contains(p.part.id.as_str())) {
            self.faults.push(format!("{} is on no plate", p.part.id));
        }
        Ok(())
    }

    /// Compares the file of a whole plate, if there is one, with its parts
    fn printed_plate(
        &mut self,
        folder: &Path,
        name: &str,
        together: &[Solid],
        left: &mut Limits,
    ) -> Result<(), ReadError> {
        let file = format!("print/{name}.stl");
        let data = match listed_bytes(folder, &file, left) {
            Err(ReadError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(());
            }
            data => data?,
        };
        let no_area = || ReadError::NoArea(file.clone());
        let corners = listed_corners(&data, &file, left)?;
        left.triangles -= corners.len();
        let other = Mesh::new(&corners).ok_or_else(no_area)?;
        let bed: Vec<[Point; 3]> = together.iter().flat_map(|s| s.mesh.faces()).collect();
        let bed = Mesh::new(&bed).ok_or_else(no_area)?;
        match bed
            .deviation(&other, 2.0)
            .and_then(|there| Ok(there.largest.max(other.deviation(&bed, 2.0)?.largest)))
        {
            Ok(off) if off <= ROUNDING => {}
            Ok(off) => self.faults.push(format!(
                "{name}.stl differs from its named parts by {} mm",
                plain(off)
            )),
            Err(why) => self.faults.push(format!(
                "{name}.stl was not compared with its named parts, as {why}"
            )),
        }
        Ok(())
    }

    /// The overlaps that the list allows, each between two parts of it and said once
    fn overlaps(&mut self, list: &PartList, parts: &[Placed]) -> Vec<MayOverlap> {
        let mut out: Vec<MayOverlap> = Vec::new();
        for own in &list.overlaps {
            let [one, two] = &own.parts;
            let pair = format!("{one} and {two}");
            let place = |id: &String| parts.iter().position(|p| p.part.id == *id);
            let (Some(a), Some(b)) = (place(one), place(two)) else {
                self.faults
                    .push(format!("the overlap of {pair} names what is not a part"));
                continue;
            };
            let is_same = |other: &MayOverlap| other.parts == [a, b] || other.parts == [b, a];
            if a == b {
                self.faults
                    .push(format!("the overlap of {pair} is about one part"));
            } else if out.iter().any(is_same) {
                self.faults
                    .push(format!("the overlap of {pair} is listed twice"));
            } else if own.at_most_mm > 0.0 && own.at_most_mm.is_finite() {
                out.push(MayOverlap {
                    parts: [a, b],
                    most: own.at_most_mm,
                });
            } else {
                self.faults.push(format!(
                    "the overlap of {pair} is {} mm, which is no depth",
                    plain(own.at_most_mm)
                ));
            }
        }
        out
    }

    /// No two parts share material, but for those that may, and those not more than they may
    fn assembly(&mut self, parts: &[Placed], overlaps: &[MayOverlap]) {
        let together: Vec<Solid> = parts
            .iter()
            .enumerate()
            .flat_map(|(i, p)| {
                p.bodies
                    .iter()
                    .map(move |m| Solid::moved(m, |q| p.in_place.point(q), Owner::Part(i)))
            })
            .collect();
        let size = together
            .iter()
            .fold(Bounds::NOTHING, |all, s| all.join(s.bounds()))
            .size();
        let of = |a: Owner, b: Owner| {
            let mut all = overlaps.iter();
            all.find(|own| {
                let [one, two] = own.parts.map(Owner::Part);
                (one, two) == (a, b) || (one, two) == (b, a)
            })
        };
        let found = clashes_beyond(&together, |a, b| of(a, b).map_or(0.0, |own| own.most));
        let pairs = found.iter().map(|&(i, j)| {
            of(together[i].owner, together[j].owner).map(|own| {
                let [one, two] = own.parts.map(|i| &parts[i].part.id);
                let most = plain(own.most);
                format!(
                    "{one} and {two} are in each other by more than the {most} mm that they may"
                )
            })
        });
        for fault in pairs {
            let fault = fault.unwrap_or_else(|| "parts overlap in the assembly".to_owned());
            // parts of several bodies meet in several places
            if !self.faults.contains(&fault) {
                self.faults.push(fault);
            }
        }
        for own in overlaps {
            let [one, two] = own.parts.map(|i| &parts[i].part.id);
            let most = plain(own.most);
            self.notes
                .push(format!("{one} and {two} may be {most} mm in each other"));
        }
        self.notes.push(format!(
            "assembly: {} x {} x {} mm",
            fixed(size.x, 2),
            fixed(size.y, 2),
            fixed(size.z, 2)
        ));
    }
}
