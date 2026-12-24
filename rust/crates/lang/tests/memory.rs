//! The limit for memory, in a process of its own: it looks at what the whole process takes, and other tests give some back

use bloodcad::Printer;
use bloodcad_lang::diagnostic::{Diagnostic, Severity};
use bloodcad_lang::source::Source;
use bloodcad_lang::{Job, Limits, run};

/// A model that does these steps, or has a `build` of its own
fn whole(lines: &str) -> String {
    if lines.contains("fn build") {
        return format!("//! An example\n\n{lines}\n");
    }
    let steps = lines.replace('\n', "\n    ");
    format!(
        "//! An example\n\nfn build() -> Result<Design> {{\n    {steps}\n    Err(fault(\"no design\"))\n}}\n"
    )
}

fn is_error(problem: &&Diagnostic) -> bool {
    problem.severity == Severity::Error
}

#[test]
fn what_a_loop_keeps_ends_at_the_memory_of_a_run() {
    let limits = Limits {
        memory: 200_000_000,
        ..Limits::default()
    };
    // each of these stays far below the limits for steps and for elements
    let maps = "let row = for i in 0..63 { if i == 0 { 0.0 } else { 1.0 } }
let grid = for _j in 0..50000 { row }
let _maps = for _k in 0..400 { height_map(grid)? }";
    let solids = "let ball = sphere(radius: 20mm, center: (0mm, 0mm, 0mm))?
let _all = for i in 0..200000 { ball.moved(by: (i * 1mm, 0mm, 0mm))? }";
    let fields = (0..14).map(|at| format!("f{at}: Direction"));
    let fields = fields.collect::<Vec<_>>().join(", ");
    let values = (0..14).map(|at| format!("f{at}: Z"));
    let values = values.collect::<Vec<_>>().join(", ");
    let records = format!(
        "struct Many {{ {fields} }}\nfn many() -> List<Many> {{ for _i in 0..900000 {{ Many({values}) }} }}\nfn build() -> Result<Design> {{ Err(fault(\"{{many().len()}}\")) }}"
    );
    for lines in [maps, solids, &records] {
        let source = Source::new("example.bcad", whole(lines));
        let outcome = run(&Job {
            source: &source,
            sizes: &[],
            printer: Printer::unmeasured(),
            limits,
            read: &|_| unreachable!("the model names no file"),
        });
        let problems = &outcome.checked.problems;
        let codes: Vec<&str> = problems
            .iter()
            .filter(is_error)
            .map(|own| own.code.text())
            .collect();
        assert_eq!(codes, ["too_much_memory"], "{lines}");
        assert_eq!(
            problems.iter().find(is_error).expect("a refusal").message,
            "the model takes more than 200 MB of memory"
        );
    }
}
