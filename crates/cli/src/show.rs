//! Results as text for people and as JSON for programs, with the same content

mod stack;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use feruscad::{
    Answer as Found, Fault, FaultCode, LayoutPolicy, Length, Limits, MovedPart, Name,
    OffCenterPose, PartPlace, PlayEvidence, PrintedPiece, Quantity, Report, Solid, Subject,
    Verdict,
};
use feruscad_lang::diagnostic::{Code, Diagnostic};
use feruscad_lang::json::Json;
use feruscad_lang::source::Source;
use feruscad_lang::{
    InputInfo, InputRule, Limits as RunLimits, Outcome, hint_of, place_text, said_here,
    without_noise,
};

use crate::blame::Blame;
use crate::certificate::Certified;
use crate::features;
use crate::growth::{delta_json, mass_field, total_json, total_text};
use crate::list::shell_word;
use crate::model::{
    Build, Compared, Done, EndsTried, Files, FilesThere, Judged, Misnamed, Results, StepWritten,
    Written,
};
use crate::printer::Chosen;
use crate::values::Values;
use crate::{Answer, End};

/// One JSON object on a line of its own
pub fn line(fields: Vec<(&'static str, Json)>) -> String {
    format!("{}\n", Json::Object(fields))
}

/// The answer of a command that could not start
pub fn failure(code: Code, message: &str, hint: &str, json: bool) -> Answer {
    failure_of(code.text(), message, hint, json)
}

/// The same for a code of the SDK
pub fn failure_of(code: &str, message: &str, hint: &str, json: bool) -> Answer {
    let text = if json {
        let problem = Json::Object(vec![
            ("code", code.into()),
            ("severity", "error".into()),
            ("message", message.into()),
            ("hint", hint.into()),
        ]);
        line(vec![
            ("ok", Json::Bool(false)),
            ("problems", Json::List(vec![problem])),
        ])
    } else {
        format!("error[{code}]: {message}\n  hint: {hint}\n")
    };
    Answer {
        text,
        end: End::Failed,
    }
}

/// What to do about a file from elsewhere that gives no solid. `usual` is for a fault without advice
pub fn file_hint(fault: &Fault, usual: &str) -> String {
    // only a build has an option for more time
    if fault.code == FaultCode::OverBudget {
        let RunLimits {
            time, triangles, ..
        } = RunLimits::default();
        return format!(
            "a file gets at most {} s and {triangles} triangles, so take a simpler one",
            time.as_secs()
        );
    }
    let hints: Vec<String> = fault.hints.iter().map(|own| said_here(own)).collect();
    if hints.is_empty() {
        usual.into()
    } else {
        hints.join(". ")
    }
}

/// What a caller asked for
#[derive(Clone, Copy)]
pub enum Command {
    Check,
    Export,
    Ready,
}

/// A model with everything that came of it
pub struct Shown<'a> {
    pub source: &'a Source,
    pub printer: &'a Chosen,
    /// The file with sizes, if there is one
    pub values: Option<&'a Values>,
    pub results: Results<'a>,
    pub command: Command,
    /// Whether to list the holes and the like of each part
    pub features: bool,
}

impl Shown<'_> {
    pub fn answer(&self, json: bool, end: End) -> Answer {
        let text = if json { self.json(end) } else { self.text() };
        Answer { text, end }
    }

    fn text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "{}", self.printer.text());
        if let Some(values) = self.values {
            let variant = match &self.results {
                Results::One(done) => done.run.variant.as_ref(),
                Results::NoSizes(_) | Results::Each(_) => None,
            };
            let variant =
                variant.map_or(String::new(), |own| format!(", variant {}", own.as_str()));
            let _ = writeln!(out, "sizes from {}{variant}", values.path.display());
        }
        match &self.results {
            Results::One(done) => {
                self.one_text(&mut out, done, None);
            }
            Results::NoSizes(checked) => {
                for problem in &checked.problems {
                    let _ = writeln!(out, "{}", problem.render(self.source));
                }
                let _ = writeln!(out, "{}", refused(&checked.problems));
            }
            Results::Each(all) => self.each_text(&mut out, all),
        }
        out
    }

    fn each_text(&self, out: &mut String, all: &[Done<'_>]) {
        let named = |done: &Done<'_>| {
            done.run
                .variant
                .as_ref()
                .map_or("", Name::as_str)
                .to_string()
        };
        // a design that holds is not to blame while its files wait for another one
        let is_held = |own: &&Done<'_>| {
            !matches!(self.command, Command::Check)
                && own.build.is_good()
                && own.ends.is_good()
                && own.written.is_none()
                && own.ready.as_ref().is_none_or(|_| own.passes())
        };
        let bad: Vec<String> = all
            .iter()
            .filter(|own| !own.is_good && !is_held(own))
            .map(named)
            .collect();
        let bad = bad.join(", ");
        let held = format!("the files of all variants go out together, and {bad} is not ready");
        for done in all {
            let _ = writeln!(out, "\nvariant {}", named(done));
            self.one_text(out, done, Some(&held));
        }
        let good = all.iter().filter(|own| own.is_good).count();
        let _ = if good == all.len() {
            let warnings = all.iter().map(warnings_of).sum();
            let warned = with_warnings(warnings);
            writeln!(out, "\nok: all {good} variants{warned}")
        } else {
            let what = match self.command {
                Command::Check => "hold",
                Command::Export => "are written",
                Command::Ready => "are ready",
            };
            writeln!(
                out,
                "\nrefused: {good} of {} variants {what}. Look at {bad}",
                all.len()
            )
        };
    }

    /// `held` says why the files of a design that holds are not written
    fn one_text(&self, out: &mut String, done: &Done<'_>, held: Option<&str>) {
        self.build_text(out, &done.build);
        if let Some(design) = self.featured(done) {
            features::text(out, design);
        }
        if let Some(motion) = &done.build.motion_certificates {
            motion.text(out);
        }
        match &done.ends {
            EndsTried::NotAsked => {}
            EndsTried::LeftOut => {
                let _ = writeln!(
                    out,
                    "note the ends of the ranges were left out. Before others change the sizes: feruscad check {} --ends",
                    shell_word(self.source.name())
                );
            }
            EndsTried::Skipped => out.push_str(
                "the ends of the ranges were not tried, as the sizes as given do not hold\n",
            ),
            EndsTried::Tried(ends) => ends.text(out),
        }
        if let Some(ready) = &done.ready {
            ready.text(out);
        }
        if let Some(written) = &done.written {
            match &written.result {
                Ok(files) => files_text(out, written, files),
                Err(fault) => fault_text(out, fault),
            }
        }
        done.certificate.text(out);
        if let Certified::Failed(fault) = &done.certificate {
            fault_text(out, fault);
        }
        if let Some(there) = &done.there {
            // only an export would have written something
            let start = match self.command {
                Command::Check => "",
                Command::Export | Command::Ready => "nothing was written. ",
            };
            // what stops an export can also be why nobody can tell, and once is enough
            let is_told = match (done.written.as_ref().map(|own| &own.result), there) {
                (Some(Err(fault)), FilesThere::Unknown { why, .. }) => fault.reason == *why,
                _ => false,
            };
            if !is_told {
                there_text(out, start, &done.run.out, there);
            }
        }
        let _ = writeln!(out, "{}", self.last_line(done, held));
    }

    /// The design whose features the caller asked for
    fn featured<'a>(&self, done: &'a Done<'_>) -> Option<&'a feruscad::Design> {
        done.build.judged.design().filter(|_| self.features)
    }

    fn json(&self, end: End) -> String {
        let (problems, variants) = match &self.results {
            Results::One(done) => return line(self.one_json(done)),
            Results::NoSizes(checked) => {
                let all = checked.problems.iter();
                (
                    all.map(|own| own.to_json(self.source)).collect(),
                    Vec::new(),
                )
            }
            Results::Each(all) => {
                let variants = all.iter().map(|done| Json::Object(self.one_json(done)));
                (Vec::new(), variants.collect())
            }
        };
        line(vec![
            ("ok", Json::Bool(end == End::Done)),
            ("file", self.source.name().into()),
            (
                "values_file",
                Json::text_or_null(self.values.map(|own| own.path.display().to_string())),
            ),
            ("problems", Json::List(problems)),
            ("variants", Json::List(variants)),
        ])
    }

    fn last_line(&self, done: &Done<'_>, held: Option<&str>) -> String {
        let build = &done.build;
        let problems = &build.outcome.checked.problems;
        let mut times = format!("checked in {}", ms(build.outcome.check_time));
        let is_ruled_out = matches!(build.judged, Judged::RuledOut(_));
        if !build.outcome.run_time.is_zero() && !is_ruled_out {
            let _ = write!(times, ", built in {}", ms(build.outcome.run_time));
        }
        if build.design().is_some() || matches!(build.judged, Judged::Stopped(_)) {
            let _ = write!(times, ", verified in {}", ms(build.verify_time));
        }
        if let Some(written) = &done.written {
            let _ = write!(times, ", written in {}", ms(written.time));
        }
        let what = match &build.judged {
            _ if done.is_good => {
                let start = match (done.pass(), &done.ready) {
                    (Some(pass), Some(ready)) => pass.text(&done.run.out.join(&ready.project)),
                    _ => "ok".to_string(),
                };
                format!("{start}{}", with_warnings(warnings_of(done)))
            }
            Judged::ModelRefuses(_) => "refused by the model itself".to_string(),
            Judged::RuledOut(broken) => {
                let count = broken.len();
                let words = counted(count, "input rule is", "input rules are");
                format!("refused: {count} {words} broken")
            }
            Judged::NoDesign => refused(problems),
            Judged::Refused(refused) => {
                let open = refused.report.open().count();
                let all = refused.report.answers.len();
                format!("refused: {open} of {all} requirements are open")
            }
            Judged::Misnamed(own) => {
                let count = own.exceptions.len();
                let words = counted(count, "exception names", "exceptions name");
                format!("refused: {count} {words} no requirement")
            }
            Judged::Stopped(_) => "refused: the checks came to no end".to_string(),
            Judged::Verified(_) if !build.motion_holds() => {
                "refused: motion clearance was not certified".into()
            }
            Judged::Verified(_) => match (&done.ends, held.filter(|_| done.written.is_none())) {
                (EndsTried::Tried(ends), _) if !ends.is_good() => {
                    format!("refused: {}", ends.failures())
                }
                _ if !done.certificate.is_good() => {
                    "failed: the certificate is not written".to_string()
                }
                _ if done.ready.is_some() && done.pass().is_none() => "see each FAIL above".into(),
                (_, Some(why)) => format!("held back: {why}"),
                _ => "failed: the files are not written".to_string(),
            },
        };
        let start = match self.command {
            Command::Ready if !done.is_good => "NOT READY: ",
            _ => "",
        };
        format!("{start}{what}, {times}")
    }

    fn build_text(&self, out: &mut String, build: &Build) {
        outcome_text(out, self.source, &build.outcome);
        if let Some(blame) = &build.blame {
            let _ = writeln!(out, "  {}", blame.text());
        }
        match &build.judged {
            Judged::NoDesign | Judged::ModelRefuses(_) | Judged::RuledOut(_) => {}
            Judged::Stopped(fault) => fault_text(out, fault),
            Judged::Misnamed(own) => {
                parts_text(out, &own.design);
                report_text(out, &own.report);
                open_text(out, &own.report);
                for (message, hint) in misnamed(own) {
                    let code = Code::UnknownException.text();
                    let _ = writeln!(out, "error[{code}]: {message}\n  hint: {hint}");
                }
            }
            Judged::Verified(verified) => {
                parts_text(out, verified.design());
                pieces_text(out, verified.design(), verified.pieces());
                report_text(out, verified.report());
            }
            Judged::Refused(refused) => {
                parts_text(out, &refused.design);
                pieces_text(out, &refused.design, refused.pieces());
                report_text(out, &refused.report);
                open_text(out, &refused.report);
            }
        }
    }

    fn one_json(&self, done: &Done<'_>) -> Vec<(&'static str, Json)> {
        let checked = &done.build.outcome.checked;
        let mut fields = vec![
            ("ok", Json::Bool(done.is_good)),
            ("file", self.source.name().into()),
            ("about", checked.about.as_str().into()),
            ("printer", self.printer.json()),
            (
                "values_file",
                Json::text_or_null(self.values.map(|own| own.path.display().to_string())),
            ),
            (
                "variant",
                Json::text_or_null(done.run.variant.as_ref().map(Name::as_str)),
            ),
            (
                "inputs",
                Json::List(checked.inputs.iter().map(input_json).collect()),
            ),
            ("rules", rules_json(self.source, &checked.rules)),
        ];
        fields.extend(build_json(self.source, &done.build));
        let features = self.featured(done).map(features::json);
        fields.push(("features", features.unwrap_or(Json::Null)));
        let blame = done.build.blame.as_ref();
        fields.push(("blame", blame.map_or(Json::Null, Blame::json)));
        let ends = match &done.ends {
            EndsTried::NotAsked | EndsTried::LeftOut | EndsTried::Skipped => Json::Null,
            EndsTried::Tried(ends) => ends.json(),
        };
        fields.push(("ends", ends));
        let files = done.written.as_ref().map(|written| match &written.result {
            Ok(Files { export, step }) => Json::Object(vec![
                ("folder", written.folder.display().to_string().into()),
                (
                    "files",
                    Json::List(
                        export
                            .files
                            .iter()
                            .map(|file| file.display().to_string().into())
                            .collect(),
                    ),
                ),
                (
                    "left",
                    Json::List(
                        written
                            .left()
                            .map(|(file, meaning)| {
                                Json::Object(vec![
                                    ("file", file.display().to_string().into()),
                                    ("text", meaning.into()),
                                ])
                            })
                            .collect(),
                    ),
                ),
                ("layout", export.layout.as_str().into()),
                (
                    "moved",
                    Json::List(export.moved.iter().map(moved_json).collect()),
                ),
                (
                    "notes",
                    Json::List(export.notes.iter().map(|own| own.clone().into()).collect()),
                ),
                (
                    "delta",
                    export.delta.as_ref().map_or(Json::Null, delta_json),
                ),
                ("step", step.as_ref().map_or(Json::Null, step_json)),
                ("write_ms", in_ms(written.time)),
            ]),
            Err(fault) => Json::Object(vec![("problem", fault_json(fault))]),
        });
        fields.push(("export", files.unwrap_or(Json::Null)));
        fields.push(("certificate", done.certificate.json()));
        let there = done.there.as_ref();
        let there = there.map(|there| there_json(&done.run.out, there));
        fields.push(("files_there", there.unwrap_or(Json::Null)));
        let ready = done.ready.as_ref();
        // checks that pass are no good without the files that they are about
        let ready = ready.map(|own| own.json(done.pass().filter(|_| done.is_good)));
        fields.push(("ready", ready.unwrap_or(Json::Null)));
        fields
    }
}

/// How many errors keep a model from being built
fn refused(problems: &[Diagnostic]) -> String {
    let errors = problems.iter().filter(|own| own.is_error()).count();
    format!("refused: {errors} {}", counted(errors, "error", "errors"))
}

/// A part that an export put into another place
fn moved_json(own: &MovedPart) -> Json {
    let place = |at: &PartPlace| {
        let spot = |spot: [Length; 2]| Json::List(spot.map(|x| Json::Number(x.in_mm())).to_vec());
        Json::Object(vec![
            ("plate", at.plate.into()),
            ("spot_mm", at.spot.map_or(Json::Null, spot)),
            ("is_turned", Json::Bool(at.is_turned)),
        ])
    };
    Json::Object(vec![
        ("part", own.part.as_str().into()),
        ("slot", own.slot.into()),
        ("from", place(&own.from)),
        ("to", place(&own.to)),
    ])
}

fn files_text(out: &mut String, written: &Written, files: &Files) {
    for file in &files.export.files {
        let _ = writeln!(out, "wrote {}", file.display());
    }
    for (file, meaning) in written.left() {
        let _ = writeln!(out, "left {}: {meaning}", file.display());
    }
    if files.export.layout == LayoutPolicy::RepackKeepingIdentity {
        let what = match files.export.moved.len() {
            0 => "every part lies where it was".into(),
            1 => "1 part moved and kept its place in the list".into(),
            count => format!("{count} parts moved, and each kept its place in the list"),
        };
        let _ = writeln!(out, "layout repack: {what}");
    }
    for moved in &files.export.moved {
        let _ = writeln!(out, "moved {moved}");
    }
    for note in &files.export.notes {
        let _ = writeln!(out, "note: {note}");
    }
    if let Some(step) = &files.step {
        step_text(out, step);
    }
    if let Some(delta) = &files.export.delta {
        let _ = writeln!(out, "{delta}");
    }
}

/// What a run of a model says while it builds, and what is wrong with it
pub fn outcome_text(out: &mut String, source: &Source, outcome: &Outcome) {
    for (span, text) in &outcome.log {
        let line = source.place(span.start).line;
        let _ = writeln!(out, "dbg {}:{line}: {text}", source.name());
    }
    for problem in &outcome.checked.problems {
        let _ = writeln!(out, "{}", problem.render(source));
    }
    for rule in &outcome.checked.rules {
        let _ = writeln!(out, "{rule}");
    }
}

pub fn log_json(source: &Source, outcome: &Outcome) -> Json {
    let log = outcome.log.iter().map(|(span, text)| {
        Json::Object(vec![
            ("line", source.place(span.start).line.into()),
            ("text", text.as_str().into()),
        ])
    });
    Json::List(log.collect())
}

pub fn problems_json(source: &Source, outcome: &Outcome) -> Vec<Json> {
    let all = outcome.checked.problems.iter();
    all.map(|problem| problem.to_json(source)).collect()
}

/// One build with everything that came of it
pub fn build_json(source: &Source, build: &Build) -> Vec<(&'static str, Json)> {
    let outcome = &build.outcome;
    let mut problems = problems_json(source, outcome);
    let broken = outcome.violations.iter().map(|own| own.to_json(source));
    let none = || Json::List(Vec::new());
    let (parts, pieces, report) = match &build.judged {
        Judged::NoDesign | Judged::ModelRefuses(_) | Judged::RuledOut(_) => {
            (none(), none(), Json::Null)
        }
        Judged::Stopped(fault) => {
            problems.push(fault_json(fault));
            (none(), none(), Json::Null)
        }
        Judged::Misnamed(own) => {
            problems.extend(misnamed(own).map(|(message, hint)| {
                Json::Object(vec![
                    ("code", Code::UnknownException.text().into()),
                    ("severity", "error".into()),
                    ("message", message.into()),
                    ("hint", hint.into()),
                ])
            }));
            (parts_json(&own.design), none(), report_json(&own.report))
        }
        Judged::Refused(refused) => (
            parts_json(&refused.design),
            pieces_json(refused.pieces()),
            report_json(&refused.report),
        ),
        Judged::Verified(verified) => (
            parts_json(verified.design()),
            pieces_json(verified.pieces()),
            report_json(verified.report()),
        ),
    };
    let mut fields = vec![
        ("problems", Json::List(problems)),
        ("broken_rules", Json::List(broken.collect())),
        ("log", log_json(source, outcome)),
        ("parts", parts),
        ("solid", total_json(build.design())),
        ("pieces", pieces),
        ("report", report),
        ("check_ms", in_ms(outcome.check_time)),
        ("build_ms", in_ms(outcome.run_time)),
        ("verify_ms", in_ms(build.verify_time)),
    ];
    if let Some(motion) = &build.motion_certificates {
        fields.push(("motion_certificates", motion.json()));
    }
    fields
}

/// Says what is wrong with the files of an earlier export, and nothing if they are of this design
fn there_text(out: &mut String, start: &str, folder: &Path, there: &FilesThere) {
    let folder = folder.display();
    let own = match there {
        FilesThere::Nothing => return,
        FilesThere::Unknown { why, hint } => {
            let _ = writeln!(
                out,
                "{start}Nobody can tell whether the files in {folder} are of this design: {why}"
            );
            if let Some(hint) = hint {
                let _ = writeln!(out, "  hint: {hint}");
            }
            return;
        }
        FilesThere::Compared(own) => own,
    };
    let headline = match state(own) {
        State::OfThisDesign => return,
        State::Stale => {
            "are stale: they are not of this design. Do not print them, and export again"
        }
        State::Incomplete => "are not complete. Export again",
        State::Changed => "are of this design or of a preview, but for what somebody changed since",
    };
    let _ = writeln!(out, "{start}The files in {folder} {headline}");
    for (files, word, meaning) in [
        (
            &own.stale,
            "stale",
            "it is of another design or of an earlier state of this one",
        ),
        (&own.missing, "missing", "an export wrote it and it is gone"),
        (
            &own.changed,
            "changed",
            "somebody changed it since an export wrote it",
        ),
    ] {
        for file in files {
            let _ = writeln!(out, "{word} {}: {meaning}", file.display());
        }
    }
}

/// What a reader has to know first about files that were compared
#[derive(Clone, Copy)]
enum State {
    OfThisDesign,
    Stale,
    Incomplete,
    Changed,
}

/// The worst that is true of any of them
fn state(own: &Compared) -> State {
    if !own.stale.is_empty() {
        State::Stale
    } else if !own.missing.is_empty() {
        State::Incomplete
    } else if !own.changed.is_empty() {
        State::Changed
    } else {
        State::OfThisDesign
    }
}

fn there_json(folder: &Path, there: &FilesThere) -> Json {
    let none = Compared::default();
    let (name, own, unknown) = match there {
        FilesThere::Nothing => ("nothing", &none, None),
        FilesThere::Unknown { why, hint } => ("unknown", &none, Some((why, hint))),
        FilesThere::Compared(own) => {
            let name = match state(own) {
                State::OfThisDesign => "of_this_design",
                State::Stale => "stale",
                State::Incomplete => "incomplete",
                State::Changed => "changed",
            };
            (name, own, None)
        }
    };
    Json::Object(vec![
        ("folder", folder.display().to_string().into()),
        ("state", name.into()),
        ("stale", paths_json(&own.stale)),
        ("missing", paths_json(&own.missing)),
        ("changed", paths_json(&own.changed)),
        (
            "reason",
            Json::text_or_null(unknown.map(|(why, _)| why.clone())),
        ),
        (
            "hint",
            Json::text_or_null(unknown.and_then(|(_, hint)| hint.clone())),
        ),
    ])
}

fn paths_json(files: &[PathBuf]) -> Json {
    let files = files.iter().map(|file| file.display().to_string().into());
    Json::List(files.collect())
}

pub fn counted(count: usize, one: &'static str, more: &'static str) -> &'static str {
    if count == 1 { one } else { more }
}

pub fn ms(time: Duration) -> String {
    let ms = time.as_secs_f64() * 1e3;
    if ms < 10.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.0} ms")
    }
}

pub fn in_ms(time: Duration) -> Json {
    Json::Number((time.as_secs_f64() * 1e6).round() / 1e3)
}

/// What a CAD program finds in a STEP file, as it cannot read a diameter from facets
fn step_text(out: &mut String, step: &StepWritten) {
    let own = &step.contents;
    let (bodies, faces) = (own.body_count(), own.face_count());
    let exact = own.exact_curve_count();
    let _ = write!(
        out,
        "wrote {}: {bodies} {}, {faces} {}, {exact} exact {}",
        step.path.display(),
        counted(bodies, "body", "bodies"),
        counted(faces, "face", "faces"),
        counted(exact, "curve", "curves"),
    );
    let facets = own.faceted_curve_count();
    if facets > 0 {
        let _ = write!(
            out,
            ". {facets} curved {} flat facets, so no program can read a size from that",
            counted(facets, "face is", "faces are"),
        );
    }
    if own.is_mixed() {
        out.push_str(
            ". Flat-only parts list only corners to stay within 45 MB, while parts with exact curves keep full B-Rep",
        );
    } else if own.is_short() {
        out.push_str(
            ". It lists only corners, as it is above 45 MB, and not every CAD program reads that",
        );
    }
    out.push('\n');
}

fn step_json(step: &StepWritten) -> Json {
    let own = &step.contents;
    Json::Object(vec![
        ("file", step.path.display().to_string().into()),
        ("bodies", own.body_count().into()),
        ("faces", own.face_count().into()),
        ("exact_curves", own.exact_curve_count().into()),
        ("faceted_curves", own.faceted_curve_count().into()),
        ("lists_only_corners", Json::Bool(own.is_short())),
    ])
}

/// What to say about each exception that is about nothing
fn misnamed(own: &Misnamed) -> impl Iterator<Item = (String, String)> {
    own.exceptions.iter().map(|(written, near)| {
        let hint = match near {
            Some(near) => format!("write --except {near}"),
            None => {
                let mut ids: Vec<String> = own.report.answers.iter().map(Found::id).collect();
                ids.sort_unstable();
                ids.dedup();
                format!("leave it out. The requirements are {}", ids.join(", "))
            }
        };
        (
            format!("no requirement of this design is named {written}"),
            hint,
        )
    })
}

/// Every answer, and how many there are of each kind
fn report_text(out: &mut String, report: &Report) {
    let _ = writeln!(out, "{report}\n{}", report.tally());
}

/// Everything that somebody should look at though nothing is wrong: in the lines of the model, in what its design has to hold, and at the ends of its ranges
fn warnings_of(done: &Done<'_>) -> usize {
    let build = &done.build;
    let problems = build.outcome.checked.problems.iter();
    let of_model = problems.filter(|own| !own.is_error()).count();
    let report = match &build.judged {
        Judged::NoDesign | Judged::ModelRefuses(_) | Judged::RuledOut(_) | Judged::Stopped(_) => {
            None
        }
        Judged::Misnamed(own) => Some(&own.report),
        Judged::Refused(own) => Some(&own.report),
        Judged::Verified(own) => Some(own.report()),
    };
    let of_ends = match &done.ends {
        EndsTried::Tried(ends) => ends.new_warnings(),
        EndsTried::NotAsked | EndsTried::LeftOut | EndsTried::Skipped => 0,
    };
    of_model
        + report.map_or(0, |own| {
            own.answers
                .iter()
                .filter(|a| a.is_warning && !a.verdict.is_open())
                .count()
        })
        + of_ends
}

/// Behind a word that sounds as if nothing was left to do
pub fn with_warnings(count: usize) -> String {
    match count {
        0 => String::new(),
        1 => ", with 1 warning".into(),
        more => format!(", with {more} warnings"),
    }
}

/// Only what is wrong with a build
pub fn trouble_text(source: &Source, build: &Build) -> String {
    let mut out = String::new();
    for problem in build
        .outcome
        .checked
        .problems
        .iter()
        .filter(|own| own.is_error())
    {
        let _ = writeln!(out, "{}", problem.render(source));
    }
    match &build.judged {
        Judged::NoDesign | Judged::ModelRefuses(_) | Judged::RuledOut(_) | Judged::Verified(_) => {}
        Judged::Stopped(fault) => fault_text(&mut out, fault),
        Judged::Misnamed(own) => open_answers(&mut out, &own.report),
        Judged::Refused(refused) => open_answers(&mut out, &refused.report),
    }
    if !build.motion_holds()
        && let Some(motion) = &build.motion_certificates
    {
        motion.text(&mut out);
    }
    out
}

/// The answers that keep a design from being printed, as its report has them
fn open_answers(out: &mut String, report: &Report) {
    for answer in report.open() {
        let _ = writeln!(out, "{} {answer}", answer.verdict.as_str());
    }
}

/// What to do about each answer that keeps a design from being printed. Its text stands right above, so nothing of it is told again
///
/// An exception is only for what nothing can tell. A reader who is offered one for a part that fails would take it
fn open_text(out: &mut String, report: &Report) {
    let mut told: Vec<String> = Vec::new();
    for answer in report.open() {
        let id = answer.id();
        let hint = match (answer.verdict, change(answer.subject)) {
            (Verdict::NotSupported, _) => format!(
                "nothing can tell yet whether {id} holds. --except {id} goes on without this answer"
            ),
            // without a number, something stopped the check, and its text says what
            (Verdict::NotClear, _) if answer.measured.is_some() => {
                format!("{id} is too close to its limit to tell. Give it more room")
            }
            (Verdict::Fails(_), Some(change)) => format!("for {id}, {change}"),
            _ => continue,
        };
        if !told.contains(&hint) {
            let _ = writeln!(out, "hint: {hint}");
            told.push(hint);
        }
    }
}

/// What helps when this does not hold, where the text of the answer does not say it itself
fn change(subject: Subject) -> Option<&'static str> {
    Some(match subject {
        Subject::Overlap => {
            "move one of the two, or cut the room for it out of the other with a gap around it"
        }
        Subject::Clearance => {
            "move the faces of one of the two by what is missing to these limits, on each side where they meet"
        }
        Subject::Reach => {
            "put a slope or a wall below what hangs, lay the part another way with `print:`, or ask for `supports: .Everywhere`"
        }
        Subject::PlateGap => {
            "move one of the two on its plate, or leave its place out, and it gets one with room around it"
        }
        Subject::ToleranceStack => {
            "model the length farther from the limit that it breaks, or make the tolerance with the largest part of the range tighter"
        }
        _ => return None,
    })
}

/// What a reader compares with numbers of their own
fn parts_text(out: &mut String, design: &feruscad::Design) {
    for part in design.parts() {
        for body in part.bodies() {
            let solid: &Solid = body.solid();
            let bounds = solid.bounds();
            let own = if body.name() == part.name() {
                String::new()
            } else {
                format!(" {}", body.name())
            };
            let what = if part.is_reference() {
                "reference part"
            } else {
                "part"
            };
            if part.is_reference() {
                let _ = writeln!(
                    out,
                    "{what} {}{own}: size {}, from {}, volume {:.3}",
                    part.name(),
                    corner(bounds.size()),
                    corner(bounds.low()),
                    solid.volume(),
                );
            } else {
                let _ = writeln!(
                    out,
                    "{what} {}{own}: size {}, from {}, volume {:.3}, rough solid mass {}",
                    part.name(),
                    corner(bounds.size()),
                    corner(bounds.low()),
                    solid.volume(),
                    body.solid_estimate().mass_text()
                );
            }
        }
    }
    total_text(out, design);
}

/// What a split part prints as. Any other part prints as one piece with its own name
fn pieces_text(out: &mut String, design: &feruscad::Design, pieces: &[PrintedPiece]) {
    for piece in pieces {
        if design.parts().iter().any(|part| *part.name() == piece.name) {
            continue;
        }
        let plate = piece.plate.map(|own| format!(" on plate {own}"));
        let _ = writeln!(
            out,
            "piece {}: prints{} with size {}, volume {:.3}",
            piece.name,
            plate.unwrap_or_default(),
            corner(piece.size),
            piece.volume
        );
    }
}

/// A place with as many digits as a reader needs. The JSON has all of them
pub fn corner(at: feruscad::Point3) -> String {
    format!("({:.3}, {:.3}, {:.3})", at.x, at.y, at.z)
}

pub fn point(at: feruscad::Point3) -> Json {
    Json::List(
        [at.x, at.y, at.z]
            .map(|own| Json::Number(own.in_mm()))
            .into(),
    )
}

pub fn pieces_json(pieces: &[PrintedPiece]) -> Json {
    let pieces = pieces.iter().map(|piece| {
        Json::Object(vec![
            ("name", piece.name.as_str().into()),
            ("plate", piece.plate.map_or(Json::Null, Json::from)),
            ("size_mm", point(piece.size)),
            ("volume_mm3", Json::Number(piece.volume.in_mm3())),
        ])
    });
    Json::List(pieces.collect())
}

fn parts_json(design: &feruscad::Design) -> Json {
    let parts = design.parts().iter().map(|part| {
        let bodies = part.bodies();
        let bodies = bodies.iter().map(|body| {
            let solid: &Solid = body.solid();
            let bounds = solid.bounds();
            let mut told = vec![
                ("name", body.name().as_str().into()),
                (
                    "filament",
                    Json::text_or_null(body.filament().map(|own| own.name())),
                ),
            ];
            // those of its faces too, if they have others than the inside
            let all = body.filaments();
            if all.len() > 1 {
                let names = all.iter().map(|own| own.name().into());
                told.push(("filaments", Json::List(names.collect())));
            }
            told.extend([
                ("low_mm", point(bounds.low())),
                ("high_mm", point(bounds.high())),
                ("volume_mm3", Json::Number(solid.volume().in_mm3())),
                ("area_mm2", Json::Number(solid.area().in_mm2())),
                ("triangles", solid.triangle_count().into()),
            ]);
            Json::Object(told)
        });
        Json::Object(vec![
            ("name", part.name().as_str().into()),
            ("role", part.role().as_str().into()),
            ("bodies", Json::List(bodies.collect())),
            mass_field(&part.solid_estimate()),
        ])
    });
    Json::List(parts.collect())
}

/// One answer by itself, without what its report says about it
pub fn answer_fields(own: &Found) -> Vec<(&'static str, Json)> {
    let limits = own.limits.map(|limits| match limits {
        Limits::AtLeast(low) => format!("at least {low}"),
        Limits::AtMost(high) => format!("at most {high}"),
        Limits::Between(low, high) => format!("{low} to {high}"),
    });
    let texts = |all: &[String]| Json::List(all.iter().map(|own| own.as_str().into()).collect());
    let mut fields = vec![
        ("id", own.id().into()),
        ("verdict", own.verdict.as_str().into()),
        ("evidence", own.evidence().as_str().into()),
        ("is_warning", Json::Bool(own.is_warning)),
        ("text", own.text.as_str().into()),
        (
            "measured",
            Json::text_or_null(own.measured.map(|own| own.to_string())),
        ),
        ("limits", Json::text_or_null(limits)),
        (
            "place",
            Json::text_or_null(own.place.map(|own| own.to_string())),
        ),
        ("assumptions", texts(&own.assumptions)),
    ];
    if let Some(evidence) = &own.evidence {
        fields.push(("play_evidence", evidence_json(evidence)));
    }
    if let Some(stack) = &own.stack {
        fields.push(("tolerance_stack", stack::json(stack)));
    }
    fields
}

/// Without the last digits, which come from the math
fn tidy(value: f64) -> Json {
    Json::Number((value * 1e6).round() / 1e6 + 0.0)
}

/// How sure a clearance with play is, field for field as `report.json` has it, so that a program can read
/// both alike. What does not go with its kind is left out
fn evidence_json(own: &PlayEvidence) -> Json {
    let mm = |length: &Length| tidy(length.in_mm());
    let between =
        |a: &String, b: &String| Json::List([a, b].map(|name| Json::from(name.as_str())).into());
    let mut fields: Vec<(&'static str, Json)> = vec![
        ("kind", own.kind().into()),
        ("is_proven", Json::Bool(own.verdict().is_proven())),
    ];
    let mut tell = |name, value: Option<Json>| fields.extend(value.map(|value| (name, value)));
    match own {
        PlayEvidence::Proven {
            first,
            second,
            nominal_min_gap,
            max_displacement_margin,
            shape_error,
            path_error,
            proven_min_gap,
            ..
        } => {
            tell("between", Some(between(first, second)));
            tell("nominal_min_gap_mm", Some(mm(nominal_min_gap)));
            tell(
                "max_displacement_margin_mm",
                Some(mm(max_displacement_margin)),
            );
            tell("shape_error_mm", Some(mm(shape_error)));
            tell("path_error_mm", Some(mm(path_error)));
            tell("proven_min_gap_mm", Some(mm(proven_min_gap)));
        }
        PlayEvidence::Sampled {
            first,
            second,
            nominal_min_gap,
            worst_sampled_gap,
            poses_checked,
            worst_pose,
            at_drive,
            ..
        } => {
            tell("between", Some(between(first, second)));
            tell("nominal_min_gap_mm", nominal_min_gap.as_ref().map(mm));
            tell("worst_gap_mm", Some(mm(worst_sampled_gap)));
            tell("poses_checked", Some((*poses_checked).into()));
            tell("drive", at_drive.map(quantity_json));
            tell("pose", Some(pose_json(worst_pose)));
        }
        PlayEvidence::Collides {
            first,
            second,
            at_drive,
            off_center_pose,
            penetration_or_gap,
            shared,
            ..
        } => {
            tell("between", Some(between(first, second)));
            tell("worst_gap_mm", Some(mm(penetration_or_gap)));
            tell("shared_mm3", shared.map(|both| tidy(both.in_mm3())));
            tell("drive", at_drive.map(quantity_json));
            tell("pose", Some(pose_json(off_center_pose)));
        }
        PlayEvidence::NotProven { reason, .. } => tell("reason", Some(reason.as_str().into())),
        _ => {}
    }
    Json::Object(fields)
}

/// A value with its unit, which is always the same one for a kind
fn quantity_json(own: Quantity) -> Json {
    let (value, unit) = own.in_usual_unit();
    Json::Object(vec![("value", Json::Number(value)), ("unit", unit.into())])
}

/// The parts that are not where they are modeled
fn pose_json(pose: &OffCenterPose) -> Json {
    let triple = |all: [f64; 3]| Json::List(all.map(tidy).into());
    let parts = pose.parts.iter().map(|own| {
        let axis = own.turn_axis.map(|way| triple([way.x(), way.y(), way.z()]));
        Json::Object(vec![
            ("part", own.part.as_str().into()),
            (
                "shift_mm",
                triple([own.shift.x, own.shift.y, own.shift.z].map(Length::in_mm)),
            ),
            ("turn_axis", axis.unwrap_or(Json::Null)),
            ("turn_degrees", tidy(own.turn.in_degrees())),
        ])
    });
    Json::List(parts.collect())
}

/// How many answers there are of each kind
pub fn counts_json(report: &Report) -> Json {
    let tally = report.tally();
    let counts = [
        ("holds", tally.holds),
        ("warnings", tally.warnings),
        ("skipped", tally.skipped),
        ("excepted", tally.excepted),
        ("open", tally.open),
    ];
    Json::Object(counts.map(|(name, count)| (name, count.into())).into())
}

pub fn report_json(report: &Report) -> Json {
    let answers = report.answers.iter().map(|own| {
        let is_excepted = report.is_excepted(own);
        let mut fields = answer_fields(own);
        fields.push(("excepted", Json::Bool(is_excepted)));
        Json::Object(fields)
    });
    let notes = report.notes.iter().map(|note| {
        Json::Object(vec![
            (
                "part",
                Json::text_or_null(note.part.as_ref().map(feruscad::Name::as_str)),
            ),
            ("text", note.text.as_str().into()),
            ("evidence", note.evidence().as_str().into()),
        ])
    });
    Json::Object(vec![
        ("answers", Json::List(answers.collect())),
        ("counts", counts_json(report)),
        ("notes", Json::List(notes.collect())),
        ("digest", report.digest.to_string().into()),
    ])
}

/// An input for a program that reads it
pub fn input_json(input: &InputInfo) -> Json {
    let texts = |all: &[String]| Json::List(all.iter().map(|own| own.as_str().into()).collect());
    let range = |(low, high): &(String, String)| texts(&[low.clone(), high.clone()]);
    Json::Object(vec![
        ("name", input.name.as_str().into()),
        ("doc", input.doc.as_str().into()),
        ("type", input.ty.as_str().into()),
        ("default", input.default.as_str().into()),
        ("range", input.range.as_ref().map_or(Json::Null, range)),
        ("choices", texts(&input.choices)),
    ])
}

/// The rules between the inputs for a program that reads them
pub fn rules_json(source: &Source, rules: &[InputRule]) -> Json {
    Json::List(rules.iter().map(|own| own.to_json(source)).collect())
}

/// A fault that no line of the model is to blame for
pub fn fault_text(out: &mut String, fault: &Fault) {
    let _ = writeln!(
        out,
        "error[{}]: {}: {}",
        fault.code,
        fault.subject,
        without_noise(&fault.reason)
    );
    if let Some(place) = fault.place {
        let _ = writeln!(out, "  near: {}", place_text(place));
    }
    for (name, value) in [("found", fault.measured), ("expected", fault.required)] {
        if let Some(value) = value {
            let _ = writeln!(out, "  {name}: {}", without_noise(&value.to_string()));
        }
    }
    if let Some(hint) = hint_of(fault) {
        let _ = writeln!(out, "  hint: {hint}");
    }
}

pub fn fault_json(fault: &Fault) -> Json {
    Json::Object(vec![
        ("code", fault.code.as_str().into()),
        ("severity", "error".into()),
        (
            "message",
            format!("{}: {}", fault.subject, without_noise(&fault.reason)).into(),
        ),
        (
            "found",
            Json::text_or_null(fault.measured.map(|own| own.to_string())),
        ),
        (
            "expected",
            Json::text_or_null(fault.required.map(|own| own.to_string())),
        ),
        ("place", Json::text_or_null(fault.place.map(place_text))),
        ("hint", Json::text_or_null(hint_of(fault))),
    ])
}

#[cfg(test)]
mod tests {
    use std::fs;

    use feruscad::{
        BearingPlay, Design, Direction, Exceptions, LoadDisplacement, Motion, Part, PlayEnvelope,
        PlayEvidence, PlaySource, Point3, Printer, Pushed, Requirement, ShaftClearance, Solid,
        degrees, mm,
    };
    use serde_json::Value;

    use super::evidence_json;

    fn block(name: &str, size: [f64; 3], middle: [f64; 3]) -> Part {
        let [x, y, z] = size.map(mm);
        let [a, b, c] = middle.map(mm);
        let solid = Solid::block(x, y, z, Point3::new(a, b, c)).expect("a block");
        Part::new(name, &solid).expect("a part")
    }

    /// The evidence of a design with one clearance with play, and the same as its report has it
    fn both(parts: &[&Part], rule: Requirement) -> (PlayEvidence, Value) {
        let parts = parts.iter().map(|&p| p.clone()).collect();
        let made =
            Design::new(&Printer::unmeasured(), parts, vec![], vec![rule]).expect("a design");
        let open: Vec<String> = match made.clone().verify(&Exceptions::none()) {
            Ok(_) => Vec::new(),
            Err(refused) => refused.report.open().map(|a| a.id()).collect(),
        };
        let done = made.verify(&Exceptions::named(open)).expect("files");
        let own = done
            .report()
            .answers
            .iter()
            .find_map(|a| a.evidence.clone());
        let folder = tempfile::tempdir().expect("a folder");
        done.export(folder.path()).expect("files");
        let text = fs::read_to_string(folder.path().join("report.json")).expect("a report");
        let report: Value = serde_json::from_str(&text).expect("JSON");
        let answers = report["answers"].as_array().expect("answers");
        let written = answers.iter().find_map(|a| a.get("play_evidence")).cloned();
        (own.expect("evidence"), written.expect("evidence"))
    }

    /// The same with every number as an `f64`, as one file writes 0 and the other one 0.0
    fn alike(value: Value) -> Value {
        match value {
            Value::Number(n) => n.as_f64().into(),
            Value::Array(all) => all.into_iter().map(alike).collect(),
            Value::Object(all) => all.into_iter().map(|(name, v)| (name, alike(v))).collect(),
            other => other,
        }
    }

    #[test]
    fn evidence_is_the_same_for_programs_here_and_in_a_report() {
        let still = |gap: f64, source: PlaySource, tall: f64| {
            let post = block("post", [4.0; 3], [4.4, 0.0, tall / 2.0]);
            let bar = block("bar", [4.0, 4.0, tall], [0.0, 0.0, tall / 2.0]);
            let loose = [PlayEnvelope::new(&bar, source).expect("play")];
            let rule = Requirement::clearance_with_play(&[&bar, &post], mm(gap), &[], &loose);
            both(&[&bar, &post], rule.expect("a rule"))
        };
        let moving = |gap: f64, source: PlaySource| {
            let slider = block("slider", [4.0; 3], [0.0; 3]);
            let post = block("post", [4.0; 3], [10.0, 4.5, 0.0]);
            let loose = [PlayEnvelope::new(&slider, source).expect("play")];
            let rule = Motion::new(mm(0.0), mm(20.0))
                .and_then(|m| m.with_part(&slider, &[Pushed::along(Direction::X)]))
                .and_then(|m| m.with_part(&post, &[]))
                .and_then(|m| m.keeps_clear_with_play(mm(gap), &loose));
            both(&[&slider, &post], rule.expect("a rule"))
        };
        let bearing = |radial: f64, tilt: f64| -> PlaySource {
            let middle = feruscad::Axis {
                through: Point3::new(mm(0.0), mm(0.0), mm(50.0)),
                direction: Direction::Z,
            };
            let own = BearingPlay::new(middle, mm(radial));
            let own = own.and_then(|b| b.with_tilt(degrees(tilt)));
            own.expect("a bearing").into()
        };
        let shaft = |radial: f64| -> PlaySource {
            let own = ShaftClearance::radial_gap(Direction::X, mm(radial));
            own.expect("a shaft").into()
        };
        let turned = LoadDisplacement::toward(Point3::ORIGIN)
            .and_then(|l| l.with_turn(Direction::Z, degrees(0.0), degrees(2.0)))
            .expect("a load");
        // each with a field that it is here for
        let cases = [
            (
                still(0.1, bearing(0.1, 0.0), 100.0),
                "proven",
                "path_error_mm",
            ),
            (
                still(0.15, bearing(0.1, 0.5), 100.0),
                "sampled",
                "nominal_min_gap_mm",
            ),
            (
                still(0.1, bearing(0.6, 0.5), 100.0),
                "collides",
                "shared_mm3",
            ),
            (moving(0.1, shaft(0.6)), "collides", "drive"),
            (moving(0.4, turned.into()), "collides", "drive"),
        ];
        for ((own, written), kind, field) in cases {
            let shown = evidence_json(&own).to_string();
            let shown: Value = serde_json::from_str(&shown).expect("JSON");
            assert_eq!(shown["kind"], kind, "{own}");
            assert!(shown.get(field).is_some(), "{field}: {shown}");
            assert_eq!(alike(shown), alike(written), "{own}");
        }
    }
}
