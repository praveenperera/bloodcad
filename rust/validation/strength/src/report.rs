//! All that there is to say about a solver

use crate::answer::Word;
use crate::judge::{Fit, Judged, Truth};
use crate::words::percent;

/// How many cases of one number lie where
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tally {
    inside: usize,
    unsafe_ones: usize,
    too_careful: usize,
    small: usize,
    missing: usize,
    unknown: usize,
    worst_unsafe: f64,
    worst_careful: f64,
}

impl Tally {
    fn of(fits: impl Iterator<Item = Fit>) -> Self {
        let mut out = Self::default();
        for fit in fits {
            match fit {
                Fit::Missing => out.missing += 1,
                Fit::Unknown => out.unknown += 1,
                Fit::Small => out.small += 1,
                Fit::Inside { .. } => out.inside += 1,
                Fit::Unsafe { .. } => out.unsafe_ones += 1,
                Fit::TooCareful { .. } => out.too_careful += 1,
            }
            if let Some(off) = fit.off() {
                out.worst_unsafe = out.worst_unsafe.min(off);
                out.worst_careful = out.worst_careful.max(off);
            }
        }
        out
    }
    fn words(self) -> String {
        let asked = self.inside + self.unsafe_ones + self.too_careful;
        if asked == 0 {
            return "no numbers".into();
        }
        let unknown = if self.unknown > 0 {
            format!(", {} that the reference does not have", self.unknown)
        } else {
            String::new()
        };
        format!(
            "{} of {asked} ({}) within the range that the solver gives, {} unsafe, {} too careful. Its number is off by \
             {} at worst on the unsafe side and by {} on the other. {} too small to matter, {} missing{unknown}",
            self.inside,
            percent(self.inside as f64 / asked as f64),
            self.unsafe_ones,
            self.too_careful,
            percent(self.worst_unsafe),
            percent(self.worst_careful),
            self.small,
            self.missing
        )
    }
}

impl Judged {
    /// What is wrong with the answer, in words
    pub fn faults(&self) -> Vec<String> {
        let mut out = vec![];
        if self.is_wrong_hold() {
            out.push(
                "it says holds, and the part takes more than the careful end of the limit".into(),
            );
        }
        if self.is_wrong_fail() {
            out.push("it says fails, and the part takes less than bars bear on average".into());
        }
        if self.answer.word == Word::Broken {
            out.push(format!("it broke off: {}", self.answer.why));
        }
        if let Some(off) = self.below_balance {
            out.push(format!(
                "the high end of its strain is {} off what the balance of forces demands",
                percent(off)
            ));
        }
        for (name, fit) in [
            ("bending", self.way),
            ("strain along the layers", self.along),
            ("strain across the layers", self.across),
            ("the largest strain", self.most),
        ] {
            match fit {
                Fit::Unsafe { by, off } => out.push(format!(
                    "{name} is {} off, and its range ends {} short",
                    percent(off),
                    percent(by)
                )),
                Fit::TooCareful { by, off } => out.push(format!(
                    "{name} is {} off, and its range begins {} above",
                    percent(off),
                    percent(by)
                )),
                Fit::Missing | Fit::Unknown | Fit::Small | Fit::Inside { .. } => {}
            }
        }
        out
    }
}

/// What a solver does with all cases
pub fn report(all: &[Judged]) -> String {
    let mut out = String::new();
    for one in all.iter().filter(|one| !one.is_right()) {
        let mark = if one.is_wrong_hold() {
            "DANGER"
        } else {
            "wrong "
        };
        out += &format!("{mark} {}: {}\n", one.name, one.faults().join("; "));
    }
    for (name, pick) in [
        ("bending", (|one| one.way) as fn(&Judged) -> Fit),
        ("strain along the layers", |one| one.along),
        ("strain across the layers", |one| one.across),
        ("the largest strain", |one| one.most),
    ] {
        out += &format!("{name}: {}\n", Tally::of(all.iter().map(pick)).words());
    }
    out += "words            must hold  either  must not hold  must break\n";
    for word in Word::ALL {
        let count = |truth: Truth| {
            all.iter()
                .filter(|one| one.truth == truth && one.answer.word == word)
                .count()
        };
        out += &format!(
            "{:<15}{:>11}{:>8}{:>15}{:>12}\n",
            word.text(),
            count(Truth::MustHold),
            count(Truth::Either),
            count(Truth::MustNotHold),
            count(Truth::MustBreak)
        );
    }
    let count = |pick: &dyn Fn(&Judged) -> bool| all.iter().filter(|one| pick(one)).count();
    let clear = |one: &Judged| matches!(one.truth, Truth::MustHold | Truth::MustBreak);
    let is_bold = |one: &Judged| {
        let word = one.answer.word;
        (one.truth == Truth::MustHold && word == Word::Holds)
            || (one.truth == Truth::MustBreak && word == Word::Fails)
    };
    let (known, bold) = (count(&clear), count(&is_bold));
    // a solver that never says anything makes no mistake either
    out += &format!(
        "the reference is clear in {known} of {} cases, and the solver gives the clear answer in {bold} of these ({})\n",
        all.len(),
        percent(bold as f64 / known.max(1) as f64)
    );
    let mut wide: Vec<f64> = all.iter().filter_map(|one| one.range).collect();
    wide.sort_by(f64::total_cmp);
    if let Some(worst) = wide.last() {
        out += &format!(
            "its widest range in a case is {} to each side in the middle case, and {} in the worst\n",
            percent(wide[wide.len() / 2]),
            percent(*worst)
        );
    }
    let short: Vec<f64> = all.iter().filter_map(|one| one.below_edge).collect();
    out += &format!(
        "{} ranges end below the stress 0.25 mm away from sharp lines, {} at worst. {} wrong holds show only there\n",
        short.len(),
        percent(short.iter().copied().fold(0.0, f64::min)),
        count(&Judged::leaves_out_an_edge)
    );
    out += &format!(
        "{} wrong holds, {} wrong fails, {} below the balance of forces, {} of {} cases right\n",
        count(&Judged::is_wrong_hold),
        count(&Judged::is_wrong_fail),
        count(&|one| one.below_balance.is_some()),
        count(&Judged::is_right),
        all.len()
    );
    out
}
