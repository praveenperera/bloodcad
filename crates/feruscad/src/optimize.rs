//! Bounded search over model inputs and print orientation

mod metric;
mod space;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use feruscad_kernel::{Budget, Limit};
use serde::Serialize;

use crate::{Basis, Design, Exceptions, Report, Subject, Verdict, Verified};
pub use metric::{
    Estimate, Estimator, Material, Metric, MetricBasis, Objective, Slice, SlicerCheck,
};
pub use space::{Candidate, Orientation, Parameter};
use space::{Point, Space, grid};

/// Limits for the whole search, including the baseline and any slicer checks
#[derive(Clone, Copy, Debug)]
pub struct SearchBudget {
    /// Maximum number of distinct candidates to attempt
    pub evaluations: usize,
    /// Time for the whole search. Hooks must also honor their remaining time
    pub time: Duration,
}

/// A deterministic optimization problem
#[derive(Clone, Debug)]
pub struct Problem {
    /// Inputs in declaration order
    pub parameters: Vec<Parameter>,
    /// Objective, orientation candidates, constraints, and limits
    pub options: Options,
}

/// Configuration independent of the model's input declarations
#[derive(Clone, Debug)]
pub struct Options {
    /// Orientations in search order. The first is the baseline orientation
    ///
    /// An empty list uses the orientation from the model
    pub orientations: Vec<Orientation>,
    /// What to minimize
    pub objective: Objective,
    /// Uniform material settings for rough estimates and material price for sliced cost
    pub material: Material,
    /// Named strength requirements that need independent evidence. The optimizer currently
    /// reports them as unsupported and cannot certify designs that require them
    pub strength: Vec<String>,
    /// Limits of the search
    pub budget: SearchBudget,
}

impl Options {
    /// Check material settings and the objective before spending the search budget
    pub fn validate(&self) -> Result<(), ProblemError> {
        self.material.validate()?;
        if self.objective == Objective::Cost && self.material.price_per_kg.is_none() {
            return Err(ProblemError::MissingPrice);
        }
        Ok(())
    }
}

/// Why the search ended. None of these reasons certifies a global optimum
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    /// Every combination of the finite domains was tried
    Exhausted,
    /// The exploration grid and local refinement finished at their configured resolution
    Converged,
    /// Another distinct candidate would exceed the evaluation limit
    EvaluationLimit,
    /// The search deadline was reached
    TimeBudget,
    /// An enclosing kernel budget stopped the search early for another reason
    Interrupted,
    /// The planned search finished without a feasible candidate with a score
    NoFeasibleFound,
}

impl StopReason {
    /// The name used in reports
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exhausted => "exhausted",
            Self::Converged => "converged",
            Self::EvaluationLimit => "evaluation_limit",
            Self::TimeBudget => "time_budget",
            Self::Interrupted => "interrupted",
            Self::NoFeasibleFound => "no_feasible_found",
        }
    }
}

/// An invalid search domain or estimate configuration
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProblemError {
    /// A parameter has invalid bounds, a repeated name, or a default outside its domain
    InvalidParameter(String),
    /// Density or price is outside its valid range
    InvalidMaterial,
    /// A price per kilogram is required for material cost
    MissingPrice,
}

impl std::fmt::Display for ProblemError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidParameter(name) => write!(f, "invalid optimization domain for {name}"),
            Self::MissingPrice => f.write_str("the cost objective needs a price per kilogram"),
            Self::InvalidMaterial => {
                f.write_str("material density must be positive and price nonnegative, both finite")
            }
        }
    }
}

impl std::error::Error for ProblemError {}

/// A named constraint verdict from outside the standard geometry report
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    /// The constraint's name
    pub name: String,
    /// Its verdict
    pub verdict: Verdict,
    /// What evidence was available
    pub detail: String,
}

/// One attempt to build, verify and measure a candidate
#[derive(Clone, Debug)]
pub struct Evaluation {
    /// Exact overrides and print orientation
    pub candidate: Candidate,
    /// The objective measurement if available
    pub metric: Option<Metric>,
    /// The full geometry, fit, and printability report if verification finished
    pub report: Option<Report>,
    /// Additional hard checks, including unavailable evidence and limits
    pub checks: Vec<Check>,
    /// Slicer measurements and warnings, if a hook ran
    pub slice: Option<Slice>,
    /// Caveats about the metric and missing measurements
    pub notes: Vec<String>,
}

impl Evaluation {
    /// Whether all verification and supplemental constraints hold
    pub fn is_feasible(&self) -> bool {
        self.report
            .as_ref()
            .is_some_and(|r| r.answers.iter().all(|a| a.verdict.is_holds()))
            && self.checks.iter().all(|check| check.verdict.is_holds())
    }

    fn score(&self) -> Option<f64> {
        self.metric
            .as_ref()
            .filter(|_| self.is_feasible())
            .map(|metric| metric.value)
    }
}

/// Search results in evaluation order, with stable ties resolved by that order
#[derive(Clone, Debug)]
pub struct SearchResult {
    /// The minimized metric
    pub objective: Objective,
    /// Why the search ended
    pub stop: StopReason,
    /// The caller's limits
    pub budget: SearchBudget,
    /// All attempts, including refusals and uncertainty. The baseline is first, if attempted
    pub evaluations: Vec<Evaluation>,
    /// Index of the best feasible, scored candidate, if any
    pub best: Option<usize>,
}

impl SearchResult {
    /// The selected attempt if its index is valid and it is feasible and scored
    pub fn best_evaluation(&self) -> Option<&Evaluation> {
        self.winner().map(|(attempt, _)| attempt)
    }

    fn winner(&self) -> Option<(&Evaluation, f64)> {
        let attempt = self.evaluations.get(self.best?)?;
        Some((attempt, attempt.score()?))
    }

    /// The first evaluation, at the default or fixed input values and baseline orientation
    pub fn baseline(&self) -> Option<&Evaluation> {
        self.evaluations.first()
    }
}

/// Builds and verifies each distinct candidate before it can become a finalist. No verification
/// exceptions are accepted. The builder receives the remaining search time and must honor it
pub fn optimize(
    problem: &Problem,
    mut build: impl FnMut(&Candidate, Duration) -> Result<Design, Check>,
    estimator: Option<&dyn Estimator>,
    slicer: Option<&dyn SlicerCheck>,
) -> Result<SearchResult, ProblemError> {
    let start = Instant::now();
    let options = &problem.options;
    options.validate()?;
    let space = Space::new(problem)?;
    let mut search = Search {
        result: SearchResult {
            objective: options.objective,
            stop: StopReason::Exhausted,
            budget: options.budget,
            evaluations: Vec::new(),
            best: None,
        },
        seen: BTreeMap::new(),
        start,
    };
    let mut evaluate = |search: &mut Search, point: &Point<'_>| {
        search.evaluate(space.candidate(point), |evaluation, remaining| {
            judge(
                evaluation, options, remaining, &mut build, estimator, slicer,
            );
        })
    };
    let mut explore = grid(&space);
    let stop = (|| {
        // leave room for refinement, after visiting the baseline in every orientation
        let explore_first = (options.budget.evaluations / 2)
            .max(space.orientations.len() * 3)
            .min(options.budget.evaluations);
        let finite = space.is_finite_grid();
        let mut seeds = Vec::new();
        while search.result.evaluations.len() < explore_first
            || (!finite && search.result.best.is_none())
        {
            let Some(point) = explore.next() else {
                break;
            };
            let next = search.result.evaluations.len();
            let index = evaluate(&mut search, &point)?;
            // keep the first three distinct winners in score order for refinement
            if !finite
                && index == next
                && let Some(score) = search.result.evaluations[index].score()
            {
                seeds.push((point, score));
                seeds.sort_by(|a, b| a.1.total_cmp(&b.1));
                seeds.truncate(3);
            }
        }
        refine(&mut seeds, |point| {
            let index = evaluate(&mut search, point)?;
            Ok(search.result.evaluations[index].score())
        })?;
        for point in explore {
            evaluate(&mut search, &point)?;
        }
        search.remaining()?;
        Ok(if search.result.best.is_none() {
            StopReason::NoFeasibleFound
        } else if finite {
            StopReason::Exhausted
        } else {
            StopReason::Converged
        })
    })();
    search.result.stop = stop.unwrap_or_else(|limit| limit);
    Ok(search.result)
}

struct Search {
    result: SearchResult,
    seen: BTreeMap<Candidate, usize>,
    start: Instant,
}

impl Search {
    fn remaining(&self) -> Result<Duration, StopReason> {
        let remaining = self.result.budget.time.saturating_sub(self.start.elapsed());
        if remaining.is_zero() {
            Err(StopReason::TimeBudget)
        } else {
            Ok(remaining)
        }
    }

    fn evaluate(
        &mut self,
        candidate: Candidate,
        work: impl FnOnce(&mut Evaluation, Duration),
    ) -> Result<usize, StopReason> {
        let remaining = self.remaining()?;
        if let Some(&index) = self.seen.get(&candidate) {
            return Ok(index);
        }
        let index = self.result.evaluations.len();
        if index >= self.result.budget.evaluations {
            return Err(StopReason::EvaluationLimit);
        }
        self.seen.insert(candidate.clone(), index);
        let mut evaluation = Evaluation {
            candidate,
            metric: None,
            report: None,
            checks: Vec::new(),
            slice: None,
            notes: Vec::new(),
        };
        let budget = Budget {
            time: Some(remaining),
            ..Budget::default()
        };
        let limit = budget.run(|| work(&mut evaluation, remaining)).err();
        if let Some(limit) = limit.or_else(|| self.remaining().is_err().then_some(Limit::Time)) {
            let reason = if limit == Limit::Time {
                StopReason::TimeBudget
            } else {
                StopReason::Interrupted
            };
            evaluation.checks.push(Check {
                name: reason.as_str().into(),
                verdict: Verdict::NotClear,
                detail: limit.to_string(),
            });
            self.result.evaluations.push(evaluation);
            return Err(reason);
        }
        if let Some(score) = evaluation.score()
            && self.result.winner().is_none_or(|(_, old)| score < old)
        {
            self.result.best = Some(index);
        }
        self.result.evaluations.push(evaluation);
        Ok(index)
    }
}

fn refine<'a>(
    seeds: &mut [(Point<'a>, f64)],
    mut evaluate: impl FnMut(&Point<'a>) -> Result<Option<f64>, StopReason>,
) -> Result<(), StopReason> {
    // interleave the seeds so an early cutoff still refines several regions
    for divisor in [8, 16, 32, 64, 128, 256, 512, 1024] {
        for (best, score) in seeds.iter_mut() {
            let center = best.clone();
            for point in center.neighbors(divisor) {
                if let Some(measured) = evaluate(&point)?
                    && measured < *score
                {
                    (*best, *score) = (point, measured);
                }
            }
        }
    }
    Ok(())
}

fn judge(
    evaluation: &mut Evaluation,
    options: &Options,
    remaining: Duration,
    build: &mut impl FnMut(&Candidate, Duration) -> Result<Design, Check>,
    estimator: Option<&dyn Estimator>,
    slicer: Option<&dyn SlicerCheck>,
) {
    let start = Instant::now();
    let left = || remaining.saturating_sub(start.elapsed());
    if slicer.is_none() {
        evaluation.notes.push("No slicer check was run.".into());
    }
    evaluation
        .checks
        .extend(options.strength.iter().map(|name| Check {
            name: name.clone(),
            verdict: Verdict::NotSupported,
            detail: "no validated strength analysis is available".into(),
        }));
    let design = match build(&evaluation.candidate, left()) {
        Ok(design) => design,
        Err(check) => {
            evaluation.checks.push(check);
            return;
        }
    };
    if !options.strength.is_empty() {
        let defaults = design.printer().defaults();
        if !defaults.is_empty() {
            evaluation.checks.push(Check {
                name: "printer_calibration".into(),
                verdict: Verdict::NotClear,
                detail: format!("unmeasured printer values: {}", defaults.join(", ")),
            });
        }
    }
    if feruscad_kernel::limit_now().is_some() {
        return;
    }
    let mut design = design;
    if let Err(fault) = evaluation.candidate.orientation.apply(&mut design) {
        evaluation.checks.push(Check {
            name: "print_orientation".into(),
            verdict: Verdict::Fails(Basis::Exhaustive),
            detail: fault.to_string(),
        });
        return;
    }
    let verified = match design.verify(&Exceptions::none()) {
        Ok(verified) => verified,
        Err(refused) => {
            if refused
                .report
                .answers
                .iter()
                .all(|a| a.subject != Subject::Pieces || a.verdict.is_holds())
                && !(slicer.is_some() && options.objective.uses_slicer())
                && !(options.objective == Objective::PrintTime && estimator.is_some())
            {
                evaluation.metric = options.material.rough(options.objective, refused.pieces());
            }
            evaluation.report = Some(refused.report);
            return;
        }
    };
    evaluation.report = Some(verified.report().clone());
    if feruscad_kernel::limit_now().is_some() {
        return;
    }
    measure(evaluation, options, &verified, left(), estimator, slicer);
}

fn measure(
    evaluation: &mut Evaluation,
    options: &Options,
    verified: &Verified,
    remaining: Duration,
    estimator: Option<&dyn Estimator>,
    slicer: Option<&dyn SlicerCheck>,
) {
    let start = Instant::now();
    if let Some(slicer) = slicer {
        let sliced = slicer.check(verified, remaining);
        evaluation.checks.push(Check {
            name: "slicer".into(),
            verdict: sliced.verdict,
            detail: sliced.detail.clone(),
        });
        evaluation.slice = Some(sliced);
    }

    let goal = options.objective;
    evaluation.metric = match (&evaluation.slice, goal, estimator) {
        (Some(slice), goal, _) if goal.uses_slicer() => options.material.sliced(goal, slice),
        (None, Objective::PrintTime, Some(estimator)) => {
            let answer = estimator.estimate(verified, remaining.saturating_sub(start.elapsed()));
            evaluation.notes.push(answer.detail);
            answer
                .time
                .and_then(|time| Metric::new(time.as_secs_f64(), MetricBasis::EstimatedTime))
        }
        _ => options.material.rough(goal, verified.pieces()),
    };
    if evaluation.metric.is_none()
        && goal == Objective::PrintTime
        && estimator.is_some()
        && slicer.is_none()
    {
        evaluation.checks.push(Check {
            name: "print_time_estimate".into(),
            verdict: Verdict::NotClear,
            detail: "the estimator did not give a print duration".into(),
        });
    }
    if evaluation.metric.is_none() {
        evaluation
            .notes
            .push("The selected objective could not be measured.".into());
    }
}
