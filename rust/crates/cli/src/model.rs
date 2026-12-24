//! From a model to a design that is checked, and to its files

use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bloodcad::{Budget, Exceptions, Export, Fault, Printer, Refused, Verified};
use bloodcad_lang::source::Source;
use bloodcad_lang::{FileName, InputInfo, Job, Limits, Outcome, run};

use crate::args::{CheckArgs, ExportArgs, ModelArgs};
use crate::show::{Shown, failure};
use crate::{Answer, End};

/// More than any model, font or profile has
const MOST_BYTES: u64 = 64 << 20;

/// What came of a design
pub enum Judged {
    /// There is none, as the model has errors
    NoDesign,
    /// Something in it does not hold, or nobody can tell
    Refused(Box<Refused>),
    /// The checks used up their budget
    Stopped(Fault),
    /// All of it holds, except what the caller goes on without
    Verified(Box<Verified>),
}

/// One build of a model
pub struct Build {
    /// What the language says
    pub outcome: Outcome,
    /// What the checks say
    pub judged: Judged,
    /// How long the checks took
    pub verify_time: Duration,
}

impl Build {
    pub fn is_good(&self) -> bool {
        matches!(self.judged, Judged::Verified(_))
    }
}

/// A build with one size at an end of its range
pub struct EdgeBuild {
    pub size: String,
    pub build: Build,
}

/// The files of an export
pub struct Written {
    pub folder: PathBuf,
    pub result: Result<Export, Fault>,
    pub time: Duration,
}

/// A model with all that its builds need
struct Session {
    source: Source,
    folder: PathBuf,
    printer: Printer,
    exceptions: Exceptions,
    sizes: Vec<(String, String)>,
}

impl Session {
    fn open(args: &ModelArgs) -> Result<Self, Answer> {
        let name = args.file.display().to_string();
        let refuse =
            |code: &str, message: String, hint: &str| failure(code, &message, hint, args.json);
        let bytes = read(&args.file).map_err(|error| {
            refuse(
                "missing_file",
                format!("{name} cannot be read: {error}"),
                "name a model that ends in .bcad",
            )
        })?;
        let text = String::from_utf8(bytes).map_err(|_| {
            refuse(
                "missing_file",
                format!("{name} is no text in UTF-8"),
                "name a model that ends in .bcad",
            )
        })?;
        let printer = match &args.printer {
            None => Printer::unmeasured(),
            Some(path) => profile(path).map_err(|message| {
                refuse(
                    "printer",
                    message,
                    "name the JSON file of a printer, or leave out --printer",
                )
            })?,
        };
        Ok(Self {
            source: Source::new(name, text),
            folder: args.file.parent().unwrap_or(Path::new("")).to_path_buf(),
            printer,
            exceptions: Exceptions::named(&args.except),
            sizes: args.sizes.clone(),
        })
    }

    fn build(&self, sizes: &[(String, String)]) -> Build {
        let limits = Limits::default();
        let read = |name: FileName<'_>| match name {
            FileName::OfModel(path) => read(&self.folder.join(path)),
            FileName::OfCaller(path) => read(Path::new(path)),
        };
        let mut outcome = run(&Job {
            source: &self.source,
            sizes,
            printer: self.printer.clone(),
            limits,
            read: &read,
        });
        let start = Instant::now();
        // the design moves on, so nothing can look at it beside its report
        let judged = match outcome.design.take() {
            None => Judged::NoDesign,
            Some(design) => {
                let budget = Budget::new().time(limits.time).triangles(limits.triangles);
                match budget.run(|| Ok(design.verify(&self.exceptions))) {
                    Err(fault) => Judged::Stopped(fault),
                    Ok(Err(refused)) => Judged::Refused(refused),
                    Ok(Ok(verified)) => Judged::Verified(Box::new(verified)),
                }
            }
        };
        Build {
            outcome,
            judged,
            verify_time: start.elapsed(),
        }
    }

    /// Builds with every size at the edges of its range, and the others as they are
    fn edges(&self, inputs: &[InputInfo]) -> Vec<EdgeBuild> {
        let mut builds = Vec::new();
        for input in inputs {
            for edge in &input.edges {
                let mut sizes = self.sizes.clone();
                sizes.retain(|(name, _)| *name != input.name);
                sizes.push((input.name.clone(), edge.clone()));
                builds.push(EdgeBuild {
                    size: format!("{}={edge}", input.name),
                    build: self.build(&sizes),
                });
            }
        }
        builds
    }
}

/// Reads a file whole, unless it is larger than anything that belongs here
fn read(path: &Path) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("it is no file"));
    }
    let mut bytes = Vec::new();
    file.take(MOST_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MOST_BYTES {
        return Err(io::Error::other("it is larger than 64 MB"));
    }
    Ok(bytes)
}

fn profile(path: &Path) -> Result<Printer, String> {
    let name = path.display();
    let bytes = read(path).map_err(|error| format!("{name} cannot be read: {error}"))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{name} is no text in UTF-8"))?;
    Printer::parse(&text).map_err(|fault| format!("{name}: {}: {}", fault.subject, fault.reason))
}

pub fn check(args: &CheckArgs) -> Answer {
    let session = match Session::open(&args.model) {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let build = session.build(&session.sizes);
    let edges = if args.ends && build.is_good() {
        session.edges(&build.outcome.checked.inputs)
    } else {
        Vec::new()
    };
    let is_good = build.is_good() && edges.iter().all(|edge| edge.build.is_good());
    Shown {
        source: &session.source,
        build: &build,
        edges: &edges,
        written: None,
        old_files: None,
        is_good,
    }
    .answer(
        args.model.json,
        if is_good { End::Done } else { End::Refused },
    )
}

pub fn export(args: &ExportArgs) -> Answer {
    let session = match Session::open(&args.model) {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let folder = args
        .out
        .clone()
        .unwrap_or_else(|| Path::new("out").join(args.model.file.file_stem().unwrap_or_default()));
    let build = session.build(&session.sizes);
    let start = Instant::now();
    let written = match &build.judged {
        Judged::Verified(verified) => Some(Written {
            result: verified.export(&folder),
            folder: folder.clone(),
            time: start.elapsed(),
        }),
        _ => None,
    };
    let is_good = written
        .as_ref()
        .is_some_and(|written| written.result.is_ok());
    // somebody who misses the error would take the files of an earlier run for new ones
    let has_files = || folder.read_dir().is_ok_and(|mut all| all.next().is_some());
    let old_files = (!is_good && has_files()).then_some(folder.as_path());
    Shown {
        source: &session.source,
        build: &build,
        edges: &[],
        written: written.as_ref(),
        old_files,
        is_good,
    }
    .answer(
        args.model.json,
        if is_good { End::Done } else { End::Refused },
    )
}
