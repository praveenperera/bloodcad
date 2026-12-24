//! Folders that a person works in between exports, as the model in `proofs/models/there` has them
//!
//! With `BLOODCAD_STEP_LOGS` the answers of `files_in` go into lists for WarpSpec. Without it this is
//! a test like any other

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};
use tempfile::TempDir;

use super::super::save::RECORD;
use super::FaultCode;
use super::designs::design_of;
use super::lists::{keep, wanted};
use crate::export::FilesIn;
use crate::verify::{Exceptions, Verified};

/// The files that the model has, by its names. The STL file is the same in the first two designs, and
/// only the second one has the extra one
const FILES: [(&str, &str); 4] = [
    ("plates", "design.3mf"),
    ("stl", "parts/base.stl"),
    ("extra", "parts/spare.stl"),
    ("report", "report.json"),
];

/// What somebody writes who does not care what was there
const OWN: &[u8] = b"mine";
/// What a person adds to a report, which can still be read then
const ADDED: &[u8] = b"\n \n";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    Export { design: usize, is_anew: bool },
    Removes(&'static str),
    Writes(&'static str),
    AddsToReport,
    LosesList,
}

/// Three designs and what their exports write, by the number of the first design that writes it
struct Known {
    designs: Vec<Verified>,
    contents: BTreeMap<(&'static str, Vec<u8>), usize>,
}

impl Known {
    fn new() -> Self {
        let designs = [
            design_of(10.0, &["base", "lid"], None),
            design_of(10.0, &["base", "lid", "spare"], None),
            design_of(11.0, &["base", "lid"], None),
        ];
        let designs: Vec<Verified> = designs
            .into_iter()
            .map(|d| d.verify(&Exceptions::none()).unwrap())
            .collect();
        let mut contents = BTreeMap::new();
        for (design, number) in designs.iter().zip(1..) {
            for file in design.files().unwrap() {
                if let Some((name, _)) = FILES[..3].iter().find(|f| f.1 == file.path()) {
                    let bytes = file.bytes().to_vec();
                    contents.entry((*name, bytes)).or_insert(number);
                }
            }
        }
        Self { designs, contents }
    }
}

struct Place<'a> {
    known: &'a Known,
    folder: TempDir,
    /// What an export wrote that kept to the places of parts from before, which moves them on the plates
    kept_places: BTreeMap<(&'static str, Vec<u8>), usize>,
    lines: Vec<Value>,
}

impl<'a> Place<'a> {
    fn new(known: &'a Known) -> Self {
        let mut place = Self {
            known,
            folder: TempDir::new().unwrap(),
            kept_places: BTreeMap::new(),
            lines: vec![],
        };
        place.write_down(None, "", &[], &[]);
        place
    }

    fn at(&self, name: &str) -> PathBuf {
        let (_, path) = FILES.iter().find(|f| f.0 == name).unwrap();
        self.folder.path().join(path)
    }

    /// The contents of a file as the model counts them
    fn contents(&self, name: &'static str) -> usize {
        let Ok(bytes) = fs::read(self.at(name)) else {
            return 0;
        };
        if bytes == OWN {
            return 4;
        }
        if name != "report" {
            let key = (name, bytes);
            let found = self.known.contents.get(&key);
            let found = found.or_else(|| self.kept_places.get(&key));
            return *found.unwrap_or_else(|| panic!("nobody wrote this {name}"));
        }
        let report: Value = serde_json::from_slice(&bytes).unwrap();
        let is_own = |d: &Verified| d.design().digest().to_string() == report["digest"];
        let number = 1 + self.known.designs.iter().position(is_own).unwrap();
        number + if bytes.ends_with(ADDED) { 4 } else { 0 }
    }

    /// Only the project file depends on what was there, and only when another layout was
    fn learn(&mut self, design: usize) {
        let key = ("plates", fs::read(self.at("plates")).unwrap());
        if !self.known.contents.contains_key(&key) {
            self.kept_places.insert(key, design);
        }
    }

    fn write_down(
        &mut self,
        action: Option<&str>,
        said: &str,
        stale: &[PathBuf],
        changed: &[PathBuf],
    ) {
        let named = |files: &[PathBuf]| {
            let is_there = |f: &&(&str, &str)| files.contains(&self.folder.path().join(f.1));
            json!({ "#set": FILES.iter().filter(is_there).map(|f| f.0).collect::<Vec<_>>() })
        };
        let file: BTreeMap<_, _> = FILES.iter().map(|f| (f.0, self.contents(f.0))).collect();
        let mut line = json!({ "state": {
            "file": file,
            "said": said,
            "stale": named(stale),
            "changed": named(changed),
        }});
        if let Some(action) = action {
            line["action"] = action.into();
        }
        self.lines.push(line);
    }

    /// Does it, or gives nothing when that would change nothing
    fn does(&mut self, what: Does) -> Option<()> {
        let action = match what {
            Does::Export { design, is_anew } => {
                let verified = &self.known.designs[design - 1];
                let made = if is_anew {
                    verified.export_anew(self.folder.path())
                } else {
                    verified.export(self.folder.path())
                };
                let is = if is_anew { "TRUE" } else { "FALSE" };
                match made {
                    Ok(_) => {
                        self.learn(design);
                        let begins = format!("Begins({design},{is})");
                        self.lines
                            .push(json!({ "action": begins, "state": { "said": "" } }));
                        self.write_down(Some(&format!("Done({design},{is})")), "done", &[], &[])
                    }
                    Err(fault) => {
                        assert_eq!(fault.code, FaultCode::NotOurs, "{fault}");
                        let action = format!("Refused({design},{is})");
                        self.write_down(Some(&action), "refused", &[], &[]);
                    }
                }
                return Some(());
            }
            Does::Removes(name) => {
                fs::remove_file(self.at(name)).ok()?;
                "Works"
            }
            Does::Writes(name) => {
                if matches!(self.contents(name), 0 | 4) {
                    return None;
                }
                fs::write(self.at(name), OWN).unwrap();
                "Works"
            }
            Does::AddsToReport => {
                if !(1..=3).contains(&self.contents("report")) {
                    return None;
                }
                let mut bytes = fs::read(self.at("report")).unwrap();
                bytes.extend(ADDED);
                fs::write(self.at("report"), bytes).unwrap();
                "Works"
            }
            Does::LosesList => {
                fs::remove_file(self.folder.path().join(RECORD)).ok()?;
                "Loses"
            }
        };
        self.write_down(Some(action), "", &[], &[]);
        Some(())
    }

    /// Whether all files are those of this design. A person can add to the report unseen when the list
    /// is lost
    fn is_of(&self, design: usize) -> bool {
        let stl = if design == 2 { 1 } else { design };
        let report = self.contents("report");
        self.contents("plates") == design
            && self.contents("stl") == stl
            && (design != 2 || self.contents("extra") == 2)
            && (report == design
                || (report == design + 4 && !self.folder.path().join(RECORD).exists()))
    }

    /// What `files_in` says for one of the designs
    fn look(&mut self, design: usize) -> &'static str {
        let own = &self.known.designs[design - 1];
        let (said, stale, changed) = match own.design().files_in(self.folder.path()) {
            Ok(FilesIn::Nothing) => ("nothing", vec![], vec![]),
            Ok(FilesIn::OfThis(_)) => ("of this", vec![], vec![]),
            Ok(FilesIn::Stale { files, changed }) => ("stale", files, changed),
            Ok(FilesIn::Changed { files }) => ("changed", vec![], files),
            Err(fault) if fault.code == FaultCode::File => ("no report", vec![], vec![]),
            Err(fault) if fault.code == FaultCode::BadFile => ("bad report", vec![], vec![]),
            Err(fault) => panic!("the model has no word for {fault}"),
        };
        self.write_down(Some(&format!("Look({design})")), said, &stale, &changed);
        said
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        keep("there", std::mem::take(&mut self.lines));
    }
}

#[test]
fn what_is_in_a_folder_is_told_after_exports_and_work_of_a_person() {
    let known = Known::new();
    let exports: Vec<Does> = (1..=3)
        .flat_map(|design| [false, true].map(|is_anew| Does::Export { design, is_anew }))
        .collect();
    let touches = FILES
        .iter()
        .flat_map(|f| [Does::Removes(f.0), Does::Writes(f.0)]);
    let all: Vec<Does> = exports
        .iter()
        .copied()
        .chain(touches)
        .chain([Does::AddsToReport, Does::LosesList])
        .collect();
    // everything twice when somebody compares the steps, and an export after each touch otherwise
    let (firsts, thirds) = match wanted() {
        Some(_) => (&[1, 2, 3][..], &all),
        None => (&[2][..], &exports),
    };
    let mut told = BTreeMap::<_, usize>::new();
    for &design in firsts {
        for &second in &all {
            for &third in thirds {
                let mut place = Place::new(&known);
                assert_eq!(place.look(design), "nothing");
                let first = Does::Export {
                    design,
                    is_anew: false,
                };
                for what in [first, second, third] {
                    if place.does(what).is_none() {
                        break;
                    }
                    for own in 1..=3 {
                        let said = place.look(own);
                        *told.entry(said).or_default() += 1;
                        assert!(
                            said != "of this" || place.is_of(own),
                            "{first:?} {second:?} {third:?}"
                        );
                    }
                }
            }
        }
    }
    for said in ["of this", "stale", "changed", "no report", "bad report"] {
        assert!(told.get(said).is_some_and(|&count| count > 10), "{told:?}");
    }
}

// the answers about the layout go behind those about the requirements, so the report is another one
#[test]
#[should_panic(expected = "report.json")]
fn a_second_export_of_a_design_with_a_requirement_changes_no_file() {
    let verified = design_of(10.0, &["base", "lid"], Some(50.0))
        .verify(&Exceptions::none())
        .unwrap();
    let folder = TempDir::new().unwrap();
    verified.export(folder.path()).unwrap();
    let again = verified.export(folder.path()).unwrap();
    assert!(again.saved.written.is_empty(), "{:?}", again.saved.written);
}
