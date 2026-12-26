//! From a model to a design that is checked, and to its files

use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::mem;
use std::path::{Path, PathBuf};
use std::slice;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use feruscad::{
    Budget, Design, Exceptions, Export, Fault, FaultCode, FilesIn, LayoutPolicy, Look, LookError,
    Looked, Name, ReadyExport, Refused, Report, Verified, WrittenStep,
};
use feruscad_lang::diagnostic::{Code, Diagnostic};
use feruscad_lang::nearest::nearest;
use feruscad_lang::ranges::{RangeLimits, check_ranges};
use feruscad_lang::source::Source;
use feruscad_lang::{
    BuildOutcome, Checked, FileName, Job, Limits, Outcome, check_sizes, hint_of, run,
};

use crate::args::{CheckArgs, ExportArgs, ModelArgs};
use crate::blame::{AtDefault, Blame, Tried, blame, is_blamable};
use crate::calibrate::PLATE;
use crate::certificate::Certified;
use crate::crash::will_write;
use crate::ends::{self, EndBuild, Ends, MOST_BUILDS, Moved, try_ends};
use crate::file::{put, read};
use crate::motion::Certifications;
use crate::printer::{Chosen, For};
use crate::ready::{Checked as ReadyChecked, Pass};
use crate::show::{Command, Shown, build_json, failure, trouble_text};
use crate::values::{Sizes, Values};
use crate::{Answer, End};

/// What came of a design
pub enum Judged {
    /// There is none, as the model has errors or a step gave no shape
    NoDesign,
    /// There is none, as the model says itself that these sizes do not go together
    ModelRefuses(Box<Diagnostic>),
    /// There is none, as the sizes break rules between the inputs. Nothing of the model ran
    RuledOut,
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

impl Judged {
    /// The design, if the model gave one that was judged
    pub fn design(&self) -> Option<&Design> {
        match self {
            Self::NoDesign | Self::ModelRefuses(_) | Self::RuledOut | Self::Stopped(_) => None,
            Self::Refused(own) => Some(&own.design),
            Self::Misnamed(own) => Some(&own.design),
            Self::Verified(own) => Some(own.design()),
        }
    }
}

impl Misnamed {
    fn of(refused: Refused) -> Self {
        let Refused {
            design,
            report,
            unknown,
            ..
        } = refused;
        let ids: Vec<String> = report.answers.iter().map(feruscad::Answer::id).collect();
        let with_nearest = |own: String| {
            let near = nearest(&own, ids.iter().map(String::as_str)).map(String::from);
            (own, near)
        };
        Self {
            design,
            exceptions: unknown.into_iter().map(with_nearest).collect(),
            report,
        }
    }
}

/// One build of a model
pub struct Build {
    /// What the language says
    pub outcome: Outcome,
    /// What the checks say
    pub judged: Judged,
    pub motion_certificates: Option<Certifications>,
    /// How long the checks took
    pub verify_time: Duration,
    /// Which of the changed sizes keeps it from being built, if somebody looked for it
    pub blame: Option<Blame>,
}

impl Build {
    pub fn is_good(&self) -> bool {
        matches!(self.judged, Judged::Verified(_)) && self.motion_holds()
    }

    pub fn motion_holds(&self) -> bool {
        self.motion_certificates
            .as_ref()
            .is_none_or(Certifications::holds)
    }

    /// The design that was judged
    pub fn design(&self) -> Option<&Design> {
        self.judged.design()
    }

    /// The same without its solids, as there can be many of these builds
    fn into_end(self, source: &Source, moved: Moved) -> EndBuild {
        let trouble = trouble_text(source, &self);
        let json = build_json(source, &self);
        let (outcome, warnings) = match &self.judged {
            Judged::Verified(own) => {
                let outcome = if self.motion_holds() {
                    ends::Outcome::Holds
                } else {
                    ends::Outcome::Fails { has_finding: false }
                };
                (outcome, Some(warnings(own.report())))
            }
            Judged::ModelRefuses(why) => (ends::Outcome::ModelRefuses(why.clone()), None),
            Judged::RuledOut => (ends::Outcome::RuledOut(self.outcome.violations), None),
            Judged::Refused(own) => failed_at_end(&own.report),
            Judged::Misnamed(own) => failed_at_end(&own.report),
            Judged::NoDesign | Judged::Stopped(_) => {
                (ends::Outcome::Fails { has_finding: false }, None)
            }
        };
        EndBuild {
            moved,
            outcome,
            warnings,
            trouble,
            json,
        }
    }

    /// What an earlier export left in a folder, seen from this design
    pub fn files_in(&self, folder: &Path) -> FilesThere {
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

/// A refused range end can still contain a finding at the sizes it tried.
fn failed_at_end(report: &Report) -> (ends::Outcome, Option<Vec<feruscad::Answer>>) {
    let has_finding = report
        .open()
        .any(|answer| matches!(answer.verdict, feruscad::Verdict::Fails(_)));
    (ends::Outcome::Fails { has_finding }, Some(warnings(report)))
}

/// The answers that somebody should look at
fn warnings(report: &Report) -> Vec<feruscad::Answer> {
    let all = report.answers.iter();
    all.filter(|own| own.is_warning).cloned().collect()
}

/// What a check does about the ends of the ranges
pub enum EndsTried {
    /// Nobody asked for them
    NotAsked,
    /// The caller does without them where they belong to it
    LeftOut,
    /// The sizes as given do not hold, so each end would only tell the same
    Skipped,
    Tried(Ends),
}

impl EndsTried {
    pub fn is_good(&self) -> bool {
        match self {
            Self::NotAsked | Self::LeftOut => true,
            Self::Skipped => false,
            Self::Tried(ends) => ends.is_good(),
        }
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

/// The files of an export
pub struct Written {
    pub folder: PathBuf,
    pub scope: Scope,
    pub result: Result<Files, Fault>,
    pub time: Duration,
}

impl Written {
    /// Files of an earlier export that are still in the folder though the design no longer has them, and what that means
    pub fn left(&self) -> impl Iterator<Item = (PathBuf, &'static str)> {
        let saved = self.result.iter().map(|own| &own.export.saved);
        let files = saved.flat_map(|own| own.leftover.iter().map(move |file| (file, own)));
        files.map(|(file, saved)| {
            let is_edited = saved.edited.contains(file);
            let meaning = match self.scope {
                Scope::Viewer => "it is of an earlier export, and a preview does not replace it. Export again before you print",
                Scope::Export(LayoutPolicy::RepackKeepingIdentity) if is_edited => {
                    "somebody changed it, so it stays. It has the parts as they lay before, and the new layout has no such file, so do not print it together with the new ones"
                }
                _ if is_edited => {
                    "somebody changed it, so it stays. It belongs to the parts as they lay before, and its part numbers no longer fit, so do not open it together with the new files"
                }
                _ => "it is of an earlier export, and this design no longer has it",
            };
            (self.folder.join(file), meaning)
        })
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

/// Which files a caller wants in a folder
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// All files with the requested plate layout
    Export(LayoutPolicy),
    /// The viewer and the report alone
    Viewer,
}

/// What a caller wants
pub struct Wanted<'a> {
    pub scope: Scope,
    /// The STEP file to write
    pub step: Option<&'a Path>,
}

/// All files of an export, which their folder takes. Nothing is written yet
pub struct ReadyFiles {
    pub export: ReadyExport,
    folder: PathBuf,
    step: Option<StepWritten>,
    /// How long it took to make them
    time: Duration,
}

impl ReadyFiles {
    fn of(verified: &Verified, folder: &Path, wanted: &Wanted<'_>) -> Result<Self, Fault> {
        let step = match wanted.step {
            Some(path) => Some(StepWritten {
                path: path.into(),
                contents: verified.step_assembly()?.write()?,
            }),
            None => None,
        };
        let export = match wanted.scope {
            Scope::Export(policy) => verified.ready_export_with(folder, policy),
            Scope::Viewer => verified.ready_preview(folder),
        }?;
        Ok(Self {
            export,
            folder: folder.into(),
            step,
            time: Duration::ZERO,
        })
    }

    fn planned_paths(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.export
            .planned_paths()
            .chain(self.step.iter().map(|step| step.path.clone()))
    }

    fn write(self) -> Result<Files, Fault> {
        let Self {
            export,
            folder,
            step,
            ..
        } = self;
        for file in export.files() {
            will_write(&folder.join(file.path()), file.bytes());
        }
        // before the others, so that a refusal of it leaves none of them behind
        if let Some(step) = &step {
            put(&step.path, step.contents.text().as_bytes()).map_err(|error| {
                let what = format!("STEP file {}", step.path.display());
                Fault::new(FaultCode::File, what, error.to_string())
                    .hint("name a file in a folder that is there")
            })?;
        }
        let export = export.write()?;
        Ok(Files { export, step })
    }
}

/// Reads the text of a model
pub fn read_model(path: &Path, json: bool) -> Result<Source, Answer> {
    let name = path.display().to_string();
    let refuse = |message: String| {
        let hint = "name a model that ends in .fcad";
        failure(Code::MissingFile, &message, hint, json)
    };
    let bytes = read(path).map_err(|error| refuse(format!("{name} cannot be read: {error}")))?;
    let text =
        String::from_utf8(bytes).map_err(|_| refuse(format!("{name} is no text in UTF-8")))?;
    Ok(Source::new(name, text))
}

/// A model with all that its builds need
pub struct Session {
    source: Source,
    /// What the design and its file with all plates are called
    name: String,
    /// Where the model lies
    folder: PathBuf,
    printer: Chosen,
    exceptions: Vec<String>,
    /// What one build may take, and then its checks
    limits: Limits,
    /// Those of the command line
    given: Vec<(String, String)>,
    /// Those of a file
    values: Option<Values>,
    runs: Runs,
    certify_motion: bool,
    /// The files that the model has read, with what was in them. It is nothing for one that could not be read
    seen: Mutex<BTreeMap<PathBuf, Option<Vec<u8>>>>,
}

/// The builds that a caller asks for
enum Runs {
    One(Run),
    /// One for each variant of a file with sizes. They hold together or not at all
    Each(Vec<Run>),
}

impl Runs {
    fn all(&self) -> &[Run] {
        match self {
            Self::One(run) => slice::from_ref(run),
            Self::Each(runs) => runs,
        }
    }
}

/// The sizes of one build, and where its files go
pub struct Run {
    pub variant: Option<Name>,
    /// From the command line and the file with sizes
    sizes: Sizes,
    pub out: PathBuf,
}

impl Session {
    pub fn open(args: &ModelArgs) -> Result<Self, Answer> {
        let source = read_model(&args.file, args.json)?;
        let folder = args.file.parent().unwrap_or(Path::new(""));
        Self::of(source, &For::Model(folder), args)
    }

    /// The plate that measures a printer. It is in the program, so `args` says only what it is called
    pub fn of_plate(args: &ModelArgs) -> Result<Self, Answer> {
        let source = Source::new(args.file.display().to_string(), PLATE);
        Self::of(source, &For::Plate, args)
    }

    fn of(source: Source, wanted: &For<'_>, args: &ModelArgs) -> Result<Self, Answer> {
        let printer = Chosen::new(args.printer.as_deref(), args.bed_margin, wanted, args.json)?;
        let folder = match wanted {
            For::Model(folder) => folder.to_path_buf(),
            // it reads no file
            For::Plate => PathBuf::new(),
        };
        let values = match &args.values {
            Some(path) => Some(Values::read(path, args.json)?),
            None => None,
        };
        let stem = args.file.file_stem().unwrap_or_default();
        let out = args.out.clone();
        let out = out.unwrap_or_else(|| Path::new("out").join(stem));
        let runs = Self::sizes_of(args, values.as_ref(), out)?;
        Ok(Self {
            source,
            name: design_name(&stem.to_string_lossy()),
            folder,
            printer,
            exceptions: args.except.clone(),
            limits: Limits {
                time: Duration::from_secs(args.seconds),
                ..Limits::default()
            },
            given: args.sizes.clone(),
            values,
            runs,
            seen: Mutex::default(),
            certify_motion: false,
        })
    }

    /// The builds that the caller asks for
    pub fn runs(&self) -> &[Run] {
        self.runs.all()
    }

    /// The text of the model
    pub fn text(&self) -> &str {
        self.source.text()
    }

    /// The files that are not as they were when this began: the model, its printer, its sizes and all that it has read
    pub fn changed(&self, args: &ModelArgs) -> Vec<String> {
        let mut out = Vec::new();
        // a file that is gone or broken by now is another one too
        match Self::open(args) {
            Err(_) => out.push(format!("{} or a file beside it", self.source.name())),
            Ok(now) => {
                if now.text() != self.text() {
                    out.push(self.source.name().into());
                }
                if now.printer.printer != self.printer.printer {
                    out.push("the profile of the printer".into());
                }
                if now.values != self.values
                    && let Some(values) = &self.values
                {
                    out.push(values.path.display().to_string());
                }
            }
        }
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let files = seen
            .iter()
            .filter(|(path, bytes)| read(path).ok() != **bytes);
        out.extend(files.map(|(path, _)| path.display().to_string()));
        out
    }

    fn sizes_of(args: &ModelArgs, values: Option<&Values>, out: PathBuf) -> Result<Runs, Answer> {
        let variants = values.map_or(&[][..], |own| &own.variants);
        let run = |own: &(Name, Sizes)| {
            let (name, sizes) = own;
            Run {
                variant: Some(name.clone()),
                sizes: values.map_or(Vec::new(), |own| own.under(Some(sizes), &args.sizes)),
                out: out.join(name.as_str()),
            }
        };
        if let Some(wanted) = &args.variant {
            if let Some(own) = variants.iter().find(|(name, _)| name.as_str() == wanted) {
                return Ok(Runs::One(run(own)));
            }
            let message = format!("there is no variant {wanted:?}");
            let names: Vec<&str> = variants.iter().map(|(name, _)| name.as_str()).collect();
            let hint = match nearest(wanted, names.iter().copied()) {
                Some(near) => format!("write --variant {near}"),
                None if names.is_empty() => {
                    r#"name a file with {"variants": {..}} behind --file"#.into()
                }
                None => format!("the variants are {}", names.join(", ")),
            };
            return Err(failure(Code::BadValues, &message, &hint, args.json));
        }
        Ok(if variants.is_empty() {
            Runs::One(Run {
                variant: None,
                sizes: match values {
                    Some(own) => own.under(None, &args.sizes),
                    None => args.sizes.clone(),
                },
                out,
            })
        } else {
            Runs::Each(variants.iter().map(run).collect())
        })
    }

    /// Refuses what is for one build where the caller asks for several
    fn only_one(&self, option: &str, json: bool) -> Result<(), Answer> {
        let Runs::Each(runs) = &self.runs else {
            return Ok(());
        };
        let names = runs.iter().filter_map(|own| own.variant.as_ref());
        let names: Vec<&str> = names.map(Name::as_str).collect();
        let message = format!("{option} is for one build, and the file with sizes has variants");
        let hint = format!("add --variant with one of {}", names.join(", "));
        Err(failure(Code::BadValues, &message, &hint, json))
    }

    /// Reads a file that an input names
    fn read(&self, name: FileName<'_>) -> io::Result<Vec<u8>> {
        let path = match name {
            FileName::OfModel(path) => self.folder.join(path),
            FileName::OfCaller(path) => path.into(),
        };
        let bytes = read(&path);
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        // the first look counts, so a change between two builds is seen too
        seen.entry(path)
            .or_insert_with(|| bytes.as_ref().ok().cloned());
        bytes
    }

    /// What is wrong with a size of the file, also in a variant that nobody asked for and where the command line has the same size.
    /// Then all that is wrong is told at once
    fn bad_values(&self) -> Option<Checked> {
        let values = self.values.as_ref()?;
        let read = |name: FileName<'_>| self.read(name);
        let of = |sizes: &[(String, String)]| check_sizes(&self.source, sizes, &read);
        let is_of_size = |own: &Diagnostic| own.argument.is_some();
        let mut checked = of(&values.sizes);
        let all = mem::take(&mut checked.problems);
        let (mut sizes, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(is_of_size);
        sizes = sizes
            .into_iter()
            .map(|own| values.blamed(None, own))
            .collect();
        for (name, variant) in &values.variants {
            let own = of(variant).problems.into_iter().filter(is_of_size);
            sizes.extend(own.map(|own| values.blamed(Some(name), own)));
        }
        sizes.extend(of(&self.given).problems.into_iter().filter(is_of_size));
        checked.problems = rest.into_iter().chain(sizes).collect();
        // each build would tell the same
        checked
            .problems
            .iter()
            .any(Diagnostic::is_error)
            .then_some(checked)
    }

    /// Runs the model with these sizes, and checks nothing of what comes of it
    fn outcome(&self, sizes: &[(String, String)], limits: Limits) -> Outcome {
        run(&Job {
            source: &self.source,
            sizes,
            printer: self.printer.printer.clone(),
            limits,
            read: &|name: FileName<'_>| self.read(name),
        })
    }

    /// What the checks of a design may take, or a picture of it
    fn budget(&self) -> Budget {
        let Limits {
            time, triangles, ..
        } = self.limits;
        Budget::new().time(time).triangles(triangles)
    }

    fn build(&self, sizes: &[(String, String)], exceptions: &Exceptions) -> Build {
        self.judge(
            self.outcome(sizes, self.limits),
            self.limits.time,
            exceptions,
        )
    }

    fn judge(&self, mut outcome: Outcome, time: Duration, exceptions: &Exceptions) -> Build {
        let start = Instant::now();
        // the design moves on, so nothing can look at it beside its report
        let judged = match take_design(&mut outcome) {
            Err(reason) => reason,
            Ok(design) => {
                match self
                    .budget()
                    .time(time)
                    .run(|| Ok(design.with_name(&self.name)?.verify(exceptions)))
                {
                    Err(fault) => Judged::Stopped(fault),
                    Ok(Err(refused)) => Judged::Refused(refused),
                    Ok(Ok(verified)) => Judged::Verified(Box::new(verified)),
                }
            }
        };
        let motion_certificates = if self.certify_motion {
            judged.design().map(|design| {
                let budget = feruscad_kernel::Budget {
                    time: Some(self.limits.time),
                    triangles: Some(self.limits.triangles),
                    ..feruscad_kernel::Budget::default()
                };
                Certifications(budget.run(|| {
                    design.certify_motion(feruscad::motion_certificate::Options::default())
                }))
            })
        } else {
            None
        };
        Build {
            outcome,
            judged,
            verify_time: start.elapsed(),
            blame: None,
            motion_certificates,
        }
    }

    /// Whether sizes give a design in this time, whatever its checks say
    fn try_sizes(&self, sizes: &Sizes, time: Duration) -> Tried {
        let limits = Limits {
            time: time.min(self.limits.time),
            ..self.limits
        };
        let outcome = self.outcome(sizes, limits);
        match outcome.result() {
            BuildOutcome::Design(_) => Tried::Built,
            BuildOutcome::Incomplete(problems)
                if problems.iter().any(Diagnostic::is_incomplete) =>
            {
                Tried::Unknown
            }
            // a bad index or arithmetic error still tells us that these sizes fail
            BuildOutcome::Incomplete(_)
            | BuildOutcome::BrokenRules(_)
            | BuildOutcome::Refused(_) => Tried::Refused,
        }
    }

    /// Looks for the size that keeps a model from being built
    fn blame(&self, run: &Run, build: &Build) -> Option<Blame> {
        let Judged::NoDesign = build.judged else {
            return None;
        };
        let checked = &build.outcome.checked;
        if !is_blamable(&checked.problems) {
            return None;
        }
        let changed = checked.inputs.iter().filter(|input| {
            let mut own = run.sizes.iter().filter(|(name, _)| *name == input.name);
            own.any(|(_, value)| *value != input.default)
        });
        let changed: Vec<AtDefault> = changed
            .map(|input| AtDefault {
                name: input.name.clone(),
                default: input.default.clone(),
            })
            .collect();
        blame(&run.sizes, &changed, &mut |sizes, time| {
            self.try_sizes(sizes, time)
        })
    }

    /// The build that the caller asked for. Its exceptions have to be about something
    ///
    /// At the edges of a size a part or a fit may be gone, so they count only here
    pub fn main_build(&self, run: &Run) -> Build {
        let build = self.build(&run.sizes, &Exceptions::named(&self.exceptions));
        let blame = self.blame(run, &build);
        let judged = match build.judged {
            Judged::Refused(refused) if !refused.unknown.is_empty() => {
                Judged::Misnamed(Box::new(Misnamed::of(*refused)))
            }
            other => other,
        };
        Build {
            judged,
            blame,
            ..build
        }
    }

    /// Draws the design of the only build, whatever its checks would say. If there is none, the answer is that of `check`
    pub fn look(&self, look: &Look, json: bool) -> Result<Drawn<'_>, Answer> {
        self.only_one("a picture", json)?;
        if let Some(results) = self.no_sizes() {
            return Err(self.answer(results, Command::Check, json, End::Refused));
        }
        let run = &self.runs()[0];
        let mut outcome = self.outcome(&run.sizes, self.limits);
        let design = match take_design(&mut outcome) {
            Ok(design) => design,
            Err(judged) => {
                let mut build = Build {
                    judged,
                    motion_certificates: None,
                    outcome,
                    verify_time: Duration::ZERO,
                    blame: None,
                };
                build.blame = self.blame(run, &build);
                let done = Done {
                    run,
                    build,
                    ends: EndsTried::NotAsked,
                    written: None,
                    certificate: Certified::NotAsked,
                    there: None,
                    ready: None,
                    is_good: false,
                };
                let results = Results::One(done.into());
                return Err(self.answer(results, Command::Check, json, End::Refused));
            }
        };
        let looked = self
            .budget()
            .run(|| Ok(design.with_name(&self.name)?.look_with_cause(look)))
            .unwrap_or_else(|fault| Err(fault.into()));
        Ok(Drawn {
            source: &self.source,
            printer: &self.printer,
            outcome,
            looked,
        })
    }

    /// Builds with the sizes at the ends of their ranges, if the sizes as given hold
    pub fn ends(&self, run: &Run, first: &Build, most: usize) -> EndsTried {
        let Judged::Verified(verified) = &first.judged else {
            return EndsTried::Skipped;
        };
        if !first.motion_holds() {
            return EndsTried::Skipped;
        }
        let exceptions = Exceptions::if_there(&self.exceptions);
        let mut build = |moved: Moved| {
            let is_moved = |own: &str| moved.iter().any(|(name, _)| name == own);
            let mut sizes = run.sizes.clone();
            sizes.retain(|(name, _)| !is_moved(name));
            sizes.extend(moved.iter().cloned());
            self.build(&sizes, &exceptions)
                .into_end(&self.source, moved)
        };
        let stands: Vec<(String, String)> = verified
            .design()
            .inputs()
            .iter()
            .map(|input| (input.name().to_string(), input.value().to_string()))
            .collect();
        EndsTried::Tried(try_ends(
            &first.outcome.checked.inputs,
            &stands,
            warnings(verified.report()),
            most,
            &mut build,
        ))
    }
}

/// Only a refusal written by the model gets the CLI's special explanation
fn take_design(outcome: &mut Outcome) -> Result<Design, Judged> {
    match outcome.take_result() {
        BuildOutcome::Design(design) => Ok(design),
        BuildOutcome::BrokenRules(_) => Err(Judged::RuledOut),
        BuildOutcome::Refused(why) if why.code == Code::Refused => {
            Err(Judged::ModelRefuses(Box::new(why.clone())))
        }
        BuildOutcome::Refused(_) | BuildOutcome::Incomplete(_) => Err(Judged::NoDesign),
    }
}

/// A picture of a build that nobody has checked
pub struct Drawn<'a> {
    pub source: &'a Source,
    pub printer: &'a Chosen,
    /// What the language says, without the design
    pub outcome: Outcome,
    /// The picture, or why there is none
    pub looked: Result<Looked, LookError>,
}

/// The most letters of a design's name that come from its file, which leaves room for a word before them
const MOST_LETTERS: usize = 50;

/// The name of a design after its file, with only what every slicer and system takes: `My Box_2.fcad` is `my-box-2`
pub fn design_name(stem: &str) -> String {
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

/// What came of one run
pub struct Done<'a> {
    pub run: &'a Run,
    pub build: Build,
    pub ends: EndsTried,
    pub written: Option<Written>,
    pub certificate: Certified,
    /// What an earlier export left in its folder. Nothing after a new export
    pub there: Option<FilesThere>,
    /// What `ready` found out about the files
    pub ready: Option<ReadyChecked>,
    pub is_good: bool,
}

impl Done<'_> {
    /// Whether nothing is wrong but that the files were not written
    pub fn passes(&self) -> bool {
        self.build.is_good() && self.ends.is_good() && self.pass().is_some()
    }

    /// What the checks of `ready` allow
    pub fn pass(&self) -> Option<Pass> {
        self.ready.as_ref()?.pass()
    }
}

/// What a command has to show
pub enum Results<'a> {
    One(Box<Done<'a>>),
    /// One for each variant
    Each(Vec<Done<'a>>),
    /// Something is wrong with the model or its sizes already, so no variant was built
    NoSizes(Checked),
}

impl Session {
    /// What to show if the model or a size is wrong, before anything is built
    pub fn no_sizes(&self) -> Option<Results<'_>> {
        let checked = self.bad_values()?;
        Some(match &self.runs {
            Runs::Each(_) => Results::NoSizes(checked),
            Runs::One(run) => {
                let build = Build {
                    outcome: Outcome {
                        checked,
                        design: None,
                        violations: Vec::new(),
                        log: Vec::new(),
                        check_time: Duration::ZERO,
                        run_time: Duration::ZERO,
                    },
                    judged: Judged::NoDesign,
                    motion_certificates: None,
                    verify_time: Duration::ZERO,
                    blame: None,
                };
                Results::One(Box::new(Done {
                    run,
                    there: Some(build.files_in(&run.out)),
                    build,
                    ends: EndsTried::NotAsked,
                    written: None,
                    certificate: Certified::NotAsked,
                    ready: None,
                    is_good: false,
                }))
            }
        })
    }

    pub fn results<'a>(&self, mut all: Vec<Done<'a>>) -> Results<'a> {
        match (&self.runs, all.pop()) {
            (Runs::One(_), Some(only)) => Results::One(only.into()),
            (_, last) => {
                all.extend(last);
                Results::Each(all)
            }
        }
    }

    pub fn answer(&self, results: Results<'_>, command: Command, json: bool, end: End) -> Answer {
        self.shown(results, command, false).answer(json, end)
    }

    fn shown<'a>(&'a self, results: Results<'a>, command: Command, features: bool) -> Shown<'a> {
        Shown {
            source: &self.source,
            printer: &self.printer,
            values: self.values.as_ref(),
            results,
            command,
            features,
        }
    }

    fn check<'a>(&'a self, run: &'a Run, args: &CheckArgs) -> Done<'a> {
        let build = self.main_build(run);
        let ends = if args.ends {
            self.ends(run, &build, args.builds.unwrap_or(MOST_BUILDS))
        } else {
            EndsTried::NotAsked
        };
        let certificate = self.certificate(&build, args.certificate.as_deref());
        let certificate = certificate.written();
        Done {
            run,
            is_good: build.is_good() && ends.is_good() && certificate.is_good(),
            there: Some(build.files_in(&run.out)),
            build,
            ends,
            written: None,
            certificate,
            ready: None,
        }
    }

    /// Searches for the proofs that a caller wants, in as much time as the checks have
    fn certificate(&self, build: &Build, path: Option<&Path>) -> Certified {
        Certified::of(&build.judged, path, &self.limits)
    }
}

pub fn check(args: &CheckArgs) -> Answer {
    check_all(args).unwrap_or_else(|answer| answer)
}

fn check_all(args: &CheckArgs) -> Result<Answer, Answer> {
    let json = args.model.json;
    let mut session = Session::open(&args.model)?;
    session.certify_motion = args.certify_motion;
    if args.all_sizes {
        let read = |name: FileName<'_>| session.read(name);
        let job = Job {
            source: &session.source,
            sizes: &[],
            printer: session.printer.printer.clone(),
            limits: session.limits,
            read: &read,
        };
        let mut limits = RangeLimits::default();
        if let Some(builds) = args.builds {
            limits.builds = builds;
            limits.regions = limits.regions.max(builds.saturating_mul(4));
        }
        let result = check_ranges(&job, limits, |outcome, time| {
            let build = session.judge(outcome, time, &Exceptions::none());
            crate::ranges::point(build)
        });
        return Ok(crate::ranges::answer(
            &result,
            &session.source,
            &session.printer,
            json,
        ));
    }
    if args.ends {
        session.only_one("--ends", json)?;
    }
    if args.certificate.is_some() {
        session.only_one("--certificate", json)?;
    }
    if let Some(results) = session.no_sizes() {
        return Ok(session.answer(results, Command::Check, json, End::Refused));
    }
    let runs = session.runs.all().iter();
    let all: Vec<Done<'_>> = runs.map(|run| session.check(run, args)).collect();
    let is_good = all.iter().all(|own| own.is_good);
    let end = if is_good {
        End::Done
    } else if all.iter().any(|own| !own.certificate.is_good()) {
        End::Failed
    } else {
        End::Refused
    };
    let shown = session.shown(session.results(all), Command::Check, args.features);
    Ok(shown.answer(json, end))
}

pub fn export(args: &ExportArgs) -> Answer {
    let layout = match args.layout.policy("export", args.model.json) {
        Ok(layout) => layout,
        Err(answer) => return answer,
    };
    let session = Session::open(&args.model);
    let answer = session.and_then(|own| export_of(&own, args, layout));
    answer.unwrap_or_else(|answer| answer)
}

/// Builds and checks what a session has, and writes its files
pub fn export_of(
    session: &Session,
    args: &ExportArgs,
    layout: LayoutPolicy,
) -> Result<Answer, Answer> {
    let json = args.model.json;
    if args.step.is_some() {
        session.only_one("--step", json)?;
    }
    if args.certificate.is_some() {
        session.only_one("--certificate", json)?;
    }
    if let Some(results) = session.no_sizes() {
        return Ok(session.answer(results, Command::Export, json, End::Refused));
    }
    let wanted = Wanted {
        scope: if args.viewer_only {
            Scope::Viewer
        } else {
            Scope::Export(layout)
        },
        step: args.step.as_deref(),
    };
    let (all, end) = session.export_with_certificate(&wanted, args.certificate.as_deref());
    Ok(session.answer(session.results(all), Command::Export, json, end))
}

impl Session {
    /// Builds and checks each run, and writes the files of all of them if each one holds
    pub fn export(&self, wanted: &Wanted<'_>) -> (Vec<Done<'_>>, End) {
        self.export_with_certificate(wanted, None)
    }

    /// Builds and checks each run, writes the files of all of them, and optionally writes a gap certificate
    pub fn export_with_certificate(
        &self,
        wanted: &Wanted<'_>,
        wanted_proofs: Option<&Path>,
    ) -> (Vec<Done<'_>>, End) {
        let runs: Vec<(&Run, Build)> = self
            .runs()
            .iter()
            .map(|run| (run, self.main_build(run)))
            .collect();
        let plan = make_all(&runs, wanted);
        let certificates: Vec<Certified> = runs
            .iter()
            .map(|(_, build)| match wanted_proofs {
                Some(_) if !build.is_good() => Certified::None("the design does not hold"),
                None => Certified::NotAsked,
                Some(path) => match &plan {
                    Ok(files) => Certified::beside(
                        path,
                        files.iter().flat_map(ReadyFiles::planned_paths),
                        || self.certificate(build, Some(path)),
                    ),
                    Err(_) => Certified::None("its files are not written"),
                },
            })
            .collect();
        let written = match plan {
            // whoever wants a certificate gets no files without it
            Ok(_) if !certificates.iter().all(Certified::is_good) => {
                runs.iter().map(|_| None).collect()
            }
            Ok(ready) => write_all(&runs, ready, wanted),
            Err(own) => {
                let (at, refusal) = *own;
                let mut out: Vec<Option<Written>> = runs.iter().map(|_| None).collect();
                out[at] = Some(refusal);
                out
            }
        };
        let done = |((run, build), (written, certificate)): ((_, Build), (Option<Written>, _))| {
            let run: &Run = run;
            let is_written = written.as_ref().is_some_and(|own| own.result.is_ok());
            // it is about files, so it goes out after them
            let certificate: Certified = certificate;
            let certificate = match certificate {
                Certified::Made(_) if !is_written => Certified::None("its files are not written"),
                other => other.written(),
            };
            let is_good = is_written && certificate.is_good();
            Done {
                run,
                // somebody who misses the error would take the files of an earlier run for new ones
                there: (!is_written).then(|| build.files_in(&run.out)),
                build,
                ends: EndsTried::NotAsked,
                written,
                certificate,
                ready: None,
                is_good,
            }
        };
        let results = written.into_iter().zip(certificates);
        let all: Vec<Done<'_>> = runs.into_iter().zip(results).map(done).collect();
        let end = if all.iter().all(|own| own.is_good) {
            End::Done
        } else if all.iter().all(|own| own.build.is_good()) {
            // the designs are right, and their files could not be written
            End::Failed
        } else {
            End::Refused
        };
        (all, end)
    }
}

/// The files of each build, or none while one of them does not hold. A folder that refuses its files is told with the place of its
/// build
pub fn make_all(
    runs: &[(&Run, Build)],
    wanted: &Wanted<'_>,
) -> Result<Vec<ReadyFiles>, Box<(usize, Written)>> {
    let mut out = Vec::new();
    if !runs.iter().all(|(_, build)| build.is_good()) {
        return Ok(out);
    }
    for (at, (run, build)) in runs.iter().enumerate() {
        let Judged::Verified(verified) = &build.judged else {
            continue;
        };
        let start = Instant::now();
        match ReadyFiles::of(verified, &run.out, wanted) {
            Ok(files) => out.push(ReadyFiles {
                time: start.elapsed(),
                ..files
            }),
            Err(fault) => {
                let refusal = Written {
                    folder: run.out.clone(),
                    scope: wanted.scope,
                    result: Err(fault),
                    time: start.elapsed(),
                };
                return Err(Box::new((at, refusal)));
            }
        }
    }
    Ok(out)
}

/// Writes the files of all builds, or nothing if there are none
pub fn write_all(
    runs: &[(&Run, Build)],
    ready: Vec<ReadyFiles>,
    wanted: &Wanted<'_>,
) -> Vec<Option<Written>> {
    let mut out: Vec<Option<Written>> = runs.iter().map(|_| None).collect();
    for ((written, (run, _)), files) in out.iter_mut().zip(runs).zip(ready) {
        let (start, made) = (Instant::now(), files.time);
        let result = files.write();
        let is_written = result.is_ok();
        *written = Some(Written {
            folder: run.out.clone(),
            scope: wanted.scope,
            result,
            time: made + start.elapsed(),
        });
        if !is_written {
            break;
        }
    }
    out
}
