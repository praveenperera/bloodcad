//! Results as text for people and as JSON for programs, with the same content

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bloodcad::{Answer as Found, Fault, Limits, PrintedPiece, Report, Solid, Verdict};
use bloodcad_lang::diagnostic::Code;
use bloodcad_lang::json::Json;
use bloodcad_lang::source::Source;
use bloodcad_lang::{InputInfo, hint_of, place_text, without_noise};

use crate::model::{
    Build, Compared, EdgeBuild, Files, FilesThere, Judged, Misnamed, StepWritten, Written,
};
use crate::printer::Chosen;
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

/// What a caller asked for
#[derive(Clone, Copy)]
pub enum Command {
    Check,
    Export,
}

/// A model with everything that came of it
pub struct Shown<'a> {
    pub source: &'a Source,
    pub printer: &'a Chosen,
    pub build: &'a Build,
    pub edges: &'a [EdgeBuild],
    pub written: Option<&'a Written>,
    pub command: Command,
    /// The folder of the files, and what an earlier export left there. Nothing after a new export
    pub there: Option<(&'a Path, FilesThere)>,
    pub is_good: bool,
}

impl Shown<'_> {
    pub fn answer(&self, json: bool, end: End) -> Answer {
        let text = if json { self.json() } else { self.text() };
        Answer { text, end }
    }

    fn text(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "{}", self.printer.text());
        self.build_text(&mut out, self.build);
        for edge in self.edges {
            if edge.build.is_good() {
                let _ = writeln!(out, "holds with {}", edge.size);
            } else {
                let _ = writeln!(out, "\nrefused with {}", edge.size);
                self.build_text(&mut out, &edge.build);
            }
        }
        if let Some(written) = self.written {
            match &written.result {
                Ok(files) => {
                    for file in &files.export.files {
                        let _ = writeln!(out, "wrote {}", file.display());
                    }
                    for (file, meaning) in written.left() {
                        let _ = writeln!(out, "left {}: {meaning}", file.display());
                    }
                    for note in &files.export.notes {
                        let _ = writeln!(out, "note: {note}");
                    }
                    if let Some(step) = &files.step {
                        step_text(&mut out, step);
                    }
                }
                Err(fault) => fault_text(&mut out, fault),
            }
        }
        if let Some((folder, there)) = &self.there {
            // only an export would have written something
            let start = match self.command {
                Command::Check => "",
                Command::Export => "nothing was written. ",
            };
            // what stops an export can also be why nobody can tell, and once is enough
            let is_told = match (self.written.map(|own| &own.result), there) {
                (Some(Err(fault)), FilesThere::Unknown { why, .. }) => fault.reason == *why,
                _ => false,
            };
            if !is_told {
                there_text(&mut out, start, folder, there);
            }
        }
        let _ = writeln!(out, "{}", self.last_line());
        out
    }

    fn last_line(&self) -> String {
        let build = self.build;
        let problems = &build.outcome.checked.problems;
        let mut times = format!("checked in {}", ms(build.outcome.check_time));
        if !build.outcome.run_time.is_zero() {
            let _ = write!(times, ", built in {}", ms(build.outcome.run_time));
        }
        if !matches!(build.judged, Judged::NoDesign) {
            let _ = write!(times, ", verified in {}", ms(build.verify_time));
        }
        if let Some(written) = self.written {
            let _ = write!(times, ", written in {}", ms(written.time));
        }
        let what = match &build.judged {
            _ if self.is_good => "ok".to_string(),
            Judged::NoDesign => {
                let errors = problems.iter().filter(|own| own.is_error()).count();
                format!("refused: {errors} {}", counted(errors, "error", "errors"))
            }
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
            Judged::Verified(_) => {
                let bad = self.edges.iter().filter(|own| !own.build.is_good()).count();
                if bad > 0 {
                    format!("refused: {bad} of {} edges do not hold", self.edges.len())
                } else {
                    "failed: the files are not written".to_string()
                }
            }
        };
        format!("{what}, {times}")
    }

    fn build_text(&self, out: &mut String, build: &Build) {
        for (span, text) in &build.outcome.log {
            let line = self.source.place(span.start).line;
            let _ = writeln!(out, "dbg {}:{line}: {text}", self.source.name());
        }
        for problem in &build.outcome.checked.problems {
            let _ = writeln!(out, "{}", problem.render(self.source));
        }
        match &build.judged {
            Judged::NoDesign => {}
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
                pieces_text(out, verified.design(), &verified.pieces());
                report_text(out, verified.report());
            }
            Judged::Refused(refused) => {
                parts_text(out, &refused.design);
                pieces_text(out, &refused.design, &refused.pieces());
                report_text(out, &refused.report);
                open_text(out, &refused.report);
            }
        }
    }

    fn json(&self) -> String {
        let edges = self.edges.iter().map(|edge| {
            let mut fields = vec![
                ("size", edge.size.as_str().into()),
                ("ok", Json::Bool(edge.build.is_good())),
            ];
            fields.extend(self.build_json(&edge.build));
            Json::Object(fields)
        });
        let checked = &self.build.outcome.checked;
        let mut fields = vec![
            ("ok", Json::Bool(self.is_good)),
            ("file", self.source.name().into()),
            ("about", checked.about.as_str().into()),
            ("printer", self.printer.json()),
            (
                "inputs",
                Json::List(checked.inputs.iter().map(input_json).collect()),
            ),
        ];
        fields.extend(self.build_json(self.build));
        fields.push(("ends", Json::List(edges.collect())));
        let files = self.written.map(|written| match &written.result {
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
                (
                    "notes",
                    Json::List(export.notes.iter().map(|own| own.clone().into()).collect()),
                ),
                ("step", step.as_ref().map_or(Json::Null, step_json)),
                ("write_ms", in_ms(written.time)),
            ]),
            Err(fault) => Json::Object(vec![("problem", fault_json(fault))]),
        });
        fields.push(("export", files.unwrap_or(Json::Null)));
        let there = self.there.as_ref();
        let there = there.map(|(folder, there)| there_json(folder, there));
        fields.push(("files_there", there.unwrap_or(Json::Null)));
        line(fields)
    }

    fn build_json(&self, build: &Build) -> Vec<(&'static str, Json)> {
        let outcome = &build.outcome;
        let mut problems: Vec<Json> = outcome
            .checked
            .problems
            .iter()
            .map(|problem| problem.to_json(self.source))
            .collect();
        let log = outcome.log.iter().map(|(span, text)| {
            Json::Object(vec![
                ("line", self.source.place(span.start).line.into()),
                ("text", text.as_str().into()),
            ])
        });
        let none = || Json::List(Vec::new());
        let (parts, pieces, report) = match &build.judged {
            Judged::NoDesign => (none(), none(), Json::Null),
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
                pieces_json(&refused.pieces()),
                report_json(&refused.report),
            ),
            Judged::Verified(verified) => (
                parts_json(verified.design()),
                pieces_json(&verified.pieces()),
                report_json(verified.report()),
            ),
        };
        vec![
            ("problems", Json::List(problems)),
            ("log", Json::List(log.collect())),
            ("parts", parts),
            ("pieces", pieces),
            ("report", report),
            ("check_ms", in_ms(outcome.check_time)),
            ("build_ms", in_ms(outcome.run_time)),
            ("verify_ms", in_ms(build.verify_time)),
        ]
    }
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
        State::Changed => "are of this design, but for what somebody changed since",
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

fn ms(time: Duration) -> String {
    let ms = time.as_secs_f64() * 1e3;
    if ms < 10.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.0} ms")
    }
}

fn in_ms(time: Duration) -> Json {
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
    if own.is_short() {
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

/// What to do about each answer that keeps a design from being printed
///
/// An exception is only for what nothing can tell. A reader who is offered one for a part that fails would take it
fn open_text(out: &mut String, report: &Report) {
    let mut told: Vec<String> = Vec::new();
    for answer in report.open() {
        let id = answer.id();
        let hint = match answer.verdict {
            Verdict::NotSupported => format!(
                "nothing can tell yet whether {id} holds. --except {id} goes on without this answer"
            ),
            Verdict::NotClear => format!(
                "change the model so that {id} has more room to its limit: {}",
                without_noise(&answer.text)
            ),
            Verdict::Holds | Verdict::Fails => {
                format!(
                    "change the model so that {id} holds: {}",
                    without_noise(&answer.text)
                )
            }
        };
        if !told.contains(&hint) {
            let _ = writeln!(out, "hint: {hint}");
            told.push(hint);
        }
    }
}

/// What a reader compares with numbers of their own
fn parts_text(out: &mut String, design: &bloodcad::Design) {
    for part in design.parts() {
        for body in part.bodies() {
            let solid: &Solid = body.solid();
            let bounds = solid.bounds();
            let own = if body.name() == part.name() {
                String::new()
            } else {
                format!(" {}", body.name())
            };
            let _ = writeln!(
                out,
                "part {}{own}: size {}, from {}, volume {:.3}",
                part.name(),
                corner(bounds.size()),
                corner(bounds.low()),
                solid.volume()
            );
        }
    }
}

/// What a split part prints as. Any other part prints as one piece with its own name
fn pieces_text(out: &mut String, design: &bloodcad::Design, pieces: &[PrintedPiece]) {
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
fn corner(at: bloodcad::Point3) -> String {
    format!("({:.3}, {:.3}, {:.3})", at.x, at.y, at.z)
}

fn point(at: bloodcad::Point3) -> Json {
    Json::List(
        [at.x, at.y, at.z]
            .map(|own| Json::Number(own.in_mm()))
            .into(),
    )
}

fn pieces_json(pieces: &[PrintedPiece]) -> Json {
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

fn parts_json(design: &bloodcad::Design) -> Json {
    let parts = design.parts().iter().map(|part| {
        let bodies = part.bodies();
        let bodies = bodies.iter().map(|body| {
            let solid: &Solid = body.solid();
            let bounds = solid.bounds();
            Json::Object(vec![
                ("name", body.name().as_str().into()),
                (
                    "filament",
                    Json::text_or_null(body.filament().map(|own| own.name())),
                ),
                ("low_mm", point(bounds.low())),
                ("high_mm", point(bounds.high())),
                ("volume_mm3", Json::Number(solid.volume().in_mm3())),
                ("area_mm2", Json::Number(solid.area().in_mm2())),
                ("triangles", solid.triangle_count().into()),
            ])
        });
        Json::Object(vec![
            ("name", part.name().as_str().into()),
            ("bodies", Json::List(bodies.collect())),
        ])
    });
    Json::List(parts.collect())
}

fn report_json(report: &Report) -> Json {
    let answers = report.answers.iter().map(|own| {
        let limits = own.limits.map(|limits| match limits {
            Limits::AtLeast(low) => format!("at least {low}"),
            Limits::AtMost(high) => format!("at most {high}"),
            Limits::Between(low, high) => format!("{low} to {high}"),
        });
        let texts =
            |all: &[String]| Json::List(all.iter().map(|own| own.as_str().into()).collect());
        Json::Object(vec![
            ("id", own.id().into()),
            ("verdict", own.verdict.as_str().into()),
            ("is_warning", Json::Bool(own.is_warning)),
            (
                "excepted",
                Json::Bool(own.verdict != Verdict::Holds && report.exceptions.contains(&own.id())),
            ),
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
        ])
    });
    let notes = report.notes.iter().map(|note| {
        Json::Object(vec![
            (
                "part",
                Json::text_or_null(note.part.as_ref().map(bloodcad::Name::as_str)),
            ),
            ("text", note.text.as_str().into()),
        ])
    });
    let tally = report.tally();
    let counts = [
        ("holds", tally.holds),
        ("warnings", tally.warnings),
        ("excepted", tally.excepted),
        ("open", tally.open),
    ];
    Json::Object(vec![
        ("answers", Json::List(answers.collect())),
        (
            "counts",
            Json::Object(counts.map(|(name, count)| (name, count.into())).into()),
        ),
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

/// A fault that no line of the model is to blame for
fn fault_text(out: &mut String, fault: &Fault) {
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

fn fault_json(fault: &Fault) -> Json {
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
