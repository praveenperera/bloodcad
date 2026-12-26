//! How far sizes may be off all together, and whether the finished object then still works

mod chain;
mod facets;
mod geometric;
mod range;
mod report;
mod sample;
mod solids;
mod source;
mod view;

use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::part::Part;
use crate::printer::Printer;
use crate::report::{AnswerKey, Detail, Subject};
use crate::require::Requirement;

pub use chain::{Contributor, ToleranceChain};
pub use geometric::GeometricStack;
pub use report::{
    BoundMethod, NotProvenReason, StackBound, StackEvidence, StackLimits, StackReport,
    StackSamples, StackShare, StackStatistics, StackWitness, ToleranceValue,
};
pub use source::{
    ManufacturingTolerance, PartTolerance, PrintEffect, StackTolerance, ToleranceOrigin,
};

/// A chain of lengths with its limits, or a length between two solids over their tolerances
///
/// [`Requirement::tolerance_stack`] asks a design for it, and
/// [`ToleranceStack::judged`] looks at it alone
#[derive(Clone, Debug, PartialEq)]
pub struct ToleranceStack(Kind);

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Chain(ToleranceChain, StackLimits),
    Geometric(GeometricStack),
}

impl ToleranceStack {
    /// What a chain adds up to stays within limits
    pub fn of_chain(chain: ToleranceChain, limits: impl Into<StackLimits>) -> Self {
        Self(Kind::Chain(chain, limits.into()))
    }

    /// Its name, which the ID of its answer has
    pub fn name(&self) -> &Name {
        match &self.0 {
            Kind::Chain(chain, _) => chain.name(),
            Kind::Geometric(stack) => stack.name(),
        }
    }

    /// The parts that it names, each once
    pub(crate) fn parts(&self) -> Vec<&Name> {
        match &self.0 {
            Kind::Chain(chain, _) => chain.parts(),
            Kind::Geometric(stack) => stack.parts().to_vec(),
        }
    }

    pub(crate) fn key(&self) -> AnswerKey {
        AnswerKey {
            subject: Subject::ToleranceStack,
            parts: self.parts().into_iter().cloned().collect(),
            detail: Some(Detail::Stack(self.name().clone())),
        }
    }

    /// Requires that it has something to look at. A design asks before it takes one
    pub(crate) fn check(&self) -> Result<()> {
        match &self.0 {
            Kind::Chain(..) => Ok(()),
            Kind::Geometric(stack) => stack.check(),
        }
    }

    /// Judges it for some parts and a printer, as a design does. It refuses a stack about a part that
    /// is not among them
    pub fn judged(&self, parts: &[Part], printer: &Printer) -> Result<StackReport> {
        self.check()?;
        for name in self.parts() {
            if !parts.iter().any(|p| p.name() == name) {
                let reason = "a tolerance stack is about it, and no such part is given";
                return Err(Fault::new(
                    FaultCode::UnknownPart,
                    format!("part {name}"),
                    reason,
                ));
            }
        }
        Ok(self.report(parts, printer))
    }

    /// The same for a design that has all of the parts
    pub(crate) fn report(&self, parts: &[Part], printer: &Printer) -> StackReport {
        match &self.0 {
            Kind::Chain(chain, limits) => chain.judged(*limits, printer),
            Kind::Geometric(stack) => stack.judged(parts, printer),
        }
    }
}

impl From<GeometricStack> for ToleranceStack {
    fn from(stack: GeometricStack) -> Self {
        Self(Kind::Geometric(stack))
    }
}

impl From<ToleranceStack> for Requirement {
    fn from(stack: ToleranceStack) -> Self {
        Self::tolerance_stack(stack)
    }
}

impl From<GeometricStack> for Requirement {
    fn from(stack: GeometricStack) -> Self {
        Self::tolerance_stack(stack)
    }
}

impl Digested for ToleranceStack {
    fn digest_into(&self, d: &mut Digester) {
        match &self.0 {
            Kind::Chain(chain, limits) => {
                d.text("chain");
                d.all(&[chain, limits]);
            }
            Kind::Geometric(stack) => {
                d.text("geometric");
                stack.digest_into(d);
            }
        }
    }
}
