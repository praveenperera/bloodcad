//! The steps of an export as a list that people read, beside the models in `proofs/models`
//!
//! It needs no tool, so a change of the steps is noticed in every run of the tests. When one of
//! these fails on purpose, look whether the model still says what the code does, and change both

use std::cell::RefCell;
use std::io;
use std::path::Path;

use tempfile::TempDir;

use super::super::disk::{Disk, Host};
use super::super::file::File;
use super::super::save::{Leftovers, save, save_on};
use crate::design::Design;
use crate::mm;
use crate::part::Part;
use crate::point::Point3;
use crate::printer::Printer;
use crate::solid::Solid;
use crate::verify::Exceptions;

/// The real disk, with a line for each thing that somebody asks of it
struct Told<'a> {
    folder: &'a Path,
    lines: RefCell<Vec<String>>,
}

impl Told<'_> {
    fn tell(&self, what: &str, paths: &[&Path]) {
        let inner = |path: &&Path| {
            let inner = path.strip_prefix(self.folder).unwrap();
            let name = inner.display().to_string();
            if name.is_empty() {
                "the folder".into()
            } else {
                name
            }
        };
        let paths: Vec<String> = paths.iter().map(inner).collect();
        let line = format!("{what} {}", paths.join(" to "));
        self.lines.borrow_mut().push(line);
    }
}

impl Disk for Told<'_> {
    fn make_dirs(&self, path: &Path) -> io::Result<()> {
        self.tell("make", &[path]);
        Host.make_dirs(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.tell("write", &[path]);
        Host.write(path, bytes)
    }
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.tell("copy", &[from, to]);
        Host.copy(from, to)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.tell("move", &[from, to]);
        Host.rename(from, to)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        self.tell("remove", &[path]);
        Host.remove(path)
    }
    fn remove_all(&self, path: &Path) -> io::Result<()> {
        self.tell("remove", &[path]);
        Host.remove_all(path)
    }
}

const CHANGED: &str = "look whether the model beside this list still says what the code does";

#[test]
fn an_export_has_the_steps_of_the_model_of_saving() {
    let folder = TempDir::new().unwrap();
    let files = |by: &str, paths: &[&str]| -> Vec<File> {
        let file = |path: &&str| File::new(*path, format!("{by} {path}").into_bytes()).unwrap();
        paths.iter().map(file).collect()
    };
    save(
        folder.path(),
        &files("old", &["a", "gone"]),
        Leftovers::Keep,
    )
    .unwrap();
    let disk = Told {
        folder: folder.path(),
        lines: RefCell::default(),
    };
    let next = files("new", &["a", "b"]);
    save_on(&disk, folder.path(), &next, Leftovers::Remove).unwrap();
    let wanted = include_str!("../../../../../proofs/models/save/steps.txt");
    let wanted: Vec<&str> = wanted.lines().collect();
    assert_eq!(disk.lines.into_inner(), wanted, "{CHANGED}");
}

#[test]
fn an_export_has_its_files_in_the_order_of_the_model_of_a_folder() {
    let solid = Solid::block(mm(10.0), mm(10.0), mm(10.0), Point3::ORIGIN).unwrap();
    let part = Part::new("base", &solid).unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    let files = design.verify(&Exceptions::none()).unwrap().files().unwrap();
    let folder = TempDir::new().unwrap();
    let disk = Told {
        folder: folder.path(),
        lines: RefCell::default(),
    };
    save_on(&disk, folder.path(), &files, Leftovers::Keep).unwrap();
    let lines = disk.lines.into_inner();
    let moved = |line: &String| {
        let to = line.strip_prefix("move .print-staging/new-")?;
        let (number, path) = to.split_once(" to ")?;
        number.parse::<usize>().ok().map(|_| path.to_owned())
    };
    let paths: Vec<String> = lines.iter().filter_map(moved).collect();
    let wanted = include_str!("../../../../../proofs/models/folder/files.txt");
    assert_eq!(paths, wanted.lines().collect::<Vec<_>>(), "{CHANGED}");
}
