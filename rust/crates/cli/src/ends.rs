//! A model with its sizes at the ends of their ranges, first one at a time and then together

mod search;
#[cfg(test)]
mod tests;
mod warnings;

use std::fmt::Write as _;

use feruscad::{Answer as Found, Evidence};
use feruscad_lang::InputInfo;
use feruscad_lang::diagnostic::Diagnostic;
use feruscad_lang::json::Json;

use crate::list::shell_word;
use crate::show::{answer_fields, counted};
use search::{Lever, LeverEnd, Search, Side};
use warnings::Warnings;

/// The most builds of sizes that move together, unless the caller says otherwise
pub const MOST_BUILDS: usize = 40;

/// Sizes at an end of their range, as a caller would write them. The others stand where the caller wants them
pub type Moved = Vec<(String, String)>;

/// What came of a model at some ends
pub enum Outcome {
    /// It was built, and all of it holds
    Holds,
    /// The model says by an `ensure` or a fault of its own that these sizes do not go together. That is an answer and no failure
    ModelRefuses(Box<Diagnostic>),
    /// A build or report refused the check.
    Fails {
        /// A report answer established a failure at these sizes.
        has_finding: bool,
    },
}

/// One build at some ends, without its solids
pub struct EndBuild {
    pub moved: Moved,
    pub outcome: Outcome,
    /// All warnings, or nothing if there was no design to judge
    pub warnings: Option<Vec<Found>>,
    /// What is wrong, for a person
    pub trouble: String,
    /// All of it, for a program
    pub json: Vec<(&'static str, Json)>,
}

impl EndBuild {
    /// A decided result at these sizes is a sample of the input space.
    fn evidence(&self) -> Evidence {
        match self.outcome {
            Outcome::Holds | Outcome::ModelRefuses(_) | Outcome::Fails { has_finding: true } => {
                Evidence::Sampled
            }
            Outcome::Fails { has_finding: false } => Evidence::None,
        }
    }

    fn fails(&self) -> bool {
        matches!(self.outcome, Outcome::Fails { .. })
    }

    fn is_refused(&self) -> bool {
        matches!(self.outcome, Outcome::ModelRefuses(_))
    }

    /// Whether it holds and somebody should look at it
    fn only_warns(&self) -> bool {
        matches!(self.outcome, Outcome::Holds) && !self.warned().is_empty()
    }

    fn warned(&self) -> &[Found] {
        self.warnings.as_deref().unwrap_or_default()
    }

    /// Whether both fail, or the model refuses both
    fn is_same_trouble(&self, other: &Self) -> bool {
        matches!(
            (&self.outcome, &other.outcome),
            (Outcome::Fails { .. }, Outcome::Fails { .. })
                | (Outcome::ModelRefuses(_), Outcome::ModelRefuses(_))
        )
    }

    fn text(&self, out: &mut String) {
        let sizes = written(&self.moved);
        match &self.outcome {
            Outcome::Holds => {
                let count = self.warned().len();
                let _ = match count {
                    0 => writeln!(out, "holds with {sizes}"),
                    _ => writeln!(
                        out,
                        "warns with {sizes}: {count} {}",
                        counted(count, "warning", "warnings")
                    ),
                };
            }
            Outcome::ModelRefuses(why) => {
                let _ = writeln!(out, "the model refuses it with {sizes}: {}", why.message);
            }
            Outcome::Fails { .. } => {
                let _ = writeln!(out, "\nfails with {sizes}\n{}", self.trouble);
            }
        }
    }

    fn to_json(&self) -> Json {
        let result = match self.outcome {
            Outcome::Holds => "holds",
            Outcome::ModelRefuses(_) => "model_refuses",
            Outcome::Fails { .. } => "fails",
        };
        let sizes = self.moved.iter().map(|(name, value)| {
            Json::Object(vec![
                ("name", name.as_str().into()),
                ("value", value.as_str().into()),
            ])
        });
        let mut fields = vec![
            ("sizes", Json::List(sizes.collect())),
            ("result", result.into()),
            ("evidence", self.evidence().as_str().into()),
        ];
        fields.extend(self.json.iter().cloned());
        Json::Object(fields)
    }
}

/// Sizes as somebody would write them behind `check`
fn written(moved: &Moved) -> String {
    let all = moved
        .iter()
        .map(|(name, value)| format!("{name}={}", shell_word(value)));
    all.collect::<Vec<_>>().join(" ")
}

/// Everything that came of the ends
pub struct Ends {
    /// One size at an end, and the others as they stand
    alone: Vec<EndBuild>,
    together: Together,
    warnings: Warnings,
}

/// What came of ends that stand together
struct Together {
    /// All low, all high, and what fails, is refused, or warns about something new. Each has only the ends that it takes
    sets: Vec<EndBuild>,
    /// How many different combinations were built, and how many there may be
    builds: usize,
    most: usize,
    /// All ways to put two or more of these ends together
    ways: u64,
    /// Pairs of ends, and how many of them were in a build that holds, or were found to go wrong
    pairs: usize,
    pairs_tried: usize,
    /// Builds that only warn about what is known already, maybe with other numbers
    warned_again: usize,
}

/// Builds a model at the ends of its ranges
///
/// All ways to put the ends together would be too many, 64 for six numbers, so it goes for pairs. They share their builds: ten numbers
/// with 180 pairs need about ten. `stands` has the sizes where they stand, `first` is the build of these
pub fn try_ends(
    inputs: &[InputInfo],
    stands: &[(String, String)],
    first: Vec<Found>,
    most: usize,
    build: &mut dyn FnMut(Moved) -> EndBuild,
) -> Ends {
    let mut warnings = Warnings::new(first);
    let mut alone = Vec::new();
    let mut levers = Vec::new();
    for input in inputs {
        let mut ends = Vec::new();
        for (value, side) in ends_of(input, stands) {
            let own = build(vec![(input.name.clone(), value.clone())]);
            warnings.add(&own);
            // one that fails alone says nothing new beside another
            let refusal = match &own.outcome {
                Outcome::Holds => Some(None),
                Outcome::ModelRefuses(why) => Some(Some(why.message.clone())),
                Outcome::Fails { .. } => None,
            };
            ends.extend(refusal.map(|refusal| LeverEnd {
                value,
                side,
                refusal,
            }));
            alone.push(own);
        }
        if !ends.is_empty() {
            levers.push(Lever {
                name: input.name.clone(),
                ends,
            });
        }
    }
    let together = Search::new(levers, most, &mut warnings, build).run();
    Ends {
        alone,
        together,
        warnings,
    }
}

/// The ends of an input besides the value where it stands, since that one is built already
fn ends_of(input: &InputInfo, stands: &[(String, String)]) -> Vec<(String, Option<Side>)> {
    let stand = stands.iter().find(|(name, _)| *name == input.name);
    let is_stand = |own: &str| stand.is_some_and(|(_, value)| value == own);
    let mut ends: Vec<(String, Option<Side>)> = Vec::new();
    for (at, value) in input.edges.iter().enumerate() {
        // only what has an order has a low and a high end
        let side = match (&input.range, at) {
            (Some(_), 0) => Some(Side::Low),
            (Some(_), _) => Some(Side::High),
            (None, _) => None,
        };
        if !is_stand(value) && !ends.iter().any(|(own, _)| own == value) {
            ends.push((value.clone(), side));
        }
    }
    ends
}

impl Ends {
    fn evidence(&self) -> Evidence {
        // Each input in the combined search has already been sampled alone.
        if self
            .alone
            .iter()
            .any(|build| build.evidence() == Evidence::Sampled)
        {
            Evidence::Sampled
        } else {
            Evidence::None
        }
    }

    pub fn is_good(&self) -> bool {
        !self
            .alone
            .iter()
            .chain(&self.together.sets)
            .any(EndBuild::fails)
    }

    /// Unique warnings that appeared only at range ends, not on the sizes as given
    pub fn new_warnings(&self) -> usize {
        self.warnings.new_at_ends()
    }

    /// What fails, for the last line of an answer
    pub fn failures(&self) -> String {
        let count = |all: &[EndBuild]| all.iter().filter(|own| own.fails()).count();
        let (ends, sets) = (count(&self.alone), count(&self.together.sets));
        let ends = (ends > 0).then(|| {
            format!(
                "{ends} of {} {}",
                self.alone.len(),
                counted(self.alone.len(), "end", "ends")
            )
        });
        let sets = (sets > 0).then(|| {
            format!(
                "{sets} {} of ends",
                counted(sets, "combination", "combinations")
            )
        });
        let all: Vec<String> = ends.into_iter().chain(sets).collect();
        format!("{} failed", all.join(" and "))
    }

    pub fn text(&self, out: &mut String) {
        for one in &self.alone {
            one.text(out);
        }
        let _ = writeln!(out, "{}", counts(&self.alone, "end", "ends"));
        let _ = writeln!(out, "range ends [evidence: {}]", self.evidence().as_str());
        for one in &self.together.sets {
            one.text(out);
        }
        self.together.text(out);
        self.warnings.text(out);
    }

    pub fn json(&self) -> Json {
        let builds = |all: &[EndBuild]| Json::List(all.iter().map(EndBuild::to_json).collect());
        let own = &self.together;
        Json::Object(vec![
            ("evidence", self.evidence().as_str().into()),
            ("alone", builds(&self.alone)),
            (
                "together",
                Json::Object(vec![
                    ("builds", own.builds.into()),
                    ("most_builds", own.most.into()),
                    ("combinations", Json::Number(own.ways as f64)),
                    ("pairs", own.pairs.into()),
                    ("pairs_tried", own.pairs_tried.into()),
                    ("warned_again", own.warned_again.into()),
                    ("sets", builds(&own.sets)),
                ]),
            ),
            ("warnings", self.warnings.json()),
        ])
    }
}

/// How many hold, are refused by the model, and fail
fn counts(all: &[EndBuild], one: &'static str, more: &'static str) -> String {
    let refused = all.iter().filter(|own| own.is_refused()).count();
    let failed = all.iter().filter(|own| own.fails()).count();
    let mut out = format!(
        "{} {}: {} hold",
        all.len(),
        counted(all.len(), one, more),
        all.len() - refused - failed
    );
    if refused > 0 {
        let _ = write!(out, ", the model refuses {refused}, which is no failure");
    }
    if failed > 0 {
        let _ = write!(out, ", {failed} failed");
    }
    out
}

impl Together {
    fn text(&self, out: &mut String) {
        let Self {
            builds,
            most,
            ways,
            pairs,
            pairs_tried,
            ..
        } = self;
        if *pairs == 0 {
            return;
        }
        if *most == 0 {
            let _ = writeln!(
                out,
                "only one size moved at a time. --builds {MOST_BUILDS} also tries them together"
            );
            return;
        }
        let is_all = pairs_tried == pairs;
        let tried = if is_all {
            format!("all {pairs}")
        } else {
            format!("{pairs_tried} of {pairs}")
        };
        let _ = write!(
            out,
            "together: {tried} {} of ends, in builds of ",
            counted(*pairs, "pair", "pairs")
        );
        let is_whole = *builds as u64 == *ways;
        let _ = if is_whole {
            write!(out, "all {ways} ")
        } else {
            write!(out, "{builds} of {ways} ")
        };
        out.push_str(if *ways == 1 {
            "combination"
        } else {
            "combinations"
        });
        if !is_all {
            let _ = write!(out, ". --builds {} tries more", most.saturating_mul(2));
        }
        out.push_str(if is_whole {
            "\nvalues between the ends can still go wrong\n"
        } else {
            "\nthe other combinations, and values between the ends, can still go wrong\n"
        });
    }
}

/// An answer with the sizes that it is of
fn answer_at(answer: &Found, sizes: &str) -> Json {
    let mut fields = vec![("sizes", sizes.into())];
    fields.extend(answer_fields(answer));
    Json::Object(fields)
}
