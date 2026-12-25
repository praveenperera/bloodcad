//! Every step of real exports, as the model in `proofs/models/save` has them
//!
//! A disk stands between an export and the real one. It splits each step into those that a killed
//! program can leave behind, writes down what is in the folder after each of them, and can end the
//! program or refuse a step before any one. With `FERUSCAD_STEP_LOGS` the lists go into a folder,
//! where WarpSpec compares them with the model. Without it these are tests like any other

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tempfile::TempDir;

use super::super::disk::{Disk, Host, hash};
use super::super::file::File;
use super::super::save::{Leftovers, MARK, RECORD, STAGING, Saved, save, save_on};
use super::lists::{keep, wanted};
use super::moves::Moves;
use super::{FaultCode, Result};

const PATHS: [&str; 3] = ["a", "b", "c"];
const DESIGNS: [&str; 3] = ["old", "first", "second"];
const MINE: &str = "my own work";

/// An export of the model
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Run {
    /// Writes `a` and `c`, or all three
    First,
    /// Writes `b` and `a`, and takes away what it no longer has
    Second,
    /// Writes the files of the first one again
    Last,
    /// The same, and takes away what it no longer has
    Fresh,
}

/// The files of an export in the model
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// The first design has `a` and `c`
    Two,
    /// It has `b` too
    Three,
    /// And `c` is a picture, which nothing needs
    Picture,
}

impl Shape {
    /// The name of the configuration of the model
    fn name(self) -> &'static str {
        match self {
            Self::Two => "two",
            Self::Three => "three",
            Self::Picture => "picture",
        }
    }

    /// The files of an earlier export
    fn old(self) -> Vec<File> {
        let paths = if self == Self::Picture {
            &PATHS[..]
        } else {
            &PATHS[..2]
        };
        let old = |p: &&str| self.file("old", p);
        paths.iter().map(old).collect()
    }

    fn file(self, design: &str, path: &str) -> File {
        let file = File::new(path, format!("{design} {path}").into()).unwrap();
        if self == Self::Picture && path == "c" {
            file.spare()
        } else {
            file
        }
    }
}

impl Run {
    const ALL: [Self; 4] = [Self::First, Self::Second, Self::Last, Self::Fresh];

    fn name(self) -> &'static str {
        match self {
            Self::First => "r1",
            Self::Second => "r2",
            Self::Last => "last",
            Self::Fresh => "fresh",
        }
    }

    fn files(self, shape: Shape) -> Vec<File> {
        let (design, paths): (_, &[&str]) = match (self, shape) {
            (Self::Second, _) => ("second", &["b", "a"]),
            (_, Shape::Three | Shape::Picture) => ("first", &["a", "b", "c"]),
            (_, Shape::Two) => ("first", &["a", "c"]),
        };
        let mut files: Vec<File> = paths.iter().map(|p| shape.file(design, p)).collect();
        // it is the first one in the list already, so the numbers of the copies stay in order
        let guard = files.remove(0).guarding();
        files.insert(0, guard);
        files
    }

    fn leftovers(self) -> Leftovers {
        match self {
            Self::Second | Self::Fresh => Leftovers::Remove,
            Self::First | Self::Last => Leftovers::Keep,
        }
    }
}

/// What disturbs an export, by the numbers of its steps
#[derive(Clone, Debug, Default)]
struct Trouble {
    /// The program ends before this step
    kill: Option<usize>,
    /// The disk refuses these steps
    refuse: Vec<usize>,
    /// Another export tries before this step
    other: Option<(usize, Run)>,
}

/// What happens in a folder, one after the other
#[derive(Clone, Debug)]
enum Event {
    Export(Run, Trouble),
    /// A person puts work of their own at a path
    Edit(&'static str),
}

/// What an export said, in the words of the model
fn word(outcome: &Result<Saved>) -> &'static str {
    let Err(fault) = outcome else { return "done" };
    let has = |text| fault.reason.contains(text);
    match fault.code {
        FaultCode::Busy => "busy",
        FaultCode::NotOurs => "refused",
        FaultCode::OrderChanged => "cut off",
        FaultCode::File if has("could not be put back") => "mixed",
        FaultCode::File if has("so no file was changed") => "unchanged",
        FaultCode::File if has("but not the list of them") => "unlisted",
        FaultCode::File if has("could not be removed") => "not removed",
        _ => panic!("the model has no word for {fault}"),
    }
}

/// The slice of an error after `label` up to the next clause or sentence end
fn clause_in<'a>(text: &'a str, label: &str) -> &'a str {
    let Some((_, rest)) = text.split_once(label) else {
        return "";
    };
    let end = [", and ", ". "]
        .into_iter()
        .filter_map(|stop| rest.find(stop))
        .min()
        .unwrap_or(rest.len());
    &rest[..end]
}

/// The folder with everything that was seen in it
struct Seen {
    base: TempDir,
    shape: Shape,
    lines: RefCell<Vec<Value>>,
    /// How often the disk refused, in all exports
    refused: Cell<usize>,
    /// How many exports have started, and how many of them were killed
    begun: Cell<usize>,
    killed: Cell<usize>,
    told: RefCell<BTreeMap<&'static str, &'static str>>,
    named: RefCell<BTreeMap<&'static str, Vec<String>>>,
}

impl Seen {
    fn new(parent: &Path, shape: Shape, has_old: bool) -> Self {
        let base = TempDir::new_in(parent).unwrap();
        if has_old {
            save(base.path(), &shape.old(), Leftovers::Keep).unwrap();
        }
        let seen = Self {
            base,
            shape,
            lines: RefCell::default(),
            refused: Cell::new(0),
            begun: Cell::new(0),
            killed: Cell::new(0),
            told: RefCell::new(Run::ALL.map(|r| (r.name(), "")).into()),
            named: RefCell::new(Run::ALL.map(|r| (r.name(), Vec::new())).into()),
        };
        seen.write_down(None, true);
        seen
    }

    fn folder(&self) -> &Path {
        self.base.path()
    }

    fn write_down(&self, action: Option<String>, is_end: bool) {
        let folder = self.folder();
        let staging = folder.join(STAGING);
        let there = |path: &Path| fs::symlink_metadata(path).is_ok();
        let copies = |kind: &str| -> Vec<Value> {
            let copy = |i| content(&staging.join(format!("{kind}-{i}")));
            (0..PATHS.len()).map(copy).collect()
        };
        let next = staging.join("new-record");
        let (is_next, text) = match (there(&next), listed(&next)) {
            (false, _) => ("no", listed(Path::new("")).unwrap()),
            (true, None) => ("half", listed(Path::new("")).unwrap()),
            (true, Some(text)) => ("yes", text),
        };
        let disk: BTreeMap<_, _> = PATHS.map(|p| (p, content(&folder.join(p)))).into();
        let list = listed(&folder.join(RECORD)).expect("the list is whole at every step");
        let named: BTreeMap<_, _> = self.named.borrow().clone();
        let named: BTreeMap<_, _> = named
            .into_iter()
            .map(|(run, all)| (run, json!({ "#set": all })))
            .collect();
        let mut line = json!({ "state": {
            "disk": { "x": disk },
            "list": { "x": list },
            "dir": { "x": there(&staging) },
            "mark": { "x": there(&staging.join(MARK)) },
            "new": { "x": copies("new") },
            "old": { "x": copies("old") },
            "next": { "x": is_next },
            "text": { "x": text },
            "flag": { "x": is_marked(&folder.join(RECORD)) },
            "textFlag": { "x": is_marked(&next) },
            "fails": self.refused.get(),
            "begun": self.begun.get(),
            "kills": self.killed.get(),
        }});
        // before that, nobody has heard anything yet
        if is_end {
            line["state"]["told"] = json!(*self.told.borrow());
            line["state"]["named"] = json!(named);
        }
        if let Some(action) = action {
            line["action"] = action.into();
        }
        self.lines.borrow_mut().push(line);
    }

    fn export(&self, run: Run, trouble: Trouble) -> &'static str {
        let kill = trouble.kill;
        self.begun.set(self.begun.get() + 1);
        let disk = Watched {
            seen: self,
            run,
            trouble,
            done: Cell::new(0),
            is_dead: Cell::new(false),
        };
        let folder = self.folder();
        let outcome = save_on(&disk, folder, &run.files(self.shape), run.leftovers());
        if disk.is_dead.get() {
            // the program is gone, so nobody hears what it would have said
            self.killed.set(self.killed.get() + 1);
            self.write_down(Some(format!("Kill(\"{}\")", run.name())), true);
            return "killed";
        }
        assert!(kill.is_none_or(|at| at >= disk.done.get()));
        let word = word(&outcome);
        self.told.borrow_mut().insert(run.name(), word);
        if let Err(fault) = &outcome {
            let written_text = clause_in(&fault.reason, "these have the new version: ");
            let removed_text = clause_in(&fault.reason, "these are gone: ");
            let has_path =
                |text: &str, path: &str| text.contains(&folder.join(path).display().to_string());
            let mut names = Vec::new();
            for path in PATHS {
                let is_written = has_path(written_text, path);
                let is_removed = has_path(removed_text, path);
                assert!(
                    !(is_written && is_removed),
                    "{path} named as both written and gone: {fault}"
                );
                if is_written {
                    assert!(
                        self.at(path).is_some(),
                        "{path} named as written but missing: {fault}"
                    );
                    names.push(path.into());
                } else if is_removed {
                    assert!(
                        self.at(path).is_none(),
                        "{path} named as gone but present: {fault}"
                    );
                    names.push(path.into());
                }
            }
            self.named.borrow_mut().insert(run.name(), names);
        }
        self.write_down(None, true);
        word
    }

    fn edit(&self, path: &str) {
        fs::write(self.folder().join(path), MINE).unwrap();
        self.write_down(Some(format!("Edit(\"x\",\"{path}\")")), false);
    }

    /// Whose file is at a path, or nothing
    fn at(&self, path: &str) -> Option<String> {
        let text = fs::read_to_string(self.folder().join(path)).ok()?;
        Some(text.split(' ').next().unwrap().into())
    }
}

/// What a file holds, as the model writes it: the design and the path that it was made for
fn content(path: &Path) -> Value {
    let Ok(text) = fs::read_to_string(path) else {
        return json!({ "#tup": ["none", ""] });
    };
    if text == MINE {
        return json!({ "#tup": ["mine", ""] });
    }
    match text.split_once(' ') {
        Some((design, path)) if DESIGNS.contains(&design) && PATHS.contains(&path) => {
            json!({ "#tup": [design, path] })
        }
        _ => json!({ "#tup": ["half", ""] }),
    }
}

/// The contents that a list of files counts as written by an export, by path. Nothing for a list
/// that is not whole
fn listed(path: &Path) -> Option<BTreeMap<String, Value>> {
    let mut known: BTreeMap<String, Value> = PATHS
        .iter()
        .flat_map(|path| DESIGNS.map(|design| (design, *path)))
        .map(|(design, path)| {
            let text = format!("{design} {path}");
            (hash(text.as_bytes()), json!({ "#tup": [design, path] }))
        })
        .collect();
    known.insert(hash(MINE.as_bytes()), json!({ "#tup": ["mine", ""] }));
    let mut out: BTreeMap<String, Value> = PATHS.map(|p| (p.into(), json!({ "#set": [] }))).into();
    let Ok(bytes) = fs::read(path) else {
        return Some(out);
    };
    let record: Value = serde_json::from_slice(&bytes).ok()?;
    for entry in record["files"].as_array()? {
        let hashes = entry["sha256"].as_array()?.iter();
        let all: Vec<Value> = hashes.map(|h| known[h.as_str().unwrap()].clone()).collect();
        out.insert(entry["path"].as_str()?.into(), json!({ "#set": all }));
    }
    Some(out)
}

/// Whether a list of files says that an export which replaces all of them is not through
fn is_marked(path: &Path) -> bool {
    let list = fs::read(path).ok();
    let list = list.and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    list.is_some_and(|list| list["is_mixed"] == true)
}

/// The real disk, with each step of one export written down
struct Watched<'a> {
    seen: &'a Seen,
    run: Run,
    trouble: Trouble,
    done: Cell<usize>,
    is_dead: Cell<bool>,
}

impl Watched<'_> {
    /// Does one step, unless something comes before it
    fn step(&self, action: Option<&str>, work: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        if self.is_dead.get() {
            return Err(ErrorKind::PermissionDenied.into());
        }
        let step = self.done.replace(self.done.get() + 1);
        if let Some((at, run)) = self.trouble.other
            && at == step
        {
            assert_eq!(self.seen.export(run, Trouble::default()), "busy");
        }
        if self.trouble.kill == Some(step) {
            self.is_dead.set(true);
            return Err(ErrorKind::PermissionDenied.into());
        }
        if self.trouble.refuse.contains(&step) {
            self.seen.refused.set(self.seen.refused.get() + 1);
            self.seen.write_down(None, false);
            return Err(ErrorKind::StorageFull.into());
        }
        work()?;
        let action = action.map(|a| format!("{a}(\"{}\")", self.run.name()));
        self.seen.write_down(action, false);
        Ok(())
    }

    /// A file is there before it has all of its bytes
    fn in_halves(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let [half, whole] = match kind_of(path) {
            "new" => [Some("NewHalf"), Some("New")],
            "old" => [Some("OldHalf"), Some("Old")],
            _ => [None, None],
        };
        self.step(half, || Host.write(path, &bytes[..bytes.len() / 2]))?;
        self.step(whole, || Host.write(path, bytes))
    }
}

/// Which copy in the staging folder a path is
fn kind_of(path: &Path) -> &str {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    match name.split_once('-') {
        Some((kind @ ("new" | "old"), number)) if number.parse::<usize>().is_ok() => kind,
        _ => "",
    }
}

impl Disk for Watched<'_> {
    fn make_dirs(&self, path: &Path) -> io::Result<()> {
        if path.is_dir() {
            return Ok(());
        }
        let staging = path.parent().unwrap();
        assert!(path.ends_with(MARK), "{} is no step", path.display());
        if !staging.is_dir() {
            self.step(Some("Make"), || fs::create_dir(staging))?;
        }
        self.step(Some("Mark"), || fs::create_dir(path))
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.in_halves(path, bytes)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.in_halves(to, &fs::read(from)?)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let action = match kind_of(from) {
            "new" => Some("Move"),
            "old" => Some("Back"),
            _ => None,
        };
        self.step(action, || Host.rename(from, to))
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        self.step(None, || Host.remove(path))
    }

    fn remove_all(&self, path: &Path) -> io::Result<()> {
        if fs::symlink_metadata(path).is_err() {
            return Ok(());
        }
        self.step(None, || Host.remove_all(path))
    }
}

/// The folders to try: one on the usual disk, and one in memory where the system has it
fn places() -> Vec<PathBuf> {
    let memory = PathBuf::from("/dev/shm");
    let is_there = tempfile::tempfile_in(&memory).is_ok();
    let usual = std::env::temp_dir();
    [Some(usual), is_there.then_some(memory)]
        .into_iter()
        .flatten()
        .collect()
}

/// Lets the events happen in a new folder, and keeps the list of steps if somebody asked for it
fn happen(name: &str, shape: Shape, has_old: bool, events: &[Event]) -> Seen {
    let mut all = Vec::new();
    for place in places() {
        let seen = Seen::new(&place, shape, has_old);
        for event in events {
            match event {
                Event::Export(run, trouble) => {
                    seen.export(*run, trouble.clone());
                }
                Event::Edit(path) => seen.edit(path),
            }
        }
        all.push(seen);
    }
    keep(shape.name(), all.last().unwrap().lines.borrow().clone());
    // under the name of one file is never what was made for another, at no step
    for line in all.iter().flat_map(|seen| seen.lines.borrow().clone()) {
        for path in PATHS {
            let found = &line["state"]["disk"]["x"][path]["#tup"];
            let made_for = found[1].as_str().unwrap();
            assert!(made_for.is_empty() || made_for == path, "{name}: {found}");
            assert_ne!(found[0], "half", "{name}");
        }
    }
    all.pop().unwrap()
}

fn usual(run: Run) -> Event {
    Event::Export(run, Trouble::default())
}

fn killed(run: Run, at: usize) -> Event {
    let trouble = Trouble {
        kill: Some(at),
        ..Trouble::default()
    };
    Event::Export(run, trouble)
}

fn refused(run: Run, steps: &[usize]) -> Event {
    let trouble = Trouble {
        refuse: steps.to_vec(),
        ..Trouble::default()
    };
    Event::Export(run, trouble)
}

/// The numbers of the steps of an export into a folder with these events before it
fn steps_of(run: Run, shape: Shape, has_old: bool, before: &[Event]) -> std::ops::Range<usize> {
    let place = std::env::temp_dir();
    let seen = Seen::new(&place, shape, has_old);
    for event in before {
        if let Event::Export(run, trouble) = event {
            seen.export(*run, trouble.clone());
        }
    }
    let first = seen.lines.borrow().len();
    assert_eq!(seen.export(run, Trouble::default()), "done");
    let count = seen.lines.borrow().len() - first - 1;
    assert!(count > 8, "{count}");
    0..count
}

const STARTS: [(Shape, bool); 6] = [
    (Shape::Two, false),
    (Shape::Two, true),
    (Shape::Three, false),
    (Shape::Three, true),
    (Shape::Picture, false),
    (Shape::Picture, true),
];

/// The exports to disturb, with what comes before them. After the first one, the second one also has
/// a file to take away
fn exports() -> [(&'static str, Run, Vec<Event>); 3] {
    [
        ("first", Run::First, vec![]),
        ("second", Run::Second, vec![]),
        ("second-later", Run::Second, vec![usual(Run::First)]),
    ]
}

/// What the next export says after trouble. One that takes nothing away is refused exactly where an
/// export that replaces all files was cut off, and then another one of those repairs the folder
fn next_of(seen: &Seen, name: &str) -> &'static str {
    let told = seen.told.borrow();
    let lines = seen.lines.borrow();
    let has_heard = |line: &&Value| {
        line["state"]["told"]["last"]
            .as_str()
            .is_some_and(|w| !w.is_empty())
    };
    let after = lines.iter().position(|line| has_heard(&line)).unwrap();
    // the line before the next export began
    let begun = &lines[after]["state"]["begun"];
    let before = lines[..after]
        .iter()
        .rfind(|line| &line["state"]["begun"] != begun)
        .unwrap();
    let is_cut_off = before["state"]["flag"]["x"] == true;
    assert_eq!(
        told["last"],
        if is_cut_off { "cut off" } else { "done" },
        "{name}"
    );
    assert_eq!(told["fresh"], "done", "{name}");
    assert_eq!(seen.at("a").as_deref(), Some("first"));
    assert_eq!(seen.at("c").as_deref(), Some("first"));
    assert!(!seen.folder().join(STAGING).exists());
    told["last"]
}

#[test]
fn after_a_kill_at_any_step_the_next_export_writes_all_of_its_files() {
    let mut cut_off = 0;
    for (shape, has_old) in STARTS {
        for (which, run, before) in exports() {
            for at in steps_of(run, shape, has_old, &before) {
                let name = format!("kill-{which}-{at}");
                let next = [killed(run, at), usual(Run::Last), usual(Run::Fresh)];
                let events = [&before[..], &next].concat();
                let seen = happen(&name, shape, has_old, &events);
                let is_cut_off = next_of(&seen, &name) == "cut off";
                assert!(!is_cut_off || run == Run::Second);
                cut_off += usize::from(is_cut_off);
            }
        }
    }
    assert!(cut_off > 10, "{cut_off}");
}

#[test]
fn after_two_kills_in_a_row_the_next_export_writes_all_of_its_files() {
    for first in steps_of(Run::First, Shape::Two, true, &[]) {
        let before = [killed(Run::First, first)];
        for second in steps_of(Run::Second, Shape::Two, true, &before) {
            let name = format!("kills-{first}-{second}");
            let events = [
                before[0].clone(),
                killed(Run::Second, second),
                usual(Run::Last),
                usual(Run::Fresh),
            ];
            next_of(&happen(&name, Shape::Two, true, &events), &name);
        }
    }
}

#[test]
fn an_export_that_the_disk_refuses_a_step_says_what_is_true() {
    let mut said = BTreeMap::<&str, usize>::new();
    for (shape, has_old) in STARTS {
        for (which, run, before) in exports() {
            let there = happen("before", shape, has_old, &before);
            let there = PATHS.map(|p| there.at(p));
            for at in steps_of(run, shape, has_old, &before) {
                let name = format!("refuse-{which}-{at}");
                let events = [before.clone(), vec![refused(run, &[at])]].concat();
                let seen = happen(&name, shape, has_old, &events);
                let word = seen.told.borrow()[run.name()];
                *said.entry(word).or_default() += 1;
                if word == "unchanged" {
                    assert_eq!(PATHS.map(|p| seen.at(p)), there, "{name}");
                }
                let events = [events, vec![usual(Run::Last), usual(Run::Fresh)]].concat();
                let next = happen(&format!("{name}-next"), shape, has_old, &events);
                next_of(&next, &name);
            }
        }
    }
    let words: Vec<_> = said.keys().copied().collect();
    assert_eq!(words, ["done", "not removed", "unchanged", "unlisted"]);
}

#[test]
fn an_export_that_the_disk_refuses_twice_leaves_a_folder_that_the_next_one_repairs() {
    let (mut mixed, mut both) = ([0, 0], 0);
    let steps = steps_of(Run::First, Shape::Three, true, &[]);
    for one in steps.clone() {
        // the way back after a failure is a little longer than the way on
        for two in one + 1..steps.end + 4 {
            let name = format!("refuse-r1-{one}-{two}");
            let events = [
                refused(Run::First, &[one, two]),
                usual(Run::Last),
                usual(Run::Fresh),
            ];
            let seen = happen(&name, Shape::Three, true, &events);
            let is_mixed = seen.told.borrow()["r1"] == "mixed";
            mixed[usize::from(is_mixed)] += 1;
            // the file that guards the others is new when one of them is, and both are named
            both += usize::from(seen.named.borrow()["r1"].len() == 2);
            assert_eq!(next_of(&seen, &name), "done");
        }
    }
    assert!(mixed[1] > 1 && both > 0, "{mixed:?} {both}");
}

#[test]
fn a_second_export_is_refused_at_every_step_of_the_first_one() {
    for at in steps_of(Run::First, Shape::Two, true, &[]) {
        let trouble = Trouble {
            other: Some((at, Run::Second)),
            ..Trouble::default()
        };
        let events = [Event::Export(Run::First, trouble), usual(Run::Last)];
        let seen = happen(&format!("busy-{at}"), Shape::Two, true, &events);
        assert_eq!(
            Run::ALL.map(|r| seen.told.borrow()[r.name()]),
            ["done", "busy", "done", ""]
        );
    }
}

#[test]
fn work_of_a_person_between_two_exports_stays() {
    for (shape, path) in [Shape::Three, Shape::Picture]
        .into_iter()
        .flat_map(|s| PATHS.map(|p| (s, p)))
    {
        for at in steps_of(Run::First, shape, true, &[]) {
            let events = [
                killed(Run::First, at),
                Event::Edit(path),
                usual(Run::Last),
                usual(Run::Second),
            ];
            let seen = happen(&format!("edit-{path}-{at}"), shape, true, &events);
            assert_eq!(seen.at(path).as_deref(), Some("my"), "{path} {at}");
        }
    }
}

#[test]
fn an_export_with_a_picture_that_the_disk_refuses_twice_leaves_a_folder_that_the_next_one_repairs()
{
    let steps = steps_of(Run::First, Shape::Picture, true, &[]);
    let mut said = BTreeMap::<&str, usize>::new();
    // all pairs when somebody compares the steps, which are as many again in the second try
    let apart = if wanted().is_some() { 1 } else { 5 };
    for one in steps.clone().step_by(apart) {
        for two in one + 1..2 * steps.end + 4 {
            let name = format!("refuse-picture-{one}-{two}");
            let events = [
                refused(Run::First, &[one, two]),
                usual(Run::Last),
                usual(Run::Fresh),
            ];
            let seen = happen(&name, Shape::Picture, true, &events);
            let word = seen.told.borrow()["r1"];
            *said.entry(word).or_default() += 1;
            assert_eq!(next_of(&seen, &name), "done");
        }
    }
    assert!(said["done"] > 10 && said["unchanged"] > 10, "{said:?}");
}

/// The first number of moves after which a disk is gone and the export says that it changed no file
/// although it did
fn false_word(shape: Shape) -> Option<usize> {
    let has_lied = |&most: &usize| {
        let seen = Seen::new(&std::env::temp_dir(), shape, true);
        let found = || PATHS.map(|p| seen.at(p));
        let before = found();
        let files = Run::First.files(shape);
        let ended = save_on(&Moves::until(most), seen.folder(), &files, Leftovers::Keep);
        ended.is_err() && word(&ended) == "unchanged" && found() != before
    };
    (0..12).find(has_lied)
}

#[test]
fn an_export_onto_a_disk_that_is_gone_says_which_files_changed() {
    assert_eq!(false_word(Shape::Three), None);
}

#[test]
fn an_export_with_a_picture_onto_a_disk_that_is_gone_says_which_files_changed() {
    assert_eq!(false_word(Shape::Picture), None);
}

/// Refuses selected renames of `.print-files.json`, counted from 1
struct FailListing<'a> {
    at: &'a [usize],
    seen: Cell<usize>,
}

impl Disk for FailListing<'_> {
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
        if to.file_name().is_some_and(|n| n == RECORD) {
            let count = self.seen.get() + 1;
            self.seen.set(count);
            if self.at.contains(&count) {
                return Err(ErrorKind::StorageFull.into());
            }
        }
        Host.rename(from, to)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        Host.remove(path)
    }

    fn remove_all(&self, path: &Path) -> io::Result<()> {
        Host.remove_all(path)
    }
}

/// An export anew with a spare picture into an empty folder whose `after` list fails on try 1 and
/// try 2 leaves the picture absent as it began, so it is named as neither written nor gone
#[test]
fn an_export_anew_with_a_picture_that_fails_twice_says_what_changed() {
    let base = TempDir::new().unwrap();
    let files = Run::First.files(Shape::Picture);
    let disk = FailListing {
        at: &[2, 4],
        seen: Cell::new(0),
    };
    let fault = save_on(&disk, base.path(), &files, Leftovers::Remove).unwrap_err();
    let c = base.path().join("c").display().to_string();
    let is_written = clause_in(&fault.reason, "these have the new version: ").contains(&c);
    let is_removed = clause_in(&fault.reason, "these are gone: ").contains(&c);
    assert!(
        !(is_written && is_removed),
        "c named as both written and gone: {fault}"
    );
    assert!(!is_written && !is_removed, "c did not change: {fault}");
}

/// When try 2 succeeds on an empty folder, `Unsaved::made_good` does not report the picture that
/// try 1 created and try 2 removed as removed alongside skipped
#[test]
fn an_export_anew_with_a_picture_whose_second_try_succeeds_does_not_say_it_was_removed() {
    let base = TempDir::new().unwrap();
    let files = Run::First.files(Shape::Picture);
    let disk = FailListing {
        at: &[2],
        seen: Cell::new(0),
    };
    let saved = save_on(&disk, base.path(), &files, Leftovers::Remove).unwrap();
    assert!(
        !saved.removed.iter().any(|p| p == "c"),
        "removed must not name a picture that was not there before: {saved:?}"
    );
}
