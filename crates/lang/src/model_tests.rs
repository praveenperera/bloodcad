//! Run declared examples with the language and design verifier

use std::fmt;

use feruscad::{
    Answer, Budget, Design, Exceptions, FaultCode, Geometry, PartGap, Point3, Printer, Report,
    Verdict,
};
use feruscad_units::{Dimension, Quantity};

use crate::check::{Program, check};
use crate::diagnostic::{Code, Diagnostic};
use crate::run::{self, BuildOutcome, Checked, Job, OverrideFiles, ReadFile, on_big_stack};
use crate::source::{Source, Span};
use crate::syntax::Name;
use crate::{Limits, sdk};

#[derive(Debug)]
pub(crate) struct Case {
    pub name: String,
    pub description: String,
    pub span: Span,
    pub sizes: Vec<(Name, Literal, Span)>,
    pub expected: Expect,
    pub assertions: Vec<(Assertion, Span)>,
}

#[derive(Debug)]
pub(crate) enum Literal {
    Text(String),
    Whole(i64),
    // Keep the original precision and unit for the input parser.
    Real(String),
    Truth(bool),
    Choice(String),
}

impl Literal {
    pub fn argument(&self) -> String {
        match self {
            Self::Text(text) | Self::Real(text) | Self::Choice(text) => text.clone(),
            Self::Whole(value) => value.to_string(),
            Self::Truth(value) => value.to_string(),
        }
    }
}

#[derive(Debug)]
pub(crate) enum Expect {
    Holds,
    Refuses {
        selector: Option<String>,
        reason: Option<String>,
    },
}

impl Expect {
    fn matches(&self, code: &str, message: &str) -> bool {
        match self {
            Self::Holds => false,
            Self::Refuses { selector, reason } => {
                selector.as_deref().is_none_or(|wanted| wanted == code)
                    && reason
                        .as_deref()
                        .is_none_or(|wanted| message.contains(wanted))
            }
        }
    }
}

impl fmt::Display for Expect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Holds => f.write_str("holds"),
            Self::Refuses { selector, reason } => {
                f.write_str("refuses")?;
                if let Some(selector) = selector {
                    write!(f, " {selector:?}")?;
                }
                if let Some(reason) = reason {
                    write!(f, " because {reason:?}")?;
                }
                Ok(())
            }
        }
    }
}

#[derive(Debug)]
pub(crate) enum Target {
    Design,
    Part(String),
}

impl Target {
    fn part(&self) -> Option<&str> {
        match self {
            Self::Design => None,
            Self::Part(name) => Some(name),
        }
    }
}

#[derive(Debug)]
pub(crate) enum Measure {
    Volume,
    Size(usize),
    Low(usize),
    High(usize),
}

impl Measure {
    pub fn dimension(&self) -> Dimension {
        match self {
            Self::Volume => Dimension::VOLUME,
            _ => Dimension::LENGTH,
        }
    }

    pub fn is_coordinate(&self) -> bool {
        matches!(self, Self::Low(_) | Self::High(_))
    }

    fn measured_interval(&self, geometry: Geometry) -> [f64; 2] {
        let component = |points: [Point3; 2], axis: usize| {
            points.map(|point| [point.x, point.y, point.z][axis].in_mm())
        };
        match *self {
            Self::Volume => geometry.volume.map(|volume| volume.in_mm3()),
            Self::Size(axis) => component(geometry.size, axis),
            Self::Low(axis) => component(geometry.low, axis),
            Self::High(axis) => component(geometry.high, axis),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Range {
    pub low: f64,
    pub high: f64,
}

impl Range {
    fn judge(
        &self,
        [low, high]: [f64; 2],
        dimension: Dimension,
        span: Span,
    ) -> Option<TestFinding> {
        let quantity = |value| Quantity::new(value, dimension);
        let found = if low == high {
            quantity(low).to_string()
        } else {
            format!("{} to {}", quantity(low), quantity(high))
        };
        let expected = match (self.low.is_finite(), self.high.is_finite()) {
            (false, _) => format!("at most {}", quantity(self.high)),
            (_, false) => format!("at least {}", quantity(self.low)),
            _ => format!("between {} and {}", quantity(self.low), quantity(self.high)),
        };
        let message = || format!("measured {found}, expected {expected}");
        if !low.is_finite() || !high.is_finite() || low > high {
            Some(TestFinding::new(
                TestStatus::NotClear,
                "measurement",
                message(),
                span,
            ))
        } else if low >= self.low && high <= self.high {
            None
        } else {
            let status = if high < self.low || low > self.high {
                TestStatus::Fail
            } else {
                TestStatus::NotClear
            };
            Some(TestFinding::new(status, "measurement", message(), span))
        }
    }
}

#[derive(Debug)]
pub(crate) enum Assertion {
    Has(String),
    Count(usize),
    Measure {
        target: Target,
        measure: Measure,
        range: Range,
    },
    Gap([String; 2], Range),
    Contact {
        pair: [String; 2],
        touch: bool,
    },
}

impl Assertion {
    fn judge(&self, design: &Design, span: Span) -> feruscad::Result<Option<TestFinding>> {
        let failed = |message| {
            Some(TestFinding::new(
                TestStatus::Fail,
                "assertion",
                message,
                span,
            ))
        };
        Ok(match self {
            Self::Has(name) => {
                if design
                    .parts()
                    .iter()
                    .any(|part| part.name().as_str() == name)
                {
                    None
                } else {
                    failed(format!("the design has no part {name:?}"))
                }
            }
            Self::Count(wanted) => {
                let found = design.parts().len();
                if found == *wanted {
                    None
                } else {
                    failed(format!("found {found} parts, expected {wanted}"))
                }
            }
            Self::Measure {
                target,
                measure,
                range,
            } => {
                let geometry = design.geometry(target.part())?;
                range.judge(
                    measure.measured_interval(geometry),
                    measure.dimension(),
                    span,
                )
            }
            Self::Gap([a, b], range) => match design.part_gap(a, b)? {
                PartGap::Separate(gap) => range.judge([gap.in_mm(); 2], Dimension::LENGTH, span),
                PartGap::Touching => range.judge([0.0; 2], Dimension::LENGTH, span),
                PartGap::Overlap => failed("the parts overlap".into()),
                _ => Some(TestFinding::new(
                    TestStatus::NotClear,
                    "measurement",
                    "the gap is unclear",
                    span,
                )),
            },
            Self::Contact {
                pair: [a, b],
                touch,
            } => match (design.part_gap(a, b)?, touch) {
                (PartGap::Touching, true) | (PartGap::Separate(_), false) => None,
                (PartGap::Touching, false) => failed("the parts touch".into()),
                (PartGap::Separate(gap), true) => failed(format!("the parts are {gap} apart")),
                (PartGap::Overlap, _) => failed("the parts overlap".into()),
                _ => Some(TestFinding::new(
                    TestStatus::NotClear,
                    "measurement",
                    "contact is unclear",
                    span,
                )),
            },
        })
    }
}

/// Which examples to run and what they get from the caller.
pub struct TestJob<'a> {
    /// The model containing the cases.
    pub source: &'a Source,
    /// Only names containing this text, if given.
    pub filter: Option<&'a str>,
    /// The printer in use.
    pub printer: Printer,
    /// The limits of each case, from input reading through assertions.
    pub limits: Limits,
    /// Reads files named by inputs. Test overrides are relative to the model.
    pub read: ReadFile<'a>,
}

/// What came of a case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TestStatus {
    /// The expected result was observed.
    Pass,
    /// The result differed from what the case asked for.
    Fail,
    /// The answer was unknown, unsupported, or ran out of budget.
    NotClear,
}

impl TestStatus {
    /// The name used in test results.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::NotClear => "not_clear",
        }
    }
}

/// A diagnostic, check answer or geometric assertion that explains a case's result.
#[derive(Clone, Debug)]
pub struct TestFinding {
    /// The status of this finding.
    pub status: TestStatus,
    /// A diagnostic code, check ID or assertion category.
    pub code: String,
    /// The reason or measurement.
    pub message: String,
    /// Where the finding applies.
    pub span: Span,
}

impl TestFinding {
    fn new(
        status: TestStatus,
        code: impl Into<String>,
        message: impl Into<String>,
        span: Span,
    ) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
            span,
        }
    }
}

/// The result of running one declared example.
#[derive(Clone, Debug)]
pub struct TestResult {
    /// The case name.
    pub name: String,
    /// The description from the documentation above the case.
    pub description: String,
    /// Where the case is declared.
    pub span: Span,
    /// The expected outcome as written in the test grammar.
    pub expected: String,
    /// The overall result. An unclear finding takes precedence over a failure.
    pub status: TestStatus,
    /// The findings that explain the status, including a matched refusal.
    pub findings: Vec<TestFinding>,
}

/// Checks the whole source once, then runs selected cases in declaration order.
///
/// Invalid source returns diagnostics without running any cases. An empty selection returns an empty list.
pub fn run_tests(job: &TestJob<'_>) -> Result<Vec<TestResult>, Vec<Diagnostic>> {
    on_big_stack(|| {
        let report = check(job.source, &sdk::registry());
        let program = report.program.ok_or(report.problems)?;
        Ok(program
            .tests
            .iter()
            .filter(|case| job.filter.is_none_or(|filter| case.name.contains(filter)))
            .map(|case| run_case(job, &program, case))
            .collect())
    })
}

fn run_case(job: &TestJob<'_>, program: &Program, case: &Case) -> TestResult {
    let given: Vec<_> = case
        .sizes
        .iter()
        .map(|(name, value, _)| (name.text.to_string(), value.argument()))
        .collect();
    let model = Job {
        source: job.source,
        sizes: &given,
        printer: job.printer.clone(),
        limits: job.limits,
        read: job.read,
    };
    let budget = Budget::new()
        .time(job.limits.time)
        .triangles(job.limits.triangles);
    let findings = budget
        .run(|| Ok(evaluate(model, program, case)))
        .unwrap_or_else(|fault| {
            vec![TestFinding::new(
                TestStatus::NotClear,
                fault.code.as_str(),
                fault.reason.as_str(),
                case.span,
            )]
        });
    let status = findings
        .iter()
        .map(|finding| finding.status)
        .max()
        .unwrap_or(TestStatus::Pass);
    TestResult {
        name: case.name.clone(),
        description: case.description.clone(),
        expected: case.expected.to_string(),
        span: case.span,
        status,
        findings,
    }
}

fn evaluate(job: Job<'_>, program: &Program, case: &Case) -> Vec<TestFinding> {
    let mut outcome = run::evaluate(program, &job, Checked::default(), OverrideFiles::Model);
    let design = match outcome.take_result() {
        BuildOutcome::Design(design) => design,
        BuildOutcome::BrokenRules(broken) => {
            let code = Code::BrokenRule.text();
            let mut findings = Vec::new();
            for violation in broken {
                let rule = &violation.rule;
                let matches = matches!(&case.expected, Expect::Refuses { selector, reason }
                    if selector.as_deref().is_none_or(|wanted| wanted == code)
                        && reason.as_ref().is_none_or(|wanted| Some(wanted) == rule.reason.as_ref()));
                let status = if matches {
                    TestStatus::Pass
                } else {
                    TestStatus::Fail
                };
                let finding = TestFinding::new(status, code, rule.to_string(), rule.span);
                if matches {
                    return vec![finding];
                }
                findings.push(finding);
            }
            return findings;
        }
        BuildOutcome::Refused(problem) => {
            let status = if case.expected.matches(problem.code_text(), &problem.message) {
                TestStatus::Pass
            } else {
                TestStatus::Fail
            };
            return vec![diagnostic(problem, status)];
        }
        BuildOutcome::Incomplete(problems) => {
            let mut findings: Vec<_> = problems
                .iter()
                .filter(|problem| problem.is_error())
                .map(|problem| {
                    diagnostic(
                        problem,
                        if problem.is_incomplete() {
                            TestStatus::NotClear
                        } else {
                            TestStatus::Fail
                        },
                    )
                })
                .collect();
            if findings.is_empty() {
                findings.push(TestFinding::new(
                    TestStatus::NotClear,
                    "no_design",
                    "the run gave no design",
                    case.span,
                ));
            }
            return findings;
        }
    };
    let checked = design.verify(&Exceptions::none());
    let design = match checked {
        Ok(verified) => verified,
        Err(refused) => {
            let report = &refused.report;
            if matches!(case.expected, Expect::Holds) {
                return unmet(report, case.span).collect();
            }
            let has_unknown = report
                .open()
                .any(|answer| !matches!(answer.verdict, Verdict::Fails(_)));
            let matched = !has_unknown
                && report
                    .open()
                    .any(|answer| case.expected.matches(&answer.id(), &answer.text));
            let finding = |answer: &Answer, status| {
                TestFinding::new(status, answer.id(), answer.to_string(), case.span)
            };
            if matched {
                return report
                    .open()
                    .filter(|answer| case.expected.matches(&answer.id(), &answer.text))
                    .map(|answer| finding(answer, TestStatus::Pass))
                    .collect();
            }
            return report
                .open()
                .map(|answer| {
                    let status = if matches!(answer.verdict, Verdict::Fails(_)) {
                        TestStatus::Fail
                    } else {
                        TestStatus::NotClear
                    };
                    finding(answer, status)
                })
                .collect();
        }
    };
    if matches!(case.expected, Expect::Refuses { .. }) {
        return vec![TestFinding::new(
            TestStatus::Fail,
            "unexpected_hold",
            "the design holds, but this case expected a refusal",
            case.span,
        )];
    }
    unmet(design.report(), case.span)
        .chain(case.assertions.iter().filter_map(|(assertion, span)| {
            assertion
                .judge(design.design(), *span)
                .unwrap_or_else(|fault| {
                    let status = if fault.code == FaultCode::UnknownPart {
                        TestStatus::Fail
                    } else {
                        TestStatus::NotClear
                    };
                    Some(TestFinding::new(
                        status,
                        fault.code.as_str(),
                        fault.reason.as_str(),
                        *span,
                    ))
                })
        }))
        .collect()
}

fn unmet(report: &Report, span: Span) -> impl Iterator<Item = TestFinding> {
    report.answers.iter().filter_map(move |answer| {
        let (status, message) = match answer.verdict {
            Verdict::Holds(_) => return None,
            Verdict::Fails(_) => (TestStatus::Fail, answer.to_string()),
            Verdict::Skipped => (
                TestStatus::Fail,
                format!("the check was skipped: {}", answer.text),
            ),
            Verdict::NotSupported | Verdict::NotClear => (TestStatus::NotClear, answer.to_string()),
        };
        Some(TestFinding::new(status, answer.id(), message, span))
    })
}

fn diagnostic(problem: &Diagnostic, status: TestStatus) -> TestFinding {
    TestFinding::new(status, problem.code_text(), &problem.message, problem.span)
}
