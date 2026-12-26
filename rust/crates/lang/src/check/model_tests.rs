//! Validate test inputs without building a model or opening input files

use std::collections::{BTreeMap, BTreeSet};

use super::{Checker, GlobalItem, InputKind};
use crate::diagnostic::{Code, Diagnostic};
use crate::model_tests::{Case, Literal};

impl Checker<'_> {
    pub(super) fn check_tests(&mut self, cases: &[Case]) {
        let mut names = BTreeMap::new();
        for case in cases {
            if let Some(&first) = names.get(&case.name) {
                self.tell(
                    Diagnostic::new(
                        Code::DuplicateName,
                        case.span,
                        format!("there are two tests named {:?}", case.name),
                    )
                    .note(first, "the first test"),
                );
            } else {
                names.insert(&case.name, case.span);
            }
            let mut given = BTreeSet::new();
            for (name, value, span) in &case.sizes {
                if !given.insert(&name.text) {
                    self.tell(Diagnostic::new(
                        Code::DuplicateArgument,
                        name.span,
                        format!("this test gives `{}` twice", name.text),
                    ));
                    continue;
                }
                let Some(GlobalItem::Input(index)) =
                    self.globals.get(&name.text).map(|own| &own.item)
                else {
                    self.tell(Diagnostic::new(
                        Code::UnknownSize,
                        name.span,
                        format!("the model has no input `{}`", name.text),
                    ));
                    continue;
                };
                let Some(input) = &self.inputs[*index] else {
                    continue;
                };
                match (&input.kind, value) {
                    (InputKind::File(_), Literal::Text(_)) => continue,
                    (InputKind::Text(..), Literal::Text(_))
                    | (InputKind::Whole(..), Literal::Whole(_))
                    | (InputKind::Real(..), Literal::Real(_) | Literal::Whole(_))
                    | (InputKind::Truth, Literal::Truth(_))
                    | (InputKind::Choice(_), Literal::Choice(_)) => {}
                    _ => {
                        let expected = match input.kind {
                            InputKind::File(_) => "a quoted file path",
                            InputKind::Text(..) => "quoted text",
                            InputKind::Whole(..) => "a whole number",
                            InputKind::Real(..) => "a number or quantity",
                            InputKind::Truth => "`true` or `false`",
                            InputKind::Choice(_) => "a choice starting with `.`",
                        };
                        self.tell(Diagnostic::new(
                            Code::UnreadableSize,
                            *span,
                            format!("expected {expected} for `{}` ({})", name.text, input.ty),
                        ));
                        continue;
                    }
                }
                if let Err(problem) = input.parse(&value.argument()) {
                    self.tell(Diagnostic {
                        span: *span,
                        ..*problem
                    });
                }
            }
        }
    }
}
