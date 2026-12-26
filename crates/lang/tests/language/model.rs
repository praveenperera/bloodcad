//! Models in a few lines

use feruscad::Printer;
use feruscad_lang::diagnostic::{Diagnostic, Severity};
use feruscad_lang::source::Source;
use feruscad_lang::{FileName, Job, Limits, Outcome, run};

/// A model whose `build` runs a function `example` with these lines first
pub fn around(lines: &str) -> String {
    let item = |line: &str| {
        [
            "fn ", "input ", "require ", "struct ", "enum ", "type ", "///", "//!",
        ]
        .iter()
        .any(|start| line.starts_with(start))
    };
    let (items, steps) = if item(lines.trim_start()) {
        (lines, "")
    } else {
        ("", lines)
    };
    let steps = steps
        .lines()
        .map(|line| format!("    {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    let build = if items.contains("fn build") {
        ""
    } else {
        "fn build() -> Result<Design> {
    example()?
    design(parts: [part(\"block\", box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?])
}"
    };
    format!(
        "//! An example\n\n/// Along x\ninput width: Length = 20mm in 1mm..=90mm\n\n{items}\n\nfn example() -> Result<()> {{\n{steps}\n}}\n\n{build}\n"
    )
}

/// Runs a model with sizes such as `width=30mm`
pub fn run_with(source: &Source, sizes: &[&str]) -> Outcome {
    let sizes: Vec<(String, String)> = sizes
        .iter()
        .map(|size| size.split_once('=').expect("a size has a name and a value"))
        .map(|(name, value)| (name.into(), value.into()))
        .collect();
    let read = |name: FileName<'_>| match name {
        FileName::OfModel(path) | FileName::OfCaller(path) => std::fs::read(path),
    };
    run(&Job {
        source,
        sizes: &sizes,
        printer: Printer::unmeasured(),
        limits: Limits::default(),
        read: &read,
    })
}

/// The errors of a run
pub fn errors(outcome: &Outcome) -> Vec<&Diagnostic> {
    outcome
        .checked
        .problems
        .iter()
        .filter(|problem| problem.severity == Severity::Error)
        .collect()
}

/// What `dbg` prints in lines that run without an error
pub fn printed(lines: &str) -> Vec<String> {
    let source = Source::new("example.fcad", around(lines));
    let outcome = run_with(&source, &[]);
    let problems: Vec<String> = errors(&outcome)
        .iter()
        .map(|problem| problem.render(&source))
        .collect();
    assert!(problems.is_empty(), "{}\n{lines}", problems.join("\n"));
    outcome.log.into_iter().map(|(_, text)| text).collect()
}
