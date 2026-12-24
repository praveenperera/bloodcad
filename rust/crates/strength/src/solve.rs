//! From a question to its answer

use crate::answer::{Answer, Numbers};
use crate::decide::{Coverage, Finding, Findings};
use crate::gap::{Beyond, Gap};
use crate::question::Question;

impl Question {
    /// Answers the question
    ///
    /// There is no solver yet, so the answer is always `NotSupported`, with what is missing in the
    /// profile beside that
    pub fn answer(&self) -> Answer {
        let print = self.print();
        let service = self.service();
        let lines = self.profile().strength_in_layers(print.lines, service);
        let bonds = self.profile().strength_across_layers(service);
        let mut numbers = Numbers::default();
        numbers.gaps.push(Gap::Model(Beyond::NoSolver));
        let mut finding = |limit| match limit {
            Ok(limit) => {
                numbers.limits.push(limit);
                Finding::NoRange
            }
            Err(gap) => {
                numbers.gaps.push(gap);
                Finding::NoLimit
            }
        };
        let findings = Findings {
            coverage: Coverage::Outside,
            lines: finding(lines),
            bonds: finding(bonds),
            moves: self.most_move().map(|_| Finding::NoRange),
        };
        Answer::new(self, findings, numbers)
    }
}
