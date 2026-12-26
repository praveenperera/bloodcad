//! Where a `return` may stand

use super::Checker;
use crate::tree::{Block, Expr, File, Kind, Over, Step, TextPart};

/// Tells each `return` at a place where no function may end
///
/// A `return` may stand where the value of the function would, or as the last line of an `if` without `else` before that.
/// `return Err(..)` may stand anywhere
pub(super) fn check(checker: &mut Checker<'_>, file: &File) {
    for own in &file.functions {
        checker.last_block(&own.body);
    }
    for own in &file.values {
        checker.inner(&own.value);
    }
}

impl Checker<'_> {
    /// A block whose value is that of the function
    fn last_block(&mut self, block: &Block) {
        let Some((last, before)) = block.steps.split_last() else {
            return;
        };
        for step in before {
            self.early(step);
        }
        match step_value(last) {
            (true, value) => self.last(value),
            (false, value) => self.inner(value),
        }
    }

    /// A line before the last one
    fn early(&mut self, step: &Step) {
        let (is_value, value) = step_value(step);
        let Kind::If(condition, then, None) = &value.kind else {
            self.inner(value);
            return;
        };
        self.inner(condition);
        let ends = matches!(
            then.steps.last(),
            Some(Step::Value(Expr {
                kind: Kind::Return(_),
                ..
            }))
        );
        if is_value && ends {
            self.last_block(then);
        } else {
            self.inner_block(then);
        }
    }

    /// The value of the function
    fn last(&mut self, value: &Expr) {
        match &value.kind {
            Kind::Return(Some(own)) if matches!(own.kind, Kind::Return(_)) => self.inner(own),
            Kind::Return(Some(own)) => self.last(own),
            Kind::Return(None) => {}
            Kind::Block(own) => self.last_block(own),
            Kind::If(condition, then, Some(other)) => {
                self.inner(condition);
                self.last_block(then);
                self.last(other);
            }
            Kind::Match(of, arms) => {
                self.inner(of);
                for own in arms {
                    // only braces make an arm that ends the function
                    match own.value.kind {
                        Kind::Return(_) => self.inner(&own.value),
                        _ => self.last(&own.value),
                    }
                }
            }
            _ => self.inner(value),
        }
    }

    fn inner_block(&mut self, block: &Block) {
        for own in &block.steps {
            self.inner(step_value(own).1);
        }
    }

    /// Any other place
    fn inner(&mut self, value: &Expr) {
        match &value.kind {
            Kind::Whole(_) | Kind::Number(_) | Kind::Size(..) | Kind::Name(_) => {}
            Kind::Text(parts) => {
                for own in parts {
                    if let TextPart::Value(own) = own {
                        self.inner(own);
                    }
                }
            }
            Kind::Case(_, _, args) => {
                for own in args.iter().flatten() {
                    self.inner(&own.value);
                }
            }
            Kind::List(all) | Kind::Tuple(all) => {
                for own in all {
                    self.inner(own);
                }
            }
            Kind::Minus(own) | Kind::Not(own) | Kind::Field(own, _) | Kind::Ask(own, _) => {
                self.inner(own);
            }
            Kind::Sign(_, left, right) | Kind::Place(left, right) => {
                self.inner(left);
                self.inner(right);
            }
            Kind::Call { before, args, .. } => {
                if let Some(own) = before {
                    self.inner(own);
                }
                for own in args {
                    self.inner(&own.value);
                }
            }
            Kind::Block(own) => self.inner_block(own),
            Kind::If(condition, then, other) => {
                self.inner(condition);
                self.inner_block(then);
                if let Some(own) = other {
                    self.inner(own);
                }
            }
            Kind::Match(of, arms) => {
                self.inner(of);
                for own in arms {
                    self.inner(&own.value);
                }
            }
            Kind::For(own) => {
                match &own.over {
                    Over::List(list) => self.inner(list),
                    Over::Range(low, high, _) => {
                        self.inner(low);
                        self.inner(high);
                    }
                }
                for own in own.only.iter().chain(own.with.as_ref().map(|own| &own.1)) {
                    self.inner(own);
                }
                self.inner_block(&own.body);
            }
            Kind::Return(given) => {
                let is_failure = |own: &&Expr| matches!(&own.kind, Kind::Call { name, before: None, .. } if name.0 == "Err");
                match given.as_deref().filter(is_failure) {
                    Some(own) => self.inner(own),
                    None => self.tell(
                        "foreign_syntax",
                        value.at,
                        "no `return` in the middle of a value",
                    ),
                }
            }
        }
    }
}

/// The value of a line, and whether nobody names it
fn step_value(step: &Step) -> (bool, &Expr) {
    match step {
        Step::Let(own) => (false, &own.value),
        Step::Value(own) => (true, own),
    }
}
