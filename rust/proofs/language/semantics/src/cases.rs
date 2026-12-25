//! Models in files, each with what has to come of it
//!
//! A file holds any number of cases:
//!
//! ```text
//! //# case NAME [SIZE=VALUE ..] [steps=N] [ms=N] [mb=N] [peak=N]
//! //# expect LINE
//! the text of the model
//! ```
//!
//! The lines behind `expect` are the ones of [`told`]. Lines of `dbg` are part of them. A case from the core of the language has lines
//! behind `says` instead, which leave out places and warnings, and one about
//! marks has the lines of [`marked`] behind `marks`. `//# told CODE` asks for an error with that code and no design, and `//# refused`
//! asks for any error and no design (only for open-bug replays whose future error code is not fixed)

use std::path::{Path, PathBuf};
use std::time::Duration;

use bloodcad::{Budget, Design, Exceptions, Printer, Report};
use bloodcad_lang::diagnostic::Diagnostic;
use bloodcad_lang::source::Source;
use bloodcad_lang::{FileName, Job, Limits, Outcome, run};
use color_eyre::eyre::{Context, Result, bail};

/// How a case without exact `//# expect` lines is judged
enum Told {
    /// An error with this exact code, and no design
    ErrorCode(String),
    /// Any error and no design, for open-bug replays whose future error code is not fixed
    Refused,
}

/// One model with what has to come of it
pub struct Case {
    /// What messages call it
    pub name: String,
    pub sizes: Vec<(String, String)>,
    pub limits: Limits,
    expected: Vec<String>,
    /// The same without places, warnings and the text before a value, for programs that nobody wrote by hand
    said: Vec<String>,
    /// The failures that the end of the run has to tell, and what ended it, for the programs about marks
    marks: Vec<String>,
    /// The most megabytes that the program may have taken after it, however short
    peak: Option<u64>,
    /// Non-exact refusal expectation, when exact spans/lines are not pinned
    told: Option<Told>,
    /// Answers that the report has to have, each of them once
    answers: Vec<Wanted>,
    /// True for a standalone model file without `//# case` headers, where `dbg` output is allowed
    plain_model: bool,
    /// The text of the model
    pub text: String,
}

/// The cases of a file. One without any mark is a single model that has to be accepted
pub fn read(path: &Path) -> Result<Vec<Case>> {
    let text = std::fs::read_to_string(path).wrap_err_with(|| path.display().to_string())?;
    let mut cases: Vec<Case> = Vec::new();
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("//# case ") {
            cases.push(headed(head)?);
            continue;
        }
        let Some(case) = cases.last_mut() else {
            if line.starts_with("//#") {
                bail!(
                    "{}: a line for a case before the first case",
                    path.display()
                );
            }
            cases.push(Case {
                name: path.display().to_string(),
                sizes: Vec::new(),
                limits: Limits::default(),
                expected: vec!["design".into()],
                said: Vec::new(),
                marks: Vec::new(),
                told: None,
                peak: None,
                answers: Vec::new(),
                plain_model: true,
                text: format!("{line}\n"),
            });
            continue;
        };
        if let Some(own) = line.strip_prefix("//# expect ") {
            case.expected.push(own.into());
        } else if let Some(own) = line.strip_prefix("//# says ") {
            case.said.push(own.into());
        } else if let Some(own) = line.strip_prefix("//# marks ") {
            case.marks.push(own.into());
        } else if let Some(own) = line.strip_prefix("//# answer ") {
            case.answers.push(Wanted::read(own)?);
        } else if let Some(code) = line.strip_prefix("//# told") {
            let code = code.trim();
            if code.is_empty() {
                bail!(
                    "{}: bare `//# told` is not allowed; name an error code or use `//# expect` / `//# refused`",
                    path.display()
                );
            }
            case.told = Some(Told::ErrorCode(code.to_string()));
        } else if line.trim() == "//# refused" {
            case.told = Some(Told::Refused);
        } else {
            case.text.push_str(line);
            case.text.push('\n');
        }
    }
    Ok(cases)
}

fn headed(head: &str) -> Result<Case> {
    let mut words = head.split(' ');
    let name = words.next().unwrap_or_default().to_string();
    let mut limits = Limits::default();
    let mut peak = None;
    let mut sizes = Vec::new();
    for word in words {
        let Some((key, value)) = word.split_once('=') else {
            bail!("{name}: `{word}` is no size");
        };
        match key {
            "steps" => limits.steps = value.parse()?,
            "peak" => peak = Some(value.parse()?),
            "mb" => limits.memory = 1_000_000 * value.parse::<u64>()?,
            "ms" => limits.time = Duration::from_millis(value.parse()?),
            _ => sizes.push((key.into(), value.into())),
        }
    }
    Ok(Case {
        name,
        sizes,
        limits,
        expected: Vec::new(),
        said: Vec::new(),
        marks: Vec::new(),
        told: None,
        peak,
        answers: Vec::new(),
        plain_model: false,
        text: String::new(),
    })
}

/// An answer that a report has to have, as `//# answer ID VERDICT | words | words`
struct Wanted {
    id: String,
    verdict: String,
    /// What its text has to name
    words: Vec<String>,
}

impl Wanted {
    fn read(line: &str) -> Result<Self> {
        let mut pieces = line.split(" | ");
        let head = pieces.next().unwrap_or_default();
        let Some((id, verdict)) = head.split_once(' ') else {
            bail!("`{line}` is no answer");
        };
        Ok(Self {
            id: id.into(),
            verdict: verdict.into(),
            words: pieces.map(String::from).collect(),
        })
    }

    /// What is wrong with a report about it
    fn missing(&self, report: &Report) -> Option<String> {
        let own: Vec<_> = report
            .answers
            .iter()
            .filter(|answer| answer.id() == self.id)
            .collect();
        let [answer] = own.as_slice() else {
            return Some(format!("{} answers are called {}", own.len(), self.id));
        };
        let found = answer.verdict.as_str();
        if found != self.verdict {
            return Some(format!(
                "{} is `{found}` and not `{}`",
                self.id, self.verdict
            ));
        }
        let word = self
            .words
            .iter()
            .find(|word| !answer.text.contains(word.as_str()))?;
        Some(format!(
            "{} does not name `{word}`: {}",
            self.id, answer.text
        ))
    }
}

/// What is wrong with the answers about the design of a case
fn unanswered(case: &Case, design: Option<Design>) -> Vec<String> {
    if case.answers.is_empty() {
        return Vec::new();
    }
    let Some(design) = design else {
        return vec!["there is no design to answer for".into()];
    };
    let report = match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report,
    };
    case.answers
        .iter()
        .filter_map(|own| own.missing(&report))
        .collect()
}

/// Runs a text with its sizes
pub fn outcome(source: &Source, sizes: &[(String, String)], limits: Limits) -> Outcome {
    let folder = Path::new(source.name()).parent().map(Path::to_path_buf);
    let folder = folder.unwrap_or_default();
    let read = |name: FileName<'_>| match name {
        FileName::OfModel(path) => std::fs::read(folder.join(path)),
        FileName::OfCaller(path) => std::fs::read(path),
    };
    run(&Job {
        source,
        sizes,
        printer: Printer::unmeasured(),
        limits,
        read: &read,
    })
}

/// What came of a run, in lines that are the same whenever the same came of it
pub fn told(source: &Source, outcome: &Outcome) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for problem in &outcome.checked.problems {
        let place = source.place(problem.span.start);
        let severity = if problem.is_error() {
            "error"
        } else {
            "warning"
        };
        let code = problem.code_text();
        lines.push(format!("{severity} {code} {}:{}", place.line, place.column));
    }
    lines.extend(
        outcome
            .log
            .iter()
            .map(|(_, text)| format!("dbg {}", text.replace('\n', "\\n"))),
    );
    if outcome.design.is_some() {
        lines.push("design".into());
    }
    lines
}

/// What came of a run, in the words of a program that `says` what it does
fn said(source: &Source, outcome: &Outcome) -> Vec<String> {
    let is_refused = outcome.checked.is_refused() && outcome.run_time.is_zero();
    if is_refused {
        return vec!["refused".into()];
    }
    let mut lines: Vec<String> = Vec::new();
    for (_, text) in &outcome.log {
        lines.push(format!(
            "dbg {}",
            text.rsplit(" = ").next().unwrap_or_default()
        ));
    }
    for line in told(source, outcome) {
        if let Some(problem) = line.strip_prefix("error ") {
            lines.push(format!(
                "error {}",
                problem.split(' ').next().unwrap_or_default()
            ));
        }
    }
    lines
}

/// The failures that the end of a run tells, by their own names, and the one that ended it
fn marked(outcome: &Outcome) -> Vec<String> {
    let mut left = Vec::new();
    let mut end = Vec::new();
    for problem in &outcome.checked.problems {
        let code = problem.code_text();
        if problem.is_error() {
            // the reason of a fault is its name, and that of a limit is none
            let name = if code == "refused" {
                format!(" {}", problem.message)
            } else {
                String::new()
            };
            end.push(format!("error {code}{name}"));
        } else if code == "unanswered_failure" {
            left.push(told_place(&problem.message).unwrap_or_else(|| problem.message.clone()));
        }
    }
    left.sort_by_key(|line| {
        line.split(' ')
            .nth(1)
            .and_then(|name| name.get(1..)?.parse::<u64>().ok())
    });
    left.append(&mut end);
    if outcome.design.is_some() {
        left.push("design".into());
    }
    left
}

/// `left NAME COUNT`, and ` printed` if `dbg` has shown the first one, of a warning
fn told_place(message: &str) -> Option<String> {
    let rest = message.strip_prefix("this step failed, and ")?;
    let (answer, rest) = rest.split_once(": ")?;
    let (name, more) = rest
        .split_once(". The same place failed ")
        .unwrap_or((rest, ""));
    let count = match more {
        "" => 1,
        "once more" => 2,
        more => 1 + more.strip_suffix(" more times")?.parse::<u64>().ok()?,
    };
    let printed = match answer {
        "nothing answered it" => "",
        "it was printed, but never answered" => " printed",
        _ => return None,
    };
    Some(format!("left {name} {count}{printed}"))
}

/// Everything that a run says, with its hints, and what the checks say about the design
fn everything(source: &Source, case: &Case) -> String {
    let outcome = outcome(source, &case.sizes, case.limits);
    let mut all: Vec<String> = outcome
        .checked
        .problems
        .iter()
        .map(|problem| problem.render(source))
        .collect();
    all.extend(told(source, &outcome));
    if let Some(design) = outcome.design {
        all.push(design.digest().to_string());
        let judged = Budget::new().run(|| Ok(design.verify(&Exceptions::none())));
        all.push(match judged {
            Ok(Ok(verified)) => format!("verified\n{}", verified.report()),
            Ok(Err(refused)) => format!("refused\n{}", refused.report),
            Err(fault) => format!("stopped {fault}"),
        });
    }
    all.join("\n")
}

fn files_of(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            for entry in std::fs::read_dir(path)? {
                let own = entry?.path();
                if own.extension().is_some_and(|end| end == "bcad") {
                    files.push(own);
                }
            }
        } else {
            files.push(path.clone());
        }
    }
    files.sort();
    Ok(files)
}

/// The cases of all files, and of all files in folders
pub fn read_all(paths: &[PathBuf]) -> Result<Vec<Case>> {
    let mut all = Vec::new();
    for file in files_of(paths)? {
        all.extend(read(&file)?);
    }
    Ok(all)
}

/// Runs all cases of all files. Returns how many do not come out as they say
pub fn run_files(paths: &[PathBuf], only: Option<&str>, show: bool, times: usize) -> Result<usize> {
    let mut cases = read_all(paths)?;
    cases.retain(|case| only.is_none_or(|name| case.name == name));
    if cases.is_empty() {
        bail!("there is no case in these files");
    }
    let mut bad = 0;
    for case in &cases {
        let source = Source::new(case.name.clone(), case.text.clone());
        let result = outcome(&source, &case.sizes, case.limits);
        let found = told(&source, &result);
        if !case.said.is_empty() || !case.marks.is_empty() {
            let (wanted, found) = if case.marks.is_empty() {
                (&case.said, said(&source, &result))
            } else {
                (&case.marks, marked(&result))
            };
            if found != *wanted {
                bad += 1;
                println!(
                    "{}: the core says\n  {}\nand the machine\n  {}\n{}",
                    case.name,
                    wanted.join("\n  "),
                    found.join("\n  "),
                    case.text
                );
                for problem in result.checked.problems.iter().filter(|own| own.is_error()) {
                    println!("{}", problem.render(&source));
                }
            }
            continue;
        }
        if let Some(wanted) = case.told.as_ref().filter(|_| !show) {
            let (ok, missing) = match wanted {
                Told::ErrorCode(code) => (
                    result.design.is_none()
                        && result
                            .checked
                            .problems
                            .iter()
                            .any(|own| own.is_error() && own.code_text() == *code),
                    format!("no {code}"),
                ),
                Told::Refused => (
                    result.design.is_none()
                        && result.checked.problems.iter().any(Diagnostic::is_error),
                    "no error".into(),
                ),
            };
            if !ok {
                bad += 1;
                println!(
                    "{}: {missing} is said, and this came of it\n  {}",
                    case.name,
                    found.join("\n  ")
                );
            }
        } else if show {
            println!("//# case {}", case.name);
            for problem in &result.checked.problems {
                println!("{}", problem.render(&source));
            }
            for line in &found {
                println!("//# expect {line}");
            }
            if let Some(design) = &result.design {
                let judged = design.clone().verify(&Exceptions::none());
                let word = if judged.is_ok() {
                    "verified"
                } else {
                    "refused"
                };
                println!("and its checks: {word}");
            }
        } else {
            let checked: Vec<&String> = found
                .iter()
                .filter(|line| !case.plain_model || !line.starts_with("dbg "))
                .collect();
            let expected: Vec<&String> = case.expected.iter().collect();
            if checked != expected {
                bad += 1;
                println!(
                    "{}: expected\n  {}\nfound\n  {}",
                    case.name,
                    case.expected.join("\n  "),
                    found.join("\n  ")
                );
            }
        }
        if !show {
            let missing = unanswered(case, result.design.clone());
            bad += usize::from(!missing.is_empty());
            for problem in missing {
                println!("{}: {problem}", case.name);
            }
        }
        if let (Some(most), Some(taken)) = (case.peak, peak())
            && taken > most
        {
            bad += 1;
            println!(
                "{}: the program took {taken} MB, and {most} MB at most were meant",
                case.name
            );
        }
        bad += usize::from(!is_steady(&source, case, times)?);
    }
    println!("{} cases, {bad} bad", cases.len());
    Ok(bad)
}

/// The most megabytes that this program has taken so far, where the system tells
fn peak() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))?;
    let kilobytes: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kilobytes / 1000)
}

/// Whether each run says the same, with any number of threads
fn is_steady(source: &Source, case: &Case, times: usize) -> Result<bool> {
    if times < 2 {
        return Ok(true);
    }
    let first = everything(source, case);
    for round in 1..times {
        let threads = [1, 2, 3, 8][round % 4];
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()?;
        let again = pool.install(|| everything(source, case));
        if again != first {
            println!(
                "{}: run {round} with {threads} threads says\n{again}\nand the first one\n{first}",
                case.name
            );
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn bare_told_is_rejected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("bare.bcad");
        std::fs::write(
            &file,
            "//# case bad\n//# told\nfn build() -> Result<Design> { Err(fault(\"no\")) }\n",
        )
        .expect("write");
        let err = read(&file).err().expect("bare told must be rejected");
        assert!(err.to_string().contains("bare `//# told` is not allowed"));
    }
}
