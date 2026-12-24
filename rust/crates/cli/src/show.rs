//! Results as text for people and as JSON for programs, with the same content

use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

use bloodcad::{Answer as Found, Fault, FaultPlace, Limits, Report, Solid, Verdict};
use bloodcad_lang::InputInfo;
use bloodcad_lang::json::Json;
use bloodcad_lang::source::Source;

use crate::model::{Build, EdgeBuild, Judged, Written};
use crate::{Answer, End};

/// One JSON object on a line of its own
pub fn line(fields: Vec<(&'static str, Json)>) -> String {
    format!("{}\n", Json::Object(fields))
}

/// The answer of a command that could not start
pub fn failure(code: &str, message: &str, hint: &str, json: bool) -> Answer {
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

/// A model with everything that came of it
pub struct Shown<'a> {
    pub source: &'a Source,
    pub build: &'a Build,
    pub edges: &'a [EdgeBuild],
    pub written: Option<&'a Written>,
    /// A folder that still holds files of an earlier run
    pub old_files: Option<&'a Path>,
    pub is_good: bool,
}

impl Shown<'_> {
    pub fn answer(&self, json: bool, end: End) -> Answer {
        let text = if json { self.json() } else { self.text() };
        Answer { text, end }
    }

    fn text(&self) -> String {
        let mut out = String::new();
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
                Ok(export) => {
                    for file in &export.files {
                        let _ = writeln!(out, "wrote {}", file.display());
                    }
                }
                Err(fault) => fault_text(&mut out, fault),
            }
        }
        if let Some(folder) = self.old_files {
            let _ = writeln!(
                out,
                "nothing was written. The files in {} are older than this model",
                folder.display()
            );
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
                format!("refused: {open} of {all} requirements do not hold")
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
            Judged::Verified(verified) => {
                parts_text(out, verified.design());
                let _ = writeln!(out, "{}", verified.report());
            }
            Judged::Refused(refused) => {
                parts_text(out, &refused.design);
                let _ = writeln!(out, "{}", refused.report);
                for id in open_ids(&refused.report) {
                    let _ = writeln!(
                        out,
                        "hint: change the model, or go on without this answer with --except {id}"
                    );
                }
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
            (
                "inputs",
                Json::List(checked.inputs.iter().map(input_json).collect()),
            ),
        ];
        fields.extend(self.build_json(self.build));
        fields.push(("ends", Json::List(edges.collect())));
        let files = self.written.map(|written| match &written.result {
            Ok(export) => Json::Object(vec![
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
                ("write_ms", in_ms(written.time)),
            ]),
            Err(fault) => Json::Object(vec![("problem", fault_json(fault))]),
        });
        fields.push(("export", files.unwrap_or(Json::Null)));
        let old = self.old_files.map(|folder| folder.display().to_string());
        fields.push(("older_files_in", Json::text_or_null(old)));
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
        let (parts, report) = match &build.judged {
            Judged::NoDesign => (Json::List(Vec::new()), Json::Null),
            Judged::Stopped(fault) => {
                problems.push(fault_json(fault));
                (Json::List(Vec::new()), Json::Null)
            }
            Judged::Refused(refused) => (parts_json(&refused.design), report_json(&refused.report)),
            Judged::Verified(verified) => (
                parts_json(verified.design()),
                report_json(verified.report()),
            ),
        };
        vec![
            ("problems", Json::List(problems)),
            ("log", Json::List(log.collect())),
            ("parts", parts),
            ("report", report),
            ("check_ms", in_ms(outcome.check_time)),
            ("build_ms", in_ms(outcome.run_time)),
            ("verify_ms", in_ms(build.verify_time)),
        ]
    }
}

fn counted(count: usize, one: &'static str, more: &'static str) -> &'static str {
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

/// The names of the answers that keep a design from being printed, each one once
fn open_ids(report: &Report) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for id in report.open().map(Found::id) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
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
                bounds.size(),
                bounds.low(),
                solid.volume()
            );
        }
    }
}

fn parts_json(design: &bloodcad::Design) -> Json {
    let point = |at: bloodcad::Point3| {
        Json::List(
            [at.x, at.y, at.z]
                .map(|own| Json::Number(own.in_mm()))
                .into(),
        )
    };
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
    Json::Object(vec![
        ("answers", Json::List(answers.collect())),
        ("notes", Json::List(notes.collect())),
        ("digest", report.digest.to_string().into()),
    ])
}

fn input_json(input: &InputInfo) -> Json {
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
        fault.code, fault.subject, fault.reason
    );
    for (name, value) in [("found", fault.measured), ("expected", fault.required)] {
        if let Some(value) = value {
            let _ = writeln!(out, "  {name}: {value}");
        }
    }
    for hint in &fault.hints {
        let _ = writeln!(out, "  hint: {hint}");
    }
}

fn fault_json(fault: &Fault) -> Json {
    let place = fault.place.map(|place| match place {
        FaultPlace::Drawing(at) => at.to_string(),
        FaultPlace::Space(at) => at.to_string(),
    });
    Json::Object(vec![
        ("code", fault.code.as_str().into()),
        ("severity", "error".into()),
        (
            "message",
            format!("{}: {}", fault.subject, fault.reason).into(),
        ),
        (
            "found",
            Json::text_or_null(fault.measured.map(|own| own.to_string())),
        ),
        (
            "expected",
            Json::text_or_null(fault.required.map(|own| own.to_string())),
        ),
        ("place", Json::text_or_null(place)),
        (
            "hint",
            Json::text_or_null((!fault.hints.is_empty()).then(|| fault.hints.join(". "))),
        ),
    ])
}
