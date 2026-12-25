//! Models in a few lines, and what the real checker and interpreter say to them

use feruscad::Printer;
use feruscad_lang::diagnostic::Diagnostic;
use feruscad_lang::source::Source;
use feruscad_lang::{FileName, InputInfo, Job, Limits, check_only, run};

/// The rest of a model around items and the steps of a function that `build` calls
fn around(items: &str, steps: &str) -> String {
    format!(
        "//! An example\n{items}\nfn example() -> Result<()> {{\n{steps}\n}}\nfn build() -> Result<Design> {{\n    example()?\n    design(parts: [part(\"block\", box(width: 5mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?])\n}}\n"
    )
}

/// What came of a model
#[derive(Debug)]
pub struct Answer {
    /// The whole text
    pub source: Source,
    /// What `dbg` printed, only the values
    pub values: Vec<String>,
    /// The inputs with their defaults and ranges in all of their digits
    pub inputs: Vec<InputInfo>,
    /// Errors, of the text or of the run
    pub errors: Vec<Diagnostic>,
}

/// Runs steps behind items of a model, with sizes from a caller
pub fn answer(items: &str, steps: &str, sizes: &[(&str, &str)]) -> Answer {
    let source = Source::new(
        "example.fcad",
        around(items, &format!("{steps}\n    Ok(())")),
    );
    let sizes: Vec<(String, String)> = sizes
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
    let read = |name: FileName<'_>| match name {
        FileName::OfModel(path) | FileName::OfCaller(path) => std::fs::read(path),
    };
    let outcome = run(&Job {
        source: &source,
        sizes: &sizes,
        printer: Printer::unmeasured(),
        limits: Limits::default(),
        read: &read,
    });
    let value = |text: String| {
        text.split_once(" = ")
            .map_or(text.clone(), |(_, value)| value.to_string())
    };
    Answer {
        values: outcome
            .log
            .into_iter()
            .map(|(_, text)| value(text))
            .collect(),
        inputs: outcome.checked.inputs,
        errors: only_errors(outcome.checked.problems),
        source,
    }
}

/// The errors that the checker alone finds in items
pub fn refusals(items: &str) -> (Source, Vec<Diagnostic>) {
    let source = Source::new("example.fcad", around(items, "    Ok(())"));
    let problems = only_errors(check_only(&source).problems);
    (source, problems)
}

fn only_errors(problems: Vec<Diagnostic>) -> Vec<Diagnostic> {
    problems.into_iter().filter(Diagnostic::is_error).collect()
}
