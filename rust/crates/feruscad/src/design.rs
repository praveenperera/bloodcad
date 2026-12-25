//! Named parts, how they fit and what they have to hold

use std::collections::{BTreeMap, HashSet};

use crate::digest::{Digest, Digester, MARK};
use crate::fault::{Fault, FaultCode, Result};
use crate::filament::Filament;
use crate::input::Input;
use crate::name::Name;
use crate::part::{Body, Part};
use crate::print::is_free_name;
use crate::printer::Printer;
use crate::require::{PartFit, Requirement};

/// Named parts of a finished object, for one printer
///
/// Files list the parts by plate, and then in the order of `parts`. [`Design::verify`] is the way
/// to files
#[derive(Clone, Debug)]
pub struct Design {
    name: Name,
    pub(crate) printer: Printer,
    pub(crate) parts: Vec<Part>,
    pub(crate) fits: Vec<PartFit>,
    pub(crate) requirements: Vec<Requirement>,
    inputs: Vec<Input>,
}

impl Design {
    /// Puts parts together, with the fits between them and what else has to hold
    ///
    /// Names are unique, a slot stands for one filament, and every fit and requirement is about a part of this design. A
    /// motion has a part of this design, and all of its parts with such a name are the same solids.
    /// A clearance is large enough on this printer to tell it from parts that touch
    pub fn new(
        printer: &Printer,
        parts: Vec<Part>,
        fits: Vec<PartFit>,
        requirements: Vec<Requirement>,
    ) -> Result<Self> {
        if parts.is_empty() {
            return Err(Fault::new(FaultCode::BadCount, "design", "it has no parts"));
        }
        let mut names: HashSet<&Name> = HashSet::new();
        let mut slots: BTreeMap<u32, (&Name, Filament)> = BTreeMap::new();
        for part in &parts {
            if !names.insert(part.name()) {
                let reason = "two parts of the design have this name";
                return Err(Fault::new(
                    FaultCode::NameTaken,
                    format!("part {}", part.name()),
                    reason,
                ));
            }
            for filament in part.bodies().iter().flat_map(Body::filaments) {
                let (owner, known) = slots
                    .entry(filament.slot())
                    .or_insert_with(|| (part.name(), filament.clone()));
                if known != filament {
                    let place = if *owner == part.name() {
                        "another body of it".into()
                    } else {
                        format!("part {owner}")
                    };
                    let reason = format!(
                        "slot {} has another name or color in {place}: it is {} there, and {} here",
                        filament.slot(),
                        known.told(),
                        filament.told()
                    );
                    let subject = format!("part {}", part.name());
                    let fault = Fault::new(FaultCode::BadSlot, subject, reason);
                    return Err(fault.hint("a slot stands for one filament in all of a design"));
                }
            }
        }
        let wanted = fits
            .iter()
            .flat_map(PartFit::parts)
            .chain(requirements.iter().flat_map(Requirement::names));
        for name in wanted {
            if !names.contains(name) {
                let fault = Fault::new(
                    FaultCode::UnknownPart,
                    format!("part {name}"),
                    "a fit or a requirement is about it, and the design has no such part",
                );
                return Err(fault.hint(format!("the parts are {}", listed(&parts))));
            }
        }
        for fit in &fits {
            fit.is_about(&parts)?;
            fit.limits(printer)?;
        }
        for motion in requirements.iter().filter_map(Requirement::motion) {
            motion.check_parts(&parts, &fits)?;
        }
        Ok(Self {
            name: Name::new("design")?,
            printer: printer.clone(),
            parts,
            fits,
            requirements,
            inputs: Vec::new(),
        })
    }

    /// The same with a name for its file with all plates, in place of `design`
    pub fn with_name(self, name: &str) -> Result<Self> {
        let name = Name::new(name)?;
        if !is_free_name(name.as_str()) {
            let reason = "a file of each design has this name already";
            return Err(Fault::new(
                FaultCode::BadName,
                format!("design {name}"),
                reason,
            ));
        }
        Ok(Self { name, ..self })
    }

    /// The same with the sizes and files that it was made with, which the digest covers
    #[must_use]
    pub fn with_inputs(self, inputs: Vec<Input>) -> Self {
        Self { inputs, ..self }
    }

    /// Its name, which its file with all plates has too
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// The sizes and files that it was made with
    pub fn inputs(&self) -> &[Input] {
        &self.inputs
    }

    /// The printer that it is for
    pub fn printer(&self) -> &Printer {
        &self.printer
    }

    /// Its parts in order
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The fits between its parts
    pub fn fits(&self) -> &[PartFit] {
        &self.fits
    }

    /// What else has to hold
    pub fn requirements(&self) -> &[Requirement] {
        &self.requirements
    }

    /// Of the name, the inputs, the printer, the geometry and the requirements. Any change gives
    /// another one
    pub fn digest(&self) -> Digest {
        let Self {
            name,
            printer,
            parts,
            fits,
            requirements,
            inputs,
        } = self;
        let mut d = Digester::default();
        d.text(MARK);
        d.all(&[name, inputs, printer, parts, fits, requirements]);
        d.end()
    }
}

fn listed(parts: &[Part]) -> String {
    let names: Vec<&str> = parts.iter().map(|p| p.name().as_str()).collect();
    names.join(", ")
}
