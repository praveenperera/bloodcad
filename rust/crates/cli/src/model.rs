//! From a model to a design that is checked, and to its files

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bloodcad::{
    Budget, Design, Exceptions, Export, Fault, FaultCode, FilesIn, Printer, Refused, Report,
    Verified, WrittenStep,
};
use bloodcad_lang::diagnostic::Code;
use bloodcad_lang::nearest::nearest;
use bloodcad_lang::source::Source;
use bloodcad_lang::{FileName, InputInfo, Job, Limits, Outcome, hint_of, run};

use crate::args::{CheckArgs, ExportArgs, ModelArgs};
use crate::file::{put, read};
use crate::show::{Command, Shown, failure};
use crate::{Answer, End};

/// What came of a design
pub enum Judged {
    /// There is none, as the model has errors
    NoDesign,
    /// Something in it does not hold, or nobody can tell
    Refused(Box<Refused>),
    /// An exception names no answer, so the caller thinks of something that is not looked at
    Misnamed(Box<Misnamed>),
    /// The checks used up their budget
    Stopped(Fault),
    /// All of it holds, except what the caller goes on without
    Verified(Box<Verified>),
}

/// A judged design with the exceptions that are about nothing
pub struct Misnamed {
    pub design: Design,
    pub report: Report,
    /// As the caller wrote them, with the names of answers that they may mean
    pub exceptions: Vec<(String, Option<String>)>,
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

    /// The design that was judged
    fn design(&self) -> Option<&Design> {
        match &self.judged {
            Judged::NoDesign | Judged::Stopped(_) => None,
            Judged::Refused(own) => Some(&own.design),
            Judged::Misnamed(own) => Some(&own.design),
            Judged::Verified(own) => Some(own.design()),
        }
    }

    /// What an earlier export left in a folder, seen from this design
    fn files_in(&self, folder: &Path) -> FilesThere {
        match self.design().map(|design| design.files_in(folder)) {
            Some(Ok(files)) => FilesThere::of(files),
            Some(Err(fault)) => FilesThere::Unknown {
                why: fault.reason.clone(),
                hint: hint_of(&fault),
            },
            None => Self::files_of_nobody(folder),
        }
    }

    /// The files in a folder while the model gives no design. Only one that is not there or holds nothing has none
    fn files_of_nobody(folder: &Path) -> FilesThere {
        let why = match folder.read_dir().map(|mut files| files.next().is_none()) {
            Ok(true) => return FilesThere::Nothing,
            Err(error) if error.kind() == ErrorKind::NotFound => return FilesThere::Nothing,
            Ok(false) => "the model gives no design to compare them with".into(),
            Err(error) => format!("the folder cannot be read: {error}"),
        };
        FilesThere::Unknown { why, hint: None }
    }
}

/// The files in the folder of an export
pub enum FilesThere {
    /// There is none
    Nothing,
    /// Each was compared with this design
    Compared(Compared),
    /// Nobody can tell what they are of
    Unknown { why: String, hint: Option<String> },
}

/// Files that are not as an export of this design leaves them. All others are
#[derive(Default)]
pub struct Compared {
    /// Of another design, or of an earlier state of this one
    pub stale: Vec<PathBuf>,
    /// An export wrote them, and they are gone
    pub missing: Vec<PathBuf>,
    /// Somebody changed them by hand
    pub changed: Vec<PathBuf>,
}

impl FilesThere {
    fn of(files: FilesIn) -> Self {
        let (others, changed) = match files {
            FilesIn::Nothing => return Self::Nothing,
            FilesIn::OfThis(_) => return Self::Compared(Compared::default()),
            FilesIn::Stale { files, changed } => (files, changed),
            FilesIn::Changed { files } => (Vec::new(), files),
        };
        // a user prints neither, but only one of them is there to be printed
        let (stale, missing) = others
            .into_iter()
            .partition(|file| file.symlink_metadata().is_ok());
        Self::Compared(Compared {
            stale,
            missing,
            changed,
        })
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
    /// Whether the caller gave up the places of the export before
    pub is_anew: bool,
    pub result: Result<Files, Fault>,
    pub time: Duration,
}

impl Written {
    /// Files of an earlier export that are still in the folder though the design no longer has them, and what that means
    pub fn left(&self) -> impl Iterator<Item = (PathBuf, &'static str)> {
        // without `--anew` nothing is taken away, and with it only what nobody touched
        let meaning = if self.is_anew {
            "somebody changed it, so it stays. It belongs to the parts as they lay before, and its part numbers no longer fit, so do not open it together with the new files"
        } else {
            "it is of an earlier export, and this design no longer has it"
        };
        let files = self
            .result
            .iter()
            .flat_map(|own| &own.export.saved.leftover);
        files.map(move |file| (self.folder.join(file), meaning))
    }
}

/// All that an export has written
pub struct Files {
    /// For a slicer
    pub export: Export,
    /// For a CAD program, if the caller wants one
    pub step: Option<StepWritten>,
}

/// A STEP file with what is in it
pub struct StepWritten {
    pub path: PathBuf,
    pub contents: WrittenStep,
}

impl Files {
    fn write(verified: &Verified, folder: &Path, args: &ExportArgs) -> Result<Self, Fault> {
        // what cannot become a STEP file is refused before anything is written
        let step = match &args.step {
            Some(path) => Some(StepWritten {
                path: path.clone(),
                contents: verified.step_assembly()?.write()?,
            }),
            None => None,
        };
        let export = if args.anew {
            verified.export_anew(folder)?
        } else {
            verified.export(folder)?
        };
        if let Some(step) = &step {
            put(&step.path, step.contents.text()).map_err(|error| {
                let what = format!("STEP file {}", step.path.display());
                Fault::new(FaultCode::File, what, error.to_string()).hint(
                    "the files for the slicer are written. Name a file in a folder that is there",
                )
            })?;
        }
        Ok(Self { export, step })
    }
}

/// A model with all that its builds need
struct Session {
    source: Source,
    /// What the design and its file with all plates are called
    name: String,
    /// Where the model lies
    folder: PathBuf,
    /// Where its files go
    out: PathBuf,
    printer: Printer,
    exceptions: Vec<String>,
    sizes: Vec<(String, String)>,
}

impl Session {
    fn open(args: &ModelArgs) -> Result<Self, Answer> {
        let name = args.file.display().to_string();
        let refuse =
            |code: Code, message: String, hint: &str| failure(code, &message, hint, args.json);
        let bytes = read(&args.file).map_err(|error| {
            refuse(
                Code::MissingFile,
                format!("{name} cannot be read: {error}"),
                "name a model that ends in .bcad",
            )
        })?;
        let text = String::from_utf8(bytes).map_err(|_| {
            refuse(
                Code::MissingFile,
                format!("{name} is no text in UTF-8"),
                "name a model that ends in .bcad",
            )
        })?;
        let printer = match &args.printer {
            None => Printer::unmeasured(),
            Some(path) => profile(path).map_err(|message| {
                refuse(
                    Code::BadProfile,
                    message,
                    "name the JSON file of a printer, or leave out --printer",
                )
            })?,
        };
        let stem = args.file.file_stem().unwrap_or_default();
        Ok(Self {
            source: Source::new(name, text),
            name: design_name(&stem.to_string_lossy()),
            folder: args.file.parent().unwrap_or(Path::new("")).to_path_buf(),
            out: args
                .out
                .clone()
                .unwrap_or_else(|| Path::new("out").join(stem)),
            printer,
            exceptions: args.except.clone(),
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
                let exceptions = Exceptions::named(&self.exceptions);
                match budget.run(|| Ok(design.with_name(&self.name)?.verify(&exceptions))) {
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

    /// The build that the caller asked for. Its exceptions have to be about something
    ///
    /// At the edges of a size a part or a fit may be gone, so they count only here
    fn main_build(&self) -> Build {
        let build = self.build(&self.sizes);
        let judged = match build.judged {
            Judged::Refused(refused) => match self.misnamed(&refused.report) {
                Some(exceptions) => Judged::Misnamed(Box::new(Misnamed {
                    design: refused.design,
                    report: refused.report,
                    exceptions,
                })),
                None => Judged::Refused(refused),
            },
            Judged::Verified(verified) => match self.misnamed(verified.report()) {
                Some(exceptions) => Judged::Misnamed(Box::new(Misnamed {
                    design: verified.design().clone(),
                    report: verified.report().clone(),
                    exceptions,
                })),
                None => Judged::Verified(verified),
            },
            other => other,
        };
        Build { judged, ..build }
    }

    /// The exceptions that no answer has the name of
    fn misnamed(&self, report: &Report) -> Option<Vec<(String, Option<String>)>> {
        let ids: Vec<String> = report.answers.iter().map(bloodcad::Answer::id).collect();
        let wrong = self.exceptions.iter().filter(|own| !ids.contains(own));
        let wrong: Vec<_> = wrong
            .map(|own| {
                let near = nearest(own, ids.iter().map(String::as_str));
                (own.clone(), near.map(String::from))
            })
            .collect();
        (!wrong.is_empty()).then_some(wrong)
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

/// The most letters of a design's name that come from its file, which leaves room for a word before them
const MOST_LETTERS: usize = 50;

/// The name of a design after its file, with only what every slicer and system takes: `My Box_2.bcad` is `my-box-2`
fn design_name(stem: &str) -> String {
    let plain = |letter: char| letter.is_ascii_alphanumeric();
    let words: Vec<String> = stem
        .split(|letter| !plain(letter))
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let mut name = words.join("-");
    name.truncate(MOST_LETTERS);
    let name = name.trim_end_matches('-');
    // each design has files named `assembly` and `plate-1`, and a name starts with a letter
    let is_free = name != "assembly"
        && !name.starts_with("plate-")
        && name.starts_with(|first: char| first.is_ascii_lowercase());
    match (name, is_free) {
        ("", _) => "design".into(),
        (name, true) => name.into(),
        (name, false) => format!("design-{name}"),
    }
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
    let build = session.main_build();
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
        command: Command::Check,
        there: Some((&session.out, build.files_in(&session.out))),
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
    let folder = session.out.clone();
    let build = session.main_build();
    let start = Instant::now();
    let written = match &build.judged {
        Judged::Verified(verified) => Some(Written {
            result: Files::write(verified, &folder, args),
            folder: folder.clone(),
            is_anew: args.anew,
            time: start.elapsed(),
        }),
        _ => None,
    };
    let is_good = written
        .as_ref()
        .is_some_and(|written| written.result.is_ok());
    // somebody who misses the error would take the files of an earlier run for new ones
    let there = (!is_good).then(|| (folder.as_path(), build.files_in(&folder)));
    Shown {
        source: &session.source,
        build: &build,
        edges: &[],
        written: written.as_ref(),
        command: Command::Export,
        there,
        is_good,
    }
    .answer(
        args.model.json,
        match &written {
            _ if is_good => End::Done,
            // the design is right, and its files could not be written
            Some(_) => End::Failed,
            None => End::Refused,
        },
    )
}
