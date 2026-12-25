//! Folders that a person works in between exports, as the model in `proofs/models/there` has them
//!
//! With `FERUSCAD_STEP_LOGS` the answers of `files_in` go into lists for WarpSpec. Without it this is
//! a test like any other

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tempfile::TempDir;

use super::super::save::RECORD;
use super::FaultCode;
use super::designs::{cut_off_export, design_of};
use super::drawn::{export_as, files_of};
use super::lists::{keep, wanted};
use crate::export::FilesIn;
use crate::verify::{Exceptions, Verified};

/// The files that the model has, by its names, and the one of each that a person changes. The STL file
/// is the same in the first two designs, and only the second one has the extra one
const FILES: [(&str, &str); 4] = [
    ("plates", "design.3mf"),
    ("stl", "parts/base.stl"),
    ("extra", "parts/spare.stl"),
    ("report", "report.json"),
];

/// Files by their paths in the folder
type Files = BTreeMap<String, Vec<u8>>;

/// The file of the model that this one is a part of. The report names no picture, so nothing is told
/// about them
fn group_of(path: &str) -> Option<&'static str> {
    match path {
        "report.json" => Some("report"),
        _ if path.starts_with("pictures/") => None,
        _ if path.ends_with("/base.stl") => Some("stl"),
        _ if path.ends_with("/spare.stl") => Some("extra"),
        _ => Some("plates"),
    }
}

fn groups_of<'a>(
    files: impl Iterator<Item = (&'a str, &'a [u8])>,
) -> BTreeMap<&'static str, Files> {
    let mut groups = BTreeMap::<_, Files>::new();
    for (path, bytes) in files {
        if let Some(name) = group_of(path) {
            let group = groups.entry(name).or_default();
            group.insert(path.into(), bytes.into());
        }
    }
    groups
}

/// What somebody writes who does not care what was there
const OWN: &[u8] = b"mine";
/// What a person adds to a report, which can still be read then
const ADDED: &[u8] = b"\n \n";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    Export {
        design: usize,
        is_anew: bool,
    },
    /// An export that is killed after so many moves
    IsKilled {
        design: usize,
        is_anew: bool,
        moves: usize,
    },
    Removes(&'static str),
    Writes(&'static str),
    AddsToReport,
    LosesList,
}

/// Three designs and what their exports write, by the number of the first design that writes it
struct Known {
    designs: Vec<Verified>,
    contents: Vec<(&'static str, Files, usize)>,
}

impl Known {
    fn new() -> Self {
        let designs = [
            design_of(10.0, &["base", "lid"], 50.0),
            design_of(10.0, &["base", "lid", "spare"], 50.0),
            design_of(11.0, &["base", "lid"], 50.0),
        ];
        let designs: Vec<Verified> = designs
            .into_iter()
            .map(|d| d.verify(&Exceptions::none()).unwrap())
            .collect();
        let mut contents = Vec::new();
        for (design, number) in designs.iter().zip(1..) {
            let files = files_of(design);
            let groups = groups_of(files.iter().map(|f| (f.path(), f.bytes())));
            contents.extend(
                groups
                    .into_iter()
                    .map(|(name, files)| (name, files, number)),
            );
        }
        Self { designs, contents }
    }

    /// Whether this design has such a file
    fn has(&self, name: &str, design: usize) -> bool {
        self.contents.iter().any(|k| k.0 == name && k.2 == design)
    }
}

struct Place<'a> {
    known: &'a Known,
    folder: TempDir,
    /// What an export wrote that kept to the places of parts from before, which moves them on the plates
    kept_places: Vec<(&'static str, Files, usize)>,
    /// The files whose export was killed on its way, with its design, until another one writes them
    cut_off: BTreeMap<&'static str, usize>,
    lines: Vec<Value>,
}

impl<'a> Place<'a> {
    fn new(known: &'a Known) -> Self {
        let mut place = Self {
            known,
            folder: TempDir::new().unwrap(),
            kept_places: vec![],
            cut_off: BTreeMap::new(),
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
            let is_there = |(path, bytes): (&String, &Vec<u8>)| {
                fs::read(self.folder.path().join(path)).is_ok_and(|now| now == *bytes)
            };
            let mut all = self.known.contents.iter().chain(&self.kept_places);
            let found = all.find(|k| k.0 == name && k.1.iter().all(is_there));
            return match (found, self.cut_off.get(name)) {
                (Some(found), _) => found.2,
                // some of them are new, and the look calls them stale then, as when all of them are
                (None, Some(&design)) => self.first_with(name, design),
                (None, None) => panic!("nobody wrote this {name}"),
            };
        }
        let report: Value = serde_json::from_slice(&bytes).unwrap();
        let is_own = |d: &Verified| d.design().digest().to_string() == report["digest"];
        let number = 1 + self.known.designs.iter().position(is_own).unwrap();
        number + if bytes.ends_with(ADDED) { 4 } else { 0 }
    }

    /// The first design whose file of this name is the same as that of this design
    fn first_with(&self, name: &str, design: usize) -> usize {
        let contents = &self.known.contents;
        let own = contents.iter().find(|k| k.0 == name && k.2 == design);
        let own = &own.unwrap().1;
        contents
            .iter()
            .find(|k| k.0 == name && k.1 == *own)
            .unwrap()
            .2
    }

    /// Only the plates depend on what was there, and only when another layout was
    fn learn<'b>(&mut self, design: usize, files: impl Iterator<Item = (&'b str, &'b [u8])>) {
        let plates = groups_of(files).remove("plates").unwrap();
        self.kept_places.push(("plates", plates, design));
    }

    fn write_down(
        &mut self,
        action: Option<&str>,
        said: &str,
        stale: &[PathBuf],
        changed: &[PathBuf],
    ) {
        let file: BTreeMap<_, _> = FILES.iter().map(|f| (f.0, self.contents(f.0))).collect();
        let named = |files: &[PathBuf]| {
            let is_named = |(name, own): &&(&str, &str)| {
                files.iter().any(|path| {
                    let path = path.strip_prefix(self.folder.path()).unwrap();
                    // a person only changed this one, and the others go on as they were
                    if file[name] == 4 {
                        return path == Path::new(own);
                    }
                    group_of(path.to_str().unwrap()) == Some(*name)
                })
            };
            let named: Vec<_> = FILES.iter().filter(is_named).map(|f| f.0).collect();
            json!({ "#set": named })
        };
        let (stale, changed) = (named(stale), named(changed));
        let mut line = json!({ "state": {
            "file": file,
            "said": said,
            "stale": stale,
            "changed": changed,
        }});
        if let Some(action) = action {
            line["action"] = action.into();
        }
        self.lines.push(line);
    }

    /// An export is on its way. What it does to the files until it ends is for the search to find
    fn begins(&mut self, design: usize, is_anew: bool) {
        let is = if is_anew { "TRUE" } else { "FALSE" };
        let begins = format!("Begins({design},{is})");
        self.lines
            .push(json!({ "action": begins, "state": { "said": "" } }));
    }

    /// Whether the list says that an export which lays the folder out anew was cut off
    fn is_marked(&self) -> bool {
        let Ok(list) = fs::read(self.folder.path().join(RECORD)) else {
            return false;
        };
        let list: Value = serde_json::from_slice(&list).unwrap();
        list["is_mixed"] == true
    }

    /// Does it, or gives nothing when that would change nothing
    fn does(&mut self, what: Does) -> Option<()> {
        let action = match what {
            Does::Export { design, is_anew } => {
                let verified = &self.known.designs[design - 1];
                let made = export_as(verified, self.folder.path(), is_anew);
                let is = if is_anew { "TRUE" } else { "FALSE" };
                match made {
                    Ok(export) => {
                        let read = export.files.iter().map(|path| {
                            let inner = path.strip_prefix(self.folder.path()).unwrap();
                            (inner.to_str().unwrap().to_owned(), fs::read(path).unwrap())
                        });
                        let files: Files = read.collect();
                        self.learn(
                            design,
                            files.iter().map(|(p, b)| (p.as_str(), b.as_slice())),
                        );
                        self.cut_off.retain(|name, _| !self.known.has(name, design));
                        self.begins(design, is_anew);
                        self.write_down(Some(&format!("Done({design},{is})")), "done", &[], &[])
                    }
                    Err(fault) => {
                        // without a report nobody can say that the folder is marked, but it is refused
                        let is_marked = self.is_marked() && !is_anew;
                        let is_known = fault.code == FaultCode::NotOurs
                            || (is_marked && fault.code == FaultCode::OrderChanged);
                        assert!(is_known, "{fault}");
                        let action = format!("Refused({design},{is})");
                        self.write_down(Some(&action), "refused", &[], &[]);
                    }
                }
                return Some(());
            }
            Does::IsKilled {
                design,
                is_anew,
                moves,
            } => {
                let verified = &self.known.designs[design - 1];
                let files =
                    cut_off_export(verified, self.folder.path(), is_anew, moves).unwrap()?;
                self.learn(design, files.iter().map(|f| (f.path(), f.bytes())));
                let own = FILES.iter().filter(|f| self.known.has(f.0, design));
                self.cut_off.extend(own.map(|f| (f.0, design)));
                self.begins(design, is_anew);
                let is = if is_anew { "TRUE" } else { "FALSE" };
                self.write_down(Some(&format!("Stops({design},{is})")), "killed", &[], &[]);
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
            Err(fault) if fault.code == FaultCode::OrderChanged => ("mixed", vec![], vec![]),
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

#[test]
fn what_a_killed_export_leaves_is_never_called_the_work_of_a_person() {
    let known = Known::new();
    let exports: Vec<(usize, bool)> = (1..=3)
        .flat_map(|design| [false, true].map(|is_anew| (design, is_anew)))
        .collect();
    let firsts = match wanted() {
        Some(_) => &[1, 2, 3][..],
        None => &[2],
    };
    let mut told = BTreeMap::<_, usize>::new();
    for &before in firsts {
        for &(design, is_anew) in &exports {
            // the disk that is gone before the first move has nothing new
            for moves in 1.. {
                let mut place = Place::new(&known);
                let first = Does::Export {
                    design: before,
                    is_anew: false,
                };
                place.does(first).unwrap();
                let second = Does::IsKilled {
                    design,
                    is_anew,
                    moves,
                };
                if place.does(second).is_none() {
                    // the same design again only has the list to move
                    assert!(moves > 3 || design == before, "{first:?} {second:?}");
                    break;
                }
                // each of the exports comes after some of the kills
                let (design, is_anew) = exports[moves % exports.len()];
                for third in [None, Some(Does::Export { design, is_anew })] {
                    if let Some(third) = third {
                        place.does(third).unwrap();
                    }
                    for own in 1..=3 {
                        let said = place.look(own);
                        *told.entry(said).or_default() += 1;
                        let what = format!("{first:?} {second:?} {third:?}");
                        assert!(said != "of this" || place.is_of(own), "{what}");
                        let changed = &place.lines.last().unwrap()["state"]["changed"];
                        assert_eq!(changed["#set"], json!([]), "{what}");
                    }
                }
            }
        }
    }
    for said in ["of this", "stale", "mixed"] {
        assert!(told.get(said).is_some_and(|&count| count > 10), "{told:?}");
    }
}
