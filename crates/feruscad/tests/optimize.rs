//! Verification evidence, objective provenance, and limits of design optimization

use std::time::{Duration, Instant};

use feruscad::optimize::{
    Estimate, Estimator, Material, MetricBasis, Objective, Options, Parameter, Problem,
    ProblemError, SearchBudget, Slice, SlicerCheck, StopReason, optimize,
};
use feruscad::{Basis, Design, Part, Printer, Solid, Verdict, Verified, mm};

fn problem(objective: Objective) -> Problem {
    Problem {
        parameters: vec![Parameter::Integer {
            name: "width".into(),
            default: 6,
            bounds: [4, 6],
        }],
        options: Options {
            orientations: Vec::new(),
            objective,
            material: Material::default(),
            strength: Vec::new(),
            budget: SearchBudget {
                evaluations: 20,
                time: Duration::from_secs(10),
            },
        },
    }
}

fn block(width: f64) -> Design {
    let solid = Solid::block(mm(width), mm(8.0), mm(10.0), (mm(0.0), mm(0.0), mm(5.0))).unwrap();
    let part = Part::new("block", &solid).unwrap();
    Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap()
}

struct Slicer;

impl SlicerCheck for Slicer {
    fn check(&self, design: &Verified, remaining: Duration) -> Slice {
        assert!(remaining > Duration::ZERO);
        let width = design.pieces()[0].size.x.in_mm();
        Slice {
            verdict: if width < 5.0 {
                Verdict::NotClear
            } else {
                Verdict::Holds(Basis::Exhaustive)
            },
            detail: "controlled slicer response".into(),
            mass_grams: Some(7.0 - width),
            time: Some(Duration::from_secs(60)),
            warnings: vec!["control warning".into()],
        }
    }
}

#[test]
fn sliced_mass_ranks_verified_candidates_and_uncertainty_disqualifies() {
    let found = optimize(
        &problem(Objective::Mass),
        |point, _| Ok(block(point.overrides[0].1.parse().unwrap())),
        None,
        Some(&Slicer),
    )
    .unwrap();
    assert_eq!(found.stop, StopReason::Exhausted);
    assert_eq!(found.evaluations.len(), 3);
    assert_eq!(found.best, Some(0));
    let baseline = found.baseline().unwrap();
    assert_eq!(
        found.best_evaluation().unwrap().candidate,
        baseline.candidate
    );
    let metric = baseline.metric.as_ref().unwrap();
    assert_eq!(metric.basis, MetricBasis::SlicedMass);
    assert_eq!(metric.value, 1.0);
    assert_eq!(
        baseline.slice.as_ref().unwrap().warnings,
        ["control warning"]
    );
    let uncertain = found
        .evaluations
        .iter()
        .find(|e| e.candidate.overrides[0].1 == "4")
        .unwrap();
    assert_eq!(uncertain.checks[0].verdict, Verdict::NotClear);
    assert!(!uncertain.is_feasible());
}

#[test]
fn refused_candidates_keep_geometric_metrics_with_a_slicer() {
    use feruscad::{Requirement, Volume};

    let solid = Solid::block(mm(6.0), mm(8.0), mm(10.0), (mm(0.0), mm(0.0), mm(5.0))).unwrap();
    let part = Part::new("block", &solid).unwrap();
    let limit = Requirement::volume_at_most(&part, Volume::mm3(100.0)).unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![limit]).unwrap();
    for (goal, expected) in [
        (Objective::Volume, Some(MetricBasis::SolidVolume)),
        (Objective::Height, Some(MetricBasis::PrintedHeight)),
        (Objective::Mass, None),
        (Objective::Cost, None),
        (Objective::PrintTime, None),
    ] {
        let mut problem = problem(goal);
        problem.parameters.clear();
        problem.options.material.price_per_kg = Some(20.0);
        let mut found = optimize(&problem, |_, _| Ok(design.clone()), None, Some(&Slicer)).unwrap();
        assert_eq!(found.best, None);
        found.best = Some(0);
        assert!(found.best_evaluation().is_none());
        found.best = Some(1);
        assert!(found.best_evaluation().is_none());
        let refused = found.baseline().unwrap();
        assert!(!refused.is_feasible());
        assert!(refused.slice.is_none());
        assert_eq!(
            refused.metric.as_ref().map(|m| m.basis),
            expected,
            "{goal:?}"
        );
    }
}

#[test]
fn refinement_preserves_compound_dimensions_between_grid_points() {
    use feruscad::{Dimension, Quantity};

    let speed = Dimension::LENGTH.over(Dimension::TIME).unwrap();
    let quantity = |value| Quantity::new(value, speed);
    let mut problem = problem(Objective::Volume);
    problem.parameters = vec![Parameter::Quantity {
        name: "speed".into(),
        default: quantity(4.0),
        bounds: [quantity(0.0), quantity(8.0)],
    }];
    let found = optimize(&problem, |_, _| Ok(block(6.0)), None, None).unwrap();
    for value in [3.0, 5.0] {
        assert!(
            found
                .evaluations
                .iter()
                .any(|e| e.candidate.overrides[0].1 == quantity(value).to_string())
        );
    }
}

#[test]
fn refinement_replays_mass_across_the_gram_and_kilogram_boundary() {
    use feruscad::Quantity;

    let quantity = |text| Quantity::parse(text).unwrap();
    let mut problem = problem(Objective::Volume);
    problem.parameters = vec![Parameter::Quantity {
        name: "mass".into(),
        default: quantity("1kg"),
        bounds: [quantity("500g"), quantity("1.5kg")],
    }];
    let found = optimize(&problem, |_, _| Ok(block(6.0)), None, None).unwrap();
    let values: Vec<_> = found
        .evaluations
        .iter()
        .map(|attempt| attempt.candidate.overrides[0].1.as_str())
        .collect();
    assert_eq!(values[0], "1kg");
    // keep every digit needed to recover the refined value in the stored mass unit
    assert_eq!(&values[5..7], ["875g", "1.1250000000000001kg"]);
    for text in values {
        assert_eq!(quantity(text).to_string(), text);
    }
}

#[test]
fn an_interrupted_baseline_cannot_win() {
    use feruscad::{Budget, FaultCode};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let stop = Arc::new(AtomicBool::new(false));
    let design = block(6.0);
    let outer = Budget::new().stop_with(stop.clone()).run(|| {
        let found = optimize(
            &problem(Objective::Volume),
            |_, _| {
                stop.store(true, Ordering::Relaxed);
                Ok(design.clone())
            },
            None,
            None,
        )
        .unwrap();
        assert_eq!(found.stop, StopReason::Interrupted);
        assert_eq!(found.evaluations.len(), 1);
        assert_eq!(
            found.baseline().unwrap().checks[0].verdict,
            Verdict::NotClear
        );
        assert_eq!(found.best, None);
        assert!(found.best_evaluation().is_none());
        Ok(())
    });
    assert_eq!(outer.unwrap_err().code, FaultCode::OverBudget);
}

#[test]
fn strength_and_unmeasured_calibration_are_visible() {
    let mut problem = problem(Objective::Volume);
    problem.options.strength.push("bracket load".into());
    let found = optimize(&problem, |_, _| Ok(block(6.0)), None, None).unwrap();
    assert_eq!(found.stop, StopReason::NoFeasibleFound);
    assert_eq!(found.best, None);
    for evaluation in found.evaluations {
        assert!(!evaluation.is_feasible());
        assert_eq!(evaluation.checks[0].name, "bracket load");
        assert_eq!(evaluation.checks[0].verdict, Verdict::NotSupported);
        assert_eq!(evaluation.checks[1].name, "printer_calibration");
        assert_eq!(evaluation.checks[1].verdict, Verdict::NotClear);
    }
}

#[test]
fn a_deadline_during_a_candidate_preserves_its_uncertainty() {
    let mut problem = problem(Objective::Mass);
    problem.options.budget.time = Duration::from_millis(200);
    let design = block(6.0);
    let start = Instant::now();
    let found = optimize(
        &problem,
        |_, remaining| {
            assert!(remaining <= Duration::from_millis(200));
            std::thread::sleep(remaining);
            Ok(design.clone())
        },
        None,
        None,
    )
    .unwrap();
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(found.stop, StopReason::TimeBudget);
    assert_eq!(found.best, None);
    let baseline = found.baseline().unwrap();
    assert!(!baseline.is_feasible());
    assert!(
        baseline
            .checks
            .iter()
            .any(|check| check.verdict == Verdict::NotClear)
    );
}

struct Timer;

impl Estimator for Timer {
    fn estimate(&self, _: &Verified, _: Duration) -> Estimate {
        Estimate {
            time: Some(Duration::from_secs(55)),
            detail: "controlled estimate".into(),
        }
    }
}

#[test]
fn time_estimate_and_height_proxy_have_different_units() {
    let mut problem = problem(Objective::PrintTime);
    problem.parameters.clear();
    for (estimator, basis, unit, value) in [
        (None, MetricBasis::HeightProxy, "mm", 10.0),
        (
            Some(&Timer as &dyn Estimator),
            MetricBasis::EstimatedTime,
            "s",
            55.0,
        ),
    ] {
        let found = optimize(&problem, |_, _| Ok(block(6.0)), estimator, None).unwrap();
        let metric = found.baseline().unwrap().metric.as_ref().unwrap();
        assert_eq!(
            (metric.basis, metric.unit, metric.value),
            (basis, unit, value)
        );
    }
}

#[test]
fn invalid_bounds_are_refused_before_building() {
    let mut problem = problem(Objective::Volume);
    problem.parameters = vec![Parameter::Integer {
        name: "width".into(),
        default: 6,
        bounds: [6, 4],
    }];
    let refused = optimize(
        &problem,
        |_, _| panic!("invalid domain was built"),
        None,
        None,
    );
    assert_eq!(
        refused.unwrap_err(),
        ProblemError::InvalidParameter("width".into())
    );
}

#[test]
fn an_unmeasurable_volume_requirement_stays_in_the_verification_report() {
    use feruscad::{Relief, Requirement, Subject, Volume};

    let mut problem = problem(Objective::Volume);
    problem.parameters.clear();
    let plate = Solid::block(mm(20.0), mm(10.0), mm(5.0), (mm(10.0), mm(5.0), mm(2.5))).unwrap();
    let thin = Solid::block(mm(10.0), mm(0.25), mm(5.0), (mm(25.0), mm(4.125), mm(2.5))).unwrap();
    let part = Part::new("plate", &plate.join(&thin).unwrap())
        .unwrap()
        .with_relief(Relief::By(mm(0.15)))
        .unwrap();
    let limit = Requirement::volume_at_most(&part, Volume::mm3(2000.0)).unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![limit]).unwrap();
    let found = optimize(&problem, |_, _| Ok(design.clone()), None, None).unwrap();
    assert_eq!(found.stop, StopReason::NoFeasibleFound);
    let evaluation = found.baseline().unwrap();
    assert!(!evaluation.is_feasible());
    let report = evaluation.report.as_ref().unwrap();
    assert!(report.answers.iter().any(
        |answer| answer.subject == Subject::VolumeAtMost && answer.verdict == Verdict::NotClear
    ));
}
