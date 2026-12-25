//! The answer for a person to read

use std::collections::BTreeSet;
use std::fmt;

use feruscad_check::Point;

use crate::against::{CaseAnswer, CaseAnswers};
use crate::finding::{Comparison, Finding, Group, Held, Subject, Unit, Value, Verdict, What};

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => write!(f, "nothing"),
            Self::Count(n) => write!(f, "{n}"),
            Self::Number(x) => write!(f, "{x:.4}"),
            Self::Text(t) if t.is_empty() => write!(f, "no words"),
            // a name from a file must not write over the terminal
            Self::Text(t) => write!(f, "{}", clean(t)),
            Self::Place(p) => write!(f, "({})", spot(*p)),
            Self::Box([low, high]) => write!(f, "({}) to ({})", spot(*low), spot(*high)),
        }
    }
}

impl fmt::Display for Subject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let named = |part: &str, body: &str| {
            let part = if part.is_empty() { "no name" } else { part };
            if body.is_empty() || part == body {
                clean(part)
            } else {
                format!("{}, {}", clean(part), clean(body))
            }
        };
        match self {
            Self::Parts => write!(f, "parts"),
            Self::Body { part, body } => write!(f, "{}", named(part, body)),
            Self::Project { file } | Self::Step { file } => write!(f, "{}", clean(file)),
            Self::Item { file, part } => {
                write!(f, "{}: {} on its plate", clean(file), named(part, ""))
            }
            Self::ItemBody { file, part, body } => {
                write!(f, "{}: {}", clean(file), named(part, body))
            }
            Self::StepSolid { file, solid } => write!(f, "{}: {}", clean(file), named(solid, "")),
            Self::Files => write!(f, "files"),
            Self::Case => write!(f, "case"),
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let verdict = match self.held {
            // what has to be looked at stands out in a long list
            Held::Fails => "FAILS",
            Held::Undecided(_) => "UNDECIDED",
            Held::Unproven => "UNPROVEN",
            _ => self.held.name(),
        };
        write!(f, "{verdict:<11}{:<15}", self.what.name())?;
        let mut told = Vec::new();
        if let Some(key) = &self.key {
            told.push(clean(key));
        }
        if let Some([a, b]) = &self.sides {
            told.push(if a == b {
                a.to_string()
            } else {
                format!("{a} and {b}")
            });
        }
        if let Some(apart) = &self.apart {
            let unit = match apart.unit {
                Unit::Millimeters => "mm",
                Unit::Percent => "%",
                Unit::Degrees => "degrees",
            };
            let at = apart
                .at
                .map_or(String::new(), |at| format!(" at ({})", spot(at)));
            let places = apart
                .places
                .map_or(String::new(), |n| format!(" of {n} places"));
            let most = apart.at_most.map_or(String::new(), |most| {
                format!(", proven below {most:.6} {unit}")
            });
            told.push(format!("{:.6} {unit} apart{at}{places}{most}", apart.by));
        }
        if let Some(limit) = self.limit {
            told.push(format!("at most {limit}"));
        }
        if let Held::Undecided(why) = &self.held {
            told.push(clean(why));
        }
        write!(f, "{}", told.join(", "))
    }
}

impl fmt::Display for Group {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", self.about)?;
        let is_long = self.about == Subject::Files;
        let mut same = 0;
        for finding in &self.findings {
            if is_long && finding.held == Held::Holds {
                same += 1;
            } else {
                writeln!(f, "  {finding}")?;
            }
        }
        if same > 0 {
            writeln!(f, "  {:<11}{:<15}{same} files", "holds", What::Bytes.name())?;
        }
        Ok(())
    }
}

impl fmt::Display for Comparison {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for g in &self.groups {
            writeln!(f, "{g}")?;
        }
        write!(f, "{}{}", self.verdict(), left_out(self.findings()))
    }
}

/// What was not judged, as a reader of the last line alone has to learn what it does not say
fn left_out<'a>(findings: impl Iterator<Item = &'a Finding>) -> String {
    let left: BTreeSet<&str> = findings
        .filter(|f| f.held == Held::NotJudged)
        .map(|f| f.what.name())
        .collect();
    if left.is_empty() {
        return String::new();
    }
    let left: Vec<&str> = left.into_iter().collect();
    format!(". Not judged: {}", left.join(", "))
}

impl fmt::Display for CaseAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", clean(&self.id), self.verdict())?;
        for g in &self.groups {
            let bad =
                |f: &&Finding| matches!(f.held, Held::Fails | Held::Undecided(_) | Held::Unproven);
            for finding in g.findings.iter().filter(bad) {
                write!(f, "\n  {}\n    {finding}", g.about)?;
            }
        }
        Ok(())
    }
}

impl fmt::Display for CaseAnswers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for c in &self.cases {
            writeln!(f, "{c}")?;
        }
        let agree = |c: &&CaseAnswer| matches!(c.verdict(), Verdict::Agree { .. });
        let count = self.cases.iter().filter(agree).count();
        let all = self.cases.iter().flat_map(|c| &c.groups);
        let left = left_out(all.flat_map(|g| &g.findings));
        write!(f, "{count} of {} cases agree", self.cases.len())?;
        let open = |c: &&CaseAnswer| matches!(c.verdict(), Verdict::Unproven { .. });
        let open = self.cases.iter().filter(open).count();
        if open > 0 {
            write!(
                f,
                ", and {open} are built where the reference refuses, which needs another proof"
            )?;
        }
        write!(f, "{left}")
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Agree { holds, .. } => {
                write!(f, "they agree in all {holds} things that were judged")
            }
            Self::Differ {
                holds,
                fails,
                undecided,
                unproven,
                ..
            } => {
                write!(
                    f,
                    "they differ: {fails} things fail, {undecided} are undecided, {holds} hold"
                )?;
                match unproven {
                    0 => Ok(()),
                    n => write!(f, ", {n} need another proof"),
                }
            }
            Self::Unproven { unproven, .. } => write!(
                f,
                "only the second one is built, so {unproven} things need another proof"
            ),
            Self::NothingToCompare => write!(f, "nothing was compared"),
        }
    }
}

fn spot(p: Point) -> String {
    format!("{:.4}, {:.4}, {:.4}", p.x, p.y, p.z)
}

/// Text from a file without what a terminal would act on
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect()
}
