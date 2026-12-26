//! Validate test inputs without building a model or opening input files

use std::collections::{BTreeMap, BTreeSet};

use super::{Checker, GlobalItem, InputKind};
use crate::diagnostic::{Code, Diagnostic};
use crate::model_tests::Case;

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
                if let Some(input) = &self.inputs[*index]
                    && !matches!(input.kind, InputKind::File(_))
                    && let Err(problem) = input.parse(value)
                {
                    self.tell(Diagnostic {
                        span: *span,
                        ..*problem
                    });
                }
            }
        }
    }
}
