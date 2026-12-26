//! Plants mistakes, one at a time in a copy, and checks that the proof or the tie that is meant to
//! find each of them does
//!
//! `faults FOLDER kani|ties|crate|lean|verus [CHECK]` works in that folder, which it makes. With a check,
//! only the mistakes that it is meant to find are planted. The copy has to pass before anything is
//! planted, except for Kani, whose whole run comes first by hand. A mistake counts as found only
//! when the named check fails. One that does not compile, or that runs out of time, is not found

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// What finds a mistake
#[derive(Clone, Copy, PartialEq, Eq)]
enum Finder {
    /// A harness on the functions of the program
    Kani,
    /// A test that compares the program with the examples or with exact numbers
    Ties,
    /// A unit test inside the strength crate itself (for internal nets and mistakes)
    Crate,
    /// A theorem over the model
    Lean,
    /// A proof over copies of loops
    Verus,
}

struct Fault {
    /// What somebody might get wrong
    mistake: &'static str,
    /// Below the repository root
    file: &'static str,
    old: &'static str,
    new: &'static str,
    finder: Finder,
    /// The harness, test, theorem or function that has to fail
    check: &'static str,
}

const DECIDE: &str = "crates/strength/src/decide.rs";
const CAREFUL: &str = "crates/strength/src/careful.rs";
const LIMIT: &str = "crates/strength/src/limit.rs";
const SOLVE: &str = "crates/strength/src/solve.rs";
const NARROW: &str = "crates/strength/src/bend/narrow.rs";
const BALANCE: &str = "crates/strength/src/bend/balance.rs";
const STAGE: &str = "crates/strength/src/bend/stage.rs";
const RISE: &str = "crates/strength/src/bend/rise.rs";
const WORST: &str = "crates/strength/src/bend/worst.rs";
const SECTION_RS: &str = "crates/strength/src/bend/section.rs";
const DECISION: &str = "proofs/strength/lean/Strength/Decision.lean";
const ROUNDING: &str = "proofs/strength/lean/Strength/Rounding.lean";
const EVIDENCE: &str = "proofs/strength/lean/Strength/Evidence.lean";
const TOGETHER: &str = "proofs/strength/lean/Strength/Together.lean";
const TIME: &str = "proofs/strength/lean/Strength/Time.lean";
const AGAINST: &str = "proofs/strength/lean/Strength/Against.lean";
const STAND_IN: &str = "proofs/strength/lean/Strength/StandIn.lean";
const SPREAD: &str = "proofs/strength/lean/Strength/Spread.lean";
const WAYS: &str = "proofs/strength/lean/Strength/Ways.lean";
const CONDITIONS: &str = "proofs/strength/lean/Strength/Conditions.lean";
const EDGE: &str = "proofs/strength/lean/Strength/Edge.lean";
const NET: &str = "proofs/strength/lean/Strength/Net.lean";
const AVERAGE: &str = "proofs/strength/lean/Strength/Average.lean";
const SECTION: &str = "proofs/strength/lean/Strength/Section.lean";
const LISTS: &str = "proofs/strength/verus/lists.rs";

const FAULTS: &[Fault] = &[
    Fault {
        mistake: "warmer bars that fail are set aside beside warmer ones that carry",
        file: LIMIT,
        old: "if w.warmer.is_some_and(|heat| Some(heat) <= warmest) {",
        new: "if w.warmer.is_some_and(|heat| Some(heat) < warmest) {",
        finder: Finder::Ties,
        check: "what_carries_for_a_moment_counts_against",
    },
    Fault {
        mistake: "weak bars with hollows are set aside beside such ones that carry",
        file: LIMIT,
        old: "Known::Is(100) => Worth::SAME,",
        new: "Known::Is(100) => Worth::SAME,\n                    Known::Is(..100) => Worth::WORSE,",
        finder: Finder::Ties,
        check: "what_carries_for_a_moment_counts_against",
    },
    Fault {
        mistake: "a bar that broke counts only where nothing about it is worse than for the part",
        file: LIMIT,
        old: "let is_ours = !matches!(m.of, WhoseData::Another(_));",
        new: "let is_ours = !matches!(m.of, WhoseData::Another(_)) && broke_unlike.is_empty();",
        finder: Finder::Ties,
        check: "what_carries_a_load_that_stays_counts_against",
    },
    Fault {
        mistake: "a result is set aside for a condition under which another one carries",
        file: CONDITIONS,
        old: "l ≤ part k ∨ ∃ c ∈ e, c.Carries part ∧ ∃ m, c.level k = some m ∧ l ≤ m",
        new: "l ≤ part k ∨ ∃ c ∈ e, c.Carries part ∧ ∃ m, c.level k = some m ∧ l < m",
        finder: Finder::Lean,
        check: "same_conditions_count",
    },
    Fault {
        mistake: "a rounding counts with all of its surface, however small it is",
        file: EDGE,
        old: "then min (surface radius) beside else",
        new: "then surface radius else",
        finder: Finder::Lean,
        check: "smaller_is_never_milder",
    },
    Fault {
        mistake: "across the layers a sharp edge counts like inside them, and inside them ten times",
        file: EDGE,
        old: "if across then 10 * beside else beside",
        new: "if across then beside else 10 * beside",
        finder: Finder::Lean,
        check: "across_is_never_milder",
    },
    Fault {
        mistake: "a place without a number is left out in silence",
        file: EDGE,
        old: "if known = .holds ∧ none ∈ places then .notClear else known",
        new: "if known = .holds ∧ places = [none] then .notClear else known",
        finder: Finder::Lean,
        check: "place_without_a_number",
    },
    Fault {
        mistake: "a range that is no number passes the border",
        file: DECIDE,
        old: "let is_range = low >= 0.0 && low <= high && high < f64::INFINITY;",
        new: "let is_range = !(low < 0.0 || low > high || high == f64::INFINITY);",
        finder: Finder::Kani,
        check: "a_range_is_finite_and_in_order",
    },
    Fault {
        mistake: "a limit without an end passes the border",
        file: DECIDE,
        old: "careful <= average && average < f64::INFINITY;",
        new: "careful <= average;",
        finder: Finder::Kani,
        check: "a_limit_is_finite_and_above_zero",
    },
    Fault {
        mistake: "a safety below 1 is taken",
        file: DECIDE,
        old: "(1.0..f64::INFINITY)",
        new: "(0.0..f64::INFINITY)",
        finder: Finder::Kani,
        check: "a_safety_is_finite_and_at_least_one",
    },
    Fault {
        mistake: "a product that was rounded down to the limit holds",
        file: DECIDE,
        old: "(range.high * safety.0).next_up()",
        new: "(range.high * safety.0)",
        finder: Finder::Kani,
        check: "stands_right_with_1_and_a_half",
    },
    Fault {
        mistake: "the low end of the range is compared",
        file: DECIDE,
        old: "(range.high * safety.0).next_up()",
        new: "(range.low * safety.0).next_up()",
        finder: Finder::Kani,
        check: "stands_right_with_2",
    },
    Fault {
        mistake: "the safety is forgotten",
        file: DECIDE,
        old: "(range.high * safety.0).next_up()",
        new: "range.high.next_up()",
        finder: Finder::Kani,
        check: "stands_right_with_2",
    },
    Fault {
        mistake: "the average is taken for the careful end",
        file: DECIDE,
        old: "if most <= limit.careful {",
        new: "if most <= limit.average {",
        finder: Finder::Kani,
        check: "stands_right_with_2",
    },
    Fault {
        mistake: "missing evidence for the bonds is overlooked",
        file: DECIDE,
        old: "let all = [found.lines, found.bonds, moves];",
        new: "let all = [found.lines, found.lines, moves];",
        finder: Finder::Kani,
        check: "only_what_is_all_below_holds",
    },
    Fault {
        mistake: "how far the part moves is overlooked",
        file: DECIDE,
        old: "let moves = found.moves.unwrap_or(Finding::Stands(Standing::Below));",
        new: "let moves = Finding::Stands(Standing::Below);",
        finder: Finder::Kani,
        check: "no_odd_number_holds",
    },
    Fault {
        mistake: "a part that the model does not cover is judged",
        file: DECIDE,
        old: "let is_within = found.coverage == Coverage::Within;",
        new: "let is_within = found.coverage != Coverage::Outside;",
        finder: Finder::Kani,
        check: "only_what_is_all_below_holds",
    },
    Fault {
        mistake: "missing evidence hides a part that breaks",
        file: DECIDE,
        old: "if is_within && is_any(Finding::Stands(Standing::Above)) {",
        new: "if is_within && !is_any(Finding::NoLimit) && is_any(Finding::Stands(Standing::Above)) {",
        finder: Finder::Kani,
        check: "only_what_is_all_below_holds",
    },
    Fault {
        mistake: "of two ranges the smaller high end is kept",
        file: DECIDE,
        old: "high: self.high.max(other.high),",
        new: "high: self.high.min(other.high),",
        finder: Finder::Kani,
        check: "a_hull_has_both_in_it",
    },
    Fault {
        mistake: "a missing number is read as good",
        file: DECIDE,
        old: "is_range.then_some(Self { careful, average })",
        new: "Some(if is_range { Self { careful, average } } else { Self { careful: 1e9, average: 1e9 } })",
        finder: Finder::Ties,
        check: "the_program_decides_as_the_specification",
    },
    Fault {
        mistake: "the rule without a strict comparison",
        file: ROUNDING,
        old: "else if (m.mul x.high x.safety).lt x.careful then .holds",
        new: "else if !(x.careful.lt (m.mul x.high x.safety)) then .holds",
        finder: Finder::Lean,
        check: "Machine.decide_safe",
    },
    Fault {
        mistake: "a range that crosses the limit holds",
        file: DECISION,
        old: "if r.high * s.times < l.careful then .holds",
        new: "if r.low * s.times < l.careful then .holds",
        finder: Finder::Lean,
        check: "decide_right",
    },
    Fault {
        mistake: "a revision that only one side names is overlooked",
        file: EVIDENCE,
        old: "  | .unsaid, .unsaid => true\n",
        new: "  | .unsaid, _ | _, .unsaid => true\n",
        finder: Finder::Lean,
        check: "Said.agrees_iff",
    },
    Fault {
        mistake: "values of the line stand for a color with fibers in it",
        file: EVIDENCE,
        old: "  | .line, .color _ => true\n",
        new: "  | .line, _ => true\n",
        finder: Finder::Lean,
        check: "Tested.carries_cases",
    },
    Fault {
        mistake: "an average without a spread carries an answer",
        file: EVIDENCE,
        old: "  | .average a => ⟨none, some a⟩",
        new: "  | .average a => ⟨some (a / (3 / 2)), some a⟩",
        finder: Finder::Lean,
        check: "average_alone_is_no_careful_end",
    },
    Fault {
        mistake: "the spread is not taken off",
        file: EVIDENCE,
        old: "  | .spread a d => min (a / (3 / 2)) (a - 3 * d)",
        new: "  | .spread a _ => a / (3 / 2)",
        finder: Finder::Lean,
        check: "spread_careful",
    },
    Fault {
        mistake: "evidence against a part is set aside because nobody says how warm it was",
        file: EVIDENCE,
        old: "| some t => t ≤ q.warmest | none => true)",
        new: "| some t => t ≤ q.warmest | none => false)",
        finder: Finder::Lean,
        check: "Bars.set_aside",
    },
    Fault {
        mistake: "nothing to look at holds",
        file: TOGETHER,
        old: "  | [] => .notSupported\n",
        new: "  | [] => .holds\n",
        finder: Finder::Lean,
        check: "verdictOf_holds",
    },
    Fault {
        mistake: "a shorter test counts",
        file: TIME,
        old: "((tests.filter (hours ≤ ·.hours)).map (·.carried)).max?",
        new: "((tests.filter (·.hours ≤ hours)).map (·.carried)).max?",
        finder: Finder::Lean,
        check: "carriedFor_some",
    },
    Fault {
        mistake: "the first old failure: an average is an upper bound",
        file: AVERAGE,
        old: "sum cells (fun c => c.volume * c.strain) ≤ largest * sum cells (·.volume) := by",
        new: "largest * sum cells (·.volume) ≤ sum cells (fun c => c.volume * c.strain) := by",
        finder: Finder::Lean,
        check: "average_below_largest",
    },
    Fault {
        mistake: "the second old failure: a face held on average has the true strain",
        file: AVERAGE,
        old: "k * (w0 - h0) < k * (v0 - g0) ∧ k * (v0 - g0) ≤ 2 * (k * (w0 - h0)) := by",
        new: "k * (v0 - g0) ≤ k * (w0 - h0) ∧ k * (v0 - g0) ≤ 2 * (k * (w0 - h0)) := by",
        finder: Finder::Lean,
        check: "average_hold_is_unsafe",
    },
    Fault {
        mistake: "balance alone gives the whole formula of a bent bar",
        file: SECTION,
        old: "    4 * moment ≤ most * (wide * height * height) := by",
        new: "    6 * moment ≤ most * (wide * height * height) := by",
        finder: Finder::Lean,
        check: "bend_floor",
    },
    Fault {
        mistake: "the last place of a list is not looked at",
        file: LISTS,
        old: "while i < places.len()\n",
        new: "while i + 1 < places.len()\n",
        finder: Finder::Verus,
        check: "highest",
    },
    Fault {
        mistake: "an empty list holds",
        file: LISTS,
        old: "unsupported || all.len() == 0",
        new: "unsupported",
        finder: Finder::Verus,
        check: "together",
    },
    Fault {
        mistake: "a bar that broke just when the time was over is skipped",
        file: LISTS,
        old: "if t.time <= time && t.stress < broke {",
        new: "if t.time < time && t.stress < broke {",
        finder: Finder::Verus,
        check: "carried",
    },
    Fault {
        mistake: "a bar that held picks the worst instead of the best",
        file: LISTS,
        old: "Some(h) => t.stress > h,",
        new: "Some(h) => t.stress < h,",
        finder: Finder::Verus,
        check: "carried",
    },
    Fault {
        mistake: "carried returns zero instead of the best qualifying test",
        file: LISTS,
        old: "let m = if h < broke { h } else { broke };",
        new: "let m = 0;",
        finder: Finder::Verus,
        check: "carried",
    },
    Fault {
        mistake: "a bar that broke just when the time was over is overlooked, in the model",
        file: AGAINST,
        old: "t.broke && t.againstAnyWarmth q && t.hours ≤ asked",
        new: "t.broke && t.againstAnyWarmth q && t.hours < asked",
        finder: Finder::Lean,
        check: "broke_at_that_very_time",
    },
    Fault {
        mistake: "a bar that broke counts as one that held",
        file: AGAINST,
        old: "!t.broke && t.gaps q = []",
        new: "t.gaps q = []",
        finder: Finder::Lean,
        check: "against_never_held",
    },
    Fault {
        mistake: "evidence against a part does not reach the careful end",
        file: AGAINST,
        old: "(e.filter (·.against q (asked.getD 0))).map (·.cap)).min?",
        new: "(e.filter (·.fits q)).map (·.cap)).min?",
        finder: Finder::Lean,
        check: "below_lowestEnd",
    },
    Fault {
        mistake: "a bar that broke stands for one that carried its load",
        file: LISTS,
        old: "    !t.broke && t.time >= time",
        new: "    t.time >= time",
        finder: Finder::Verus,
        check: "a_broken_bar_never_helps",
    },
    Fault {
        mistake: "bars that nobody calls damp stand for a damp part",
        file: EVIDENCE,
        old: "(if q.damp = true ∧ m.water ≠ .said .damp then",
        new: "(if q.damp = true ∧ m.water = .said .dry then",
        finder: Finder::Lean,
        check: "Bars.carries_of_no_gap",
    },
    Fault {
        mistake: "a value that nobody could confirm carries an answer",
        file: EVIDENCE,
        old: "(if m.confirmed then [] else [.unconfirmed])",
        new: "(if m.confirmed then [] else [])",
        finder: Finder::Lean,
        check: "Bars.carries_of_no_gap",
    },
    Fault {
        mistake: "a pull of which nobody says how it lay is set aside",
        file: EVIDENCE,
        old: "| .said d => d.rank ≤ q.direction.rank | _ => true)\n    &&",
        new: "| .said d => d.rank ≤ q.direction.rank | .inLayers => true | .unsaid => false)\n    &&",
        finder: Finder::Lean,
        check: "Bars.set_aside",
    },
    Fault {
        mistake: "a value that nobody could confirm is set aside by what it says about itself",
        file: EVIDENCE,
        old: "&& (!m.confirmed || ((match",
        new: "&& (false || ((match",
        finder: Finder::Lean,
        check: "Bars.set_aside",
    },
    Fault {
        mistake: "a pull of which nobody says how it lay stands in for crossed lines",
        file: STAND_IN,
        old: "(m.direction = .inLayers || m.direction",
        new: "(m.direction = .inLayers || m.direction = .unsaid || m.direction",
        finder: Finder::Lean,
        check: "doubtful_only_lowers",
    },
    Fault {
        mistake: "a value with lines that nobody describes counts more than the layers",
        file: STAND_IN,
        old: ".foldl min a",
        new: ".foldl max a",
        finder: Finder::Lean,
        check: "standIn_lowest",
    },
    Fault {
        mistake: "the best test of any way of printing counts for each",
        file: WAYS,
        old: "e.filter fun r => !r.held q h || r.bars.way = w",
        new: "e.filter fun r => !r.held q h || r.bars.way = r.bars.way",
        finder: Finder::Lean,
        check: "named_has_its_own",
    },
    Fault {
        mistake: "a way of printing without a test is passed over",
        file: WAYS,
        old: "    | _, _ => none\n",
        new: "    | some a, none => some a\n    | none, b => b\n",
        finder: Finder::Lean,
        check: "lowestOf_some",
    },
    Fault {
        mistake: "a bar that broke is set aside, as nobody says how fast it was printed",
        file: WAYS,
        old: "t.broke && t.way.clashes w",
        new: "t.broke && t.way ≠ w",
        finder: Finder::Lean,
        check: "broken_in_another_way",
    },
    Fault {
        mistake: "what stands in for unnamed lines overlooks the ways of printing",
        file: STAND_IN,
        old: "    (limitEnd e q.across asked way).map",
        new: "    (lowestEnd e q.across asked).map",
        finder: Finder::Lean,
        check: "standIn_lowest",
    },
    Fault {
        mistake: "an answer says no ways of printing where the layers stand in",
        file: STAND_IN,
        old: "  let of := if e.any (·.fits q) then q else q.across\n",
        new: "  let of := q\n",
        finder: Finder::Lean,
        check: "covered_never_empty",
    },
    Fault {
        mistake: "the first old failure in the program: the sides of a groove are glued",
        file: SOLVE,
        old: "self.answer_with(EFFORT, Mistakes::default())",
        new: "self.answer_with(EFFORT, Mistakes { is_glued: true, ..Mistakes::default() })",
        finder: Finder::Ties,
        check: "a_narrow_groove_is_not_glued",
    },
    Fault {
        mistake: "a web is taken for stronger than its bending",
        file: SECTION,
        old: "(six : 6 * sixth = height * height) (hs",
        new: "(six : 5 * sixth = height * height) (hs",
        finder: Finder::Lean,
        check: "web_floor",
    },
    Fault {
        mistake: "a source that is silent about annealing is taken for one that says there was none",
        file: EVIDENCE,
        old: "(if m.treatment = .said q.treatment then [] else [.treatment])",
        new: "(if m.treatment = .said q.treatment ∨ m.treatment = .unsaid then [] else [.treatment])",
        finder: Finder::Lean,
        check: "Bars.carries_of_no_gap",
    },
    Fault {
        mistake: "a pull beside a bending counts twice",
        file: SECTION,
        old: "    pull * height + 6 * moment ≤",
        new: "    2 * (pull * height) + 6 * moment ≤",
        finder: Finder::Lean,
        check: "web_floor_with_pull",
    },
    Fault {
        mistake: "bars that were molded count",
        file: LIMIT,
        old: "Known::Is(Specimen::Molded | Specimen::Bulk) | Known::NotSaid => {",
        new: "Known::Is(Specimen::Molded) => {}\n            Known::Is(Specimen::Bulk) | Known::NotSaid => {",
        finder: Finder::Ties,
        check: "only_what_fits_in_every_respect_is_a_limit",
    },
    Fault {
        mistake: "another product counts",
        file: LIMIT,
        old: "return w.is(Worth::NOTHING, Unfit::OtherProduct(name.clone()));",
        new: "return drop(name.clone());",
        finder: Finder::Ties,
        check: "only_what_fits_in_every_respect_is_a_limit",
    },
    Fault {
        mistake: "a temperature that nobody names counts",
        file: LIMIT,
        old: "Known::NotSaid => w.is(Worth::UNKNOWN, too_cold(tested)),",
        new: "Known::NotSaid => {}",
        finder: Finder::Ties,
        check: "only_what_fits_in_every_respect_is_a_limit",
    },
    Fault {
        mistake: "a treatment that nobody names counts",
        file: LIMIT,
        old: "if w.of.treated != Known::Is(service.treated.clone()) {",
        new: "if w.of.treated.said().is_some_and(|t| *t != service.treated) {",
        finder: Finder::Ties,
        check: "only_what_fits_in_every_respect_is_a_limit",
    },
    Fault {
        mistake: "a value that nobody found in its source counts",
        file: LIMIT,
        old: "return Some((Worth::UNKNOWN, Some(Unfit::NotFound)));",
        new: "return Some((Worth::SAME, None));",
        finder: Finder::Ties,
        check: "only_what_fits_in_every_respect_is_a_limit",
    },
    Fault {
        mistake: "a grade that only the source names counts",
        file: LIMIT,
        old: "if !is_same_name(&product.grade, grade) {",
        new: "if product.grade.said().is_some() && !is_same_name(&product.grade, grade) {",
        finder: Finder::Ties,
        check: "only_what_fits_in_every_respect_is_a_limit",
    },
    Fault {
        mistake: "a pull that nobody describes counts for one across the layers",
        file: LIMIT,
        old: "(Self::AcrossLayers, Pulled::AcrossLayers) => return Some((Worth::SAME, None)),",
        new: "(Self::AcrossLayers, Pulled::AcrossLayers | Pulled::InLayers(_)) => return Some((Worth::SAME, None)),",
        finder: Finder::Ties,
        check: "only_what_fits_in_every_respect_is_a_limit",
    },
    Fault {
        mistake: "a load that stays is judged by what bars take at once",
        file: LIMIT,
        old: "if let Lasts::For(_) = service.lasts {",
        new: "if let (Lasts::For(_), false) = (service.lasts, self.measurements().len() == 1) {",
        finder: Finder::Ties,
        check: "a_moment_says_nothing_about_a_load_that_stays",
    },
    Fault {
        mistake: "a creep test counts for longer than it took",
        file: LIMIT,
        old: "} else if test.time.get() < asked.get() {",
        new: "} else if test.time.get() * 1.01 < asked.get() {",
        finder: Finder::Ties,
        check: "a_load_that_stays_gets_what_the_best_test_carried",
    },
    Fault {
        mistake: "a bar that broke in time is overlooked",
        file: LIMIT,
        old: "broke = Some(broke.map_or(stress, |least| least.min(stress)));",
        new: "broke = Some(broke.unwrap_or(f64::INFINITY)).filter(|_| stress > 0.0);",
        finder: Finder::Ties,
        check: "a_bar_that_broke_in_the_asked_time_counts",
    },
    Fault {
        mistake: "a bar that broke raises what the others carried",
        file: LIMIT,
        old: "let mut least = broke.unwrap_or(f64::INFINITY);\n        for (test, _) in &held {\n            least = least.min(test.stress.get().in_mpa());\n        }\n",
        new: "let mut least = f64::INFINITY;\n        for (test, _) in &held {\n            least = least.min(test.stress.get().in_mpa());\n        }\n        least = least.max(broke.unwrap_or(0.0));\n",
        finder: Finder::Ties,
        check: "evidence_against_never_raises_the_careful_end",
    },
    Fault {
        mistake: "a bar that broke just when the time was over is overlooked",
        file: LIMIT,
        old: "if test.time.get() > asked.get() {",
        new: "if test.time.get() >= asked.get() {",
        finder: Finder::Ties,
        check: "evidence_against_caps_the_careful_end",
    },
    Fault {
        mistake: "evidence from the cold is set aside",
        file: LIMIT,
        old: "w.is(Worth::BETTER, too_cold(tested))",
        new: "w.is(Worth::NOTHING, too_cold(tested))",
        finder: Finder::Ties,
        check: "evidence_against_caps_the_careful_end",
    },
    Fault {
        mistake: "evidence is set aside because nobody says how warm it was",
        file: LIMIT,
        old: "w.is(Worth::UNKNOWN, too_cold(tested))",
        new: "w.is(Worth::NOTHING, too_cold(tested))",
        finder: Finder::Ties,
        check: "evidence_against_caps_the_careful_end",
    },
    Fault {
        mistake: "the best test of any way of printing counts",
        file: LIMIT,
        old: "ways.iter().position(|(way, _)| *way == own)",
        new: "ways.iter().position(|(way, _)| *way == own || true)",
        finder: Finder::Ties,
        check: "the_lowest_of_the_ways_counts_and_the_best_within_one",
    },
    Fault {
        mistake: "a way of printing without a test is passed over by the program",
        file: LIMIT,
        old: "ways.iter().map(|(_, best)| *best).collect();",
        new: "Some(ways.iter().filter_map(|(_, best)| *best).collect());",
        finder: Finder::Ties,
        check: "a_way_without_a_test_that_lasted_is_a_gap",
    },
    Fault {
        mistake: "two thirds of an average are rounded up",
        file: CAREFUL,
        old: "(average / SCATTER).next_down()",
        new: "average / SCATTER",
        finder: Finder::Kani,
        check: "two_thirds_are_never_rounded_up",
    },
    Fault {
        mistake: "the upper stiffness has no end",
        file: CAREFUL,
        old: ".next_up().min(f64::MAX)",
        new: ".next_up()",
        finder: Finder::Kani,
        check: "three_halves_are_never_rounded_down",
    },
    Fault {
        mistake: "stiffest_end overlooks an odd ± (NaN) instead of returning infinity",
        file: CAREFUL,
        old: "        if !is_spread {\n            return f64::INFINITY;\n        }",
        new: "        if deviation < 0.0 {\n            return f64::INFINITY;\n        }",
        finder: Finder::Kani,
        check: "a_stiffest_end_is_at_least_all_that_is_told",
    },
    Fault {
        mistake: "stiffest_end takes only one spread instead of three",
        file: CAREFUL,
        old: "end = end.max((average + (SPREADS * deviation).next_up()).next_up());",
        new: "end = end.max((average + deviation.next_up()).next_up());",
        finder: Finder::Kani,
        check: "a_stiffest_end_keeps_three_spreads",
    },
    Fault {
        mistake: "stiffest_end lowers the ceiling to the strongest bar instead of raising it",
        file: CAREFUL,
        old: "end = end.max(strongest);",
        new: "end = end.min(strongest);",
        finder: Finder::Kani,
        check: "a_stiffest_end_is_at_least_all_that_is_told",
    },
    Fault {
        mistake: "the weakest bar raises the careful end",
        file: CAREFUL,
        old: "end = end.min(weakest);",
        new: "end = end.max(weakest);",
        finder: Finder::Kani,
        check: "a_careful_end_is_below_all_that_is_told",
    },
    Fault {
        mistake: "only one spread is taken from the average",
        file: CAREFUL,
        old: "average - (SPREADS * deviation).next_up()",
        new: "average - deviation.next_up()",
        finder: Finder::Kani,
        check: "a_careful_end_keeps_three_spreads",
    },
    Fault {
        mistake: "evidence that only counts against a part is overlooked",
        file: CAREFUL,
        old: "if worth.is_floor || worth.is_against {",
        new: "if worth.is_floor {",
        finder: Finder::Kani,
        check: "all_that_counts_caps_the_end",
    },
    Fault {
        mistake: "evidence against a part makes a limit where there was none",
        file: CAREFUL,
        old: "has_floor |= worth.is_floor;",
        new: "has_floor |= worth.is_floor || worth.is_against;",
        finder: Finder::Kani,
        check: "evidence_against_only_lowers",
    },
    Fault {
        mistake: "a test that fits in one way carries in all",
        file: CAREFUL,
        old: "self.is_floor && other.is_floor,",
        new: "self.is_floor || other.is_floor,",
        finder: Finder::Kani,
        check: "differences_never_help",
    },
    Fault {
        mistake: "the ends of an average are swapped",
        file: CAREFUL,
        old: "([of(low).next_down(), of(high).next_up()], weakest, count)",
        new: "([of(high).next_up(), of(low).next_down()], weakest, count)",
        finder: Finder::Kani,
        check: "an_average_lies_between_its_ends",
    },
    Fault {
        mistake: "a limit without a floor tells what holds",
        file: DECIDE,
        old: "Self::Stands(Standing::Below) => Self::Stands(Standing::Crosses),",
        new: "Self::Stands(Standing::Below) => Self::Stands(Standing::Below),",
        finder: Finder::Kani,
        check: "without_a_floor_nothing_is_below",
    },
    Fault {
        mistake: "a pull that nobody describes is passed over",
        file: LIMIT,
        old: "return Some((Worth::UNKNOWN, Some(Unfit::NoDirection))),",
        new: "return None,",
        finder: Finder::Ties,
        check: "evidence_against_caps_the_careful_end",
    },
    Fault {
        mistake: "a value that nobody found in its source is passed over",
        file: LIMIT,
        old: "return Some((Worth::UNKNOWN, Some(Unfit::NotFound)));",
        new: "return None;",
        finder: Finder::Ties,
        check: "evidence_against_caps_the_careful_end",
    },
    Fault {
        mistake: "a load that stays does not say which ways of printing were tested",
        file: LIMIT,
        old: "known.assume(Assumption::TestedWays(ways));",
        new: "known.assume(Assumption::TestedWays(Vec::clone(&ways).split_off(ways.len())));",
        finder: Finder::Ties,
        check: "evidence_against_caps_the_careful_end",
    },
    Fault {
        mistake: "bars with their lines along the pull stand for crossed lines",
        file: LIMIT,
        old: "careful: any.careful.min(across.careful),",
        new: "careful: any.careful,",
        finder: Finder::Ties,
        check: "lines_that_nobody_names_count_as_the_layers_do",
    },
    Fault {
        mistake: "a bar that broke is set aside, as its test was warmer than the part gets",
        file: AGAINST,
        old: "t.broke && t.againstAnyWarmth q",
        new: "t.broke && t.against q",
        finder: Finder::Lean,
        check: "broken_counts_like_held",
    },
    Fault {
        mistake: "a setting that one way does not name makes it another one, also for pulls",
        file: WAYS,
        old: "!r.held q h || m.way.clashes r.bars.way",
        new: "!r.held q h || m.way ≠ r.bars.way",
        finder: Finder::Lean,
        check: "ways_of_pulls",
    },
    Fault {
        mistake: "two bars show a spread",
        file: SPREAD,
        old: "if t.count < 3 then",
        new: "if t.count < 2 then",
        finder: Finder::Lean,
        check: "few_bars_carry_nothing",
    },
    Fault {
        mistake: "a ± that nobody explains is taken for the spread of the bars",
        file: SPREAD,
        old: ".spread t.average (t.plusMinus * root)",
        new: ".spread t.average t.plusMinus",
        finder: Finder::Lean,
        check: "unsaid_holds_in_both",
    },
    Fault {
        mistake: "a `±` that is no number is left out without a word",
        file: CAREFUL,
        old: "        if !is_spread {\n            return f64::NEG_INFINITY;\n        }",
        new: "        if deviation < 0.0 {\n            return f64::NEG_INFINITY;\n        }",
        finder: Finder::Kani,
        check: "an_odd_spread_is_no_careful_end",
    },
    Fault {
        mistake: "the spread behind an error is rounded to the nearest number",
        file: CAREFUL,
        old: "let times = f64::from(bars.max(1)).sqrt().next_up();\n    (error * times).next_up()",
        new: "let times = f64::from(bars.max(1)).sqrt();\n    error * times",
        finder: Finder::Kani,
        check: "a_spread_behind_an_error_is_never_rounded_down",
    },
    Fault {
        mistake: "a `±` that nobody explains is taken for the spread of the bars, in the program",
        file: LIMIT,
        old: "Some((by.max(spread_behind(by, count)), Some(assumption)))",
        new: "Some((by.min(spread_behind(by, count)), Some(assumption)))",
        finder: Finder::Ties,
        check: "a_spread_that_nobody_explains_counts_in_the_worse_reading",
    },
    Fault {
        mistake: "bars in the layers are passed over for a pull across them",
        file: LIMIT,
        old: "return Some((Worth::BETTER, Some(Unfit::InLayers)));",
        new: "return None;",
        finder: Finder::Ties,
        check: "what_does_not_fit_still_counts_against_a_part",
    },
    Fault {
        mistake: "a way that is only known from pulls is passed over",
        file: LIMIT,
        old: "&& !held.iter().any(is_tested) {",
        new: "&& !held.iter().any(is_tested) && held.is_empty() {",
        finder: Finder::Ties,
        check: "a_way_that_is_known_from_pulls_needs_a_test_too",
    },
    Fault {
        mistake: "a way named by an unconfirmed source is overlooked under a load that stays",
        file: LIMIT,
        old: "let is_open = w.worth.is_against && !settings.is_other_way(&service.way);",
        new: "let is_open = is_found(m) && w.worth.is_against && !settings.is_other_way(&service.way);",
        finder: Finder::Ties,
        check: "a_way_named_by_any_weak_source_is_a_gap",
    },
    Fault {
        mistake: "a wide spread reaching zero beside a good result does not add a gap",
        file: LIMIT,
        old: "if !nothing.is_empty() {",
        new: "if false && !nothing.is_empty() {",
        finder: Finder::Ties,
        check: "a_wide_spread_that_reaches_zero_carries_nothing",
    },
    Fault {
        mistake: "combining two findings keeps the better one instead of the worse",
        file: DECIDE,
        old: "if bad(self) < bad(other) { other } else { self }",
        new: "if bad(self) > bad(other) { other } else { self }",
        finder: Finder::Kani,
        check: "finding_and_never_helps_or_hides_failure",
    },
    Fault {
        mistake: "a limit whose careful end is zero-like is not marked as nothing",
        file: DECIDE,
        old: "self.careful <= f64::MIN_POSITIVE",
        new: "self.careful < 0.0",
        finder: Finder::Kani,
        check: "a_limit_that_is_nothing_never_holds",
    },
    Fault {
        mistake: "a dropped range falls through to Holds instead of NotClear",
        file: DECIDE,
        old: "    } else {\n        Verdict::NotClear\n    }",
        new: "    } else {\n        Verdict::Holds\n    }",
        finder: Finder::Kani,
        check: "a_failed_net_never_holds_or_fails",
    },
    Fault {
        mistake: "sharp inner edges across layers use the in-layer distance instead of a hundredth",
        file: WORST,
        old: "Self::Layers(_) | Self::LayersInAnyWay => EVENS_ACROSS,",
        new: "Self::Layers(_) | Self::LayersInAnyWay => EVENS,",
        finder: Finder::Ties,
        check: "roundings_and_sharp_edges_match_the_model_rules",
    },
    Fault {
        mistake: "in-layer evening distance is ten times too wide",
        file: WORST,
        old: "Self::Lines | Self::Walls { .. } => EVENS,",
        new: "Self::Lines | Self::Walls { .. } => 10.0 * EVENS,",
        finder: Finder::Ties,
        check: "roundings_and_sharp_edges_match_the_model_rules",
    },
    Fault {
        mistake: "a Williams power entry in POWERS changes silently",
        file: RISE,
        old: "(45.0, 0.3264),",
        new: "(45.0, 0.10),",
        finder: Finder::Ties,
        check: "modeled_functions_match_their_stamps",
    },
    Fault {
        mistake: "the 24 uniform directions are dropped from compressed section tensile equilibrium",
        file: SECTION_RS,
        old: "for n in 0..TURNS {",
        new: "for n in 0..0 {",
        finder: Finder::Ties,
        check: "a_compressed_column_under_biaxial_bending_checks_uniform_directions",
    },
    Fault {
        mistake: "a rounding is not capped by its sharp twin",
        file: RISE,
        old: "        let raw = if is_through {\n            (round / line).min(edge / own)\n        } else {\n            round.min(edge * far) / line\n        };",
        new: "        let raw = round / line;",
        finder: Finder::Ties,
        check: "roundings_and_sharp_edges_match_the_model_rules",
    },
    Fault {
        mistake: "the held-face rim rise is dropped (set to 1.0)",
        file: RISE,
        old: "fn held_times(long: f64) -> f64 {\n    beside(HELD, long, EVENS).max(1.0)\n}",
        new: "fn held_times(_long: f64) -> f64 {\n    1.0\n}",
        finder: Finder::Ties,
        check: "a_held_face_rim_never_makes_a_part_fail_early",
    },
    Fault {
        mistake: "wall-line pull uses a section normal and can produce Fails",
        file: SECTION_RS,
        old: "Asks::Walls { .. } => Vec::new(),",
        new: "Asks::Walls { .. } => self.axes.to_vec(),",
        finder: Finder::Ties,
        check: "wall_line_pull_and_unknown_stacking_never_fail",
    },
    Fault {
        mistake: "unknown stacking uses section normals and can produce Fails",
        file: SECTION_RS,
        old: "Asks::LayersInAnyWay => Vec::new(),",
        new: "Asks::LayersInAnyWay => self.axes.to_vec(),",
        finder: Finder::Ties,
        check: "wall_line_pull_and_unknown_stacking_never_fail",
    },
    Fault {
        mistake: "the cut-balance net is not asked",
        file: NARROW,
        old: "is_held && (setup.mistakes.trusts_sums || f.is_told && f.peaks[0].range.high() >= least)",
        new: "is_held",
        finder: Finder::Crate,
        check: "a_deep_narrow_groove_is_not_glued",
    },
    Fault {
        mistake: "cuts between surface corners are skipped (missing narrow grooves)",
        file: BALANCE,
        old: "own.map(|(gap, from)| from + gap / 2.0).collect()",
        new: "Vec::new()",
        finder: Finder::Crate,
        check: "a_deep_narrow_groove_is_not_glued",
    },
    Fault {
        mistake: "the cut-balance floor is halved",
        file: BALANCE,
        old: "most = most.max(Cut::new(s, way, at).least(&own));",
        new: "most = most.max(0.5 * Cut::new(s, way, at).least(&own));",
        finder: Finder::Crate,
        check: "an_arm_takes_at_least_two_thirds_of_the_formula",
    },
    Fault {
        mistake: "the held-face net is not asked",
        file: NARROW,
        old: "let is_held = setup.mistakes.trusts_held_faces || stage.held_share(setup) <= HELD;",
        new: "let is_held = true;",
        finder: Finder::Crate,
        check: "a_face_that_moves_is_not_held",
    },
    Fault {
        mistake: "held faces are always held only on average",
        file: STAGE,
        old: "setup.mistakes.holds_on_average,\n                );",
        new: "true,\n                );",
        finder: Finder::Crate,
        check: "a_held_face_is_held_at_every_spot",
    },
    Fault {
        mistake: "held faces are held on one spot of the face only",
        file: STAGE,
        old: "for d in dots {\n        add(counts(d.shares), std::slice::from_ref(d));\n    }",
        new: "for d in dots.iter().take(1) {\n        add(counts(d.shares), std::slice::from_ref(d));\n    }",
        finder: Finder::Crate,
        check: "a_held_face_is_held_at_every_spot",
    },
    Fault {
        mistake: "a uniform weak hold lets a pulled face shift rigidly, caught by production held_share",
        file: STAGE,
        old: "let hold = |f: &Frame| HOLD / size_of(f.volume);",
        new: "let hold = |_: &Frame| 0.005;",
        finder: Finder::Ties,
        check: "a_uniformly_pulled_bar_is_held_against_rigid_shift",
    },
    Fault {
        mistake: "Bent::hull keeps only the first range (dropping stiffer filled bound)",
        file: NARROW,
        old: "        Self {\n            peaks: self.peaks.iter().zip(&other.peaks).map(peak).collect(),\n            is_told: self.is_told && other.is_told,\n            moves: self.moves.hull(other.moves),\n            work: self.work.hull(other.work),\n            turns: self.turns.hull(other.turns),\n            stays_at: self.stays_at.hull(other.stays_at),\n        }",
        new: "        let _ = peak;\n        self.clone()",
        finder: Finder::Ties,
        check: "a_partially_filled_bar_hulls_hollow_and_filled_ranges",
    },
    Fault {
        mistake: "Bent::hull keeps only the second range (dropping higher hollow bound)",
        file: NARROW,
        old: "        Self {\n            peaks: self.peaks.iter().zip(&other.peaks).map(peak).collect(),\n            is_told: self.is_told && other.is_told,\n            moves: self.moves.hull(other.moves),\n            work: self.work.hull(other.work),\n            turns: self.turns.hull(other.turns),\n            stays_at: self.stays_at.hull(other.stays_at),\n        }",
        new: "        let _ = peak;\n        other.clone()",
        finder: Finder::Ties,
        check: "a_partially_filled_bar_hulls_hollow_and_filled_ranges",
    },
    Fault {
        mistake: "precomputed Shares::times drops the SLACK_LN crease margin",
        file: RISE,
        old: "let round = near.unwrap_or(f) * feruscad_trig::exp(below.max(0.0) + lone * SLACK_LN);",
        new: "let round = near.unwrap_or(f) * feruscad_trig::exp(below.max(0.0));",
        finder: Finder::Crate,
        check: "shares_give_the_same_times",
    },
    Fault {
        mistake: "excess treats every small inward turn as flank-explained smooth curve",
        file: RISE,
        old: "(own - a.explains(b.dense) - b.explains(a.dense)).clamp(0.0, own)",
        new: "0.0",
        finder: Finder::Crate,
        check: "curved_flank_valleys_and_small_kinks_keep_peak",
    },
    Fault {
        mistake: "compressed asymmetric sections skip the one-sided tensile equilibrium bound",
        file: SECTION_RS,
        old: "if self.pull < -1e-6 * bend_most {",
        new: "if false && self.pull < -1e-6 * bend_most {",
        finder: Finder::Crate,
        check: "a_compressed_asymmetric_t_section_has_no_proven_tension",
    },
    Fault {
        mistake: "one-sided tensile equilibrium bound flips the sign of compression",
        file: SECTION,
        old: "sum cut (fun s => s.area * s.stress * s.place) + (-w_min) * sum cut (fun s => s.area * s.stress)",
        new: "sum cut (fun s => s.area * s.stress * s.place) - (-w_min) * sum cut (fun s => s.area * s.stress)",
        finder: Finder::Lean,
        check: "one_sided_tensile_floor",
    },
    Fault {
        mistake: "the cut net ignores the balance floor in the model",
        file: NET,
        old: "if told && floor ≤ r.high then some r else none",
        new: "if told then some r else none",
        finder: Finder::Lean,
        check: "cutNet_holds_above_floor",
    },
    Fault {
        mistake: "the held-face net reads only differences within the face in the model",
        file: NET,
        old: "heldMoves.all fun m => m ≤ share * partMax",
        new: "diffOnlyNet heldMoves partMax share",
        finder: Finder::Lean,
        check: "heldNet_checks_every_spot",
    },
    Fault {
        mistake: "unconfirmed sources are skipped when collecting print ways in the model",
        file: WAYS,
        old: "(r.bars.product.fits q.product && r.bars.way ≠ .unsaid && r.opens e q h)",
        new: "(r.bars.confirmed && r.bars.product.fits q.product && r.bars.way ≠ .unsaid && r.opens e q h)",
        finder: Finder::Lean,
        check: "any_source_way_is_a_gap",
    },
];

/// A pair of edits showing that a production net catches a planted failure mode (`setup`) and that
/// weakening the net (`old` -> `new`) blinds it so the same failure mode slips back through
struct NetContrast {
    mistake: &'static str,
    file: &'static str,
    setup_old: &'static str,
    setup_new: &'static str,
    old: &'static str,
    new: &'static str,
    finder: Finder,
    check: &'static str,
}

const CONTRASTS: &[NetContrast] = &[
    NetContrast {
        mistake: "held_share measuring only within-face spread (max - min) misses a rigid shift",
        file: STAGE,
        setup_old: "let hold = |f: &Frame| HOLD / size_of(f.volume);",
        setup_new: "let hold = |_: &Frame| 0.005;",
        old: "        let most = dots.map(|d| self.move_at(d.bit, d.shares).len());\n        most.fold(0.0, f64::max) / self.farthest().max(f64::MIN_POSITIVE)",
        new: "        let (low, high) = dots\n            .map(|d| self.move_at(d.bit, d.shares).len())\n            .fold((f64::INFINITY, 0.0_f64), |(lo, hi), m| (lo.min(m), hi.max(m)));\n        (high - low).max(0.0) / self.farthest().max(f64::MIN_POSITIVE)",
        finder: Finder::Ties,
        check: "a_uniformly_pulled_bar_is_held_against_rigid_shift",
    },
    NetContrast {
        mistake: "skipping a net-rejected lattice turn (Ok(None) => None) lets later turns slip through to Holds",
        file: SOLVE,
        setup_old: "let one = match bend(&setup, &near, &self.measures(&setup.skin), effort, is_clear) {",
        setup_new: "let one = match if number == 0 { Ok(None) } else { bend(&setup, &near, &self.measures(&setup.skin), effort, is_clear) } {",
        old: "Ok(None) | Err(Trouble::Unsettled) => return Err(Stop::NoRange),",
        new: "Ok(None) => None,\n                    Err(Trouble::Unsettled) => return Err(Stop::NoRange),",
        finder: Finder::Ties,
        check: "a_uniformly_pulled_bar_is_held_against_rigid_shift",
    },
];

/// Copies a folder without what builds and other checkouts leave in it
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if ["target", ".lake", ".git", "_scratch", "node_modules"]
            .iter()
            .any(|skip| name == *skip)
        {
            continue;
        }
        let (from, to) = (entry.path(), to.join(name));
        if from.is_dir() {
            copy(&from, &to)?;
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// The output of a check, and whether it passed
struct Outcome {
    passed: bool,
    text: String,
}

fn run(root: &Path, finder: Finder, check: Option<&str>) -> std::io::Result<Outcome> {
    let proofs = root.join("proofs/strength");
    let mut command = match finder {
        Finder::Kani => {
            let mut c = Command::new("cargo");
            c.current_dir(root).args([
                "kani",
                "-p",
                "feruscad-strength",
                "--output-format",
                "terse",
                // the solver brings code in assembly. A proof that reached it would fail
                "-Z",
                "unstable-options",
                "--ignore-global-asm",
            ]);
            if let Some(check) = check {
                c.args(["--harness", check]);
            }
            c
        }
        Finder::Ties => {
            let mut c = Command::new("cargo");
            c.current_dir(proofs.join("tie"))
                .args(["test", "--locked", "--tests"]);
            c.args(check).args(["--", "--test-threads=2"]);
            c
        }
        Finder::Crate => {
            let mut c = Command::new("cargo");
            c.current_dir(root)
                .args(["test", "--locked", "-p", "feruscad-strength", "--lib"]);
            c.args(check).args(["--", "--test-threads=2"]);
            c
        }
        Finder::Lean => {
            let mut c = Command::new("lake");
            c.current_dir(proofs.join("lean"))
                .args(["build", "Strength"]);
            c
        }
        Finder::Verus => {
            let mut c = Command::new("verus");
            c.current_dir(proofs.join("verus"))
                .args(["--triggers-mode", "silent", "lists.rs"]);
            c
        }
    };
    let output = command.output()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok(Outcome {
        passed: output.status.success(),
        text,
    })
}

/// The line of the first error diagnostic lies between the named item and the next declaration
fn fails_in(source: &str, file: &str, name: &str, text: &str) -> bool {
    let short = Path::new(file)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(file);
    let lines: Vec<&str> = source.lines().collect();
    let is_start = |line: &str| {
        [
            "theorem ",
            "def ",
            "structure ",
            "inductive ",
            "pub fn ",
            "pub proof fn ",
            "pub open spec fn ",
            "open spec fn ",
            "spec fn ",
        ]
        .iter()
        .any(|s| line.starts_with(s))
    };
    let is_named = |line: &str| {
        is_start(line)
            && line
                .split(|c: char| c.is_whitespace() || c == '(' || c == ':')
                .any(|word| word == name)
    };
    let Some(start) = lines.iter().position(|line| is_named(line)) else {
        return false;
    };
    let after = lines[start + 1..].iter().position(|line| is_start(line));
    let end = after.map_or(lines.len(), |i| start + 1 + i);
    let mut in_error = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("error") {
            in_error = true;
        } else if trimmed.starts_with("warning") {
            in_error = false;
        }
        if !line.contains(short) {
            continue;
        }
        let is_error = line.contains("error:") || (in_error && !line.contains("warning:"));
        if !is_error {
            continue;
        }
        let mut parts = line.split(short).nth(1).unwrap_or("").split(':').skip(1);
        let number = parts.next().and_then(|n| n.trim().parse::<usize>().ok());
        if number.is_some_and(|n| n > start && n <= end) {
            return true;
        }
    }
    false
}

/// A theorem can lie in another file than the mistake, so all beside it are searched, as they are now
fn is_found(fault: &Fault, planted: &Path, outcome: &Outcome) -> std::io::Result<bool> {
    let text = &outcome.text;
    let fails_beside = || -> std::io::Result<bool> {
        for entry in fs::read_dir(planted.parent().unwrap_or(planted))? {
            let path = entry?.path();
            if path.is_file()
                && fails_in(
                    &fs::read_to_string(&path)?,
                    &path.to_string_lossy(),
                    fault.check,
                    text,
                )
            {
                return Ok(true);
            }
        }
        Ok(false)
    };
    Ok(!outcome.passed
        && match fault.finder {
            Finder::Kani => {
                text.contains(&format!(
                    "Verification failed for - proofs::{}",
                    fault.check
                )) && !text.contains("CBMC timed out")
            }
            Finder::Ties => text.contains(&format!("test {} ... FAILED", fault.check)),
            Finder::Crate => text.contains(&format!("{} ... FAILED", fault.check)),
            Finder::Lean | Finder::Verus => fails_beside()?,
        })
}

fn plant(work: &Path, finder: Finder, check: Option<&str>) -> std::io::Result<bool> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let root = work.join("workspace");
    copy(&here.canonicalize()?, &root)?;
    if !matches!(finder, Finder::Kani) {
        let clean = run(&root, finder, check)?;
        if !clean.passed {
            println!(
                "the copy does not pass before anything is planted\n{}",
                clean.text
            );
            return Ok(false);
        }
    }
    let is_wanted = |f: &&Fault| f.finder == finder && check.is_none_or(|c| c == f.check);
    let mut all_found = true;
    for fault in FAULTS.iter().filter(is_wanted) {
        let path = root.join(fault.file);
        let good = fs::read_to_string(&path)?;
        let count = good.matches(fault.old).count();
        if count != 1 {
            println!("STALE   {}: its text is there {count} times", fault.mistake);
            all_found = false;
            continue;
        }
        let bad = good.replace(fault.old, fault.new);
        fs::write(&path, bad)?;
        let outcome = run(&root, finder, Some(fault.check))?;
        let found = is_found(fault, &path, &outcome)?;
        fs::write(&path, &good)?;
        if found {
            println!("found   {} ({})", fault.mistake, fault.check);
        } else {
            println!(
                "MISSED  {} ({})\n{}",
                fault.mistake, fault.check, outcome.text
            );
            all_found = false;
        }
    }
    for contrast in CONTRASTS
        .iter()
        .filter(|c| c.finder == finder && check.is_none_or(|n| n == c.check))
    {
        let path = root.join(contrast.file);
        let good = fs::read_to_string(&path)?;
        let setup_count = good.matches(contrast.setup_old).count();
        let net_count = good.matches(contrast.old).count();
        if setup_count != 1 || net_count != 1 {
            println!(
                "STALE   {}: setup matched {setup_count}, net matched {net_count}",
                contrast.mistake
            );
            all_found = false;
            continue;
        }
        let with_setup = good.replace(contrast.setup_old, contrast.setup_new);
        fs::write(&path, &with_setup)?;
        let caught = run(&root, finder, Some(contrast.check))?;
        let blinded = with_setup.replace(contrast.old, contrast.new);
        fs::write(&path, blinded)?;
        let fooled = run(&root, finder, Some(contrast.check))?;
        fs::write(&path, &good)?;
        let expected_fail = match finder {
            Finder::Ties => format!("test {} ... FAILED", contrast.check),
            Finder::Crate => format!("{} ... FAILED", contrast.check),
            _ => String::new(),
        };
        let expected_pass = match finder {
            Finder::Ties => format!("test {} ... ok", contrast.check),
            Finder::Crate => format!("{} ... ok", contrast.check),
            _ => String::new(),
        };
        if !caught.passed
            && caught.text.contains(&expected_fail)
            && fooled.passed
            && fooled.text.contains(&expected_pass)
        {
            println!("found   {} ({})", contrast.mistake, contrast.check);
        } else {
            println!(
                "MISSED  {} ({})\n--- real net ---\n{}\n--- weakened net ---\n{}",
                contrast.mistake, contrast.check, caught.text, fooled.text
            );
            all_found = false;
        }
    }
    Ok(all_found)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (folder, finder, check) = match args.as_slice() {
        [folder, finder] => (folder, finder, None),
        [folder, finder, check] => (folder, finder, Some(check.as_str())),
        _ => {
            eprintln!("usage: faults FOLDER kani|ties|crate|lean|verus [CHECK]");
            return ExitCode::from(2);
        }
    };
    let finder = match finder.as_str() {
        "kani" => Finder::Kani,
        "ties" => Finder::Ties,
        "crate" => Finder::Crate,
        "lean" => Finder::Lean,
        "verus" => Finder::Verus,
        other => {
            eprintln!("no such finder: {other}");
            return ExitCode::from(2);
        }
    };
    // a name that finds nothing would otherwise look like a run without a miss
    if let Some(check) = check
        && !FAULTS
            .iter()
            .any(|f| f.finder == finder && f.check == check)
        && !CONTRASTS
            .iter()
            .any(|c| c.finder == finder && c.check == check)
    {
        eprintln!("no mistake is meant for {check}");
        return ExitCode::from(2);
    }
    let work = PathBuf::from(folder);
    if work.exists() {
        eprintln!("{folder} is there already, and nothing is written over");
        return ExitCode::from(2);
    }
    match plant(&work, finder, check) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fault_matches_once() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        for fault in FAULTS {
            let text = fs::read_to_string(root.join(fault.file)).expect(fault.file);
            let count = text.matches(fault.old).count();
            assert_eq!(
                count, 1,
                "stale fault {:?} in {}",
                fault.mistake, fault.file
            );
        }
        for contrast in CONTRASTS {
            let text = fs::read_to_string(root.join(contrast.file)).expect(contrast.file);
            assert_eq!(
                text.matches(contrast.setup_old).count(),
                1,
                "stale contrast setup {:?} in {}",
                contrast.mistake,
                contrast.file
            );
            assert_eq!(
                text.matches(contrast.old).count(),
                1,
                "stale contrast net {:?} in {}",
                contrast.mistake,
                contrast.file
            );
        }
    }
}
