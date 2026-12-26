//! Designs that change between real exports, as the model in `proofs/models/folder` has them
//!
//! What is in the folder after each step comes from the files alone. With `FERUSCAD_STEP_LOGS` the
//! steps go into lists for WarpSpec. Without it these are tests like any other

use std::fs;
use std::path::Path;

use feruscad_check::{Limits, read_file};
use serde_json::{Value, json};
use tempfile::TempDir;

use super::super::file::File;
use super::super::save::{Leftovers, RECORD, save_on};
use super::drawn::{export_as, files_of};
use super::lists::{keep, wanted};
use super::moves::Moves;
use super::{FaultCode, Result};
use crate::design::Design;
use crate::export::{Export, FilesIn};
use crate::mm;
use crate::part::Part;
use crate::point::Point3;
use crate::printer::Printer;
use crate::require::Requirement;
use crate::solid::Solid;
use crate::verify::{Exceptions, Verified};

/// The designs of the model. The length of the base tells which one a file is of
const DESIGNS: [(&str, f64, &[&str]); 6] = [
    ("small", 10.0, &["base", "lid"]),
    ("large", 11.0, &["base", "lid"]),
    ("loose", 12.0, &["base", "lid"]),
    ("spare", 13.0, &["base", "lid", "spare"]),
    ("other", 14.0, &["base", "lid", "other"]),
    ("turned", 15.0, &["lid", "base"]),
];

/// The answer of `loose` that does not hold
const LOOSE: &str = "size:base";

fn design(name: &str) -> Design {
    let &(_, base, parts) = DESIGNS.iter().find(|d| d.0 == name).unwrap();
    design_of(base, parts, if name == "loose" { 11.5 } else { 50.0 })
}

/// Blocks side by side. The base has this length, and the design wants at most `most`
pub(super) fn design_of(base: f64, parts: &[&str], most: f64) -> Design {
    let part = |id: &&str| {
        let long = if *id == "base" { base } else { 10.0 };
        let solid = Solid::block(mm(long), mm(10.0), mm(10.0), Point3::ORIGIN).unwrap();
        // apart from each other, so that none is inside another
        let at = ["base", "lid", "spare", "other"]
            .iter()
            .position(|n| n == id);
        let away = Point3::new(mm(40.0 * at.unwrap() as f64), mm(0.0), mm(0.0));
        Part::new(id, &solid).unwrap().with_place(away).unwrap()
    };
    let parts: Vec<Part> = parts.iter().map(part).collect();
    let base = parts.iter().find(|p| p.name().as_str() == "base").unwrap();
    let size = Requirement::fits_in(base, (mm(most), mm(50.0), mm(50.0))).unwrap();
    Design::new(&Printer::unmeasured(), parts, vec![], vec![size]).unwrap()
}

/// The design whose base has the length of this one
fn owner(meshes: &[feruscad_check::NamedMesh]) -> &'static str {
    let base = meshes.iter().find(|m| m.name == "base").unwrap();
    let bounds = base.mesh.bounds();
    let long = bounds.high.x - bounds.low.x;
    let near = |d: &&(&str, f64, &[&str])| (d.1 - long).abs() < 0.01;
    DESIGNS.iter().find(near).unwrap().0
}

fn json_of(path: &Path) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    Some(serde_json::from_slice(&bytes).unwrap())
}

/// A folder with somebody who changes the design and exports it
struct Desk {
    folder: TempDir,
    design: &'static str,
    excepts: Vec<&'static str>,
    verified: Option<Verified>,
    /// How often somebody asked for something, which the model counts up to 20
    begun: usize,
    lines: Vec<Value>,
}

impl Desk {
    fn new(design: &'static str) -> Self {
        let mut desk = Self {
            folder: TempDir::new().unwrap(),
            design,
            excepts: vec![],
            verified: None,
            begun: 0,
            lines: vec![],
        };
        desk.write_down(None, "");
        desk
    }

    fn file(&self, path: &str) -> std::path::PathBuf {
        self.folder.path().join(path)
    }

    fn write_down(&mut self, action: Option<&str>, said: &str) {
        let read = |path: &str| read_file(&self.file(path), &Limits::USUAL).ok();
        let project = read("design.3mf");
        let lists: Vec<&str> = project.iter().flatten().map(|m| m.name.as_str()).collect();
        let report = json_of(&self.file("report.json"));
        let digest = report.as_ref().map(|r| r["digest"].clone());
        let reported = digest.map(|digest| {
            let is_own = |d: &&(&str, f64, &[&str])| design(d.0).digest().to_string() == digest;
            DESIGNS.iter().find(is_own).unwrap().0
        });
        let answers = |report: &Value| {
            let all = report["answers"].as_array().unwrap().iter();
            let open = all.filter(|a| a["verdict"] != "holds");
            open.map(|a| a["id"].clone()).collect::<Vec<_>>()
        };
        let is_marked = json_of(&self.file(RECORD)).is_some_and(|list| list["is_mixed"] == true);
        let remembers = json_of(&self.file("part-order.json")).map_or_else(Vec::new, |order| {
            let parts = order["parts"].as_array().unwrap().iter();
            parts.map(|p| p["id"].clone()).collect()
        });
        let none = "none";
        let mut line = json!({ "state": {
            "design": self.design,
            "excepts": { "#set": self.excepts },
            "verified": self.verified.as_ref().map_or(none, |_| self.design),
            "of": {
                "3mf": project.as_deref().map_or(none, owner),
                "parts": read("parts/base.stl").as_deref().map_or(none, |m| {
                    let named = m.iter().map(|m| feruscad_check::NamedMesh {
                        name: "base".into(),
                        ..m.clone()
                    });
                    owner(&named.collect::<Vec<_>>())
                }),
                "report": reported.unwrap_or(none),
            },
            "lists": lists,
            "remembers": remembers,
            "report": {
                "open": { "#set": report.as_ref().map_or_else(Vec::new, answers) },
                "excepts": { "#set": report.as_ref().map_or_else(|| json!([]), |r| r["exceptions"].clone()) },
            },
            "marked": is_marked,
            "said": said,
            "begun": self.begun % 20,
        }});
        if let Some(action) = action {
            line["action"] = action.into();
        }
        self.lines.push(line);
    }

    /// Changes the design or what somebody goes on without, and then verifies it. Another pair than
    /// before gives another line
    fn turn_to(&mut self, design: &'static str, excepts: &[&'static str]) -> bool {
        if (self.design, &self.excepts[..]) != (design, excepts) {
            self.design = design;
            self.excepts = excepts.into();
            self.verified = None;
            self.begun += 1;
            self.write_down(Some("Change"), "");
        }
        if self.verified.is_none() {
            let exceptions = Exceptions::named(self.excepts.iter().copied());
            self.verified = self::design(design).verify(&exceptions).ok();
            self.begun += 1;
            let said = if self.verified.is_some() {
                ""
            } else {
                "refused"
            };
            self.write_down(Some("Verify"), said);
        }
        self.verified.is_some()
    }

    fn export(&mut self, is_anew: bool) -> &'static str {
        self.begun += 1;
        let action = ["Export", "ExportAnew"][usize::from(is_anew)];
        self.write_down(Some(action), "");
        let said = word(&export_as(
            self.verified.as_ref().unwrap(),
            self.folder.path(),
            is_anew,
        ));
        if said == "done" {
            self.write_down(Some("Finish"), said);
            assert_eq!(self.look(), "same");
        } else {
            // it was refused at once
            self.lines.pop();
            self.write_down(Some(action), said);
        }
        said
    }

    /// An export that is killed after so many moves, or nothing when it has no more of them
    fn killed_export(&mut self, is_anew: bool, moves: usize) -> Option<()> {
        // the line of the beginning has what was there before
        self.begun += 1;
        self.write_down(Some(["Export", "ExportAnew"][usize::from(is_anew)]), "");
        let verified = self.verified.as_ref().unwrap();
        if cut_off_export(verified, self.folder.path(), is_anew, moves)
            .unwrap()
            .is_none()
        {
            self.begun -= 1;
            self.lines.pop();
            return None;
        }
        let said = ["killed", "killed anew"][usize::from(is_anew)];
        self.write_down(Some("Kill"), said);
        let found = self.look();
        // an answer about a folder with the mark, or without a report, would be a guess
        let has_report = self.file("report.json").exists();
        let is_guess = self.is_marked() || (!has_report && self.file("part-order.json").exists());
        assert_eq!(found == "cannot tell", is_guess);
        assert!(found != "same" || self.is_whole());
        Some(())
    }

    /// What `files_in` says about the folder and the design
    fn look(&mut self) -> &'static str {
        let found = self::design(self.design).files_in(self.folder.path());
        let said = match found {
            Ok(FilesIn::Nothing) => "nothing",
            Ok(FilesIn::OfThis(_)) => "same",
            Ok(FilesIn::Stale { changed, .. }) if changed.is_empty() => "stale",
            // the mark of an export anew that was cut off, or no report
            Err(fault) if [FaultCode::OrderChanged, FaultCode::File].contains(&fault.code) => {
                "cannot tell"
            }
            other => panic!("the model has no word for {other:?}"),
        };
        self.write_down(Some("Check"), said);
        said
    }

    /// Whether every file is of the design
    fn is_whole(&self) -> bool {
        let of = &self.lines.last().unwrap()["state"]["of"];
        ["3mf", "parts", "report"]
            .iter()
            .all(|kind| of[kind] == self.design)
    }

    /// Whether an export that lays the folder out anew was cut off here
    fn is_marked(&self) -> bool {
        self.lines.last().unwrap()["state"]["marked"] == true
    }

    /// The parts that the folder remembers
    fn remembered(&self) -> Vec<String> {
        let last = &self.lines.last().unwrap()["state"]["remembers"];
        serde_json::from_value(last.clone()).unwrap()
    }
}

/// Also the steps before a test fails go into the list
impl Drop for Desk {
    fn drop(&mut self) {
        if !self.lines.is_empty() {
            keep("folder", std::mem::take(&mut self.lines));
        }
    }
}

/// An export that is killed after so many moves. Gives its files, or nothing when it has no more moves
///
/// The files come from a whole export into a copy of the folder, and then the same function writes
/// them here, on a disk that is gone after the moves
pub(super) fn cut_off_export(
    verified: &Verified,
    folder: &Path,
    is_anew: bool,
    moves: usize,
) -> Result<Option<Vec<File>>> {
    let copy = TempDir::new().unwrap();
    copy_all(folder, copy.path());
    let made = export_as(verified, copy.path(), is_anew)?;
    // the list of the files, those that are new, and the list once more
    if moves > made.saved.written.len() + 1 {
        return Ok(None);
    }
    // which of them guard the others or are spare is what the code itself says
    let own = files_of(verified);
    let files = made.files.iter().map(|path| {
        let inner = path.strip_prefix(copy.path()).unwrap().to_str().unwrap();
        let file = File::new(inner, fs::read(path).unwrap()).unwrap();
        let own = own.iter().find(|f| f.path() == inner).unwrap();
        if own.guards() {
            file.guarding()
        } else if own.is_spare() {
            file.spare()
        } else {
            file
        }
    });
    let files: Vec<File> = files.collect();
    let leftovers = [Leftovers::Keep, Leftovers::Remove][usize::from(is_anew)];
    save_on(&Moves::until(moves), folder, &files, leftovers).unwrap_err();
    Ok(Some(files))
}

/// What an export said, in the words of the model
fn word(outcome: &Result<Export>) -> &'static str {
    match outcome {
        Ok(_) => "done",
        Err(fault) if fault.code == FaultCode::OrderChanged => "order changed",
        Err(fault) => panic!("the model has no word for {fault}"),
    }
}

fn copy_all(from: &Path, to: &Path) {
    for file in fs::read_dir(from).unwrap() {
        let file = file.unwrap();
        let next = to.join(file.file_name());
        if file.file_type().unwrap().is_dir() {
            fs::create_dir(&next).unwrap();
            copy_all(&file.path(), &next);
        } else {
            fs::copy(file.path(), next).unwrap();
        }
    }
}

/// The exceptions that a design needs
fn needed(design: &str) -> &'static [&'static str] {
    if design == "loose" { &[LOOSE] } else { &[] }
}

/// The designs that take part, which are all of them when somebody compares the steps
fn names(few: &[&'static str]) -> Vec<&'static str> {
    if wanted().is_some() {
        return DESIGNS.map(|d| d.0).into();
    }
    few.into()
}

/// Kills an export of `second` after so many moves, over one of `first` or into an empty folder, and
/// then exports `third`. Gives whether that went through at once, or nothing when no kill was left
fn after_a_kill(
    first: Option<&'static str>,
    second: &'static str,
    is_anew: bool,
    moves: usize,
    third: &'static str,
) -> Option<bool> {
    let name = format!("{first:?} {second} {is_anew} {moves} {third}");
    let mut desk = Desk::new(first.unwrap_or(second));
    if let Some(first) = first {
        assert!(desk.turn_to(first, needed(first)));
        assert_eq!(desk.export(false), "done");
        assert!(desk.is_whole());
    }
    assert!(desk.turn_to(second, needed(second)));
    if let (Some(first), false) = (first, is_anew) {
        // an export with other parts in the same places is refused, so nothing is there to kill
        let mut copy = Desk::new(first);
        copy.lines.clear();
        copy_all(desk.folder.path(), copy.folder.path());
        let made = export_as(desk.verified.as_ref().unwrap(), copy.folder.path(), false);
        if word(&made) == "order changed" {
            let files = |desk: &Desk| fs::read(desk.file(RECORD)).unwrap();
            assert_eq!(files(&copy), files(&desk));
            assert_eq!(desk.export(false), "order changed");
            return None;
        }
    }
    desk.killed_export(is_anew, moves)?;
    assert!(desk.turn_to(third, needed(third)));
    let found = desk.look();
    assert!(found != "same" || desk.is_whole(), "{name}");
    // nothing has moved yet, so the files of the first design are all there
    assert!(moves > 0 || (found == "same") == (Some(third) == first));
    let remembered = desk.remembered();
    let own = design(third);
    let own = own.parts().iter().map(|p| p.name().as_str());
    let is_marked = desk.is_marked();
    // the mark comes with the first move, and only such an export over another one has it
    assert_eq!(is_marked, is_anew && moves > 0 && first.is_some(), "{name}");
    let goes = !is_marked && remembered.iter().zip(own).all(|(a, b)| a == b);
    let wanted = if goes { "done" } else { "order changed" };
    assert_eq!(desk.export(false), wanted, "{name}");
    assert!(!goes || desk.is_whole());
    // the way out that a refusal names, which is there after every kill
    if !goes {
        assert_eq!(desk.export(true), "done");
        assert!(desk.is_whole() && !desk.is_marked());
    }
    Some(goes)
}

#[test]
fn a_folder_after_a_kill_takes_a_design_whose_parts_go_with_what_it_remembers() {
    let mut said = [0, 0];
    let firsts = names(&["small", "spare"]).into_iter().map(Some);
    for first in firsts.chain([None]) {
        for second in names(&["large", "other", "turned"]) {
            for is_anew in [false, true] {
                for (moves, third) in (0..).flat_map(|n| [(n, "small"), (n, "other")]) {
                    match after_a_kill(first, second, is_anew, moves, third) {
                        Some(goes) => said[usize::from(goes)] += 1,
                        None => break,
                    }
                }
            }
        }
    }
    assert!(said.iter().all(|&count| count > 10), "{said:?}");
}

#[test]
fn an_exception_is_about_the_answer_of_its_name_and_the_report_shows_it() {
    for design in names(&["small", "loose"]) {
        let mut desk = Desk::new(design);
        for excepts in [&[][..], &["bed:lid"], &[LOOSE], &["plate-gap:lid+spare"]] {
            // a plate gap has an answer only where it is too small, so its name is likely a slip here
            let is_known = excepts != ["plate-gap:lid+spare"];
            let is_good = is_known && (design != "loose" || excepts == [LOOSE]);
            assert_eq!(desk.turn_to(design, excepts), is_good);
            if is_good {
                assert_eq!(desk.export(false), "done");
                let report = &desk.lines.last().unwrap()["state"]["report"];
                assert_eq!(report["open"]["#set"], json!(needed(design)));
                assert_eq!(report["excepts"]["#set"], json!(excepts));
            }
        }
    }
}
