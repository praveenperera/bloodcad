//! Makes the files of the reference by running the Blood programs, and measures them
//!
//! It takes a checkout of BloodCAD in Blood without changes. Nothing is taken over from an earlier run: a folder that has
//! files already is refused, so that every file in a set was made by the commit that the set names

mod cases;
mod everyday;
mod examples;
mod kits;
mod ladder;

use std::collections::BTreeMap;
use std::fs::{create_dir_all, read_dir, write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use feruscad_check::Limits;
use rayon::ThreadPoolBuilder;
use rayon::prelude::*;

use crate::files::OUTCOME;
use crate::frozen::{
    Built, Case, Checked, Checksum, Facts, Frozen, FrozenError, Named, Outcome, Outside, Reference,
    Said, Within,
};

/// Programs that run beside each other, as each has several threads of its own
const BESIDE: usize = 6;

/// A set of cases
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    /// The cases of verify/cases, which use one operation each
    Cases,
    /// The parts of docs/ladder.md
    Ladder,
    /// The models that make a kit, with each of their sizes at both ends of its range, beyond it, and with other choices
    Kits,
    /// The small examples that write one file
    Examples,
    /// The answers to the public everyday requests, right ones and wrong ones
    Everyday,
}

impl Set {
    /// All sets
    pub const ALL: [Self; 5] = [
        Self::Cases,
        Self::Ladder,
        Self::Kits,
        Self::Examples,
        Self::Everyday,
    ];

    /// Its name, which is also that of its folder and of its file
    pub fn name(self) -> &'static str {
        match self {
            Self::Cases => "cases",
            Self::Ladder => "ladder",
            Self::Kits => "kits",
            Self::Examples => "examples",
            Self::Everyday => "everyday",
        }
    }
}

/// Why the files of the reference cannot be made
#[derive(Debug, thiserror::Error)]
pub enum MakeError {
    /// The checkout is not one that can be named by a commit
    #[error("{0}")]
    Checkout(String),
    /// Files of an earlier run would mix with the new ones
    #[error("{} is not empty", .0.display())]
    NotEmpty(PathBuf),
    /// A program cannot be run, or did not do what it is there for
    #[error("{command}: {why}")]
    Program {
        /// What was run
        command: String,
        /// What went wrong, with the end of what it said
        why: String,
    },
    /// What a program wrote is not what it writes
    #[error("{0} does not look as it should: {1}")]
    Strange(String, String),
    /// A file cannot be read, written or measured
    #[error(transparent)]
    Frozen(#[from] FrozenError),
    /// The name of a case is no path
    #[error(transparent)]
    Name(#[from] Outside),
}

type Result<T> = std::result::Result<T, MakeError>;

/// A checkout of the reference, and the folder for its files
pub struct Maker {
    blood: PathBuf,
    files: PathBuf,
}

/// What is known about a case before its files are measured
struct Planned {
    id: Within,
    about: Option<String>,
    made_by: String,
    facts: Option<String>,
    checked: Option<Checked>,
}

/// What the program of a set leaves behind
struct Made {
    cases: Vec<Planned>,
    inputs: BTreeMap<String, Checksum>,
    has_node: bool,
}

impl Maker {
    /// Looks at the checkout, which has to be a commit without changes
    pub fn new(blood: &Path, files: &Path) -> Result<Self> {
        let full = |p: &Path| p.canonicalize().map_err(FrozenError::io(p));
        create_dir_all(files).map_err(FrozenError::io(files))?;
        let out = Self {
            blood: full(blood)?,
            files: full(files)?,
        };
        let changes = out.git(&["status", "--porcelain", "--untracked-files=no"])?;
        if !changes.is_empty() {
            let why = format!(
                "{} has changes, so no commit tells what it makes",
                blood.display()
            );
            return Err(MakeError::Checkout(why));
        }
        Ok(out)
    }

    /// Makes the files of a set in the folder of its name, and measures them
    pub fn make(&self, set: Set, limits: &Limits) -> Result<Frozen> {
        let folder = self.files.join(set.name());
        create_dir_all(&folder).map_err(FrozenError::io(&folder))?;
        let mut there = read_dir(&folder).map_err(FrozenError::io(&folder))?;
        if there.next().is_some() {
            return Err(MakeError::NotEmpty(folder));
        }
        let made = match set {
            Set::Cases => cases::make(self, &folder),
            Set::Ladder => ladder::make(self, &folder),
            Set::Kits => kits::make(self, &folder),
            Set::Examples => examples::make(self, &folder),
            Set::Everyday => everyday::make(self, &folder),
        }?;
        let reference = Reference {
            commit: self.git(&["rev-parse", "HEAD"])?,
            compiler: said(self.run("blood", &["--version".to_owned()], &self.blood)?),
            node: match made.has_node {
                true => Some(said(self.run(
                    "node",
                    &["--version".to_owned()],
                    &self.blood,
                )?)),
                false => None,
            },
            inputs: made.inputs,
        };
        let cases = made
            .cases
            .into_par_iter()
            .map(|p| p.measured(&folder, limits));
        let cases = cases.collect::<Result<Vec<Case>>>()?;
        Ok(Frozen::new(
            Within::try_from(set.name().to_owned())?,
            reference,
            cases,
        ))
    }

    fn git(&self, arguments: &[&str]) -> Result<String> {
        let arguments: Vec<String> = arguments.iter().map(ToString::to_string).collect();
        Ok(said(self.run("git", &arguments, &self.blood)?))
    }

    /// Builds a program of the checkout, and gives its path
    fn built(&self, program: &str) -> Result<String> {
        let out = format!("build/{program}");
        let words =
            ["build", &format!("{program}.main"), "--release", "-o", &out].map(String::from);
        self.run("blood", &words, &self.blood)?;
        Ok(self.blood.join(out).to_string_lossy().into_owned())
    }

    /// Runs a program that has to end well
    fn run(&self, program: &str, arguments: &[String], folder: &Path) -> Result<Output> {
        let out = self.tried(program, arguments, folder)?;
        if out.status.success() {
            return Ok(out);
        }
        let all = String::from_utf8_lossy(&out.stderr);
        let end: Vec<&str> = all.lines().rev().take(8).collect();
        let end: Vec<&str> = end.into_iter().rev().collect();
        Err(MakeError::Program {
            command: format!("{program} {}", arguments.join(" ")),
            why: format!("{}\n{}", out.status, end.join("\n")),
        })
    }

    /// Runs a program whose status says something
    fn tried(&self, program: &str, arguments: &[String], folder: &Path) -> Result<Output> {
        let mut command = Command::new(program);
        command.args(arguments).current_dir(folder);
        command.output().map_err(|e| MakeError::Program {
            command: format!("{program} {}", arguments.join(" ")),
            why: format!("it cannot be run, {e}. scripts/env.sh finds Blood, and docs/working.md names the Node.js version"),
        })
    }
}

impl Planned {
    fn new(id: String, made_by: String) -> Result<Self> {
        Ok(Self {
            id: Within::try_from(id)?,
            about: None,
            made_by,
            facts: None,
            checked: None,
        })
    }

    fn measured(self, folder: &Path, limits: &Limits) -> Result<Case> {
        let own = self.id.below(folder);
        let outcome = match Said::read(&own)? {
            Some(Said::Refused(why)) => Outcome::Refused(why),
            _ => Outcome::Built(Built {
                facts: match self.facts {
                    Some(list) => Some(Facts::of(list, &own, limits).map_err(|why| {
                        MakeError::Strange(
                            format!("the list of facts of {}", self.id.as_str()),
                            why,
                        )
                    })?),
                    None => None,
                },
                checked: self.checked,
                ..Built::of(&own, self.id.as_str(), limits)?
            }),
        };
        Ok(Case {
            id: self.id,
            about: self.about,
            made_by: self.made_by,
            outcome,
        })
    }
}

/// Runs something for each of many, a few beside each other, and stops at the first error
fn each<T: Sync, U: Send>(all: &[T], run: impl Fn(&T) -> Result<U> + Sync) -> Result<Vec<U>> {
    let pool = ThreadPoolBuilder::new().num_threads(BESIDE).build();
    let pool = pool.map_err(|e| MakeError::Checkout(e.to_string()))?;
    pool.install(|| all.par_iter().map(&run).collect())
}

/// Writes down what a case says about itself
fn tell(folder: &Path, said: &Said) -> Result<()> {
    create_dir_all(folder).map_err(FrozenError::io(folder))?;
    let text = serde_json::to_string_pretty(said)
        .map_err(|e| MakeError::Strange(OUTCOME.to_owned(), e.to_string()))?;
    let path = folder.join(OUTCOME);
    Ok(write(&path, text + "\n").map_err(FrozenError::io(&path))?)
}

fn tell_values(folder: &Path, values: Vec<Named>) -> Result<()> {
    tell(folder, &Said::Built(values))
}

fn said(out: Output) -> String {
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn parsed<T: serde::de::DeserializeOwned>(what: &str, text: &[u8]) -> Result<T> {
    serde_json::from_slice(text).map_err(|e| MakeError::Strange(what.to_owned(), e.to_string()))
}
