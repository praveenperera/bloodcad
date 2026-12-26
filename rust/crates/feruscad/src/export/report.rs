//! The report of a design as a file, for programs that look at a folder later

use feruscad_kernel as kernel;
use feruscad_units::{Quantity, Unit};
use serde::Serialize;

use crate::fault::{Fault, FaultCode, InStep, Result};
use crate::input::{Input, InputValue};
use crate::json::pretty;
use crate::name::Name;
use crate::part::{Brim, Part, PartRole, Supports};
use crate::piece::{PrintedPiece, measure_walls};
use crate::point::Point3;
use crate::print::{Body, File, Listed, Project};
use crate::printer::Printer;
use crate::report::{Answer, Limits, Note, Report};
use crate::text::{settled, tidy};
use crate::verify::Verified;
use crate::walls::Walls;

pub(super) const PATH: &str = "report.json";

pub(super) const FORMAT: &str = "feruscad-report";

/// Accepted alongside [`FORMAT`] when reading pre-rename export folders
pub(super) const LEGACY_FORMAT: &str = "bloodcad-report";

pub(super) const VERSION: u64 = 1;

/// The most bytes in a report that is read back
pub(super) const MOST_BYTES: usize = 64_000_000;

/// The text of a file that says what was checked, by the digest of the design
#[derive(Serialize)]
struct RawReport<'a> {
    format: &'static str,
    version: u64,
    design: &'a str,
    digest: String,
    /// All other files of the export
    files: Vec<Listed>,
    inputs: Vec<RawInput<'a>>,
    printer: RawPrinter<'a>,
    /// Those that the design chose, by slot
    filaments: Vec<RawFilament<'a>>,
    /// How many parts the design has of each role. A split part counts once here, and `parts` has each of
    /// its pieces
    part_counts: RawCounts,
    /// Everything that prints in the order of the files, and then the parts that nobody prints
    parts: Vec<RawEntry<'a>>,
    answers: Vec<RawAnswer<'a>>,
    /// The answers that somebody went on without
    exceptions: &'a [String],
    notes: Vec<RawNote<'a>>,
}

#[derive(Serialize)]
struct RawInput<'a> {
    name: &'a str,
    /// How to read the value: quantity, count, switch, choice, text or file
    kind: &'static str,
    /// As somebody could type it. The path for a file
    value: String,
    /// The number of a quantity or a count, with its unit
    number: Option<RawNumber>,
    /// What a file held
    file: Option<RawFile<'a>>,
    /// Whether it is what the input has when nobody chooses
    is_default: bool,
}

#[derive(Serialize)]
struct RawFile<'a> {
    sha256: &'a str,
    bytes: u64,
}

/// Where the numbers of the fits and allowances come from
#[derive(Serialize)]
struct RawPrinter<'a> {
    name: Option<&'a str>,
    values: Vec<RawSetting>,
}

#[derive(Serialize)]
struct RawSetting {
    name: String,
    mm: f64,
    from: &'static str,
}

#[derive(Serialize)]
struct RawFilament<'a> {
    slot: u32,
    name: Option<&'a str>,
    color: Option<String>,
}

#[derive(Serialize)]
struct RawCounts {
    printed: usize,
    reference: usize,
}

/// Its `role` tells the two apart
#[derive(Serialize)]
#[serde(untagged)]
enum RawEntry<'a> {
    Printed(RawPart<'a>),
    Reference(RawReference<'a>),
}

/// A part that nobody prints, so it has no plate, no filament and no walls to look at
#[derive(Serialize)]
struct RawReference<'a> {
    id: &'a str,
    role: &'static str,
    plate: Option<usize>,
    color: String,
    /// Of the box around it in the finished object
    size_mm: [f64; 3],
    volume_mm3: f64,
    triangles: usize,
    bodies: Vec<RawBody<'a>>,
}

#[derive(Serialize)]
struct RawPart<'a> {
    id: &'a str,
    role: &'static str,
    plate: usize,
    size_mm: [f64; 3],
    volume_mm3: f64,
    triangles: usize,
    /// The filament slots of its bodies. One without a filament counts as slot 1
    slots: Vec<u32>,
    /// How much narrower the first layer is on each side
    first_layer_relief_mm: Option<f64>,
    /// What the files ask of the slicer. Null leaves it to the settings there
    supports: Option<&'static str>,
    brim: Option<&'static str>,
    brim_mm: Option<f64>,
    walls: RawWalls<'a>,
    bodies: Vec<RawBody<'a>>,
}

/// The places are on the part the way it prints, before it moves to its place on a plate. For a part
/// with a relief they are about its shape without that
#[derive(Serialize)]
struct RawWalls<'a> {
    /// Without it, both places are null and say nothing about the walls
    is_known: bool,
    /// Why it is not known
    reason: Option<&'a str>,
    /// Null when it is known that no two faces make a wall
    thinnest: Option<RawWall>,
    /// Null when it is known that there is none
    sharp_edge_at_mm: Option<[f64; 3]>,
}

#[derive(Serialize)]
struct RawWall {
    size_mm: f64,
    at_mm: [f64; 3],
}

#[derive(Serialize)]
struct RawBody<'a> {
    id: &'a str,
    slot: Option<u32>,
    /// Those of its faces that have another one
    #[serde(skip_serializing_if = "Vec::is_empty")]
    face_slots: Vec<u32>,
    volume_mm3: f64,
    triangles: usize,
}

#[derive(Serialize)]
struct RawAnswer<'a> {
    id: String,
    subject: &'static str,
    parts: Vec<&'a str>,
    verdict: &'static str,
    /// Whether it holds and somebody should look at it
    is_warning: bool,
    is_excepted: bool,
    measured: Option<RawQuantity>,
    at_least: Option<RawQuantity>,
    at_most: Option<RawQuantity>,
    /// In the coordinates that its text speaks of
    place_mm: Option<[f64; 3]>,
    text: &'a str,
    assumptions: &'a [String],
    /// Only an answer about strength has these
    #[serde(skip_serializing_if = "Option::is_none")]
    strength: Option<RawStrength<'a>>,
}

#[derive(Serialize)]
struct RawStrength<'a> {
    /// As the profile names it, which may be another name than that of the slot
    filament: &'a str,
    /// What to know about it, which changes no verdict
    warnings: &'a [String],
    evidence: &'a [String],
    gaps: &'a [String],
}

#[derive(Serialize)]
struct RawQuantity {
    value: f64,
    unit: String,
}

/// Either a measured quantity or an exact whole count, so integers above 2^53 keep all their bits
#[derive(Serialize)]
#[serde(untagged)]
enum RawNumber {
    Quantity(RawQuantity),
    Count { value: i64, unit: &'static str },
}

#[derive(Serialize)]
struct RawNote<'a> {
    part: Option<&'a str>,
    text: &'a str,
}

impl From<Quantity> for RawQuantity {
    fn from(q: Quantity) -> Self {
        // always the same unit for a kind, as a program reads this. The value of a unit without a
        // name may be far below six decimals, so none is rounded
        match Unit::of(q.dimension).next() {
            Some(unit) => Self {
                value: unit.count(q.value),
                unit: unit.symbol.into(),
            },
            None => Self {
                value: q.value,
                unit: q.dimension.stored_unit(),
            },
        }
    }
}

/// The report beside the other files of an export
pub(super) fn file(
    verified: &Verified,
    report: &Report,
    project: &Project,
    others: &[File],
) -> Result<File> {
    let design = verified.design();
    let raw = RawReport {
        format: FORMAT,
        version: VERSION,
        design: design.name().as_str(),
        digest: report.digest.to_string(),
        files: others.iter().map(Listed::of).collect(),
        inputs: design.inputs().iter().map(input).collect(),
        printer: printer(design.printer()),
        filaments: filaments(project),
        part_counts: counts(design.parts()),
        parts: parts(project, verified.pieces())?,
        answers: report
            .answers
            .iter()
            .map(|a| answer(a, report.is_excepted(a)))
            .collect(),
        exceptions: &report.exceptions,
        notes: report.notes.iter().map(note).collect(),
    };
    let text = pretty(&raw)
        .map_err(|e| Fault::new(FaultCode::BadFile, PATH, format!("it has no text: {e}")))?;
    File::new(PATH, text.into_bytes())
}

fn input(input: &Input) -> RawInput<'_> {
    let value = input.value();
    let number = match value {
        InputValue::Quantity(quantity) => Some(RawNumber::Quantity((*quantity).into())),
        InputValue::Count(count) => Some(RawNumber::Count {
            value: *count,
            unit: "1",
        }),
        _ => None,
    };
    let file = match value {
        InputValue::File(file) => Some(RawFile {
            sha256: file.sha256(),
            bytes: file.bytes(),
        }),
        _ => None,
    };
    RawInput {
        name: input.name(),
        kind: value.kind(),
        value: value.to_string(),
        number,
        file,
        is_default: input.is_default(),
    }
}

fn printer(printer: &Printer) -> RawPrinter<'_> {
    let defaults = printer.defaults();
    let values = printer
        .values()
        .into_iter()
        .map(|(name, value)| RawSetting {
            from: if defaults.contains(&name) {
                "default"
            } else {
                "profile"
            },
            mm: tidy(value.in_mm()),
            name,
        });
    RawPrinter {
        name: printer.name(),
        values: values.collect(),
    }
}

fn filaments(project: &Project) -> Vec<RawFilament<'_>> {
    let all = project.filaments().iter();
    all.map(|m| RawFilament {
        slot: m.slot(),
        name: m.name(),
        color: m.color().map(|c| c.to_string()),
    })
    .collect()
}

fn counts(parts: &[Part]) -> RawCounts {
    let reference = parts.iter().filter(|p| p.is_reference()).count();
    RawCounts {
        printed: parts.len() - reference,
        reference,
    }
}

fn bodies(all: &[Body]) -> Vec<RawBody<'_>> {
    all.iter()
        .map(|b| RawBody {
            id: b.id(),
            slot: b.slot(),
            face_slots: b.face_slots(),
            volume_mm3: tidy(b.mesh().volume()),
            triangles: b.mesh().triangle_count(),
        })
        .collect()
}

/// The parts as the files have them, so with rounded points
fn parts<'a>(project: &'a Project, pieces: &'a [PrintedPiece]) -> Result<Vec<RawEntry<'a>>> {
    let printed = printed(project, pieces)?.into_iter().map(RawEntry::Printed);
    let bought = project.references().iter().map(|part| {
        let size = part.bounds().size();
        let bodies = bodies(part.bodies());
        RawEntry::Reference(RawReference {
            id: part.id(),
            role: PartRole::Reference.as_str(),
            plate: None,
            color: part.color().to_string(),
            size_mm: [size.x, size.y, size.z].map(tidy),
            volume_mm3: tidy(bodies.iter().map(|b| b.volume_mm3).sum()),
            triangles: bodies.iter().map(|b| b.triangles).sum(),
            bodies,
        })
    });
    Ok(printed.chain(bought).collect())
}

fn printed<'a>(project: &'a Project, pieces: &'a [PrintedPiece]) -> Result<Vec<RawPart<'a>>> {
    measure_walls(pieces);
    kernel::check_budget().step("report")?;
    let plates = project.plates().iter().enumerate();
    let parts = plates.flat_map(|(i, plate)| plate.parts().iter().map(move |part| (i + 1, part)));
    let entries = parts.map(|(plate, part)| {
        let size = part.bounds().size();
        let bodies = bodies(part.bodies());
        let printed = pieces.iter().find(|p| p.name.as_str() == part.id());
        let printed = printed.ok_or_else(|| {
            let reason = "it is in the files and not among the pieces of the design";
            Fault::new(FaultCode::BadFile, format!("part {}", part.id()), reason)
        })?;
        let (brim, brim_mm) = printed.brim.map(Brim::told).unzip();
        Ok(RawPart {
            id: part.id(),
            role: PartRole::Printed.as_str(),
            plate,
            size_mm: [size.x, size.y, size.z].map(tidy),
            volume_mm3: tidy(part.bodies().iter().map(|b| b.mesh().volume()).sum()),
            triangles: bodies.iter().map(|b| b.triangles).sum(),
            slots: printed.slots.clone(),
            first_layer_relief_mm: printed.relief.map(|width| tidy(width.in_mm())),
            supports: printed.supports.map(Supports::as_str),
            brim,
            brim_mm: brim_mm.flatten(),
            walls: walls(printed.walls()),
            bodies,
        })
    });
    entries.collect()
}

fn walls(walls: &Walls) -> RawWalls<'_> {
    let at = |p: Point3| [p.x, p.y, p.z].map(|x| tidy(settled(x.in_mm())));
    match walls {
        Walls::Measured(found) => RawWalls {
            is_known: true,
            reason: None,
            thinnest: found.wall.map(|wall| RawWall {
                size_mm: settled(wall.size.in_mm()),
                at_mm: at(wall.at),
            }),
            sharp_edge_at_mm: found.sharp_edge.map(at),
        },
        Walls::NotKnown(why) => RawWalls {
            is_known: false,
            reason: Some(why),
            thinnest: None,
            sharp_edge_at_mm: None,
        },
    }
}

fn answer(a: &Answer, is_excepted: bool) -> RawAnswer<'_> {
    let (at_least, at_most) = match a.limits {
        None => (None, None),
        Some(Limits::AtLeast(least)) => (Some(least), None),
        Some(Limits::AtMost(most)) => (None, Some(most)),
        Some(Limits::Between(least, most)) => (Some(least), Some(most)),
    };
    RawAnswer {
        id: a.id(),
        is_excepted,
        subject: a.subject.as_str(),
        parts: a.parts.iter().map(Name::as_str).collect(),
        verdict: a.verdict.as_str(),
        is_warning: a.is_warning,
        measured: a.measured.map(Into::into),
        at_least: at_least.map(Into::into),
        at_most: at_most.map(Into::into),
        place_mm: a.place.map(|p| [p.x, p.y, p.z].map(|x| tidy(x.in_mm()))),
        text: &a.text,
        assumptions: &a.assumptions,
        strength: a.filament.as_deref().map(|filament| RawStrength {
            filament,
            warnings: &a.filament_warnings,
            evidence: &a.evidence,
            gaps: &a.gaps,
        }),
    }
}

fn note(n: &Note) -> RawNote<'_> {
    RawNote {
        part: n.part.as_ref().map(Name::as_str),
        text: &n.text,
    }
}
