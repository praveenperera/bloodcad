//! The report of a design as a file, for programs that look at a folder later

use std::path::{Path, PathBuf};

use bloodcad_units::{Quantity, Unit};
use serde::{Deserialize, Serialize};

use crate::design::Design;
use crate::fault::{Fault, FaultCode, Result};
use crate::json::pretty;
use crate::name::Name;
use crate::print::{File, Listed, Project, Reading, read_limited};
use crate::printer::Printer;
use crate::report::{Answer, Limits, Note, Report};
use crate::text::tidy;

const PATH: &str = "report.json";

const FORMAT: &str = "bloodcad-report";

const VERSION: u64 = 1;

/// The most bytes in a report that is read back
const MOST_BYTES: usize = 64_000_000;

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
    /// In the order of the files
    parts: Vec<RawPart<'a>>,
    answers: Vec<RawAnswer<'a>>,
    /// The answers that somebody went on without
    exceptions: &'a [String],
    notes: Vec<RawNote<'a>>,
}

#[derive(Serialize)]
struct RawInput<'a> {
    name: &'a str,
    value: &'a str,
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
struct RawPart<'a> {
    id: &'a str,
    plate: usize,
    size_mm: [f64; 3],
    volume_mm3: f64,
    triangles: usize,
    bodies: Vec<RawBody<'a>>,
}

#[derive(Serialize)]
struct RawBody<'a> {
    id: &'a str,
    slot: Option<u32>,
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
}

#[derive(Serialize)]
struct RawQuantity {
    value: f64,
    unit: String,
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

/// What tells whether files belong to a design
#[derive(Deserialize)]
struct RawOrigin {
    format: String,
    version: u64,
    digest: String,
    files: Vec<Listed>,
}

impl Design {
    /// The files of an export of this very design, which must all be in the folder as they were
    /// written
    ///
    /// An export of another design is refused with [`FaultCode::Stale`], also when only a size, the
    /// printer or a requirement is different, and so is one with a file that is gone or changed.
    /// Files that the export did not write do not count. A folder without a report is refused with
    /// [`FaultCode::File`]
    pub fn exported_in(&self, folder: &Path) -> Result<Vec<PathBuf>> {
        let _reading = Reading::of(folder)?;
        let path = folder.join(PATH);
        let refused = |code, reason: String| Fault::new(code, path.display().to_string(), reason);
        let bytes = read_limited(&path, MOST_BYTES)?;
        let found: RawOrigin = serde_json::from_slice(&bytes)
            .map_err(|e| refused(FaultCode::BadFile, format!("it is no report: {e}")))?;
        if found.format != FORMAT || found.version != VERSION {
            let reason = "another program or another version of this one wrote it".into();
            return Err(refused(FaultCode::BadFile, reason));
        }
        if found.digest != self.digest().to_string() {
            let reason = "the files beside it were made from another version of this design, or from another design".into();
            return Err(refused(FaultCode::Stale, reason).hint("export the design again"));
        }
        let files = found.files.iter().map(|f| f.find_in(folder));
        files.chain([Ok(path)]).collect()
    }
}

/// The report beside the other files of an export
pub(super) fn file(
    design: &Design,
    report: &Report,
    project: &Project,
    others: &[File],
) -> Result<File> {
    let inputs = design.inputs().iter();
    let raw = RawReport {
        format: FORMAT,
        version: VERSION,
        design: design.name().as_str(),
        digest: report.digest.to_string(),
        files: others.iter().map(Listed::of).collect(),
        inputs: inputs
            .map(|(name, value)| RawInput { name, value })
            .collect(),
        printer: printer(design.printer()),
        filaments: filaments(project),
        parts: parts(project),
        answers: report
            .answers
            .iter()
            .map(|a| answer(a, &report.exceptions))
            .collect(),
        exceptions: &report.exceptions,
        notes: report.notes.iter().map(note).collect(),
    };
    let text = pretty(&raw)
        .map_err(|e| Fault::new(FaultCode::BadFile, PATH, format!("it has no text: {e}")))?;
    File::new(PATH, text.into_bytes())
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

/// The parts as the files have them, so with rounded points
fn parts(project: &Project) -> Vec<RawPart<'_>> {
    let plates = project.plates().iter().enumerate();
    let parts = plates.flat_map(|(i, plate)| plate.parts().iter().map(move |part| (i + 1, part)));
    let entries = parts.map(|(plate, part)| {
        let size = part.bounds().size();
        let bodies: Vec<RawBody<'_>> = part
            .bodies()
            .iter()
            .map(|b| RawBody {
                id: b.id(),
                slot: b.slot(),
                volume_mm3: tidy(b.mesh().volume()),
                triangles: b.mesh().triangle_count(),
            })
            .collect();
        RawPart {
            id: part.id(),
            plate,
            size_mm: [size.x, size.y, size.z].map(tidy),
            volume_mm3: tidy(part.bodies().iter().map(|b| b.mesh().volume()).sum()),
            triangles: bodies.iter().map(|b| b.triangles).sum(),
            bodies,
        }
    });
    entries.collect()
}

fn answer<'a>(a: &'a Answer, exceptions: &[String]) -> RawAnswer<'a> {
    let (at_least, at_most) = match a.limits {
        None => (None, None),
        Some(Limits::AtLeast(least)) => (Some(least), None),
        Some(Limits::AtMost(most)) => (None, Some(most)),
        Some(Limits::Between(least, most)) => (Some(least), Some(most)),
    };
    let id = a.id();
    RawAnswer {
        is_excepted: exceptions.contains(&id),
        id,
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
    }
}

fn note(n: &Note) -> RawNote<'_> {
    RawNote {
        part: n.part.as_ref().map(Name::as_str),
        text: &n.text,
    }
}
