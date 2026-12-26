//! What changed in size since the last export into the same folder
//!
//! Nothing here judges a design or limits it. It puts numbers side by side, so that whoever makes the
//! next part sees at once how much the last change has added

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io::ErrorKind;
use std::path::Path;

use feruscad_units::{Area, Length, Mass, Volume};
use serde::Deserialize;

use super::report::{FORMAT, LEGACY_FORMAT, MOST_BYTES, PATH, VERSION};
use crate::estimate::{SolidEstimate, rough};
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::part::PartRole;
use crate::point::Point3;
use crate::print::{no_file, read_limited};
use crate::text::trimmed;

/// A side that changed by less than this looks the same on the bed, and comes from the facets of a
/// round shape as easily as from a change of the design. The report has six decimals, so 0.1 mm can
/// read as a little less
const MATERIAL_MM: f64 = 0.1 - 1e-6;

/// The same for the volume of a part whose box stays as it is, as a share of what it was
const MATERIAL_SHARE: f64 = 0.01;

/// The most parts that a text names one by one. The values have all of them
const MOST_TOLD: usize = 12;

/// The size of each part in the `report.json` of an export
#[derive(Clone, Debug, PartialEq)]
pub struct ReportFile {
    design: Name,
    digest: String,
    /// In the order of the files
    parts: Vec<Printed>,
}

/// One object that prints
#[derive(Clone, Debug, PartialEq)]
struct Printed {
    name: Name,
    size: Point3,
    estimate: SolidEstimate,
}

#[derive(Deserialize)]
struct RawReport {
    format: String,
    version: u64,
    design: String,
    digest: String,
    filaments: Vec<RawFilament>,
    parts: Vec<RawPart>,
}

#[derive(Deserialize)]
struct RawFilament {
    slot: u32,
    name: Option<String>,
}

#[derive(Deserialize)]
struct RawPart {
    #[serde(default)]
    role: PartRole,
    id: String,
    size_mm: [f64; 3],
    bodies: Vec<RawBody>,
}

#[derive(Deserialize)]
struct RawBody {
    slot: Option<u32>,
    volume_mm3: f64,
}

impl ReportFile {
    /// Reads the text of a `report.json`. Refused with [`FaultCode::BadFile`] when it is none, or has a
    /// size that no part can have
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let refused = |reason: String| Fault::new(FaultCode::BadFile, PATH, reason);
        let raw: RawReport = serde_json::from_slice(bytes)
            .map_err(|e| refused(format!("it is no report of an export: {e}")))?;
        let is_known = [FORMAT, LEGACY_FORMAT].contains(&raw.format.as_str());
        if !is_known || raw.version != VERSION {
            let reason = "another program or another version of this one wrote it";
            return Err(refused(reason.into()));
        }
        let name_of = |text: &str| Name::new(text).map_err(|e| refused(e.to_string()));
        let filaments: HashMap<u32, &str> = raw
            .filaments
            .iter()
            .filter_map(|own| Some((own.slot, own.name.as_deref()?)))
            .collect();
        let mut names = HashSet::new();
        let mut parts = Vec::with_capacity(raw.parts.len());
        for part in &raw.parts {
            let mut volumes = part.bodies.iter().map(|body| body.volume_mm3);
            let is_size = |x: f64| x.is_finite() && x >= 0.0;
            if !part.size_mm.into_iter().all(is_size) || !volumes.all(is_size) {
                let reason = "a part has a size that is no number or below zero";
                return Err(refused(reason.into()));
            }
            let name = name_of(&part.id)?;
            if !names.insert(part.id.as_str()) {
                return Err(refused(format!("the part {name} is in it twice")));
            }
            let [x, y, z] = part.size_mm.map(Length::mm);
            let size = Point3::new(x, y, z);
            if !footprint(size).in_mm2().is_finite() {
                return Err(refused(format!("the footprint of {name} is too large")));
            }
            if part.role == PartRole::Reference {
                continue;
            }
            let bodies = part.bodies.iter().map(|body| {
                let filament = body.slot.and_then(|slot| filaments.get(&slot).copied());
                (filament, Volume::mm3(body.volume_mm3))
            });
            parts.push(Printed {
                name,
                size,
                estimate: SolidEstimate::of(bodies),
            });
        }
        let report = Self {
            design: name_of(&raw.design)?,
            digest: raw.digest,
            parts,
        };
        // Body volumes and estimated masses are nonnegative, so a finite total also bounds each part.
        if !report.volume().in_mm3().is_finite() {
            return Err(refused("the total volume is too large".into()));
        }
        if !report.rough_solid_mass().in_grams().is_finite() {
            return Err(refused("the total rough solid mass is too large".into()));
        }
        Ok(report)
    }

    /// Reads the report in the folder of an export. None when there is none
    pub fn in_folder(folder: &Path) -> Result<Option<Self>> {
        let path = folder.join(PATH);
        match path.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(no_file(&path, "could not read it", &e)),
            Ok(meta) if !meta.is_file() => {
                return Err(Fault::new(
                    FaultCode::File,
                    path.display().to_string(),
                    "it is not a plain file",
                ));
            }
            Ok(_) => {}
        }
        read_limited(&path, MOST_BYTES)
            .and_then(|bytes| Self::parse(&bytes))
            .map(Some)
    }

    fn by_name(&self) -> HashMap<&str, &Printed> {
        let parts = self.parts.iter();
        parts.map(|part| (part.name.as_str(), part)).collect()
    }

    fn volume(&self) -> Volume {
        self.parts.iter().map(|part| part.estimate.volume).sum()
    }

    fn rough_solid_mass(&self) -> Mass {
        let masses = self.parts.iter().map(|part| part.estimate.rough_solid_mass);
        masses.sum()
    }
}

/// A value before and after
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change<T> {
    /// In the export before
    pub before: T,
    /// In this one
    pub after: T,
}

/// A part of both exports with another size
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PartDelta {
    /// Its name in the files
    pub name: Name,
    /// The box around it the way it prints
    pub size: Change<Point3>,
    /// Its volume
    pub volume: Change<Volume>,
}

fn footprint(size: Point3) -> Area {
    size.x * size.y
}

impl PartDelta {
    /// How many percent more area its box takes on the bed, below zero where that shrinks. None when
    /// there was no area before or the percentage is out of range
    pub fn footprint_percent(&self) -> Option<f64> {
        percent(footprint(self.size.before), footprint(self.size.after))
    }

    /// Whether the box around it is another one, so by more than 0.1 mm on a side
    pub fn has_new_size(&self) -> bool {
        let Change { before, after } = self.size;
        let sides = [after.x - before.x, after.y - before.y, after.z - before.z];
        sides.iter().any(|by| by.abs().in_mm() >= MATERIAL_MM)
    }

    fn has_new_volume(&self) -> bool {
        let Change { before, after } = self.volume;
        (after - before).abs() > before * MATERIAL_SHARE
    }
}

/// How the size of a design changed from one export to the next
///
/// It only tells. No number of parts, volume or growth is too much here, as only the person who makes
/// the design can say what it is worth. All of it is about what prints, so a split part counts with each
/// piece and each loose pin
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct DesignDelta {
    /// The names of both designs, which differ when the folder had the files of another one
    pub design: Change<Name>,
    /// Whether both have one digest, so that nothing at all is different
    pub is_same_design: bool,
    /// How many objects print
    pub part_count: Change<usize>,
    /// The volume of all of them
    pub volume: Change<Volume>,
    /// What that weighs at 100% plastic, as [`SolidEstimate`] has it. It is no mass of a print
    pub rough_solid_mass: Change<Mass>,
    /// Those that are new, in the order of the files
    pub added: Vec<Name>,
    /// Those that are gone, in the order of the files before
    pub removed: Vec<Name>,
    /// Those with another size: at least 0.1 mm on a side, or 1% of the volume
    pub resized: Vec<PartDelta>,
}

impl DesignDelta {
    /// Whether a part came, went or has another size, or the volume or mass of all of them differs in
    /// the few digits that its text shows
    pub fn has_changes(&self) -> bool {
        let is_moved = |of: Change<f64>| rough(of.before) != rough(of.after);
        !(self.added.is_empty() && self.removed.is_empty() && self.resized.is_empty())
            || is_moved(self.volume_cm3())
            || is_moved(self.grams())
    }

    fn volume_cm3(&self) -> Change<f64> {
        let Change { before, after } = self.volume;
        Change {
            before: before.in_cm3(),
            after: after.in_cm3(),
        }
    }

    fn grams(&self) -> Change<f64> {
        let Change { before, after } = self.rough_solid_mass;
        Change {
            before: before.in_grams(),
            after: after.in_grams(),
        }
    }
}

/// Compares two exports by their reports. Parts are the same when they have the same name
///
/// ```no_run
/// use std::path::Path;
///
/// use feruscad::{ReportFile, diff_reports};
///
/// let read = |folder: &str| ReportFile::in_folder(Path::new(folder));
/// if let (Some(old), Some(new)) = (read("out/box-1")?, read("out/box-2")?) {
///     println!("{}", diff_reports(&old, &new));
/// }
/// # Ok::<(), feruscad::Fault>(())
/// ```
pub fn diff_reports(previous: &ReportFile, current: &ReportFile) -> DesignDelta {
    let (old, new) = (previous.by_name(), current.by_name());
    let not_in = |report: &ReportFile, others: &HashMap<&str, &Printed>| -> Vec<Name> {
        let names = report.parts.iter().map(|part| &part.name);
        let missing = names.filter(|name| !others.contains_key(name.as_str()));
        missing.cloned().collect()
    };
    let resized = current.parts.iter().filter_map(|part| {
        let before = old.get(part.name.as_str())?;
        let delta = PartDelta {
            name: part.name.clone(),
            size: Change {
                before: before.size,
                after: part.size,
            },
            volume: Change {
                before: before.estimate.volume,
                after: part.estimate.volume,
            },
        };
        (delta.has_new_size() || delta.has_new_volume()).then_some(delta)
    });
    DesignDelta {
        design: Change {
            before: previous.design.clone(),
            after: current.design.clone(),
        },
        is_same_design: previous.digest == current.digest,
        part_count: Change {
            before: previous.parts.len(),
            after: current.parts.len(),
        },
        volume: Change {
            before: previous.volume(),
            after: current.volume(),
        },
        rough_solid_mass: Change {
            before: previous.rough_solid_mass(),
            after: current.rough_solid_mass(),
        },
        resized: resized.collect(),
        added: not_in(current, &old),
        removed: not_in(previous, &new),
    }
}

/// How many percent a value grew, if it had a positive base and the result is finite
fn percent<Q: Copy + std::ops::Div<Output = f64> + PartialOrd + Default>(
    before: Q,
    after: Q,
) -> Option<f64> {
    (before > Q::default())
        .then(|| (after / before - 1.0) * 100.0)
        .filter(|by| by.is_finite())
}

/// As in `+108%` or `-2.5%`, and nothing where that would read as zero
fn percent_text(of: Option<f64>) -> Option<String> {
    let of = of?;
    let decimals = if of.abs() < 10.0 { 1 } else { 0 };
    let text = trimmed(of, decimals);
    match text.as_str() {
        "0" | "-0" => None,
        _ if of > 0.0 => Some(format!("+{text}%")),
        _ => Some(format!("{text}%")),
    }
}

/// `4 -> 6`, or one number where both read the same
fn from_to(before: &str, after: &str, unit: &str) -> String {
    if before == after {
        format!("{after}{unit}, as before")
    } else {
        format!("{before} -> {after}{unit}")
    }
}

/// Lines for a person, without an end of line behind the last one
///
/// ```text
/// changes since the last export:
///   parts: 4 -> 6 (+2)
///   volume: 19.8 -> 41.2cm3 (+108%)
///   rough solid mass: 24.6 -> 51.1g. That is 100% solid, and no sliced print mass
///   wall-plate: 52 x 84 x 12 -> 78 x 108 x 14mm (+93% footprint area)
///   added: pin, cover
/// ```
impl fmt::Display for DesignDelta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Change { before, after } = &self.design;
        let last = if before == after {
            "the last export".to_string()
        } else {
            format!("the last export here, which was of {before} and not of {after}")
        };
        if self.is_same_design {
            return write!(f, "no change since {last}. It is the same design");
        }
        if !self.has_changes() {
            // a hole that moved is in none of these numbers
            return write!(
                f,
                "no notable change in parts, sizes or volume since {last}, though something else is different"
            );
        }
        write!(f, "changes since {last}:")?;

        let Change { before, after } = self.part_count;
        let count = from_to(&before.to_string(), &after.to_string(), "");
        write!(f, "\n  parts: {count}")?;
        if before != after {
            write!(f, " ({:+})", after as i64 - before as i64)?;
        }

        let volume = self.volume_cm3();
        let (old, new) = (rough(volume.before), rough(volume.after));
        write!(f, "\n  volume: {}", from_to(&old, &new, "cm3"))?;
        let by = percent_text(percent(volume.before, volume.after));
        if let Some(by) = by.filter(|_| old != new) {
            write!(f, " ({by})")?;
        }
        let grams = self.grams();
        let text = from_to(&rough(grams.before), &rough(grams.after), "g");
        write!(
            f,
            "\n  rough solid mass: {text}. That is 100% solid, and no sliced print mass"
        )?;

        for part in self.resized.iter().take(MOST_TOLD) {
            write!(f, "\n  {part}")?;
        }
        if self.resized.len() > MOST_TOLD {
            let more = self.resized.len() - MOST_TOLD;
            write!(f, "\n  and {more} more with another size")?;
        }
        for (word, names) in [("added", &self.added), ("removed", &self.removed)] {
            if names.is_empty() {
                continue;
            }
            let told: Vec<&str> = names.iter().take(MOST_TOLD).map(Name::as_str).collect();
            write!(f, "\n  {word}: {}", told.join(", "))?;
            if names.len() > MOST_TOLD {
                write!(f, " and {} more", names.len() - MOST_TOLD)?;
            }
        }
        Ok(())
    }
}

/// The box before and after, or the volume where the box is the same
impl fmt::Display for PartDelta {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.name)?;
        if !self.has_new_size() {
            let Change { before, after } = self.volume;
            let (mut old, mut new) = (rough(before.in_cm3()), rough(after.in_cm3()));
            let mut unit = "cm3";
            if old == new && before != after {
                (old, new) = (trimmed(before.in_cm3(), 4), trimmed(after.in_cm3(), 4));
                if old == new {
                    (old, new) = (
                        format!("{:e}", before.in_mm3()),
                        format!("{:e}", after.in_mm3()),
                    );
                    unit = "mm3";
                }
            }
            let text = from_to(&old, &new, unit);
            write!(f, "volume {text} in a box of the same size")?;
            let by = percent_text(percent(before, after));
            return by.map_or(Ok(()), |by| write!(f, " ({by})"));
        }
        let sides = |size: Point3| {
            let sides = [size.x, size.y, size.z].map(|side| trimmed(side.in_mm(), 2));
            sides.join(" x ")
        };
        let Change { before, after } = self.size;
        write!(f, "{} -> {}mm", sides(before), sides(after))?;
        if let Some(by) = percent_text(self.footprint_percent()) {
            return write!(f, " ({by} footprint area)");
        }
        let by = percent_text(percent(before.z, after.z));
        by.map_or(Ok(()), |by| write!(f, " ({by} height)"))
    }
}
