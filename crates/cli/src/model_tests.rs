//! Run and report the examples in a model

use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

use feruscad_lang::diagnostic::{Code, Diagnostic};
use feruscad_lang::json::Json;
use feruscad_lang::source::Source;
use feruscad_lang::{FileName, Limits, TestFinding, TestJob, TestResult, TestStatus, run_tests};

use crate::args::TestArgs;
use crate::file::read;
use crate::model::read_model;
use crate::printer::{Chosen, For};
use crate::show::{failure, line};
use crate::{Answer, End};

pub fn test(args: &TestArgs) -> Answer {
    let source = match read_model(&args.file, args.json) {
        Ok(source) => source,
        Err(answer) => return answer,
    };
    let folder = args.file.parent().unwrap_or_else(|| Path::new("."));
    let printer = match Chosen::new(
        args.printer.as_deref(),
        None,
        &For::Model(folder),
        args.json,
    ) {
        Ok(printer) => printer,
        Err(answer) => return answer,
    };
    let read_input = |name: FileName<'_>| match name {
        FileName::OfModel(path) | FileName::OfCaller(path) => read(&folder.join(path)),
    };
    let results = match run_tests(&TestJob {
        source: &source,
        filter: args.filter.as_deref(),
        printer: printer.printer.clone(),
        limits: Limits {
            time: Duration::from_secs(args.seconds),
            ..Limits::default()
        },
        read: &read_input,
    }) {
        Ok(results) => results,
        Err(problems) => return bad_source(&source, &problems, args.json),
    };
    if results.is_empty() {
        let (message, hint) = if args.filter.is_some() {
            (
                "no test names match the filter",
                "use another filter or leave it out",
            )
        } else {
            (
                "the model declares no tests",
                "add a `test \"name\" { holds }` block",
            )
        };
        return failure(Code::BadCommand, message, hint, args.json);
    }
    show(&source, &printer, &results, args.json)
}

fn bad_source(source: &Source, problems: &[Diagnostic], json: bool) -> Answer {
    let text = if json {
        line(vec![
            ("ok", Json::Bool(false)),
            ("file", source.name().into()),
            (
                "problems",
                Json::List(
                    problems
                        .iter()
                        .map(|problem| problem.to_json(source))
                        .collect(),
                ),
            ),
        ])
    } else {
        problems
            .iter()
            .map(|problem| problem.render(source) + "\n")
            .collect()
    };
    Answer {
        text,
        end: End::Failed,
    }
}

fn show(source: &Source, printer: &Chosen, results: &[TestResult], json: bool) -> Answer {
    let count = |status| {
        results
            .iter()
            .filter(|result| result.status == status)
            .count()
    };
    let passed = count(TestStatus::Pass);
    let failed = count(TestStatus::Fail);
    let not_clear = count(TestStatus::NotClear);
    let end = if passed == results.len() {
        End::Done
    } else {
        End::Refused
    };
    let text = if json {
        line(vec![
            ("ok", Json::Bool(end == End::Done)),
            ("file", source.name().into()),
            ("printer", printer.json()),
            (
                "counts",
                Json::Object(vec![
                    ("pass", passed.into()),
                    ("fail", failed.into()),
                    ("not_clear", not_clear.into()),
                ]),
            ),
            (
                "tests",
                Json::List(
                    results
                        .iter()
                        .map(|result| result_json(source, result))
                        .collect(),
                ),
            ),
        ])
    } else {
        let mut text = format!("{}\n", printer.text());
        for case in results {
            let _ = writeln!(text, "{} {}", case.status.as_str(), case.name);
            if case.status != TestStatus::Pass {
                let _ = writeln!(text, "  expected {}", case.expected);
            }
            for finding in &case.findings {
                let place = source.place(finding.span.start);
                let _ = writeln!(
                    text,
                    "  {} at {}:{}  {}",
                    finding.code,
                    source.name(),
                    place.line,
                    finding.message
                );
            }
        }
        let _ = writeln!(
            text,
            "{passed} passed, {failed} failed, {not_clear} not clear"
        );
        text
    };
    Answer { text, end }
}

fn result_json(source: &Source, result: &TestResult) -> Json {
    Json::Object(vec![
        ("name", result.name.clone().into()),
        ("description", result.description.clone().into()),
        ("line", source.place(result.span.start).line.into()),
        ("expected", result.expected.clone().into()),
        ("status", result.status.as_str().into()),
        (
            "findings",
            Json::List(
                result
                    .findings
                    .iter()
                    .map(|finding| finding_json(source, finding))
                    .collect(),
            ),
        ),
    ])
}

fn finding_json(source: &Source, finding: &TestFinding) -> Json {
    let place = source.place(finding.span.start);
    Json::Object(vec![
        ("status", finding.status.as_str().into()),
        ("code", finding.code.clone().into()),
        ("message", finding.message.clone().into()),
        ("line", place.line.into()),
        ("column", place.column.into()),
    ])
}
