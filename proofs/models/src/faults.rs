//! Mistakes that go into a copy of the real code, each of which the comparison has to find
//!
//! They show that the ties between the models and the code can fail, and that they fail where the
//! mistake is. A mistake whose place is gone from the code stops the run, since the model may be
//! about something that the code no longer does

use std::fs;
use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, WrapErr, bail, eyre};

use crate::logs::{RECORDERS, Recorder, lists_in};
use crate::warpspec::Compared;
use crate::{Made, Only, pool};

/// How a mistake shows
#[derive(Clone, Copy)]
enum By {
    /// The model cannot do a step with this in its name
    Step(&'static str),
    /// A test sees it by itself
    Test,
}

struct Fault {
    name: &'static str,
    /// The folder of the model
    model: &'static str,
    /// The file in `crates`
    file: &'static str,
    /// What is there, once, and what comes in its place
    edits: &'static [(&'static str, &'static str)],
    by: By,
    /// Words in the name of the list that shows it, which comes first since the others take time
    list: &'static str,
}

const SAVE: &str = "feruscad/src/print/save.rs";
const HELD: &str = "feruscad/src/print/held.rs";
const ORDER: &str = "feruscad/src/plates/order.rs";
const REPORT: &str = "feruscad/src/report.rs";
const ANSWERS: &str = "feruscad/src/answers.rs";
const VERIFY: &str = "feruscad/src/verify.rs";
const LISTED: &str = "feruscad/src/print/listed.rs";
const FILES_IN: &str = "feruscad/src/export/files_in.rs";
const BUDGET: &str = "kernel/src/budget.rs";

const FAULTS: [Fault; 32] = [
    Fault {
        name: "files move before the list knows them",
        model: "save",
        file: SAVE,
        edits: &[(
            "        self.during.write(disk, folder)\n    }",
            "        Ok(())\n    }",
        )],
        by: By::Step("Move"),
        list: "",
    },
    Fault {
        name: "a failed move leaves the others",
        model: "save",
        file: SAVE,
        edits: &[(
            "put_back(&self.changes[..i], disk, folder) else {",
            "put_back(&self.changes[..0], disk, folder) else {",
        )],
        by: By::Step(""),
        list: "three-an_export_that_the_disk_refuses_twice_leaves_a_folder_that_the_next_one_repairs-3",
    },
    Fault {
        name: "the way back begins with the first file",
        model: "save",
        file: SAVE,
        edits: &[("for c in done.iter().rev() {", "for c in done {")],
        by: By::Step("Back"),
        list: "three-an_export_that_the_disk_refuses_twice_leaves_a_folder_that_the_next_one_repairs-3",
    },
    Fault {
        name: "the file that guards the others goes back alone",
        model: "save",
        file: SAVE,
        edits: &[(
            ".filter(|_| c.file.guards())",
            ".filter(|_| c.file.guards() && path.as_os_str().is_empty())",
        )],
        by: By::Step("Back"),
        list: "three-an_export_that_the_disk_refuses_twice_leaves_a_folder_that_the_next_one_repairs-3",
    },
    Fault {
        name: "an export anew leaves no mark",
        model: "save",
        file: SAVE,
        edits: &[(
            "during.is_mixed = leftovers == Leftovers::Remove && !record.files.is_empty();",
            "during.is_mixed = false;",
        )],
        by: By::Step(""),
        list: "after_a_kill",
    },
    Fault {
        name: "nobody looks at the mark",
        model: "save",
        file: SAVE,
        edits: &[(
            "if record.is_mixed && leftovers == Leftovers::Keep {",
            "if record.is_mixed && folder.as_os_str().is_empty() {",
        )],
        by: By::Step(""),
        list: "after_a_kill",
    },
    Fault {
        name: "only one file that stays new is named",
        model: "save",
        file: SAVE,
        edits: &[(
            "            stuck\n                .paths\n                .push((c.file.path().into(), Effect::written(c.is_there)));\n            continue;",
            "            continue;",
        )],
        by: By::Step(""),
        list: "three-an_export_that_the_disk_refuses_twice_leaves_a_folder_that_the_next_one_repairs-3",
    },
    Fault {
        name: "the mark goes first",
        model: "save",
        file: SAVE,
        edits: &[(
            "    for e in fs::read_dir(path).at(path)? {",
            "    let mark = path.join(MARK);\n    disk.remove_all(&mark).at(&mark)?;\n    for e in fs::read_dir(path).at(path)? {",
        )],
        by: By::Step(""),
        list: "",
    },
    Fault {
        name: "nobody asks whose file it is",
        model: "save",
        file: SAVE,
        edits: &[(
            "Some(e) if e.sha256.contains(now) => return Ok(()),",
            "Some(_) if !now.is_empty() => return Ok(()),",
        )],
        by: By::Step(""),
        list: "",
    },
    Fault {
        name: "a full disk is not told",
        model: "save",
        file: SAVE,
        edits: &[(
            "self.staged(disk, folder).map_err(Unsaved::unchanged);",
            "self.staged(disk, folder).or(Ok::<(), Unsaved>(()));",
        )],
        by: By::Step(""),
        list: "",
    },
    Fault {
        name: "a picture that a person changed is replaced",
        model: "save",
        file: SAVE,
        edits: &[(
            "if let Some(now) = old.as_ref().filter(|now| **now != new) {",
            "if let Some(now) = old.as_ref().filter(|now| **now != new && !file.is_spare()) {",
        )],
        by: By::Test,
        list: "",
    },
    Fault {
        name: "the second try has the picture too",
        model: "save",
        file: SAVE,
        edits: &[(
            "match self.save_all(&needed, leftovers) {",
            "match self.save_all(if needed.is_empty() { &needed } else { files }, leftovers) {",
        )],
        by: By::Step(""),
        list: "picture",
    },
    Fault {
        name: "the second try forgets what the first one changed",
        model: "save",
        file: SAVE,
        edits: &[(
            "Err(second) => Err(second.after(first.changed).fault(&self.folder)),",
            "Err(second) => Err(second.fault(&self.folder)),",
        )],
        by: By::Step(""),
        list: "picture",
    },
    Fault {
        name: "an old picture that cannot be removed stops the export",
        model: "save",
        file: SAVE,
        edits: &[(
            "if let Some(entry) = entry.filter(|e| e.is_spare) {",
            "if let Some(entry) = entry.filter(|e| e.is_spare && gone.is_empty()) {",
        )],
        by: By::Step(""),
        list: "picture-an_export_that_the_disk_refuses_a_step_says_what_is_true",
    },
    Fault {
        name: "an old picture that stays is forgotten from the list",
        model: "save",
        file: SAVE,
        edits: &[(
            "after.to_mut().files.push(entry.clone());",
            "after.to_mut().files.reserve(0);",
        )],
        by: By::Step(""),
        list: "picture-an_export_that_the_disk_refuses_a_step_says_what_is_true",
    },
    Fault {
        name: "two exports at once",
        model: "save",
        file: HELD,
        edits: &[(
            "(!is_taken).then_some(Self(folder))",
            "(!is_taken || folder.metadata().is_ok()).then_some(Self(folder))",
        )],
        by: By::Test,
        list: "",
    },
    Fault {
        name: "a folder forgets the parts that are gone",
        model: "folder",
        file: ORDER,
        edits: &[(
            "        all.extend(self.0.iter().skip(all.len()).cloned());\n",
            "        all.truncate(all.len());\n",
        )],
        by: By::Step(""),
        list: "remembers-1",
    },
    Fault {
        name: "any order of parts",
        model: "folder",
        file: ORDER,
        edits: &[(
            "if !self.0.iter().zip(&now.0).all(is_same) {",
            "if !self.0.iter().zip(&now.0).all(is_same) && self.0.is_empty() {",
        )],
        by: By::Step("Export"),
        list: "",
    },
    Fault {
        name: "the order of parts has no place of its own",
        model: "folder",
        file: ORDER,
        edits: &[(
            "File::new(ORDER, text.into_bytes()).map(File::guarding)",
            "File::new(ORDER, text.into_bytes())",
        )],
        by: By::Step("Kill"),
        list: "",
    },
    Fault {
        name: "an exception covers every answer",
        model: "folder",
        file: REPORT,
        edits: &[(
            "self.exceptions.contains(&id) && ",
            "!self.exceptions.is_empty() && ",
        )],
        by: By::Step("Verify"),
        list: "",
    },
    Fault {
        name: "a name that no answer has is no slip",
        model: "folder",
        file: VERIFY,
        edits: &[(
            "Exceptions::Named(_) => strange,",
            "Exceptions::Named(_) => Vec::new(),",
        )],
        by: By::Step("Verify"),
        list: "",
    },
    Fault {
        name: "a file of an earlier export counts as changed",
        model: "there",
        file: LISTED,
        edits: &[(
            "There::File(now) if self.record.has(&file.path, &now) => State::Older,",
            "There::File(now) if self.record.has(&file.path, &now) => State::Changed,",
        )],
        by: By::Step("Look"),
        list: "",
    },
    Fault {
        name: "nobody misses a file",
        model: "there",
        file: LISTED,
        edits: &[(
            "There::Nothing => State::Older,",
            "There::Nothing => State::Written,",
        )],
        by: By::Step("Look"),
        list: "",
    },
    Fault {
        name: "any report is of this design",
        model: "there",
        file: FILES_IN,
        edits: &[(
            "let is_ours = origin.digest == self.digest().to_string();",
            "let is_ours = !origin.digest.is_empty();",
        )],
        by: By::Step("Look"),
        list: "",
    },
    Fault {
        name: "a second report has its answers in another order",
        model: "there",
        file: ANSWERS,
        edits: &[("all.sort_by_key(|a| Group::of(a.subject));", "")],
        by: By::Step(""),
        list: "",
    },
    Fault {
        name: "a budget forgets its limit",
        model: "budget",
        file: BUDGET,
        edits: &[("*self.reached.get_or_init(|| limit)", "limit")],
        // the threads decide whether a piece or the run itself is the first to hear it
        by: By::Step(""),
        list: "",
    },
    Fault {
        name: "threads that help have no budget",
        model: "budget",
        file: BUDGET,
        edits: &[(
            "let _restore = Restore(WATCH.with(|w| w.replace(self.0.clone())));",
            "let own = WATCH.with(|w| w.borrow().clone());\n        let _restore = Restore(WATCH.with(|w| w.replace(own)));",
        )],
        by: By::Step(""),
        list: "",
    },
    Fault {
        name: "the budget from before does not come back",
        model: "budget",
        file: BUDGET,
        edits: &[(
            "WATCH.with(|w| *w.borrow_mut() = self.0.take());",
            "drop(self.0.take());",
        )],
        by: By::Test,
        list: "",
    },
    Fault {
        name: "no last look at the budget",
        model: "budget",
        file: BUDGET,
        edits: &[(
            "match watch.look() {",
            "match watch.look().filter(|_| false) {",
        )],
        by: By::Step("Said"),
        list: "",
    },
    Fault {
        name: "only the inner budget counts",
        model: "budget",
        file: BUDGET,
        edits: &[(
            "let outer = self.outer.as_ref().and_then(|w| w.look_at(triangles));",
            "let outer = None;",
        )],
        by: By::Step(""),
        list: "flags",
    },
    Fault {
        name: "only the inner of two budgets hears of a solid",
        model: "budget",
        file: BUDGET,
        edits: &[(
            "let outer = self.outer.as_ref().and_then(|w| w.look_at(triangles));",
            "let is_over = self.triangles.is_some_and(|most| triangles > most);\n        let outer = self.outer.as_ref().filter(|_| !is_over);\n        let outer = outer.and_then(|w| w.look_at(triangles));",
        )],
        by: By::Step(""),
        list: "flags",
    },
    Fault {
        name: "work with threads of its own keeps the budget on",
        model: "budget",
        file: BUDGET,
        edits: &[(
            "let made = SharedBudget::hand_out(|_| work());",
            "let made = work();",
        )],
        by: By::Test,
        list: "",
    },
];

/// Copies the workspace inputs, including the proofs used by tests
fn copy_workspace(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    let inputs = [
        "Cargo.toml",
        "Cargo.lock",
        "crates",
        "docs",
        "fonts",
        "models",
        "proofs",
    ];
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if inputs.iter().any(|name| entry.file_name() == *name) {
            copy_entry(&entry, to)?;
        }
    }
    Ok(())
}

fn copy_entry(entry: &fs::DirEntry, to: &Path) -> Result<()> {
    let name = entry.file_name();
    if name == ".git" || name == "target" || name == ".lake" {
        return Ok(());
    }
    let kind = entry.file_type()?;
    let to = to.join(name);
    if kind.is_dir() {
        fs::create_dir_all(&to)?;
        for child in fs::read_dir(entry.path())? {
            copy_entry(&child?, &to)?;
        }
    } else if kind.is_file() {
        fs::copy(entry.path(), to)?;
    }
    Ok(())
}

impl Fault {
    fn recorder(&self) -> Result<&'static Recorder> {
        let own = RECORDERS.iter().find(|r| r.model == self.model);
        own.ok_or_else(|| eyre!("no tests write down the steps of {}", self.model))
    }

    fn put_into(&self, text: &str) -> Result<String> {
        let mut text = text.to_owned();
        for (old, new) in self.edits {
            if text.matches(old).count() != 1 {
                bail!(
                    "{} no longer has the place of \"{}\" once. Look whether the model {} still says what it does",
                    self.file,
                    self.name,
                    self.model
                );
            }
            text = text.replacen(old, new, 1);
        }
        Ok(text)
    }

    /// Records the steps of the wrong code, and gives how it shows, or nothing when it does not
    fn find(&self, here: &Path, code: &Path, jobs: usize) -> Result<Option<(By, String)>> {
        let recorder = self.recorder()?;
        let made = Made::new(here, "wrong-steps")?;
        let folder = &made.path;
        let is_good = recorder.record(code, folder)?;
        if let (By::Test, false) = (self.by, is_good) {
            return Ok(Some((By::Test, "a test fails".into())));
        }
        let mut found: Vec<String> = Vec::new();
        let mut stopped = None;
        let mut all = lists_in(folder)?;
        // false is before true
        all.sort_by_key(|list| !list.to_string_lossy().contains(self.list));
        for lists in all.chunks(jobs.max(1)) {
            let work = |list: PathBuf| {
                let name = list.file_stem().map(|n| n.to_string_lossy().into_owned());
                (name.unwrap_or_default(), recorder.compare(here, &list))
            };
            pool::each(
                lists.to_vec(),
                jobs,
                work,
                |(name, compared)| match compared {
                    Ok(Compared::Same(_)) => {}
                    Ok(Compared::Other(at)) => found.push(format!("{at} of {name}")),
                    Err(e) => stopped = Some(e),
                },
            );
            // several lists can show it, each at another step, and any of them may be the first to end
            found.sort();
            let is_there =
                |at: &&String| matches!(self.by, By::Step(action) if at.contains(action));
            if let Some(at) = found.iter().find(is_there).or(found.first()) {
                return Ok(Some((By::Step(""), at.clone())));
            }
        }
        // a list without an answer cannot show that the mistake is not in it
        match stopped {
            Some(e) => Err(e),
            None => Ok((!is_good).then(|| (By::Test, "a test fails".into()))),
        }
    }
}

/// Puts each mistake into a copy of the code, one after the other
pub(crate) fn find_all(here: &Path, only: &Only, jobs: usize) -> Result<bool> {
    let made = Made::new(here, "code")?;
    let code = &made.path;
    copy_workspace(&here.join("../.."), code)?;
    let all = FAULTS
        .iter()
        .filter(|f| only.has(&format!("{}/{}", f.model, f.name)));
    let (mut count, mut good) = (0, 0);
    for fault in all {
        count += 1;
        let path = code.join("crates").join(fault.file);
        let right = fs::read_to_string(&path).wrap_err_with(|| path.display().to_string())?;
        let wrong = match fault.put_into(&right) {
            Ok(wrong) => wrong,
            Err(e) => {
                println!("WRONG {}/{}: {e}", fault.model, fault.name);
                continue;
            }
        };
        fs::write(&path, wrong)?;
        let found = fault.find(here, code, jobs);
        fs::write(&path, right)?;
        let (is_good, words) = match (fault.by, found) {
            (_, Err(e)) => (false, format!("no answer: {e}")),
            (_, Ok(None)) => (false, "nothing finds it".into()),
            (By::Test, Ok(Some((By::Test, at)))) => (true, at),
            (By::Step(action), Ok(Some((By::Step(_), at)))) => (at.contains(action), at),
            (_, Ok(Some((_, at)))) => (false, format!("found otherwise: {at}")),
        };
        good += usize::from(is_good);
        let mark = if is_good { "ok   " } else { "WRONG" };
        println!("{mark} {}/{}: {words}", fault.model, fault.name);
    }
    println!("{good} of {count} mistakes were found where they are");
    Ok(good == count && count > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_workspace_inputs_only() -> Result<()> {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let fixture = Made::new(here, "test-copy-workspace")?;
        let from = fixture.path.join("source");
        let to = fixture.path.join("copy");
        for folder in [
            "crates",
            "crates/.git",
            "proofs",
            "_scratch",
            "out",
            "node_modules",
        ] {
            fs::create_dir_all(from.join(folder))?;
            fs::write(from.join(folder).join("file"), b"source")?;
        }
        fs::write(from.join("Cargo.toml"), b"manifest")?;
        fs::write(from.join(".git"), b"gitdir: elsewhere")?;
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(from.join("_scratch"), from.join("docs"))?;
            std::os::unix::fs::symlink(from.join("Cargo.toml"), from.join("crates/link"))?;
        }
        copy_workspace(&from, &to)?;

        assert_eq!(fs::read(to.join("Cargo.toml"))?, b"manifest");
        assert_eq!(fs::read(to.join("proofs/file"))?, b"source");
        assert!(to.join("crates/file").is_file());
        for omitted in [
            "_scratch",
            "out",
            "node_modules",
            ".git",
            "crates/.git",
            "docs",
            "crates/link",
        ] {
            assert!(to.join(omitted).symlink_metadata().is_err(), "{omitted}");
        }
        Ok(())
    }
}
