//! Asks the interpreter of the product, and writes its answer in the form that both share

use feruscad::{Exceptions, Printer};
use feruscad_lang::source::Source;
use feruscad_lang::{FileName, Job, Limits, Outcome, run};
use feruscad_language_reference::answer::{self, Answer, Case, Part, Problem, Written};

/// Runs a program with the interpreter of the product
pub fn ask(case: &Case) -> Answer {
    let source = Source::new("example.fcad", case.text.as_str());
    let sizes: Vec<(String, String)> = case
        .sizes
        .iter()
        .map(|size| size.split_once('=').unwrap_or((size, "")))
        .map(|(name, value)| (name.into(), value.into()))
        .collect();
    // The product builds with its usual time budget while the comparison varies counters.
    let usual = Limits::default();
    let limits = Limits {
        steps: case.limits.steps.unwrap_or(usual.steps),
        elements: case.limits.elements.unwrap_or(usual.elements),
        letters: case.limits.letters.unwrap_or(usual.letters),
        ..usual
    };
    let go = |limits: Limits| {
        run(&Job {
            source: &source,
            sizes: &sizes,
            printer: Printer::unmeasured(),
            limits,
            read: &|name| match name {
                FileName::OfModel(path) | FileName::OfCaller(path) => std::fs::read(path),
            },
        })
    };
    let outcome = go(limits);
    let ends_well = |limits: Limits| go(limits).design.is_some();
    let used = if case.counted && outcome.design.is_some() {
        answer::Limits {
            steps: Some(least(limits.steps, |steps| {
                ends_well(Limits { steps, ..limits })
            })),
            elements: Some(least(limits.elements, |elements| {
                ends_well(Limits { elements, ..limits })
            })),
            letters: Some(least(limits.letters, |letters| {
                ends_well(Limits { letters, ..limits })
            })),
        }
    } else {
        answer::Limits::default()
    };
    Answer {
        used,
        ..told(outcome, case.judged)
    }
}

/// The smallest limit that is enough, where a larger one is enough as well
fn least(most: u64, enough: impl Fn(u64) -> bool) -> u64 {
    let (mut low, mut high) = (0, most);
    while low < high {
        let middle = low + (high - low) / 2;
        if enough(middle) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    low
}

fn told(outcome: Outcome, judged: bool) -> Answer {
    let written = outcome.checked.inputs.iter().flat_map(|own| {
        let (low, high) = own.range.clone().unzip();
        let ends = own.edges.iter().map(|own| ("end", own.clone()));
        let one = |which, text: Option<String>| text.map(|own| (which, own));
        let all = [
            one("default", Some(own.default.clone())),
            one("low", low),
            one("high", high),
        ];
        all.into_iter()
            .flatten()
            .chain(ends)
            .map(|(which, text)| Written {
                name: own.name.clone(),
                which: which.into(),
                text,
            })
    });
    let written = written.collect();
    let problems = outcome.checked.problems.iter().map(|own| Problem {
        error: own.is_error(),
        code: own.code_text().to_string(),
        start: own.span.start as usize,
        end: own.span.end as usize,
        size: own.argument.clone(),
        message: own.message.clone(),
    });
    let problems = problems.collect();
    let log = outcome.log.iter();
    let log = log.map(|(at, text)| (at.start as usize, at.end as usize, text.clone()));
    let log = log.collect();
    let Some(design) = outcome.design else {
        return Answer {
            problems,
            log,
            written,
            ..Answer::default()
        };
    };
    let mut parts = Vec::new();
    for part in design.parts() {
        let mut bounds = [f64::INFINITY; 6];
        bounds[3..].fill(f64::NEG_INFINITY);
        let mut volume = 0.0;
        for body in part.bodies() {
            let own = body.solid().bounds();
            let (low, high) = (own.low(), own.high());
            let ends = [low.x, low.y, low.z, high.x, high.y, high.z].map(|own| own.in_mm());
            for (at, end) in ends.into_iter().enumerate() {
                bounds[at] = if at < 3 {
                    bounds[at].min(end)
                } else {
                    bounds[at].max(end)
                };
            }
            volume += body.solid().volume().in_mm3();
        }
        parts.push(Part {
            name: part.name().to_string(),
            bounds,
            volume: (volume, volume),
            room: 0.0,
        });
    }
    let asked = if judged {
        let report = match design.verify(&Exceptions::none()) {
            Ok(verified) => verified.report().clone(),
            Err(refused) => refused.report,
        };
        let line = |own: &feruscad::Answer| format!("{} {}", own.verdict.as_str(), own.id());
        report.answers.iter().map(line).collect()
    } else {
        Vec::new()
    };
    Answer {
        problems,
        log,
        made: true,
        parts,
        asked,
        used: answer::Limits::default(),
        written,
    }
}
