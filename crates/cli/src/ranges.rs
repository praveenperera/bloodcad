//! Present coverage of the declared sizes.

use std::fmt::Write;

use feruscad::ranges::{
    Coverage, GuardVerdict, InputDomain, PointCheck, PointProblem, RangeReport, Region, Witness,
};
use feruscad::{FaultCode, Verdict};
use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;
use feruscad_lang::ranges::RangeCheck;
use feruscad_lang::source::Source;

use crate::blame::is_of_a_limit;
use crate::model::{Build, Judged};
use crate::printer::Chosen;
use crate::show::{input_json, line};
use crate::{Answer, End};

pub fn point(build: Build) -> PointCheck {
    let mut errors = build
        .outcome
        .checked
        .problems
        .iter()
        .filter(|problem| problem.is_error())
        .peekable();
    if errors.peek().is_some() {
        let open = errors.clone().all(|problem| {
            is_of_a_limit(problem) || matches!(problem.code, Code::TooDeep | Code::MissingFile)
        });
        let problems = errors
            .map(|problem| PointProblem {
                code: problem.code_text().into(),
                reason: problem.message.clone(),
            })
            .collect();
        return if open {
            PointCheck::Open(problems)
        } else {
            PointCheck::Failed(problems)
        };
    }
    match build.judged {
        Judged::Verified(_) => PointCheck::Passed,
        Judged::Refused(refused) => {
            let answers = || refused.report.open();
            let fails = answers().any(|answer| matches!(answer.verdict, Verdict::Fails(_)));
            let problems = answers()
                .map(|answer| PointProblem {
                    code: answer.id(),
                    reason: answer.to_string(),
                })
                .collect();
            if fails {
                PointCheck::Failed(problems)
            } else {
                PointCheck::Open(problems)
            }
        }
        Judged::Stopped(fault) => {
            let problems = vec![PointProblem {
                code: fault.code.as_str().into(),
                reason: fault.to_string(),
            }];
            if fault.code == FaultCode::OverBudget {
                PointCheck::Open(problems)
            } else {
                PointCheck::Failed(problems)
            }
        }
        _ => PointCheck::Open(vec![PointProblem {
            code: "no_verdict".into(),
            reason: "the concrete check gave no verdict".into(),
        }]),
    }
}

pub fn answer(result: &RangeCheck, source: &Source, printer: &Chosen, json: bool) -> Answer {
    let report = result.report.as_ref();
    let ok = report.is_some_and(|own| own.failed.is_empty() && own.open.is_empty());
    let text = if json {
        line(vec![
            ("ok", Json::Bool(ok)),
            ("file", source.name().into()),
            ("printer", printer.json()),
            (
                "inputs",
                Json::List(result.checked.inputs.iter().map(input_json).collect()),
            ),
            (
                "problems",
                Json::List(
                    result
                        .checked
                        .problems
                        .iter()
                        .map(|own| own.to_json(source))
                        .collect(),
                ),
            ),
            ("ranges", report.map_or(Json::Null, report_json)),
        ])
    } else {
        let mut text = String::new();
        let _ = writeln!(text, "{}", printer.text());
        for problem in &result.checked.problems {
            let _ = writeln!(text, "{}", problem.render(source));
        }
        if let Some(report) = report {
            report_text(&mut text, report);
        }
        text
    };
    Answer {
        text,
        end: if ok { End::Done } else { End::Refused },
    }
}

fn report_text(text: &mut String, report: &RangeReport) {
    let _ = writeln!(
        text,
        "{} proven, {} sampled, {} failed, {} open regions ({} builds)",
        report.proven.len(),
        report.sampled.len(),
        report.failed.len(),
        report.open.len(),
        report.builds,
    );
    if report.all_proven() {
        let _ = writeln!(text, "All sizes proven.");
    }
    for region in &report.sampled {
        let _ = writeln!(
            text,
            "Sampled {} ({} successful checks)",
            region_text(&region.region),
            region.samples
        );
        guards_text(text, region);
    }
    for region in &report.failed {
        let _ = writeln!(text, "Failed in {}", region_text(&region.coverage.region));
        witnesses_text(text, "Failed at", &region.counterexamples);
        witnesses_text(text, "Undecided at", &region.undecided);
        if let Some(reason) = &region.stopped {
            let _ = writeln!(text, "  Sampling stopped ({reason}).");
        }
        guards_text(text, &region.coverage);
    }
    for region in &report.open {
        let _ = writeln!(
            text,
            "Open {} ({}, {} successful checks)",
            region_text(&region.coverage.region),
            region.reason,
            region.coverage.samples
        );
        witnesses_text(text, "Undecided at", &region.undecided);
        guards_text(text, &region.coverage);
    }
}

fn witnesses_text(text: &mut String, label: &str, witnesses: &[Witness]) {
    for witness in witnesses {
        let sizes: Vec<_> = witness
            .inputs
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let _ = writeln!(
            text,
            "  {label} {}",
            if sizes.is_empty() {
                "the model defaults".into()
            } else {
                sizes.join(", ")
            }
        );
        for problem in &witness.problems {
            let _ = writeln!(text, "    [{}] {}", problem.code, problem.reason);
        }
    }
}

fn guards_text(text: &mut String, region: &Coverage) {
    for guard in &region.guards {
        let _ = writeln!(
            text,
            "  Line {} {} ({})",
            guard.line,
            guard.condition,
            verdict(guard.verdict)
        );
    }
}

fn region_text(region: &Region) -> String {
    if region.is_empty() {
        return "the model defaults".into();
    }
    let domains: Vec<_> = region
        .iter()
        .map(|(name, axis)| {
            let values = match axis {
                InputDomain::Whole { low, high } if low == high => low.to_string(),
                InputDomain::Whole { low, high } => format!("[{low}, {high}]"),
                InputDomain::Continuous {
                    low,
                    includes_low,
                    high,
                } if low != high => {
                    let bracket = if *includes_low { '[' } else { '(' };
                    format!("{bracket}{low}, {high}]")
                }
                InputDomain::Continuous { low, .. } => low.to_string(),
                InputDomain::Truth(values) => values
                    .iter()
                    .map(bool::to_string)
                    .collect::<Vec<_>>()
                    .join(" or "),
                InputDomain::Choices(values) => values.join(" or "),
                InputDomain::Text { low, high } => format!("[{low}, {high}] characters"),
                InputDomain::Fixed(value) => format!("{value} (fixed)"),
            };
            format!("{name}={values}")
        })
        .collect();
    domains.join(", ")
}

fn verdict(verdict: GuardVerdict) -> &'static str {
    match verdict {
        GuardVerdict::Holds => "proven",
        GuardVerdict::Violates => "refuted",
        GuardVerdict::Open => "open",
    }
}

fn report_json(report: &RangeReport) -> Json {
    Json::Object(vec![
        ("all_proven", Json::Bool(report.all_proven())),
        ("builds", report.builds.into()),
        (
            "proven",
            list(&report.proven, |own| Json::Object(coverage_json(own))),
        ),
        (
            "sampled",
            list(&report.sampled, |own| Json::Object(coverage_json(own))),
        ),
        (
            "failed",
            list(&report.failed, |own| {
                let mut fields = coverage_json(&own.coverage);
                fields.push(("counterexamples", list(&own.counterexamples, witness_json)));
                fields.push(("undecided", list(&own.undecided, witness_json)));
                fields.push(("stopped", Json::text_or_null(own.stopped.as_deref())));
                Json::Object(fields)
            }),
        ),
        (
            "open",
            list(&report.open, |own| {
                let mut fields = coverage_json(&own.coverage);
                fields.push(("reason", own.reason.as_str().into()));
                fields.push(("undecided", list(&own.undecided, witness_json)));
                Json::Object(fields)
            }),
        ),
    ])
}

fn list<T>(items: &[T], convert: impl FnMut(&T) -> Json) -> Json {
    Json::List(items.iter().map(convert).collect())
}

fn coverage_json(own: &Coverage) -> Vec<(&'static str, Json)> {
    vec![
        (
            "region",
            list(&own.region, |(name, domain)| domain_json(name, domain)),
        ),
        ("samples", own.samples.into()),
        (
            "guards",
            list(&own.guards, |guard| {
                Json::Object(vec![
                    ("line", guard.line.into()),
                    ("condition", guard.condition.as_str().into()),
                    ("verdict", verdict(guard.verdict).into()),
                ])
            }),
        ),
    ]
}

fn domain_json(name: &str, axis: &InputDomain) -> Json {
    let mut fields = vec![("name", name.into())];
    fields.extend(match axis {
        InputDomain::Whole { low, high } => vec![
            ("kind", "whole".into()),
            ("low", low.to_string().into()),
            ("high", high.to_string().into()),
        ],
        InputDomain::Continuous {
            low,
            includes_low,
            high,
        } => vec![
            ("kind", "continuous".into()),
            ("low", low.to_string().into()),
            ("includes_low", Json::Bool(*includes_low)),
            ("high", high.to_string().into()),
        ],
        InputDomain::Truth(values) => vec![
            ("kind", "bool".into()),
            ("choices", list(values, |value| Json::Bool(*value))),
        ],
        InputDomain::Choices(values) => vec![
            ("kind", "enum".into()),
            ("choices", list(values, |value| value.as_str().into())),
        ],
        InputDomain::Text { low, high } => vec![
            ("kind", "text".into()),
            ("low", (*low).into()),
            ("high", (*high).into()),
        ],
        InputDomain::Fixed(value) => {
            vec![("kind", "fixed".into()), ("value", value.as_str().into())]
        }
    });
    Json::Object(fields)
}

fn witness_json(own: &Witness) -> Json {
    Json::Object(vec![
        (
            "inputs",
            list(&own.inputs, |(name, value)| {
                Json::Object(vec![
                    ("name", name.as_str().into()),
                    ("value", value.as_str().into()),
                ])
            }),
        ),
        (
            "problems",
            list(&own.problems, |problem| {
                Json::Object(vec![
                    ("code", problem.code.as_str().into()),
                    ("reason", problem.reason.as_str().into()),
                ])
            }),
        ),
    ])
}
