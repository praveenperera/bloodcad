//! Rules between inputs: what may stand in them, and what they are

use super::calls::KNOWN;
use super::{Checker, Item};
use crate::code::Node;
use crate::lexer::Span;
use crate::tree::{Arg, Expr, Kind, Named, TextPart};
use crate::types::Ty;

/// The functions that the page allows in a rule
const ALLOWED: [&str; 24] = [
    "abs", "min", "max", "clamp", "sqrt", "squared", "cubed", "hypot", "floor", "ceil", "round",
    "div", "pow", "exp", "ln", "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "radians",
    "len",
];

impl Checker<'_> {
    pub(super) fn all_rules(&mut self) -> Vec<Node> {
        let file = self.file;
        let mut all = Vec::new();
        for (at, rule) in file.rules.iter().enumerate() {
            self.inside = Item::Rule(at);
            let before = self.problems.len();
            let mut reads = Vec::new();
            self.may_stand_in_rule(rule, &mut reads);
            if self.problems.len() > before {
                continue;
            }
            let is_file = |own: &&(usize, Span)| matches!(self.inputs[own.0], Ty::Shape(_));
            if let Some((_, place)) = reads.iter().find(is_file) {
                self.tell("bad_rule", *place, "nobody has read the file yet");
                continue;
            }
            let node = self.wanted(rule, &Ty::Bool, false);
            if reads.is_empty() && self.problems.len() == before {
                self.tell("bad_rule", rule.at, "it reads no input");
            }
            all.push(node);
        }
        all
    }

    /// Tells what a rule cannot have, and notes the inputs that it reads
    fn may_stand_in_rule(&mut self, value: &Expr, reads: &mut Vec<(usize, Span)>) {
        match &value.kind {
            Kind::Whole(_) | Kind::Number(_) | Kind::Size(..) => {}
            Kind::Text(parts) if parts.iter().all(|own| matches!(own, TextPart::Letters(_))) => {}
            Kind::Case(_, _, args) if args.as_ref().is_none_or(Vec::is_empty) => {}
            Kind::Name(name) => {
                let input = self.file.inputs.iter().position(|own| own.name.0 == *name);
                if let Some(input) = input {
                    reads.push((input, value.at));
                } else if name == "None" || self.is_variable(name) {
                    self.tell("bad_rule", value.at, "a rule reads inputs alone");
                }
            }
            Kind::Minus(own) | Kind::Not(own) => self.may_stand_in_rule(own, reads),
            Kind::Sign(_, left, right) => {
                self.may_stand_in_rule(left, reads);
                self.may_stand_in_rule(right, reads);
            }
            Kind::Call { name, before, args } => {
                let so_far = self.problems.len();
                if let Some(before) = before {
                    self.may_stand_in_rule(before, reads);
                }
                // what follows from the first wrong step of a chain says nothing new
                if self.problems.len() == so_far && self.is_allowed(name) {
                    for Arg { value, .. } in args {
                        self.may_stand_in_rule(value, reads);
                    }
                }
            }
            Kind::Ask(own, _) => {
                let so_far = self.problems.len();
                self.may_stand_in_rule(own, reads);
                if self.problems.len() == so_far {
                    self.tell("bad_rule", value.at, "nothing in a rule can fail");
                }
            }
            _ => self.tell("bad_rule", value.at, "no rule can have this"),
        }
    }

    fn is_allowed(&mut self, (name, at): &Named) -> bool {
        let own = |known: &Named| known.0 == *name;
        let file = self.file;
        let of_model = file.functions.iter().any(|item| own(&item.name))
            || file.records.iter().any(|item| own(&item.name))
            || file.enums.iter().any(|item| own(&item.name));
        let is_known = KNOWN.iter().any(|known| known.0 == name)
            || self.host.heads.iter().any(|head| head.name == *name)
            || ["Some", "Ok", "Err", "dbg"].contains(&name.as_str());
        let is_wrong = of_model || is_known && !ALLOWED.contains(&name.as_str());
        if is_wrong {
            self.tell("bad_rule", *at, "a rule cannot call this");
        }
        !is_wrong
    }
}
