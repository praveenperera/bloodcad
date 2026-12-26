//! What models of an export found about a folder where one was cut off, in the real code

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::slice;

use tempfile::TempDir;

use super::super::disk::{Disk, Host};
use super::super::file::File;
use super::super::save::{Leftovers, RECORD, STAGING, save, save_on};
use super::FaultCode;
use crate::design::Design;
use crate::export::FilesIn;
use crate::mm;
use crate::part::Part;
use crate::point::Point3;
use crate::printer::Printer;
use crate::solid::Solid;
use crate::verify::{Exceptions, Verified};

/// Refuses some of the moves, or all from one on as if the program was killed there. To move a file
/// into place and to remove one count, copies in the staging folder do not
struct Moves<'a> {
    refuse: &'a [usize],
    kill: Option<usize>,
    done: Cell<usize>,
}

impl Moves<'_> {
    fn is_dead(&self) -> io::Result<()> {
        if self.kill.is_some_and(|at| self.done.get() >= at) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }

    fn is_next(&self) -> io::Result<()> {
        self.is_dead()?;
        let at = self.done.replace(self.done.get() + 1);
        if self.refuse.contains(&at) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }
}

impl Disk for Moves<'_> {
    fn make_dirs(&self, path: &Path) -> io::Result<()> {
        self.is_dead().and_then(|()| Host.make_dirs(path))
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.is_dead().and_then(|()| Host.write(path, bytes))
    }
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.is_dead().and_then(|()| Host.copy(from, to))
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.is_next()?;
        Host.rename(from, to)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        self.is_next().and_then(|()| Host.remove(path))
    }
    fn remove_all(&self, path: &Path) -> io::Result<()> {
        self.is_dead().and_then(|()| Host.remove_all(path))
    }
}

/// The disk of a program that panics where another one would be killed
struct Panics(Moves<'static>);

impl Panics {
    fn at(at: usize) -> Self {
        Self(killed_at(at))
    }

    fn or_panic<T>(&self, done: io::Result<T>) -> io::Result<T> {
        if self.0.is_dead().is_err() {
            panic!("a fault of the program");
        }
        done
    }
}

impl Disk for Panics {
    fn make_dirs(&self, path: &Path) -> io::Result<()> {
        self.or_panic(self.0.make_dirs(path))
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.or_panic(self.0.write(path, bytes))
    }
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.or_panic(self.0.copy(from, to))
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.or_panic(self.0.rename(from, to))
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        self.or_panic(self.0.remove(path))
    }
    fn remove_all(&self, path: &Path) -> io::Result<()> {
        self.or_panic(self.0.remove_all(path))
    }
}

/// Every file in a folder, also those of a run that was cut off
fn all_in(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(next) = open.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            let inner = path.strip_prefix(folder).unwrap().to_path_buf();
            if path.is_dir() {
                found.insert(inner, Vec::new());
                open.push(path);
            } else {
                found.insert(inner, fs::read(&path).unwrap());
            }
        }
    }
    found
}

fn blocks(names: &[&str]) -> Verified {
    let part = |name: &&str| {
        let solid = Solid::block(mm(10.0), mm(10.0), mm(10.0), Point3::ORIGIN).unwrap();
        Part::new(name, &solid).unwrap()
    };
    let parts = names.iter().map(part).collect();
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap();
    let open = match design.clone().verify(&Exceptions::none()) {
        Ok(verified) => return verified,
        Err(refused) => refused.report.open().map(|a| a.id()).collect::<Vec<_>>(),
    };
    design.verify(&Exceptions::named(open)).unwrap()
}

/// The disk of an export that is killed before the move with this number
fn killed_at(at: usize) -> Moves<'static> {
    Moves {
        refuse: &[],
        kill: Some(at),
        done: Cell::new(0),
    }
}

/// The files that an export cannot do without, so not the pictures
fn needed(files: &[File]) -> Vec<File> {
    files.iter().filter(|f| !f.is_spare()).cloned().collect()
}

/// A folder with these files from an export
fn folder_with(files: &[File]) -> TempDir {
    let out = TempDir::new().unwrap();
    save(out.path(), files, Leftovers::Keep).unwrap();
    out
}

/// Whether the project on disk is the one of these files
fn has_project(folder: &Path, files: &[File]) -> bool {
    let own = files.iter().find(|f| f.path() == "design.3mf").unwrap();
    fs::read(folder.join("design.3mf")).unwrap() == own.bytes()
}

#[test]
fn a_part_never_takes_the_place_of_one_that_a_killed_export_wrote_into_the_project() {
    let first = blocks(&["one", "two"]).files().unwrap();
    let files = blocks(&["one", "two", "spare"]).files().unwrap();
    let other = blocks(&["one", "two", "other"]);
    let mut listed = 0;
    let end = (0..60).find(|&at| {
        let out = folder_with(&first);
        let ended = save_on(&killed_at(at), out.path(), &files, Leftovers::Keep);
        // the project lists the spare part from here on
        let is_new = has_project(out.path(), &files);
        listed += usize::from(is_new && ended.is_err());
        let next = other.export(out.path());
        match at {
            // the list of files is all that moved
            0 | 1 => assert!(next.is_ok(), "nothing was written"),
            _ => assert_eq!(next.unwrap_err().code, FaultCode::OrderChanged, "{at}"),
        }
        assert!(at < 3 || is_new);
        ended.is_ok()
    });
    // the first round that came to its end, so every move before was one to be killed at
    assert!(end.is_some_and(|moves| moves > 8), "{end:?}");
    assert!(listed > 5, "{listed}");
}

#[test]
fn a_part_never_takes_the_place_of_one_that_a_failed_way_back_left_in_the_project() {
    let first = blocks(&["one", "two"]).files().unwrap();
    let all = blocks(&["one", "two", "spare"]).files().unwrap();
    let files = needed(&all);
    let other = blocks(&["one", "two", "other"]);
    let mut left = 0;
    // one move fails, and then a way back fails or the program is killed there
    for fails in 3..7 {
        // all of it goes back, and the order file too
        let out = folder_with(&first);
        let disk = Moves {
            refuse: &[fails],
            kill: None,
            done: Cell::new(0),
        };
        save_on(&disk, out.path(), &files, Leftovers::Keep).unwrap_err();
        assert!(!has_project(out.path(), &files));
        other.export(out.path()).unwrap();
        for back in fails + 1..2 * fails {
            for is_killed in [true, false] {
                let both = [fails, back];
                let disk = || Moves {
                    refuse: &both[..2 - usize::from(is_killed)],
                    kill: is_killed.then_some(back),
                    done: Cell::new(0),
                };
                // with pictures there is a second try without them, on a disk that works again
                let out = folder_with(&first);
                let ended = save_on(&disk(), out.path(), &all, Leftovers::Keep);
                assert_eq!(ended.is_err(), is_killed, "{fails} {back}");
                if has_project(out.path(), &all) {
                    let next = other.export(out.path()).unwrap_err();
                    assert_eq!(next.code, FaultCode::OrderChanged, "{fails} {back}");
                } else {
                    assert!(is_killed);
                }

                let out = folder_with(&first);
                let ended = save_on(&disk(), out.path(), &files, Leftovers::Keep);
                assert_eq!(ended.unwrap_err().code, FaultCode::File);
                if has_project(out.path(), &files) {
                    left += 1;
                    let next = other.export(out.path()).unwrap_err();
                    assert_eq!(next.code, FaultCode::OrderChanged, "{fails} {back}");
                }
            }
        }
    }
    assert!(left > 3, "{left}");
}

#[test]
fn only_another_fresh_export_follows_one_that_was_cut_off() {
    let first = blocks(&["one", "two"]);
    let second = blocks(&["two"]);
    let files = second.files().unwrap();
    let longer = [&["one", "two", "more"][..], &["two", "more"]].map(blocks);
    let old = first.files().unwrap();
    let gone: Vec<&str> = old
        .iter()
        .map(File::path)
        .filter(|&p| files.iter().all(|f| f.path() != p))
        .collect();
    assert!(gone.contains(&"parts/one.stl"), "{gone:?}");
    // how far each export came: files that are new, old ones that are gone, and the mark
    let mut states = Vec::new();
    let end = (0..60).find(|&at| {
        let out = TempDir::new().unwrap();
        save(out.path(), &old, Leftovers::Keep).unwrap();
        let read = |path: &str| fs::read(out.path().join(path)).ok();
        let is_new = |f: &&File| read(f.path()).as_deref() == Some(f.bytes());
        let started = files.iter().filter(is_new).count();
        let ended = save_on(&killed_at(at), out.path(), &files, Leftovers::Remove);
        let record = String::from_utf8(read(RECORD).unwrap()).unwrap();
        states.push((
            files.iter().filter(is_new).count() - started,
            gone.iter().filter(|p| read(p).is_none()).count(),
            record.contains("\"is_mixed\": true"),
        ));
        if ended.is_ok() {
            longer[1].export(out.path()).unwrap();
            return true;
        }
        if at == 0 {
            // the folder is still the one of the first design
            longer[0].export(out.path()).unwrap();
            return false;
        }
        for asked in [&first, &second] {
            let refused = asked.design().files_in(out.path()).unwrap_err();
            assert_eq!(refused.code, FaultCode::OrderChanged, "{at}");
            assert!(refused.hints[0].contains("anew"), "{refused}");
        }
        for next in &longer {
            let next = next.export(out.path());
            assert_eq!(next.unwrap_err().code, FaultCode::OrderChanged, "{at}");
        }
        // all that an export of everything does, without drawing the same pictures each time
        save(out.path(), &files, Leftovers::Remove).unwrap();
        longer[1].export(out.path()).unwrap();
        false
    });
    assert!(end.is_some_and(|moves| moves > 6), "{end:?}");
    // the mark is there before any other move, and until all of them are done
    let [none, marked, .., last, done] = states[..] else {
        panic!("{states:?}");
    };
    let moved = done.0;
    assert!(moved > 3, "{states:?}");
    assert_eq!((none, marked), ((0, 0, false), (0, 0, true)));
    assert_eq!(last, (moved, gone.len(), true));
    assert_eq!(done, (moved, gone.len(), false));
    // one more place to stop at than there are moves, and the mark comes and goes
    assert_eq!(states.len(), moved + gone.len() + 3);
}

#[test]
fn an_export_that_panics_leaves_the_folder_as_one_that_is_killed_there() {
    let first = blocks(&["one", "two"]).files().unwrap();
    let second = blocks(&["two", "more"]);
    let files = second.files().unwrap();
    for leftovers in [Leftovers::Keep, Leftovers::Remove] {
        let mut seen = 0;
        let end = (0..60).find(|&at| {
            let killed = folder_with(&first);
            let is_killed = save_on(&killed_at(at), killed.path(), &files, leftovers).is_err();
            let panicked = folder_with(&first);
            let disk = Panics::at(at);
            let export = || save_on(&disk, panicked.path(), &files, leftovers);
            let is_panic = catch_unwind(AssertUnwindSafe(export)).is_err();
            let (left, same) = (all_in(panicked.path()), all_in(killed.path()));
            // the last move and the end of the run have one place more to panic at
            if is_killed {
                assert!(is_panic, "{at}");
                assert_eq!(
                    left.keys().collect::<Vec<_>>(),
                    same.keys().collect::<Vec<_>>()
                );
                assert!(left == same, "other contents at {at}");
                seen += 1;
            }
            // nothing is locked, and the next run goes on from there
            save(panicked.path(), &files, Leftovers::Remove).unwrap();
            assert!(has_project(panicked.path(), &files));
            assert!(!panicked.path().join(STAGING).exists());
            !is_killed
        });
        assert!(end.is_some() && seen > 6, "{seen} of {end:?}");
    }
}

#[test]
fn a_failed_way_back_names_every_file_that_is_still_new() {
    let files =
        |by: &str| ["a", "b", "c"].map(|p| File::new(p, format!("{by} {p}").into_bytes()).unwrap());
    // the list, a and b move, c does not, and then b, a, both or none can go back
    for (refuse, new) in [(&[3, 4][..], 1), (&[3, 5], 1), (&[3, 4, 5], 2), (&[3], 0)] {
        let out = TempDir::new().unwrap();
        save(out.path(), &files("old"), Leftovers::Keep).unwrap();
        let disk = Moves {
            refuse,
            kill: None,
            done: Cell::new(0),
        };
        let fault = save_on(&disk, out.path(), &files("new"), Leftovers::Keep).unwrap_err();
        let said = fault.to_string();
        let mut found = 0;
        for path in ["a", "b"] {
            let there = out.path().join(path);
            let is_new = fs::read_to_string(&there).unwrap().starts_with("new");
            let is_named = said.contains(&there.display().to_string());
            assert_eq!(is_new, is_named, "{path}: {said}");
            found += usize::from(is_new);
        }
        assert_eq!(found, new, "{said}");
        save(out.path(), &files("next"), Leftovers::Keep).unwrap();
    }
}

#[test]
fn a_folder_where_an_export_was_cut_off_says_which_files_are_new() {
    let [first, second] = [&["one", "two"][..], &["one", "two", "spare"]].map(blocks);
    // no report names a picture, so none counts here
    let [all_old, all_new] = [&first, &second].map(|v| v.files().unwrap());
    let [old, files] = [&all_old, &all_new].map(|all| needed(all));
    let mut seen = Vec::new();
    (0..60).any(|at| {
        let out = TempDir::new().unwrap();
        let of = |files: &[File]| -> Vec<PathBuf> {
            files.iter().map(|f| out.path().join(f.path())).collect()
        };
        save(out.path(), &all_old, Leftovers::Keep).unwrap();
        let ended = save_on(&killed_at(at), out.path(), &all_new, Leftovers::Keep);
        let asked = [&first, &second].map(|v| v.design().files_in(out.path()).unwrap());
        let stale = |files: Vec<PathBuf>| FilesIn::Stale {
            files,
            changed: vec![],
        };
        // the files of the first design that the second export replaced
        let replaced: Vec<PathBuf> = old
            .iter()
            .map(|f| (f, out.path().join(f.path())))
            .filter(|(f, path)| fs::read(path).unwrap() != f.bytes())
            .map(|(_, path)| path)
            .collect();
        seen.push(replaced.len());
        // the report moves last of these, and from then on the folder is one of the second design
        let report = out.path().join("report.json");
        let is_done = fs::read(&report).unwrap() == files.last().unwrap().bytes();
        let wanted = match (replaced.is_empty(), is_done) {
            (true, _) => [FilesIn::OfThis(of(&old)), stale(of(&old))],
            (false, false) => [stale(replaced), stale(of(&old))],
            (false, true) => [stale(of(&files)), FilesIn::OfThis(of(&files))],
        };
        assert_eq!(asked, wanted, "{at}");

        // a file that somebody changed after that is told apart from the old ones
        let mine = out.path().join("parts/one.stl");
        fs::write(&mine, "mine").unwrap();
        for v in [&first, &second] {
            let (files, changed) = match v.design().files_in(out.path()).unwrap() {
                FilesIn::Stale { files, changed } => (files, changed),
                FilesIn::Changed { files } => (vec![], files),
                found => panic!("{at}: {found:?}"),
            };
            assert_eq!(changed, slice::from_ref(&mine));
            assert!(!files.contains(&mine));
        }
        ended.is_ok()
    });
    assert!(seen.is_sorted() && seen.len() > 8, "{seen:?}");
    assert_eq!((seen[0], seen[1]), (0, 0));
    assert!(seen[2] == 1 && *seen.last().unwrap() > 4, "{seen:?}");
}
