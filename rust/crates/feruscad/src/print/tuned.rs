//! What somebody chose for single parts in OrcaSlicer, which a new layout takes along

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use feruscad_files::{SlicerObject, read_slicer_objects};

use super::extras::Extras;
use crate::fault::{Fault, FaultCode, Result};

/// Settings of a slicer by their names
pub(crate) type Settings = BTreeMap<String, String>;

/// The most settings of one part or body
const MOST_SETTINGS: usize = 1000;

/// The most bytes in the value of a setting, such as a list of extruders or a piece of G-code
const LONGEST_VALUE: usize = 10_000;

/// The settings of one part, with those of its bodies by their ids
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tuned {
    pub(crate) part: Settings,
    pub(crate) bodies: BTreeMap<String, Settings>,
}

impl Tuned {
    pub(crate) fn is_empty(&self) -> bool {
        self.part.is_empty() && self.bodies.values().all(BTreeMap::is_empty)
    }

    /// Whether a file can have all of them
    pub(crate) fn is_plain(&self) -> bool {
        let is_good =
            |s: &Settings| s.len() <= MOST_SETTINGS && s.iter().all(|(k, v)| is_setting(k, v));
        is_good(&self.part) && self.bodies.values().all(is_good)
    }
}

/// Whether it is a setting that somebody can choose, in a form that a file can take. The entries of
/// the file itself are none, as each of them would be there twice
fn is_setting(key: &str, value: &str) -> bool {
    let is_part_of_key = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
    let is_text = |c: char| !c.is_control() || matches!(c, '\n' | '\r' | '\t');
    !matches!(key, NAME | SLOT)
        && !is_note(key)
        && (1..=100).contains(&key.len())
        && key.bytes().all(is_part_of_key)
        && value.len() <= LONGEST_VALUE
        && value.chars().all(is_text)
}

/// Whether the slicer notes it for itself, so that it is about the old file and no setting
fn is_note(key: &str) -> bool {
    matches!(key, "matrix" | "module") || key.starts_with("source_")
}

/// The entry with the name of a part or body, by which this program knows it again
const NAME: &str = "name";

/// The entry with the slot of the filament. It is no setting, as the design chooses filaments
const SLOT: &str = "extruder";

/// What the files of the design before asked of the slicer for one part, which is no choice of a
/// person
#[derive(Clone, Debug, Default)]
pub(crate) struct Asked {
    pub(super) extras: Extras,
    /// The filament of a part of one body
    pub(super) slot: Option<u64>,
    /// The filaments of the bodies of any other part
    pub(super) bodies: BTreeMap<String, Option<u64>>,
}

/// The settings of all parts in a project that somebody saved, and what of it does not come along
#[derive(Debug, Default)]
pub(crate) struct TunedProject {
    pub(crate) parts: BTreeMap<String, Tuned>,
    pub(crate) notes: Vec<String>,
}

impl TunedProject {
    /// Reads the settings of the parts with these ids. `asked` has what the design before asked of
    /// the slicer
    pub(crate) fn read(
        path: &Path,
        bytes: &[u8],
        ids: &[&str],
        asked: &BTreeMap<String, Asked>,
    ) -> Result<Self> {
        let objects = read_slicer_objects(bytes).map_err(|e| {
            let reason = format!(
                "somebody changed it, and its settings cannot be read: {e}. Nothing was replaced. Move it away, or write to another folder"
            );
            Fault::new(FaultCode::NotOurs, path.display().to_string(), reason)
        })?;
        let mut found = Self::default();
        for object in objects {
            let name = &object.name;
            if !ids.contains(&name.as_str()) {
                let text =
                    format!("the object \"{name}\" is no part of the design, so it was left out");
                found.notes.push(text);
            } else if found.parts.contains_key(name) {
                let text =
                    format!("part {name} is there more than once, and the first one counted");
                found.notes.push(text);
            } else {
                let own = asked.get(name).cloned().unwrap_or_default();
                let tuned = found.of_object(&object, &own);
                found.parts.insert(object.name, tuned);
            }
        }
        Ok(found)
    }

    fn of_object(&mut self, object: &SlicerObject, own: &Asked) -> Tuned {
        let name = &object.name;
        let what = format!("part {name}");
        let asked = own.extras.orca_settings();
        let is_own =
            |(key, value): &&(String, String)| !asked.iter().any(|(k, v)| k == key && v == value);
        let part = self.chosen(&what, object.settings.iter().filter(is_own), own.slot);
        let mut bodies = BTreeMap::new();
        let mut names = HashSet::new();
        for body in &object.parts {
            if !body.is_solid {
                let text = format!(
                    "{what}: \"{}\" is a modifier or a support of the slicer, which does not come along",
                    body.name
                );
                self.notes.push(text);
                continue;
            }
            let what = format!("{what}, body {}", body.name);
            if !names.insert(&body.name) {
                let text = format!("{what} is there more than once, and the first one counted");
                self.notes.push(text);
                continue;
            }
            let slot = own.bodies.get(&body.name).copied().flatten().or(own.slot);
            let settings = self.chosen(&what, body.settings.iter(), slot);
            if !settings.is_empty() {
                bodies.insert(body.name.clone(), settings);
            }
        }
        Tuned { part, bodies }
    }

    /// The settings among all entries of a part or body
    fn chosen<'s>(
        &mut self,
        what: &str,
        all: impl Iterator<Item = &'s (String, String)>,
        slot: Option<u64>,
    ) -> Settings {
        let mut out = Settings::new();
        for (key, value) in all.filter(|(key, _)| !is_note(key)) {
            if key == SLOT {
                // zero leaves it to the object, and one is what a slicer takes on its own
                let is_usual = value == "0" || *value == slot.unwrap_or(1).to_string();
                if !is_usual {
                    let value = crate::text::cut(value);
                    self.notes.push(format!(
                        "{what}: filament {value} was chosen in the slicer, and the design chooses filaments"
                    ));
                }
            } else if out.len() < MOST_SETTINGS && is_setting(key, value) {
                out.insert(key.clone(), value.clone());
            } else {
                let key = crate::text::cut(key);
                self.notes
                    .push(format!("{what}: the setting \"{key}\" does not come along"));
            }
        }
        out
    }
}
