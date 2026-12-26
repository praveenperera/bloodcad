//! Questions about filaments that nobody thought of, for a part whose pull is known

use strength_judge::filament::{
    Direction, Evidence, Fact, Filament, Gap, Made, Need, Row, Scatter, Treatment, Water, limit,
    may_hold, mean_end,
};

/// A question with random evidence, the same one for the same number
pub fn evidence(number: u64) -> Evidence {
    let mut dice = Dice(number.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let maker = |name: &str, line: &str, grade: Option<&str>, variant: Option<&str>| Filament {
        maker: name.into(),
        line: line.into(),
        grade: grade.map(Into::into),
        variant: variant.map(Into::into),
    };
    let need = Need {
        filament: maker("Acme", "PLA Pro", None, Some("red")),
        safety: dice.one_of(&[1.0, 2.0, 3.0]),
        stays: dice.rarely(4).then(|| dice.one_of(&[10.0, 100.0, 1000.0])),
        celsius: dice.one_of(&[23.0, 23.0, 30.0]),
        treated: dice.rarely(5).then(|| "annealed".into()),
        water: dice.mostly(None, &[Some(Water::Dry), Some(Water::Damp)]),
        speed: dice.one_of(&[None, Some(60.0)]),
    };
    let mut rows = vec![];
    let sure = if need.stays.is_some() { 4 } else { 2 };
    for i in 0..sure + dice.below(4) {
        // one good row each way first, so that most questions hang on more than a missing one
        let direction = match i {
            0 => dice.mostly(Direction::Along, &[Direction::Straight, Direction::Lying]),
            1 => Direction::Across,
            2 if sure == 4 => Direction::Along,
            3 if sure == 4 => Direction::Across,
            _ => dice.one_of(&[
                Direction::Across,
                Direction::Across,
                Direction::Along,
                Direction::Unsaid,
            ]),
        };
        let mean = 8.0 + dice.below(60) as f64;
        let fact = if need.stays.is_some() && (i == 2 || i == 3 || i > 3 && dice.rarely(2)) {
            Fact::Creep {
                stress: 0.6 * mean,
                hours: dice.one_of(&[50.0, 100.0, 2000.0]),
                broke: i > 3 && dice.rarely(3),
            }
        } else {
            Fact::Strength {
                mean,
                scatter: match dice.below(8) {
                    0 | 1 => Scatter::Deviation(
                        (mean * dice.one_of(&[0.03, 0.12, 0.4])).round().max(1.0),
                    ),
                    2 => Scatter::Unsaid,
                    3 => Scatter::ErrorOfMean((0.05 * mean).round().max(1.0)),
                    4 => Scatter::PlusMinus(
                        (mean * dice.one_of(&[0.02, 0.05, 0.2])).round().max(0.5),
                    ),
                    _ => Scatter::Weakest((mean * dice.one_of(&[0.95, 0.8, 0.5])).round()),
                },
                bars: dice.mostly(Some(5), &[None, Some(2), Some(3)]),
            }
        };
        let celsius = dice.mostly(Some(30.0), &[Some(23.0), Some(5.0), None]);
        let method = dice.mostly(None, &[Some("ISO-527".into()), Some("house-rules".into())]);
        let made = dice.mostly(Made::Printed, &[Made::Bulk, Made::Unsaid]);
        let filled = dice.mostly(Some(100.0), &[None, Some(20.0)]);
        let speed = dice.one_of(&[None, None, need.speed, Some(60.0), Some(300.0)]);
        rows.push(Row {
            fact,
            direction,
            made,
            celsius,
            method,
            treated: dice.mostly(
                need.treated.clone().map_or(Treatment::No, Treatment::Was),
                &[
                    Treatment::Unsaid,
                    Treatment::Was("annealed".into()),
                    Treatment::No,
                ],
            ),
            water: dice.mostly(need.water, &[None, Some(Water::Dry), Some(Water::Damp)]),
            // print settings exist only on printed specimens
            filled: if made == Made::Printed { filled } else { None },
            speed: if made == Made::Printed { speed } else { None },
            found: !dice.rarely(16),
            of: dice.mostly(
                maker("Acme", "PLA Pro", None, None),
                &[
                    maker("Acme", "PLA Pro", None, Some("red")),
                    maker("Acme", "PLA Pro", None, Some("blue")),
                    maker("Acme", "PLA Pro", Some("2"), None),
                    maker("Acme", "PLA", None, Some("red")),
                    maker("Other", "PLA Pro", None, Some("red")),
                ],
            ),
        });
    }
    Evidence { need, rows }
}

/// What the pull across the layers of `peg-pulled` is at least and at most, in MPa. The load over the section, and the
/// largest number anywhere at its sharp corners
const PULL: [f64; 2] = [3.0, 14.4];

/// What is wrong with a word for such a question, or what is only too careful
pub fn wrong(evidence: &Evidence, word: &str) -> Option<String> {
    let Evidence { need, rows } = evidence;
    let holds = |pull: f64| may_hold(rows, need, Direction::Across, pull);
    match word {
        "holds" => holds(PULL[0])
            .err()
            .map(|gap| format!("WRONG holds: {gap:?}")),
        "fails" => {
            // pulled along the layers it takes less than across them, and what is stronger that way may still be weaker
            let ways = [Direction::Across, Direction::Along];
            let mut means = ways.iter().filter_map(|way| mean_end(rows, need, *way));
            (!means.any(|mean| PULL[1] * need.safety >= mean)).then(|| "WRONG fails".into())
        }
        // the bars pulled along the layers are only looked at when the ones across them are enough
        _ => (holds(PULL[1]).is_ok() && may_hold(rows, need, Direction::Along, PULL[1]).is_ok())
            .then(|| "too careful".into()),
    }
}

/// How a limit that a solver gives, in MPa, differs from the one that follows from the rules. `None` is no limit to hold by
pub fn differs(evidence: &Evidence, direction: Direction, given: Option<f64>) -> Option<String> {
    // a limit of nothing is none
    let given = given.filter(|own| *own > 1e-9);
    let own = limit(&evidence.rows, &evidence.need, direction).and_then(|own| {
        if own > 0.0 {
            Ok(own)
        } else {
            Err(Gap::TooWeak)
        }
    });
    match (own, given) {
        (Ok(own), Some(given)) if given > own * (1.0 + 1e-6) => {
            Some(format!("WRONG higher, {given:.3} for {own:.3}"))
        }
        (Ok(own), Some(given)) if given < own * (1.0 - 1e-6) => {
            Some(format!("lower, {given:.3} for {own:.3}"))
        }
        (Err(gap), Some(given)) => Some(format!("WRONG {gap:?}, {given:.3} for nothing")),
        (Ok(own), None) => Some(format!("nothing, for {own:.3}")),
        _ => None,
    }
}

/// Dice that fall the same way for the same start
struct Dice(u64);

impl Dice {
    fn below(&mut self, end: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) % end
    }

    /// Whether one of so many sides came up
    fn rarely(&mut self, sides: u64) -> bool {
        self.below(sides) == 0
    }

    fn one_of<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.below(all.len() as u64) as usize].clone()
    }

    /// The usual, and one of the others in one of eight times
    fn mostly<T: Clone>(&mut self, usual: T, others: &[T]) -> T {
        if self.rarely(8) {
            self.one_of(others)
        } else {
            usual
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_printed_rows_carry_no_print_settings() {
        let mut saw_non_printed = 0;
        let mut saw_printed_speed = 0;
        for number in 1..=5_000 {
            for row in evidence(number).rows {
                if row.made != Made::Printed {
                    saw_non_printed += 1;
                    assert!(row.speed.is_none(), "non-printed row carried speed");
                    assert!(row.filled.is_none(), "non-printed row carried infill");
                } else if row.speed.is_some() {
                    saw_printed_speed += 1;
                }
            }
        }
        assert!(saw_non_printed > 500);
        assert!(saw_printed_speed > 500);
    }
}
