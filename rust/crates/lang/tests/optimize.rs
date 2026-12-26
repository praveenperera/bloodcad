//! Search options and enclosing budgets across the language worker thread.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use feruscad::optimize::{
    Material, Objective, Options, ProblemError, SearchBudget, SearchResult, StopReason,
};
use feruscad::{Budget, Density, FaultCode, Printer};
use feruscad_lang::source::Source;
use feruscad_lang::{Job, Limits, OptimizeError, optimize};

fn search(
    objective: Objective,
    material: Material,
    time: Duration,
) -> Result<SearchResult, OptimizeError> {
    let job = Job {
        source: &Source::new(
            "block.fcad",
            r#"
fn build() -> Result<Design> {
    let solid = box(width: 8mm, depth: 8mm, height: 8mm, center: (0mm, 0mm, 4mm))?
    design(parts: [part("block", solid)?])
}
"#,
        ),
        sizes: &[],
        printer: Printer::unmeasured(),
        limits: Limits::default(),
        read: &|_| unreachable!(),
    };
    let options = Options {
        objective,
        material,
        orientations: vec![],
        strength: vec![],
        budget: SearchBudget {
            evaluations: 1,
            time,
        },
    };
    optimize(&job, None, options, None, None)
}

#[test]
fn invalid_settings_take_precedence_over_zero_time() {
    let invalid = Material {
        density: Density::grams_per_cm3(f64::NAN),
        ..Material::default()
    };
    assert!(matches!(
        search(Objective::Mass, invalid, Duration::ZERO),
        Err(OptimizeError::Problem(ProblemError::InvalidMaterial))
    ));
    assert!(matches!(
        search(Objective::Cost, Material::default(), Duration::ZERO),
        Err(OptimizeError::Problem(ProblemError::MissingPrice))
    ));
}

#[test]
fn enclosing_stop_flag_interrupts_the_worker() {
    let flag = Arc::new(AtomicBool::new(true));
    let outer = Budget::new().stop_with(flag).run(|| {
        let found = search(
            Objective::Volume,
            Material::default(),
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(found.stop, StopReason::Interrupted);
        assert!(found.evaluations.is_empty());
        Ok(())
    });
    assert_eq!(outer.unwrap_err().code, FaultCode::OverBudget);
}
