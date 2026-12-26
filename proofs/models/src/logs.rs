//! The steps of real runs beside the models

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use color_eyre::eyre::{Result, WrapErr, bail, eyre};

use crate::warpspec::{Compared, conform};
use crate::{Made, Only, pool};

/// The tests of a crate that write down each step
pub(crate) struct Recorder {
    /// The folder of the model
    pub(crate) model: &'static str,
    module: &'static str,
    package: &'static str,
    tests: &'static str,
    /// How many steps of the model can lie between two lines
    hidden: usize,
    /// How many it can be in an order that hardly ever happens. The search for so many takes five times
    /// as long, so only a list that needs it gets it
    rare: Option<usize>,
}

pub(crate) const RECORDERS: [Recorder; 4] = [
    Recorder {
        model: "save",
        module: "SaveLog.tla",
        package: "feruscad",
        tests: "print::tests::steps",
        hidden: 4,
        rare: None,
    },
    Recorder {
        model: "folder",
        module: "FolderLog.tla",
        package: "feruscad",
        tests: "print::tests::designs",
        hidden: 5,
        rare: None,
    },
    Recorder {
        model: "there",
        module: "ThereLog.tla",
        package: "feruscad",
        tests: "print::tests::there",
        hidden: 5,
        rare: None,
    },
    Recorder {
        model: "budget",
        module: "BudgetLog.tla",
        package: "feruscad-kernel",
        // those that write no lists show a mistake by themselves
        tests: "threads::",
        hidden: 15,
        // a run whose pieces never begin, since the one around it was stopped, has 16 steps and a rest of 5
        rare: Some(24),
    },
];

/// One list of steps, with the model and the configuration that it goes with
struct Log<'a> {
    recorder: &'a Recorder,
    path: PathBuf,
    name: String,
}

impl Recorder {
    /// Runs the tests of a workspace. They write their lists into the folder, also when one fails
    pub(crate) fn record(&self, workspace: &Path, folder: &Path) -> Result<bool> {
        let mut command = Command::new("cargo");
        command
            .args(["test", "--quiet", "--lib", "-p", self.package, self.tests])
            .current_dir(workspace)
            // the models have two threads that take pieces
            .env("RAYON_NUM_THREADS", "2")
            .env("FERUSCAD_STEP_LOGS", folder);
        let ran = command.output().wrap_err("cargo does not run")?;
        let said = String::from_utf8_lossy(&ran.stdout);
        if !said.contains("test result") {
            let why = String::from_utf8_lossy(&ran.stderr);
            bail!("the tests of {} do not build: {why}", self.package);
        }
        Ok(ran.status.success())
    }

    /// Finds the first line of a list that the model cannot do
    pub(crate) fn compare(&self, here: &Path, log: &Path) -> Result<Compared> {
        let folder = here.join(self.model);
        let name = log.file_name().and_then(|n| n.to_str());
        let kind = name.and_then(|n| n.split('-').next());
        let kind = kind.ok_or_else(|| eyre!("{} has no name", log.display()))?;
        let cfg = folder.join(format!("conform_{kind}.cfg"));
        let compare = |hidden| conform(&folder.join(self.module), &cfg, log, hidden);
        match (compare(self.hidden)?, self.rare) {
            (Compared::Other(_), Some(rare)) => compare(rare),
            (found, _) => Ok(found),
        }
    }
}

/// The lists in a folder, by name
pub(crate) fn lists_in(folder: &Path) -> Result<Vec<PathBuf>> {
    let there = fs::read_dir(folder)?.map(|file| Ok(file?.path()));
    let mut all = there.collect::<Result<Vec<_>>>()?;
    all.sort();
    Ok(all)
}

/// Records the steps of the real code as it is, and compares all of them
pub(crate) fn compare_all(here: &Path, only: &Only, jobs: usize) -> Result<bool> {
    let workspace = here.join("../..");
    let base = Made::new(here, "logs")?;
    let mut all = Vec::new();
    for recorder in &RECORDERS {
        // a word that is the name of another model leaves this one out
        let is_other = |word: &String| {
            RECORDERS
                .iter()
                .any(|r| r.model == word && r.model != recorder.model)
        };
        if only.0.iter().any(is_other) {
            continue;
        }
        let folder = base.path.join(recorder.model);
        fs::create_dir(&folder)?;
        if !recorder.record(&workspace, &folder)? {
            bail!("the tests {} fail", recorder.tests);
        }
        for path in lists_in(&folder)? {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            let name = format!("{}/{stem}", recorder.model);
            if only.has(&name) {
                all.push(Log {
                    recorder,
                    path,
                    name,
                });
            }
        }
    }
    let count = all.len();
    let (mut good, mut lines) = (0, 0);
    let work = |log: Log<'_>| (log.name, log.recorder.compare(here, &log.path));
    pool::each(all, jobs, work, |(name, found)| match found {
        Ok(Compared::Same(count)) => {
            good += 1;
            lines += count;
            println!("ok    {name}, {count} lines");
        }
        Ok(Compared::Other(at)) => println!("WRONG {name}: the model cannot do {at}"),
        // the others still run
        Err(e) => println!("WRONG {name} gives no answer: {e}"),
    });
    println!("{good} of {count} lists go with the models, {lines} lines");
    Ok(good == count && count > 0)
}
