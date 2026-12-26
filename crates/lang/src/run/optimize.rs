//! Maps checked language inputs to search domains and builds candidates.

use std::time::Instant;

use feruscad::optimize::{
    self as search, Check, Estimator, Options, Parameter, Problem, ProblemError, SearchResult,
    SlicerCheck, StopReason,
};
use feruscad::{Basis, Budget, FaultCode, Quantity, Verdict};

use super::{Job, Limits, OverrideFiles, checked, on_big_stack, sizes};
use crate::check::{InputKind, Program, ProgramInput, check};
use crate::diagnostic::{Code, Diagnostic};
use crate::sdk;

/// A problem with the model or search settings before candidate evaluation.
#[derive(Debug)]
pub enum OptimizeError {
    /// The model or a fixed override was refused. Numeric inputs without explicit bounds
    /// are rejected by the language checker.
    Model(Vec<Diagnostic>),
    /// The search configuration was invalid.
    Problem(ProblemError),
}

/// Check the model once and search its declared input domains. Explicit overrides are fixed.
/// Text and file inputs stay fixed at their default or supplied value, while Boolean and enum
/// inputs use their finite domains. Compiler, builds and verification share the time budget.
pub fn optimize(
    job: &Job<'_>,
    name: Option<&str>,
    mut options: Options,
    estimator: Option<&(dyn Estimator + Sync)>,
    slicer: Option<&(dyn SlicerCheck + Sync)>,
) -> Result<SearchResult, OptimizeError> {
    let start = Instant::now();
    options.validate().map_err(OptimizeError::Problem)?;
    let work = Budget::inherit(|| {
        let budget = options.budget;
        let remaining = || budget.time.saturating_sub(start.elapsed());
        let stopped = |reason| SearchResult {
            objective: options.objective,
            stop: reason,
            budget,
            evaluations: Vec::new(),
            best: None,
        };
        if remaining().is_zero() {
            return Ok(stopped(StopReason::TimeBudget));
        }
        let compile = Budget::new()
            .time(remaining())
            .run(|| Ok(check(job.source, &sdk::registry())));
        let reason = || {
            if remaining().is_zero() {
                StopReason::TimeBudget
            } else {
                StopReason::Interrupted
            }
        };
        let Ok(compiled) = compile else {
            return Ok(stopped(reason()));
        };
        let info = checked(compiled.program.as_ref(), compiled.problems);
        let Some(program) = compiled.program.filter(|_| !info.is_refused()) else {
            return Err(OptimizeError::Model(info.problems));
        };
        // Validate fixed overrides once so malformed values and unknown names are input errors.
        let validated = Budget::new()
            .time(remaining())
            .run(|| Ok(sizes(&program, &[], job, OverrideFiles::Caller)));
        match validated {
            Err(_) => return Ok(stopped(reason())),
            Ok(Err(refusal)) => return Err(OptimizeError::Model(refusal.told)),
            Ok(Ok(_)) => {}
        }
        let parameters = domains(&program, job);
        options.budget.time = remaining();
        let problem = Problem {
            parameters,
            options,
        };
        let mut found = search::optimize(
            &problem,
            |candidate, left| {
                let attempt = Job {
                    source: job.source,
                    sizes: &candidate.overrides,
                    printer: job.printer.clone(),
                    limits: Limits {
                        time: job.limits.time.min(left),
                        ..job.limits
                    },
                    read: job.read,
                };
                let (values, inputs, machine) =
                    sizes(&program, &program.rules, &attempt, OverrideFiles::Caller)
                        .map_err(|refusal| rejected(job, &refusal.told))?;
                let (design, problems, _) = super::build(&program, &attempt, values, machine);
                let design = design
                    .ok_or_else(|| rejected(job, &problems))?
                    .with_inputs(inputs);
                match name {
                    Some(name) => design.with_name(name).map_err(|fault| Check {
                        name: "model_name".into(),
                        verdict: Verdict::Fails(Basis::Exhaustive),
                        detail: fault.to_string(),
                    }),
                    None => Ok(design),
                }
            },
            estimator.map(|hook| hook as &dyn Estimator),
            slicer.map(|hook| hook as &dyn SlicerCheck),
        )
        .map_err(OptimizeError::Problem)?;
        found.budget = budget;
        Ok(found)
    });
    on_big_stack(work)
}

fn domains(program: &Program, job: &Job<'_>) -> Vec<Parameter> {
    program
        .inputs
        .iter()
        .filter_map(|input| {
            let name = input.name.to_string();
            if let Some((_, value)) = job.sizes.iter().find(|(key, _)| *key == name) {
                return Some(Parameter::Fixed {
                    name,
                    value: value.clone(),
                });
            }
            domain(input, name)
        })
        .collect()
}

fn domain(input: &ProgramInput, name: String) -> Option<Parameter> {
    let default = &input.default;
    let parameter = match &input.kind {
        InputKind::Real(dimension, low, high) => Parameter::Quantity {
            name,
            // The checker already validated this literal and its dimensions.
            default: Quantity::parse(default).ok()?,
            bounds: [low, high].map(|value| Quantity::new(value.get(), *dimension)),
        },
        InputKind::Whole(low, high) => Parameter::Integer {
            name,
            default: default.parse().ok()?,
            bounds: [*low, *high],
        },
        InputKind::Truth => Parameter::Choice {
            name,
            default: default.clone(),
            values: vec!["false".into(), "true".into()],
        },
        InputKind::Choice(choices) => Parameter::Choice {
            name,
            default: default.clone(),
            values: choices.iter().map(|(value, _)| value.to_string()).collect(),
        },
        InputKind::Text(..) => Parameter::Fixed {
            name,
            value: default.clone(),
        },
        // Default file paths are relative to the model, whereas overrides are relative to the caller.
        InputKind::File(_) => return None,
    };
    Some(parameter)
}

fn rejected(job: &Job<'_>, problems: &[Diagnostic]) -> Check {
    let limited = problems.iter().any(|problem| match problem.code {
        Code::Geometry => problem.code_text() == FaultCode::OverBudget.as_str(),
        Code::TooManySteps | Code::TooMuchMemory | Code::ListTooLong | Code::TextTooLong => true,
        _ => false,
    });
    Check {
        name: "model_build".into(),
        verdict: if limited {
            Verdict::NotClear
        } else {
            Verdict::Fails(Basis::Exhaustive)
        },
        detail: problems
            .iter()
            .map(|problem| problem.render(job.source))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}
