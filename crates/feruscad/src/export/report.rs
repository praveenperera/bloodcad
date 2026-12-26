//! The report of a design as a file, for programs that look at a folder later

use feruscad_kernel as kernel;
use feruscad_units::{Length, Quantity};
use serde::Serialize;

use super::stack::RawStack;
use crate::displacement::{OffCenterPose, PartOffset, PlayEvidence};
use crate::fault::{Fault, FaultCode, InStep, Result};
use crate::input::{Input, InputValue};
use crate::json::pretty;
use crate::name::Name;
use crate::part::{Brim, Part, PartRole, Supports};
use crate::piece::{PrintedPiece, measure_walls};
use crate::plates::{MovedPart, PartPlace};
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

pub(super) const VERSION: u64 = 2;

/// The most bytes in a report that is read back
pub(super) const MOST_BYTES: usize = 64_000_000;

/// The text of a file that says what was checked, by the digest of the design
#[derive(Serialize)]
struct RawReport<'a> {
    format: &'static str,
    version: u64,
    design: &'a str,
    digest: String,
    /// Only the viewer goes with it, and the walls are not measured
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    is_preview: bool,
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
    /// Those that lie in another place than in the files that this export replaced
    #[serde(skip_serializing_if = "Vec::is_empty")]
    moved: Vec<RawMoved<'a>>,
    answers: Vec<RawAnswer<'a>>,
    /// The answers that somebody went on without
    exceptions: &'a [String],
    notes: Vec<RawNote<'a>>,
}

/// A part in another place than before. It is the same one to OrcaSlicer, as its place in the list
/// stays
#[derive(Serialize)]
struct RawMoved<'a> {
    id: &'a str,
    /// Its place in the list, from 1
    slot: usize,
    from: RawPlace,
    to: RawPlace,
}

#[derive(Serialize)]
struct RawPlace {
    plate: usize,
    /// From the middle of the bed to the origin of the part. Null when only the plate is known
    spot_mm: Option<[f64; 2]>,
    is_turned: bool,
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
    #[serde(flatten)]
    size: RawSize,
    from: &'static str,
}

/// A number under the name of its unit, such as `"mm": 0.4`
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum RawSize {
    Mm(f64),
    Deg(f64),
}

#[derive(Serialize)]
struct RawFilament<'a> {
    slot: u32,
    name: Option<&'a str>,
    color: Option<String>,
}

#[derive(Serialize)]
pub(super) struct RawCounts {
    pub(super) printed: usize,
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
    /// What several bodies share counts once, so it can be less than that of all bodies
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
    evidence: &'static str,
    /// Without it, both places are null and say nothing about the walls
    is_known: bool,
    /// Why it is not known
    reason: Option<&'a str>,
    /// Null when it is known that no two faces make a wall
    thinnest: Option<RawWall>,
    /// Null when it is known that there is none
    sharp_edge_at_mm: Option<[f64; 3]>,
}

impl<'a> RawWalls<'a> {
    fn unknown(reason: &'a str) -> Self {
        Self {
            evidence: "none",
            is_known: false,
            reason: Some(reason),
            thinnest: None,
            sharp_edge_at_mm: None,
        }
    }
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
    evidence: &'static str,
    /// Whether any contributing check raised a warning
    is_warning: bool,
    is_excepted: bool,
    measured: Option<RawQuantity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    strength: Option<&'a crate::StrengthReport>,
    at_least: Option<RawQuantity>,
    at_most: Option<RawQuantity>,
    /// In the coordinates that its text speaks of
    place_mm: Option<[f64; 3]>,
    text: &'a str,
    assumptions: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    tolerance_stack: Option<RawStack<'a>>,
    /// Only for a clearance with play
    #[serde(skip_serializing_if = "Option::is_none")]
    play_evidence: Option<RawEvidence<'a>>,
}

/// How sure a clearance with play is. What does not go with its kind is left out
#[derive(Serialize, Default)]
struct RawEvidence<'a> {
    kind: &'static str,
    /// Whether it holds for every place, and not only for those that were looked at
    is_proven: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'a str>,
    /// The two parts that it is about
    #[serde(skip_serializing_if = "Option::is_none")]
    between: Option<[&'a str; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nominal_min_gap_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_displacement_margin_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shape_error_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path_error_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proven_min_gap_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    worst_gap_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shared_mm3: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    poses_checked: Option<usize>,
    /// Where the drive is then, for parts that move
    #[serde(skip_serializing_if = "Option::is_none")]
    drive: Option<RawQuantity>,
    /// The parts that are not where they are modeled then. An empty list is the model itself
    #[serde(skip_serializing_if = "Option::is_none")]
    pose: Option<Vec<RawOffset<'a>>>,
}

#[derive(Serialize)]
struct RawOffset<'a> {
    part: &'a str,
    /// How far the middle of its box is off
    shift_mm: [f64; 3],
    turn_axis: Option<[f64; 3]>,
    turn_degrees: f64,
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
    evidence: &'static str,
    part: Option<&'a str>,
    text: &'a str,
}

impl<'a> From<&'a MovedPart> for RawMoved<'a> {
    fn from(own: &'a MovedPart) -> Self {
        Self {
            id: &own.part,
            slot: own.slot,
            from: own.from.into(),
            to: own.to.into(),
        }
    }
}

impl From<PartPlace> for RawPlace {
    fn from(place: PartPlace) -> Self {
        Self {
            plate: place.plate,
            spot_mm: place.spot.map(|spot| spot.map(Length::in_mm)),
            is_turned: place.is_turned,
        }
    }
}

impl From<Quantity> for RawQuantity {
    fn from(q: Quantity) -> Self {
        // always the same unit for a kind, as a program reads this. The value of a unit without a
        // name may be far below six decimals, so none is rounded
        let (value, unit) = q.in_usual_unit();
        Self { value, unit }
    }
}

/// The report beside the other files of an export
pub(super) fn file(
    verified: &Verified,
    report: &Report,
    project: &Project,
    moved: &[MovedPart],
    others: &[File],
    part_counts: RawCounts,
) -> Result<File> {
    measure_walls(verified.pieces());
    kernel::check_budget().step("report")?;
    written(verified, report, project, Some(others), moved, part_counts)
}

/// The report beside a viewer alone
pub(super) fn preview(verified: &Verified, report: &Report, project: &Project) -> Result<File> {
    written(
        verified,
        report,
        project,
        None,
        &[],
        counts(verified.design().parts()),
    )
}

/// A preview has no other files
fn written(
    verified: &Verified,
    report: &Report,
    project: &Project,
    others: Option<&[File]>,
    moved: &[MovedPart],
    part_counts: RawCounts,
) -> Result<File> {
    let design = verified.design();
    let raw = RawReport {
        format: FORMAT,
        version: VERSION,
        design: design.name().as_str(),
        digest: report.digest.to_string(),
        is_preview: others.is_none(),
        files: others.unwrap_or_default().iter().map(Listed::of).collect(),
        inputs: design.inputs().iter().map(input).collect(),
        printer: printer(design.printer()),
        filaments: filaments(project),
        part_counts,
        parts: parts(project, verified, others.is_some())?,
        moved: moved.iter().map(RawMoved::from).collect(),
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
    let values = printer.settings().into_iter().map(|own| {
        let number = RawQuantity::from(own.value);
        let size = match number.unit.as_str() {
            "mm" => RawSize::Mm,
            _ => RawSize::Deg,
        };
        RawSetting {
            name: own.name,
            size: size(tidy(number.value)),
            from: if own.is_given { "profile" } else { "default" },
        }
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

pub(super) fn counts(parts: &[Part]) -> RawCounts {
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
fn parts<'a>(
    project: &'a Project,
    verified: &'a Verified,
    is_measured: bool,
) -> Result<Vec<RawEntry<'a>>> {
    let printed = printed(project, verified.pieces(), is_measured)?;
    let printed = printed.into_iter().map(RawEntry::Printed);
    // the files have them in the order of the design
    let all = project.references().iter().zip(&verified.set.references);
    let bought = all.map(|(part, own)| {
        let size = part.bounds().size();
        let bodies = bodies(part.bodies());
        RawEntry::Reference(RawReference {
            id: part.id(),
            role: PartRole::Reference.as_str(),
            plate: None,
            color: part.color().to_string(),
            size_mm: [size.x, size.y, size.z].map(tidy),
            volume_mm3: tidy(volume(part.bodies()) - own.piece.shared_volume()),
            triangles: bodies.iter().map(|b| b.triangles).sum(),
            bodies,
        })
    });
    Ok(printed.chain(bought).collect())
}

/// The volume of all bodies together, each with all of its own
fn volume(bodies: &[Body]) -> f64 {
    bodies.iter().map(|b| b.mesh().volume()).sum()
}

fn printed<'a>(
    project: &'a Project,
    pieces: &'a [PrintedPiece],
    is_measured: bool,
) -> Result<Vec<RawPart<'a>>> {
    if is_measured {
        measure_walls(pieces);
        kernel::check_budget().step("report")?;
    }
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
            volume_mm3: tidy(volume(part.bodies())),
            triangles: bodies.iter().map(|b| b.triangles).sum(),
            slots: printed.slots.clone(),
            first_layer_relief_mm: printed.relief.map(|width| tidy(width.in_mm())),
            supports: printed.supports.map(Supports::as_str),
            brim,
            brim_mm: brim_mm.flatten(),
            walls: if is_measured {
                walls(printed.walls())
            } else {
                RawWalls::unknown("a preview does not measure walls")
            },
            bodies,
        })
    });
    entries.collect()
}

fn walls(walls: &Walls) -> RawWalls<'_> {
    let at = |p: Point3| [p.x, p.y, p.z].map(|x| tidy(settled(x.in_mm())));
    match walls {
        Walls::Measured(found) => RawWalls {
            evidence: walls.evidence().as_str(),
            is_known: true,
            reason: None,
            thinnest: found.wall.map(|wall| RawWall {
                size_mm: settled(wall.size.in_mm()),
                at_mm: at(wall.at),
            }),
            sharp_edge_at_mm: found.sharp_edge.map(at),
        },
        Walls::NotKnown(why) => RawWalls::unknown(why),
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
        evidence: a.evidence().as_str(),
        is_warning: a.is_warning,
        measured: a.measured.map(Into::into),
        strength: a.strength.as_deref(),
        at_least: at_least.map(Into::into),
        at_most: at_most.map(Into::into),
        place_mm: a.place.map(|p| [p.x, p.y, p.z].map(|x| tidy(x.in_mm()))),
        text: &a.text,
        assumptions: &a.assumptions,
        tolerance_stack: a.stack.as_deref().map(RawStack::of),
        play_evidence: a.evidence.as_ref().map(evidence),
    }
}

fn evidence(e: &PlayEvidence) -> RawEvidence<'_> {
    let mm = |length: Length| Some(tidy(length.in_mm()));
    let raw = RawEvidence {
        kind: e.kind(),
        is_proven: e.verdict().is_proven(),
        ..RawEvidence::default()
    };
    match e {
        PlayEvidence::Proven {
            first,
            second,
            nominal_min_gap,
            max_displacement_margin,
            shape_error,
            path_error,
            proven_min_gap,
        } => RawEvidence {
            between: Some([first, second]),
            nominal_min_gap_mm: mm(*nominal_min_gap),
            max_displacement_margin_mm: mm(*max_displacement_margin),
            shape_error_mm: mm(*shape_error),
            path_error_mm: mm(*path_error),
            proven_min_gap_mm: mm(*proven_min_gap),
            ..raw
        },
        PlayEvidence::Sampled {
            first,
            second,
            nominal_min_gap,
            worst_sampled_gap,
            poses_checked,
            worst_pose,
            at_drive,
            place: _,
        } => RawEvidence {
            between: Some([first, second]),
            nominal_min_gap_mm: nominal_min_gap.and_then(mm),
            worst_gap_mm: mm(*worst_sampled_gap),
            poses_checked: Some(*poses_checked),
            drive: at_drive.map(Into::into),
            pose: Some(offsets(worst_pose)),
            ..raw
        },
        PlayEvidence::Collides {
            first,
            second,
            at_drive,
            off_center_pose,
            penetration_or_gap,
            shared,
            place: _,
        } => RawEvidence {
            between: Some([first, second]),
            worst_gap_mm: mm(*penetration_or_gap),
            shared_mm3: shared.map(|both| tidy(both.in_mm3())),
            drive: at_drive.map(Into::into),
            pose: Some(offsets(off_center_pose)),
            ..raw
        },
        PlayEvidence::NotProven { reason } => RawEvidence {
            reason: Some(reason),
            ..raw
        },
    }
}

fn offsets(pose: &OffCenterPose) -> Vec<RawOffset<'_>> {
    pose.parts.iter().map(offset).collect()
}

fn offset(own: &PartOffset) -> RawOffset<'_> {
    RawOffset {
        part: &own.part,
        shift_mm: [own.shift.x, own.shift.y, own.shift.z].map(|x| tidy(x.in_mm())),
        turn_axis: own
            .turn_axis
            .map(|way| [way.x(), way.y(), way.z()].map(tidy)),
        turn_degrees: tidy(own.turn.in_degrees()),
    }
}

fn note(n: &Note) -> RawNote<'_> {
    RawNote {
        part: n.part.as_ref().map(Name::as_str),
        evidence: n.evidence().as_str(),
        text: &n.text,
    }
}
