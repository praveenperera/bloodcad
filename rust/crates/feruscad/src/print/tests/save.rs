//! Saving into a folder, also when it is stopped at any step
//!
//! A disk stands between the export and the real one, and does something before one of the steps:
//! it stops the export as a killed program would, or lets a second export into the same folder

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::{DirBuilderExt, symlink};
use std::path::Path;

use tempfile::TempDir;

use super::super::disk::{Disk, Host, hash};
use super::super::file::File;
use super::super::save::{Leftovers, Lock, MARK, RECORD, STAGING, save, save_on};
use super::{FaultCode, code, said};

const KEEP: Leftovers = Leftovers::Keep;

/// What happens before a step of an export
enum Meddle<'a> {
    /// Nothing more happens from here on
    Stop,
    /// The disk refuses this step and the other one, and does all others
    Refuse(usize),
    /// Another export comes in between, and stops at a step of its own
    Export { files: &'a [File], stop: usize },
}

/// Counts the steps that change the disk, and meddles before the one with the number `at`
struct Meddled<'a> {
    folder: &'a Path,
    at: usize,
    meddle: Meddle<'a>,
    done: Cell<usize>,
}

impl Meddled<'_> {
    /// Goes on to the next step, or fails like a program that does nothing more
    fn next(&self) -> io::Result<()> {
        let step = self.done.replace(self.done.get() + 1);
        match self.meddle {
            Meddle::Stop if step >= self.at => Err(ErrorKind::PermissionDenied.into()),
            Meddle::Refuse(other) if step == self.at || step == other => {
                Err(ErrorKind::PermissionDenied.into())
            }
            Meddle::Export { files, stop } if step == self.at => {
                stopped(self.folder, files, stop, Meddle::Stop);
                Ok(())
            }
            Meddle::Stop | Meddle::Refuse(_) | Meddle::Export { .. } => Ok(()),
        }
    }
}

impl Disk for Meddled<'_> {
    fn make_dirs(&self, path: &Path) -> io::Result<()> {
        self.next()?;
        Host.make_dirs(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        // the system makes the file first, and a program can end before it has all bytes
        self.next()?;
        Host.write(path, &[])?;
        self.next()?;
        Host.write(path, bytes)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.next()?;
        Host.copy(from, to)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.next()?;
        Host.rename(from, to)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        self.next()?;
        Host.remove(path)
    }

    fn remove_all(&self, path: &Path) -> io::Result<()> {
        self.next()?;
        Host.remove_all(path)
    }
}

/// Runs an export that something happens to before the step `at`. Gives whether it came to its end
fn stopped(folder: &Path, files: &[File], at: usize, meddle: Meddle<'_>) -> bool {
    let done = Cell::new(0);
    let disk = Meddled {
        folder,
        at,
        meddle,
        done,
    };
    save_on(&disk, folder, files, KEEP).is_ok()
}

fn file(path: &str, text: &str) -> File {
    File::new(path, text.into()).unwrap()
}

/// The files of an export. The text of each says whose it is and which path it was made for
fn files_of(by: &str, paths: &[&str]) -> Vec<File> {
    paths
        .iter()
        .map(|p| file(p, &format!("{by} {p}")))
        .collect()
}

fn text(folder: &Path, path: &str) -> String {
    fs::read_to_string(folder.join(path)).unwrap()
}

/// Whose file is at a path now, and which path it was made for
fn whose(folder: &Path, path: &str) -> (String, String) {
    let text = text(folder, path);
    let (by, made_for) = text.split_once(' ').unwrap();
    (by.into(), made_for.into())
}

/// Runs a test in a new folder that already has the files of an earlier export
fn after_old<T>(paths: &[&str], run: impl FnOnce(&Path) -> T) -> T {
    let base = TempDir::new().unwrap();
    if !paths.is_empty() {
        save(base.path(), &files_of("old", paths), KEEP).unwrap();
    }
    run(base.path())
}

#[test]
fn wherever_an_export_stops_each_file_is_whole_and_the_next_export_repairs_all() {
    let paths = ["a.stl", "b.stl", "parts/c.stl"];
    let end = (0..100).find(|&at| {
        after_old(&paths, |out| {
            let is_done = stopped(out, &files_of("new", &paths), at, Meddle::Stop);
            for path in paths {
                let (by, made_for) = whose(out, path);
                assert_eq!(made_for, path);
                assert!(by == "old" || by == "new");
            }
            save(out, &files_of("next", &paths), KEEP).unwrap();
            for path in paths {
                assert_eq!(whose(out, path).0, "next");
            }
            assert!(!out.join(STAGING).exists());
            // the record still knows a file that somebody changed
            fs::write(out.join("b.stl"), "my work").unwrap();
            let last = save(out, &files_of("last", &paths), KEEP);
            assert_eq!(code(last), FaultCode::NotOurs);
            assert_eq!(
                (text(out, "b.stl"), whose(out, "a.stl").0),
                ("my work".into(), "next".into())
            );
            is_done
        })
    });
    // the first round that came to its end, so every step before was one to stop at
    assert!(end.is_some_and(|steps| steps > 15), "{end:?}");
}

/// Lets a second export in at each step of a first one, where the second one also stops at each
/// step. Gives what `look` finds in the folder, with whether the first one came to its end
fn two_exports(old: &[&str], [first, second]: [&[&str]; 2], look: impl Fn(&Path, bool)) {
    let (first, second) = (files_of("first", first), files_of("second", second));
    for at in 0..32 {
        for stop in 0..32 {
            let files = &second[..];
            let meddle = Meddle::Export { files, stop };
            after_old(old, |out| look(out, stopped(out, &first, at, meddle)));
        }
    }
}

#[test]
fn two_exports_into_one_folder_never_mix_and_leave_none_that_the_next_one_refuses() {
    let paths = ["base.stl", "lid.stl"];
    for other in [["lid.stl", "base.stl"], paths] {
        two_exports(&paths, [&paths, &other], |out, is_done| {
            let [base, lid] = paths.map(|path| whose(out, path));
            assert_eq!([&base.1, &lid.1], paths, "under the name of another");
            // the first export says that it wrote all of its files
            assert!(!is_done || base.0 == lid.0, "{} and {}", base.0, lid.0);
            save(out, &files_of("next", &paths), KEEP).unwrap();
        });
    }
}

#[test]
fn an_export_that_ended_well_has_its_own_files_also_beside_one_of_another_design() {
    two_exports(&[], [&["handle.3mf"], &["vase.3mf"]], |out, is_done| {
        if is_done {
            let whose = whose(out, "handle.3mf");
            assert_eq!(whose, ("first".into(), "handle.3mf".into()));
        }
    });
}

#[test]
fn an_export_that_stops_while_it_clears_its_copies_does_not_stop_the_next_one() {
    let paths = ["base.stl", "lid.stl"];
    let left_at = |at| {
        after_old(&paths, |out| {
            stopped(out, &files_of("new", &paths), at, Meddle::Stop);
            let names = |e: io::Result<fs::DirEntry>| e.unwrap().file_name();
            let left = fs::read_dir(out.join(STAGING));
            let left: Vec<_> = left.into_iter().flatten().map(names).collect();
            // whatever is left there still says whose it is
            assert!(left.is_empty() || left.iter().any(|name| name == MARK));
            save(out, &files_of("next", &paths), KEEP).unwrap();
            left.len()
        })
    };
    let halfway = (0..32).filter(|&at| left_at(at) == 2).count();
    assert!(halfway > 0);
}

#[test]
fn a_run_that_stops_around_its_mark_never_leaves_a_folder_that_the_next_one_refuses() {
    // the mark is a folder, since a file is there before it is whole
    let marked = (0..32).filter(|&at| {
        after_old(&[], |out| {
            stopped(out, &files_of("new", &["base.stl"]), at, Meddle::Stop);
            let mark = out.join(STAGING).join(MARK);
            assert!(!mark.exists() || mark.is_dir());
            mark.exists()
        })
    });
    assert!(marked.count() > 0);
    // what a stop can leave before the first export ended: nothing in it, the mark alone, and the
    // mark of an earlier version, which was a file, with a copy beside it
    let left: [fn(&Path); 3] = [
        |_| {},
        |staging| fs::create_dir(staging.join(MARK)).unwrap(),
        |staging| {
            fs::write(staging.join(MARK), "").unwrap();
            fs::write(staging.join("new-0"), "half").unwrap();
        },
    ];
    for left in left {
        after_old(&[], |out| {
            let staging = out.join(STAGING);
            fs::create_dir(&staging).unwrap();
            left(&staging);
            let saved = save(out, &files_of("next", &["base.stl"]), KEEP).unwrap();
            assert_eq!(saved.written, ["base.stl"]);
            assert!(!staging.exists());
            assert_eq!(text(out, "base.stl"), "next base.stl");
        });
    }
}

#[test]
fn copies_that_an_earlier_version_left_without_their_mark_are_known_by_their_names() {
    let paths = ["base.stl", "lid.stl"];
    // it took the mark away first
    for (names, is_ours) in [
        (&["new-0", "old-0", "old-11"][..], true),
        (&["old-1"], true),
        (&["old-1", "notes.txt"], false),
        (&["new-"], false),
        (&["old-1a"], false),
    ] {
        after_old(&paths, |out| {
            let staging = out.join(STAGING);
            fs::create_dir(&staging).unwrap();
            for name in names {
                fs::write(staging.join(name), "a copy").unwrap();
            }
            let next = save(out, &files_of("next", &paths), KEEP);
            if is_ours {
                assert_eq!(next.unwrap().written, paths);
                assert!(whose(out, "lid.stl").0 == "next" && !staging.exists());
            } else {
                assert_eq!(code(next), FaultCode::NotOurs);
                assert_eq!(whose(out, "lid.stl").0, "old");
                assert_eq!(fs::read_dir(&staging).unwrap().count(), names.len());
            }
        });
    }
    // without a list of files that a run wrote, the names alone say nothing, and a folder with the
    // name of a copy is somebody's
    for make in [
        (|path| fs::write(path, "mine").unwrap()) as fn(&Path),
        |path| fs::create_dir(path).unwrap(),
    ] {
        after_old(&[], |out| {
            let copy = out.join(STAGING).join("old-1");
            fs::create_dir(out.join(STAGING)).unwrap();
            make(&copy);
            let next = save(out, &files_of("next", &["base.stl"]), KEEP);
            assert_eq!(code(next), FaultCode::NotOurs);
            assert!(copy.exists() && !out.join("base.stl").exists());
        });
    }
}

#[test]
fn a_second_export_is_told_to_wait_and_the_lock_goes_away_with_the_first() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    let files = files_of("first", &["base.stl"]);
    let lock = Lock::on(&Host, out).unwrap();
    let wait = save(out, &files, KEEP).unwrap_err();
    assert_eq!(wait.code, FaultCode::Busy);
    assert_eq!(
        wait.reason,
        "another export is writing into this folder now, so nothing was replaced. Export again when it is done"
    );
    assert!(!out.join("base.stl").exists());
    assert_eq!(lock.save(&files, KEEP).unwrap().written, ["base.stl"]);
    assert_eq!(save(out, &files, KEEP).unwrap().unchanged, ["base.stl"]);
    // one that failed keeps no lock either
    let double = save(out, &[files[0].clone(), files[0].clone()], KEEP);
    assert_eq!(said(double), "base.stl: it is there twice");
    assert_eq!(save(out, &files, KEEP).unwrap().unchanged, ["base.stl"]);
}

#[test]
fn a_folder_is_replaced_whole_and_only_when_an_export_wrote_it() {
    let base = TempDir::new().unwrap();
    let out = base.path().join("out");
    let first = [file("a.3mf", "a1"), file("sub/b.3mf", "b1")];
    let saved = save(&out, &first, KEEP).unwrap();
    assert_eq!(saved.written, ["a.3mf", "sub/b.3mf"]);
    let saved = save(&out, &first, KEEP).unwrap();
    assert_eq!((saved.written.len(), saved.unchanged.len()), (0, 2));
    let saved = save(&out, &[file("a.3mf", "a2"), file("c.3mf", "c1")], KEEP).unwrap();
    assert_eq!(saved.written, ["a.3mf", "c.3mf"]);
    assert_eq!(saved.leftover, ["sub/b.3mf"]);
    let texts = [text(&out, "a.3mf"), text(&out, "sub/b.3mf")];
    assert_eq!(texts, ["a2", "b1"]);
    assert!(!out.join(STAGING).exists());

    // a slicer saved its project over the last file. Nothing may change, not even the first file
    let place = |name: &str| out.join(name).display().to_string();
    fs::write(out.join("c.3mf"), "tuned").unwrap();
    let third = save(&out, &[file("a.3mf", "a3"), file("c.3mf", "c3")], KEEP);
    let changed = "it changed since it was written, and may be a project that you tuned.";
    assert!(said(third).starts_with(&format!("{}: {changed}", place("c.3mf"))));
    let texts = [text(&out, "a.3mf"), text(&out, "c.3mf")];
    assert_eq!(texts, ["a2", "tuned"]);

    // something else wrote a file with the name of a new one
    fs::write(out.join("d.3mf"), "other").unwrap();
    let fourth = save(&out, &[file("a.3mf", "a3"), file("d.3mf", "d1")], KEEP);
    let other = format!("{}: something else wrote it.", place("d.3mf"));
    assert!(said(fourth).starts_with(&other));
    symlink(out.join("a.3mf"), out.join("e.3mf")).unwrap();
    let fifth = save(&out, &[file("e.3mf", "e1")], KEEP);
    assert_eq!(code(fifth), FaultCode::NotOurs);
    assert_eq!(text(&out, "a.3mf"), "a2");

    for broken in ["{", "{\"version\": 2, \"files\": []}"] {
        fs::write(out.join(RECORD), broken).unwrap();
        assert_eq!(code(save(&out, &first, KEEP)), FaultCode::NotOurs);
    }
}

#[test]
fn a_fresh_start_takes_away_what_nobody_changed_and_only_inside_the_folder() {
    let base = TempDir::new().unwrap();
    let out = base.path().join("fresh");
    let all = [
        file("a.3mf", "a1"),
        file("sub/b.3mf", "b1"),
        file("old.3mf", "old"),
    ];
    save(&out, &all, KEEP).unwrap();
    fs::write(out.join("old.3mf"), "tuned").unwrap();
    let cleared = save(&out, &[file("a.3mf", "a2")], Leftovers::Remove).unwrap();
    assert_eq!(cleared.written, ["a.3mf"]);
    assert_eq!(
        (cleared.removed, cleared.leftover),
        (vec!["sub/b.3mf".into()], vec!["old.3mf".into()])
    );
    assert!(!out.join("sub/b.3mf").exists());
    assert_eq!(text(&out, "old.3mf"), "tuned");

    fs::write(base.path().join("mine.3mf"), "b1").unwrap();
    let list = text(&out, RECORD)
        .replace("old.3mf", "../mine.3mf")
        .replace(&hash(b"old"), &hash(b"b1"));
    fs::write(out.join(RECORD), list).unwrap();
    let next = save(&out, &[file("a.3mf", "a3")], Leftovers::Remove);
    assert_eq!(code(next), FaultCode::NotOurs);
    assert_eq!(text(base.path(), "mine.3mf"), "b1");
    assert_eq!(text(&out, "a.3mf"), "a2");
}

#[test]
fn a_failed_or_interrupted_save_loses_nothing() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    let first = [file("a.3mf", "a1")];
    save(out, &first, KEEP).unwrap();
    // nothing can be moved into this folder, which shows only after the first files are in place
    let locked = out.join("locked");
    fs::DirBuilder::new().mode(0o555).create(&locked).unwrap();
    let second = [
        file("a.3mf", "a2"),
        file("b.3mf", "b1"),
        file("locked/c.3mf", "c1"),
    ];
    assert_eq!(
        said(save(out, &second, KEEP)),
        format!(
            "{}: could not write it, so no file was changed: permission denied",
            locked.join("c.3mf").display()
        )
    );
    assert_eq!(text(out, "a.3mf"), "a1");
    assert!(!out.join("b.3mf").exists() && !out.join(STAGING).exists());
    assert_eq!(save(out, &first, KEEP).unwrap().unchanged, ["a.3mf"]);

    // the state when the power fails between two moves: both versions count, and copies are left
    let entry = |path: &str, all: &[&str]| {
        let hashes: Vec<String> = all
            .iter()
            .map(|t| format!("{:?}", hash(t.as_bytes())))
            .collect();
        format!(
            "{{\"path\": {path:?}, \"sha256\": [{}]}}",
            hashes.join(", ")
        )
    };
    let files = [entry("a.3mf", &["a1", "a2"]), entry("b.3mf", &["b1"])].join(", ");
    let record = format!("{{\"version\": 1, \"files\": [{files}]}}");
    fs::write(out.join(RECORD), record).unwrap();
    let staging = out.join(STAGING);
    fs::create_dir_all(staging.join(MARK)).unwrap();
    fs::write(staging.join("old-0"), "a1").unwrap();
    fs::write(out.join("a.3mf"), "a2").unwrap();
    let third = [file("a.3mf", "a3"), file("b.3mf", "b3")];
    assert_eq!(save(out, &third, KEEP).unwrap().written, ["a.3mf", "b.3mf"]);
    assert_eq!(text(out, "a.3mf"), "a3");
    assert!(!staging.exists());

    // a folder of that name with somebody's files in it
    fs::create_dir(&staging).unwrap();
    fs::write(staging.join("notes.txt"), "mine").unwrap();
    let fourth = [file("a.3mf", "a4")];
    let wanted = format!(
        "{}: it has files that this program did not put there.",
        staging.display()
    );
    assert!(said(save(out, &fourth, KEEP)).starts_with(&wanted));
    assert_eq!(text(&staging, "notes.txt"), "mine");
    assert_eq!(text(out, "a.3mf"), "a3");
    // an empty one is what a run leaves that was cut off at its first step
    fs::remove_file(staging.join("notes.txt")).unwrap();
    assert_eq!(save(out, &fourth, KEEP).unwrap().written, ["a.3mf"]);
}

/// A disk without room for a file of more than so many bytes
struct Small(usize);

impl Disk for Small {
    fn make_dirs(&self, path: &Path) -> io::Result<()> {
        Host.make_dirs(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() > self.0 {
            return Err(ErrorKind::StorageFull.into());
        }
        Host.write(path, bytes)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        Host.copy(from, to)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        Host.rename(from, to)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        Host.remove(path)
    }

    fn remove_all(&self, path: &Path) -> io::Result<()> {
        Host.remove_all(path)
    }
}

#[test]
fn a_spare_file_that_the_disk_has_no_room_for_stays_out_alone() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    let files = |text: &str, long: usize| {
        let picture = file("pictures/base.png", &text.repeat(long)).spare();
        [file("base.stl", text), picture]
    };
    save(out, &files("a", 1), KEEP).unwrap();
    let saved = save_on(&Small(5000), out, &files("b", 6000), KEEP).unwrap();
    assert_eq!(saved.written, ["base.stl"]);
    assert_eq!(saved.leftover, [""; 0]);
    let [skipped] = &saved.skipped[..] else {
        panic!("{saved:?}");
    };
    assert_eq!(skipped.path, "pictures/base.png");
    assert!(skipped.reason.contains("the disk failed at"));
    let texts = [text(out, "base.stl"), text(out, "pictures/base.png")];
    assert_eq!(texts, ["b", "a"]);
    // with room again it is still one that an export wrote
    let saved = save(out, &files("b", 6000), KEEP).unwrap();
    assert_eq!(saved.written, ["pictures/base.png"]);

    // an export of everything takes the old picture away, and still comes to its end
    let saved = save_on(&Small(5000), out, &files("d", 6000), Leftovers::Remove).unwrap();
    assert_eq!(saved.written, ["base.stl"]);
    assert_eq!(saved.removed, ["pictures/base.png"]);
    assert_eq!(saved.skipped[0].path, "pictures/base.png");
    assert!(!out.join("pictures/base.png").exists());
    let saved = save(out, &files("b", 6000), KEEP).unwrap();
    assert_eq!(saved.written, ["base.stl", "pictures/base.png"]);

    // a file that is needed stops everything, as before
    let large = [
        file("base.stl", &"c".repeat(6000)),
        files("c", 1)[1].clone(),
    ];
    let refused = save_on(&Small(5000), out, &large, KEEP).unwrap_err();
    assert_eq!(refused.code, FaultCode::File);
    assert_eq!(text(out, "base.stl"), "b");
}

/// A disk where nothing in the folder `pictures` can be replaced or taken away
struct Closed;

impl Closed {
    fn check(path: &Path) -> io::Result<()> {
        if path.components().any(|c| c.as_os_str() == "pictures") {
            return Err(ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }
}

impl Disk for Closed {
    fn make_dirs(&self, path: &Path) -> io::Result<()> {
        Host.make_dirs(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        Host.write(path, bytes)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        Host.copy(from, to)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        Self::check(to).and_then(|()| Host.rename(from, to))
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        Self::check(path).and_then(|()| Host.remove(path))
    }

    fn remove_all(&self, path: &Path) -> io::Result<()> {
        Host.remove_all(path)
    }
}

#[test]
fn an_old_spare_file_that_cannot_be_removed_stops_no_export_of_everything() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    let picture = |name: &str, text| file(&format!("pictures/{name}.png"), text).spare();
    let old = [
        file("base.stl", "a"),
        picture("all", "a"),
        picture("lid", "a"),
    ];
    let new = [file("base.stl", "b"), picture("all", "b")];
    save(out, &old, KEEP).unwrap();
    let saved = save_on(&Closed, out, &new, Leftovers::Remove).unwrap();
    assert_eq!(saved.written, ["base.stl"]);
    assert_eq!((&saved.removed, &saved.leftover), (&vec![], &vec![]));
    let mut skipped: Vec<&str> = saved.skipped.iter().map(|s| s.path.as_str()).collect();
    skipped.sort_unstable();
    assert_eq!(skipped, ["pictures/all.png", "pictures/lid.png"]);
    // it came to its end, so the next one goes on, and the old pictures are still known
    let saved = save(out, &new, KEEP).unwrap();
    assert_eq!(saved.written, ["pictures/all.png"]);
    assert_eq!(saved.leftover, ["pictures/lid.png"]);
    let saved = save(out, &new, Leftovers::Remove).unwrap();
    assert_eq!(saved.removed, ["pictures/lid.png"]);

    // a folder in the place of an old one is not looked into, and stays
    save(out, &old, KEEP).unwrap();
    fs::remove_file(out.join("pictures/lid.png")).unwrap();
    fs::create_dir(out.join("pictures/lid.png")).unwrap();
    let saved = save(out, &new, Leftovers::Remove).unwrap();
    assert_eq!(saved.skipped[0].path, "pictures/lid.png");
    assert!(out.join("pictures/lid.png").is_dir());

    // a file that is needed still stops it
    let needed = [file("base.stl", "b"), file("pictures/lid.stl", "b")];
    let other = TempDir::new().unwrap();
    save(other.path(), &needed, KEEP).unwrap();
    let refused = save_on(&Closed, other.path(), &needed[..1], Leftovers::Remove).unwrap_err();
    assert_eq!(refused.code, FaultCode::File);
}

#[test]
fn a_spare_file_that_somebody_changed_stays_and_the_others_are_replaced() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    let files = |text: &str| [file("base.stl", text), file("base.png", text).spare()];
    save(out, &files("a"), KEEP).unwrap();
    fs::write(out.join("base.png"), "mine").unwrap();
    for _ in 0..2 {
        let saved = save(out, &files("b"), KEEP).unwrap();
        assert_eq!(saved.skipped[0].path, "base.png");
        assert_eq!(
            [text(out, "base.stl"), text(out, "base.png")],
            ["b", "mine"]
        );
    }
    // it is replaced again when the one of the export is back
    fs::write(out.join("base.png"), "a").unwrap();
    assert_eq!(save(out, &files("b"), KEEP).unwrap().skipped, []);
    assert_eq!(text(out, "base.png"), "b");
}

/// What is in the files of the export that `told_as_it_is` looks at
fn contents(folder: &Path) -> BTreeMap<&'static str, Option<String>> {
    let paths = [LISTED, "a.stl", "b.stl", "gone.stl", "pictures/a.png"];
    let read = |path: &str| fs::read_to_string(folder.join(path)).ok();
    paths.into_iter().map(|path| (path, read(path))).collect()
}

/// The file that goes first and stays when others do
const LISTED: &str = "order.json";

/// Exports three files with a picture over older ones, one of which is gone now, while the disk
/// fails. Whatever comes of it, all files that are not as they were have to be named, and only
/// those. Gives whether it came to its end
fn told_as_it_is(at: usize, meddle: Meddle<'_>, leftovers: Leftovers) -> bool {
    let base = TempDir::new().unwrap();
    let out = base.path();
    let files = |by: &str, paths: &[&str]| {
        let mut files = files_of(by, paths);
        files.push(file("pictures/a.png", by).spare());
        files.push(file(LISTED, by).guarding());
        files
    };
    save(out, &files("old", &["a.stl", "gone.stl"]), KEEP).unwrap();
    let before = contents(out);
    let done = Cell::new(0);
    let disk = Meddled {
        folder: out,
        at,
        meddle,
        done,
    };
    let ended = save_on(&disk, out, &files("new", &["a.stl", "b.stl"]), leftovers);
    let now = contents(out);
    let changed: Vec<&str> = now
        .keys()
        .filter(|p| now[*p] != before[*p])
        .copied()
        .collect();
    match &ended {
        Ok(saved) => {
            let mut named: Vec<&str> = [&saved.written, &saved.removed]
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect();
            named.sort_unstable();
            assert_eq!(named, changed, "{at} {saved:?}");
            let is_skipped = saved.skipped.iter().any(|s| s.path == "pictures/a.png");
            let is_new = saved.written.iter().any(|path| path == "pictures/a.png");
            assert_ne!(is_skipped, is_new, "{at} {saved:?}");
        }
        Err(fault) => {
            assert_eq!(fault.code, FaultCode::File);
            let said = &fault.reason;
            let is_quiet = said.contains("so no file was changed");
            assert_eq!(is_quiet, changed.is_empty(), "{at} {changed:?}: {said}");
            let (new_list, gone_list) = heading_lists(said);
            for path in now.keys() {
                let shown = out.join(path).display().to_string();
                let is_named = said.contains(&shown);
                assert_eq!(is_named, changed.contains(path), "{at} {path}: {said}");
                let is_new = now[path].is_some() && now[path] != before[path];
                let is_gone = now[path].is_none() && before[path].is_some();
                assert_eq!(new_list.contains(&shown), is_new, "{at} new {path}: {said}");
                assert_eq!(
                    gone_list.contains(&shown),
                    is_gone,
                    "{at} gone {path}: {said}"
                );
            }
        }
    }
    ended.is_ok()
}

/// Splits the "these have the new version:" and "these are gone:" clauses out of a fault reason
fn heading_lists(said: &str) -> (&str, &str) {
    let slice = |head: &str, stops: &[&str]| {
        let Some((_, rest)) = said.split_once(head) else {
            return "";
        };
        let end = stops
            .iter()
            .filter_map(|stop| rest.find(stop))
            .min()
            .unwrap_or(rest.len());
        &rest[..end]
    };
    let new_list = slice(
        "these have the new version: ",
        &[", and these are gone: ", ". "],
    );
    let gone_list = slice("these are gone: ", &[". "]);
    (new_list, gone_list)
}

/// Refuses removing `blocked` for the first `times` attempts
struct FailRemove<'a> {
    blocked: &'a str,
    times: usize,
    seen: Cell<usize>,
}

impl Disk for FailRemove<'_> {
    fn make_dirs(&self, path: &Path) -> io::Result<()> {
        Host.make_dirs(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        Host.write(path, bytes)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        Host.copy(from, to)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        Host.rename(from, to)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        if path.file_name().and_then(|n| n.to_str()) == Some(self.blocked) {
            let count = self.seen.replace(self.seen.get() + 1);
            if count < self.times {
                return Err(ErrorKind::PermissionDenied.into());
            }
        }
        Host.remove(path)
    }

    fn remove_all(&self, path: &Path) -> io::Result<()> {
        Host.remove_all(path)
    }
}

#[test]
fn a_failed_fresh_start_reconciles_spare_pictures_across_both_tries() {
    // 1. Existing spare picture overwritten on try 1, deleted on try 2, then try 2 fails:
    //    must be reported only under "these are gone:", never under "these have the new version:"
    {
        let base = TempDir::new().unwrap();
        let out = base.path();
        save(
            out,
            &[
                file("a.stl", "old"),
                file("gone.stl", "old"),
                file("pictures/old.png", "old").spare(),
            ],
            KEEP,
        )
        .unwrap();
        let disk = FailRemove {
            blocked: "gone.stl",
            times: 2,
            seen: Cell::new(0),
        };
        let fault = save_on(
            &disk,
            out,
            &[
                file("a.stl", "new"),
                file("pictures/old.png", "new").spare(),
            ],
            Leftovers::Remove,
        )
        .unwrap_err();
        let (new_list, gone_list) = heading_lists(&fault.reason);
        let a = out.join("a.stl").display().to_string();
        let pic = out.join("pictures/old.png").display().to_string();
        assert!(new_list.contains(&a), "{}", fault.reason);
        assert!(!new_list.contains(&pic), "{}", fault.reason);
        assert!(gone_list.contains(&pic), "{}", fault.reason);
        assert!(!gone_list.contains(&a), "{}", fault.reason);
    }

    // 2. Brand-new spare picture created on try 1, deleted on try 2, then try 2 succeeds:
    //    must not appear in Saved::removed or Saved::written, only in Saved::skipped
    {
        let base = TempDir::new().unwrap();
        let out = base.path();
        save(out, &[file("a.stl", "old"), file("gone.stl", "old")], KEEP).unwrap();
        let disk = FailRemove {
            blocked: "gone.stl",
            times: 1,
            seen: Cell::new(0),
        };
        let saved = save_on(
            &disk,
            out,
            &[
                file("a.stl", "new"),
                file("pictures/new.png", "new").spare(),
            ],
            Leftovers::Remove,
        )
        .unwrap();
        assert_eq!(saved.written, ["a.stl"]);
        assert_eq!(saved.removed, ["gone.stl"]);
        assert_eq!(saved.skipped.len(), 1);
        assert_eq!(saved.skipped[0].path, "pictures/new.png");
    }

    // 3. Brand-new spare picture created on try 1, deleted on try 2, then try 2 also fails:
    //    folder has no change for that picture, so it appears under neither heading
    {
        let base = TempDir::new().unwrap();
        let out = base.path();
        save(out, &[file("a.stl", "old"), file("gone.stl", "old")], KEEP).unwrap();
        let disk = FailRemove {
            blocked: "gone.stl",
            times: 2,
            seen: Cell::new(0),
        };
        let fault = save_on(
            &disk,
            out,
            &[
                file("a.stl", "new"),
                file("pictures/new.png", "new").spare(),
            ],
            Leftovers::Remove,
        )
        .unwrap_err();
        let (new_list, gone_list) = heading_lists(&fault.reason);
        let a = out.join("a.stl").display().to_string();
        let pic = out.join("pictures/new.png").display().to_string();
        assert!(new_list.contains(&a), "{}", fault.reason);
        assert!(!new_list.contains(&pic), "{}", fault.reason);
        assert!(!gone_list.contains(&pic), "{}", fault.reason);
        assert!(!fault.reason.contains(&pic), "{}", fault.reason);
    }
}

#[test]
fn a_disk_that_fails_at_any_step_leaves_no_change_that_nobody_tells() {
    for leftovers in [KEEP, Leftovers::Remove] {
        // the disk is gone from one step on, also for the second try without the picture
        let end = (0..100).find(|&at| told_as_it_is(at, Meddle::Stop, leftovers));
        assert!(end.is_some_and(|steps| steps > 25), "{end:?}");
        // it refuses two steps, the later one often in the second try
        let steps = 2 * end.unwrap();
        for at in (0..steps).step_by(3) {
            for other in at + 1..steps {
                told_as_it_is(at, Meddle::Refuse(other), leftovers);
            }
        }
    }
}

#[test]
fn a_changed_project_is_never_lost_wherever_the_export_that_replaces_it_stops() {
    let mine = b"my project";
    let own = hash(mine);
    let new = || {
        let copy = File::new("tuned.3mf", mine.to_vec()).unwrap().kept();
        let project = file("a.3mf", "new a.3mf").replacing(own.clone());
        vec![copy, project, file("b.stl", "new b.stl")]
    };
    let end = (0..100).find(|&at| {
        after_old(&["a.3mf", "b.stl"], |out| {
            fs::write(out.join("a.3mf"), mine).unwrap();
            let is_done = stopped(out, &new(), at, Meddle::Stop);
            let now = fs::read(out.join("a.3mf")).unwrap();
            let is_copied = fs::read(out.join("tuned.3mf")).is_ok_and(|copy| copy == mine);
            assert!(now == mine || is_copied, "lost at step {at}");
            assert!(now == mine || now == b"new a.3mf");
            // the next export goes on from there
            save(out, &new(), KEEP).unwrap();
            assert_eq!(text(out, "a.3mf"), "new a.3mf");
            assert_eq!(fs::read(out.join("tuned.3mf")).unwrap(), mine);
            is_done
        })
    });
    assert!(end.is_some_and(|steps| steps > 5), "{end:?}");

    // it only replaces the bytes that were read
    after_old(&["a.3mf", "b.stl"], |out| {
        fs::write(out.join("a.3mf"), "changed once more").unwrap();
        assert_eq!(code(save(out, &new(), KEEP)), FaultCode::NotOurs);
        assert_eq!(text(out, "a.3mf"), "changed once more");
    });
}

#[test]
fn a_file_that_stays_only_since_somebody_changed_it_is_told_apart() {
    let all = ["a.3mf", "plate-2.3mf", "plate-3.3mf", "old.stl"].map(|name| file(name, name));
    let end = |leftovers: Leftovers| {
        let folder = TempDir::new().unwrap();
        save(folder.path(), &all, KEEP).unwrap();
        fs::write(folder.path().join("plate-3.3mf"), "mine").unwrap();
        let saved = save(folder.path(), &all[..1], leftovers).unwrap();
        (saved.leftover.join(" "), saved.edited.join(" "))
    };
    let told = |left: &str, edited: &str| (left.to_owned(), edited.to_owned());
    assert_eq!(end(KEEP), told("plate-2.3mf plate-3.3mf old.stl", ""));
    let plates = end(Leftovers::RemovePlates);
    assert_eq!(plates, told("plate-3.3mf old.stl", "plate-3.3mf"));
    let every = end(Leftovers::Remove);
    assert_eq!(every, told("plate-3.3mf", "plate-3.3mf"));
}
