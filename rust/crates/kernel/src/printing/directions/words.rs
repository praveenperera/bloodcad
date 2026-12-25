//! The choice of a direction in words

use super::{DirectionStep, DirectionTest, PrintDirection, PrintDirections, PrintGoal};

/// A number with up to two decimals
fn brief(x: f64) -> String {
    // adding 0 takes the minus sign off a zero
    format!("{}", (x * 100.0).round() / 100.0 + 0.0)
}

/// How many candidates stayed after a rule that none passed, when more than one did
fn closest_kept(among: usize, kept: usize) -> String {
    if kept <= 1 {
        String::new()
    } else if kept == among && kept > 2 {
        format!("; all {kept} come closest")
    } else {
        format!("; {kept} come closest")
    }
}

impl PrintDirections {
    /// Says in words why the first direction won, with the numbers that decided it
    ///
    /// Steps that ruled nothing out are left out
    pub fn why(&self) -> String {
        let best = self.best();
        let up = best.up.vector();
        let count = self.all().len();
        let mut out = vec![match (best.is_present, best.bed_turn()) {
            (true, Some(degrees)) => {
                format!("Turn the part on the bed by {} degrees.", brief(degrees))
            }
            (true, None) => "Leave the part as it is.".to_string(),
            (false, _) => format!(
                "Turn the part so that ({}, {}, {}) points up.",
                brief(up.x),
                brief(up.y),
                brief(up.z)
            ),
        }];
        let steps = self.steps();
        let mut left = count;
        for (i, &step) in steps.iter().enumerate() {
            let kept = if step.left == 0 {
                steps.get(i + 1).map_or(0, |next| next.among)
            } else {
                step.left
            };
            if step.left < step.among {
                out.push(best.told(step, kept, out.len() == 1));
            }
            left = kept;
        }
        if out.len() == 1 {
            out.push(if count == 1 {
                "There is no other direction to compare.".to_string()
            } else {
                format!("The {count} directions compared are about as good as each other.")
            });
        } else if left > 1 {
            out.push(if best.is_present {
                format!("Of these {left}, it is the present one.")
            } else {
                format!("Of these {left}, which are equal, it is the first.")
            });
        }
        out.join(" ")
    }
}

impl PrintDirection {
    /// A step that ruled something out, with the number of this direction that it went by
    fn told(&self, step: DirectionStep, kept: usize, is_first: bool) -> String {
        let DirectionStep { rule, among, left } = step;
        let is_one = left == 1;
        let word = |one, several| if is_one { one } else { several };
        let who = if is_first {
            format!("Of {among} directions, {left}")
        } else {
            format!("Of these {among}, {left}")
        };
        match rule {
            DirectionTest::Fits if left == 0 => {
                format!("None of the {among} directions fits the printer.")
            }
            DirectionTest::Fits => format!("{who} {} the printer.", word("fits", "fit")),
            DirectionTest::Stands if left == 0 => {
                let closest = closest_kept(among, kept);
                format!(
                    "None of them stands safely{closest}, and this one falls over when it leans by {} degrees.",
                    brief(self.lean.max(0.0))
                )
            }
            DirectionTest::Stands => {
                format!("{who} {} without falling over.", word("stands", "stand"))
            }
            DirectionTest::HoldsOn if left == 0 => {
                let closest = closest_kept(among, kept);
                format!(
                    "None of them has much contact with the bed{closest}, and this one has {} mm2.",
                    brief(self.contact)
                )
            }
            DirectionTest::HoldsOn => {
                format!("{who} {} enough contact with the bed.", word("has", "have"))
            }
            // several passed when they are about as good as the best, which this one may not be
            DirectionTest::By(PrintGoal::LeastSupport)
                if is_one && self.support <= 0.0 && self.steep_starts() == 0 =>
            {
                format!("{who} needs no support.")
            }
            DirectionTest::By(PrintGoal::LeastSupport) => format!(
                "{who} {} the least support, here {}.",
                word("needs", "need about"),
                if self.support <= 0.0 {
                    "none".to_string()
                } else {
                    format!("{} mm3", brief(self.support))
                }
            ),
            DirectionTest::By(PrintGoal::FewestStarts) if self.steep_starts() == 0 => {
                format!("{who} {} nothing in the air.", word("starts", "start"))
            }
            DirectionTest::By(PrintGoal::FewestStarts) => format!(
                "{who} {} the fewest places that start in the air, here {}.",
                word("has", "have"),
                self.steep_starts()
            ),
            DirectionTest::By(PrintGoal::AlongLayers) => format!(
                "{who} {} the loads {}closest to the layers, here within {} degrees.",
                word("has", "have"),
                word("", "about "),
                brief(self.load_angle.unwrap_or(0.0))
            ),
            DirectionTest::By(PrintGoal::MostContact) => format!(
                "{who} {} the most contact with the bed, here {} mm2.",
                word("has", "have about"),
                brief(self.contact)
            ),
            DirectionTest::By(PrintGoal::Lowest) => format!(
                "{who} {} the lowest, here {} mm.",
                word("is", "are"),
                brief(self.height)
            ),
            DirectionTest::Closely => format!(
                "{who} {} the best when the same numbers are compared closely.",
                word("is", "are")
            ),
        }
    }
}
