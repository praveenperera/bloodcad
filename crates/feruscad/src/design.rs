//! Named parts, how they fit and what they have to hold

use std::collections::{BTreeMap, HashSet};

use crate::digest::{Digest, Digester, MARK};
use crate::fault::{Fault, FaultCode, Result};
use crate::filament::Filament;
use crate::group::RigidGroup;
use crate::input::Input;
use crate::motion::rule::is_equal;
use crate::name::Name;
use crate::part::{Body, Part, Stock};
use crate::place::Move;
use crate::print::is_free_name;
use crate::printer::Printer;
use crate::require::{FitSide, PartFit, Requirement};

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
    rigid_groups: Vec<RigidGroup>,
}

impl Design {
    /// Puts parts together, with the fits between them and what else has to hold
    ///
    /// At least one part prints, and any number of others are [`Part::reference`] parts. Names are
    /// unique, also beside those that the pieces of a split part have, a slot stands for one filament,
    /// and every fit and requirement is about a part of this design. A motion has a part of this
    /// design, and all of its parts with such a name are the same solids. Clearances and gaps between pieces printed together are large enough
    /// on this printer with these filaments to tell them from contact. Each question is asked once: a part has one
    /// limit of each kind, and two parts have one gap for each way that the second one is pulled, so
    /// that every answer has a name of its own
    pub fn new(
        printer: &Printer,
        parts: Vec<Part>,
        fits: Vec<PartFit>,
        requirements: Vec<Requirement>,
    ) -> Result<Self> {
        if parts.is_empty() {
            return Err(Fault::new(FaultCode::BadCount, "design", "it has no parts"));
        }
        if parts.iter().all(Part::is_reference) {
            let reason = "all of its parts are reference parts, so there is nothing to print";
            let fault = Fault::new(FaultCode::BadCount, "design", reason);
            return Err(fault.hint("add a part that prints. An assembly checks places without one"));
        }
        let names = part_names(&parts)?;
        let mut slots: BTreeMap<u32, (&Name, Filament)> = BTreeMap::new();
        for part in &parts {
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
        let mut resolved = Vec::with_capacity(fits.len());
        for fit in &fits {
            resolved.push(fit.is_about(&parts)?);
            fit.check_seat(&parts)?;
            let bodies: Vec<Body> = parts
                .iter()
                .filter(|p| fit.parts().contains(&p.name()))
                .flat_map(Part::bodies)
                .collect();
            let filaments = bodies.iter().map(Body::filament);
            fit.limits(printer, printer.bias_for(filaments))?;
        }
        for part in &parts {
            if let Stock::Printed(own) = part.stock() {
                own.options
                    .gap_apart(part.name(), &part.bodies(), printer)?;
            }
        }
        for motion in requirements.iter().filter_map(Requirement::motion) {
            motion.check_parts(&parts, &fits)?;
        }
        requirements.iter().try_for_each(|r| r.check_fits(&fits))?;
        for stack in requirements.iter().filter_map(Requirement::stack) {
            stack.check()?;
        }
        check_questions(&fits, &resolved, &requirements)?;
        Ok(Self {
            name: Name::new("design")?,
            printer: printer.clone(),
            parts,
            fits,
            requirements,
            inputs: Vec::new(),
            rigid_groups: Vec::new(),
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

    /// The same with parts that something binds together, for whoever reads the design
    ///
    /// All parts of the group are parts of the design, with the same shape in the same place, so take
    /// them from [`RigidGroup::parts`] or [`Assembly::parts`](crate::Assembly::parts). No part is in two
    /// groups. A requirement about how parts move takes all of a group or nothing of it, or it would be
    /// about something that never happens. A motion then has the parts of the group as one, as if they
    /// were joined with [`Motion::with_joined`](crate::Motion::with_joined)
    pub fn with_rigid_group(mut self, group: &RigidGroup) -> Result<Self> {
        let placed = group.placed()?;
        for own in self.rigid_groups.iter().flat_map(RigidGroup::walk) {
            if placed.iter().any(|new| new.name == own.name) {
                return Err(Fault::new(
                    FaultCode::NameTaken,
                    own.subject(),
                    "another rigid group of the design has this name in it",
                )
                .hint("put one of the groups into the other, so that all of it is one"));
            }
        }
        for own in &placed {
            let part = self.parts.iter().find(|p| p.name() == own.name);
            match (own.part, part) {
                (None, None) => {}
                (None, Some(_)) => {
                    return Err(Fault::new(
                        FaultCode::NameTaken,
                        own.subject(),
                        "a part of the design has this name",
                    ));
                }
                (Some(_), None) => {
                    let fault = Fault::new(
                        FaultCode::UnknownPart,
                        own.subject(),
                        "a rigid group has it, and the design has no such part",
                    );
                    return Err(fault.hint(format!("the parts are {}", listed(&self.parts))));
                }
                (Some(bound), Some(part)) => {
                    let bound = bound.with_place(Move(own.place.map()))?;
                    if !is_equal(&*bound.placed_whole()?, &*part.placed_whole()?) {
                        let fault = Fault::new(
                            FaultCode::WrongSolid,
                            own.subject(),
                            "a rigid group has it in another shape or place than the design",
                        );
                        return Err(fault.hint(
                            "give the design the parts of the group, or take the group from the assembly after its mates",
                        ));
                    }
                }
            }
        }
        for rule in &self.requirements {
            rule.check_bound(group)?;
        }
        self.rigid_groups.push(group.clone());
        for motion in self.requirements.iter().filter_map(Requirement::motion) {
            motion.check_loose(&self.parts, &self.fits, &self.rigid_groups)?;
        }
        Ok(self)
    }

    /// The parts that something binds together, as far as somebody has said so.
    /// [`RigidGroup::member_names`] lists those of each
    pub fn rigid_groups(&self) -> &[RigidGroup] {
        &self.rigid_groups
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

    /// Searches for certificates for the design's motion requirements, in requirement order.
    ///
    /// A deliberate `skips_rest` warning has no claim. Other unsupported requirements have
    /// typed outcomes. This is independent of the ordinary design checks and their exceptions.
    pub fn certify_motion(
        &self,
        options: crate::motion_certificate::Options,
    ) -> Vec<crate::MotionCertification> {
        self.requirements
            .iter()
            .filter_map(Requirement::motion)
            .filter_map(|rule| rule.certify(&self.fits, options))
            .collect()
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
            rigid_groups,
        } = self;
        let mut d = Digester::default();
        d.text(MARK);
        d.all(&[name, inputs, printer, parts, fits, requirements]);
        d.added(
            "rigid groups",
            (!rigid_groups.is_empty()).then_some(rigid_groups),
        );
        d.end()
    }
}

fn listed(parts: &[Part]) -> String {
    let names: Vec<&str> = parts.iter().map(|p| p.name().as_str()).collect();
    names.join(", ")
}

/// Indexes the names after checking that none collides with another part or piece
///
/// The number of pieces follows from sizes and seams, so all names that a piece could get are taken.
/// Otherwise one size of a model could do what another one cannot
fn part_names(parts: &[Part]) -> Result<HashSet<&Name>> {
    let mut names: HashSet<&Name> = HashSet::new();
    for part in parts {
        if !names.insert(part.name()) {
            let reason = "two parts of the design have this name";
            return Err(Fault::new(
                FaultCode::NameTaken,
                format!("part {}", part.name()),
                reason,
            ));
        }
    }
    let splits: HashSet<&str> = parts
        .iter()
        .filter(|p| p.cut().is_some())
        .map(|p| p.name().as_str())
        .collect();
    for part in parts {
        let name = part.name().as_str();
        let of_piece = piece_owners(name);
        // the first piece of a split `rail-pin` would have the name of the first pin of `rail`
        let of_pins = name.strip_suffix("-pin").filter(|_| splits.contains(name));
        let mut owners = of_piece.chain(of_pins);
        if let Some(owner) = owners.find(|owner| splits.contains(owner)) {
            let reason = format!(
                "the pieces of the split part {owner} are named {owner}-1 and so on, and its loose pins {owner}-pin-1, so this name could stand for two things"
            );
            let fault = Fault::new(FaultCode::NameTaken, format!("part {name}"), reason);
            return Err(fault.hint("choose another name"));
        }
    }
    Ok(names)
}

/// The names of the split parts that could have a piece or a loose pin of this name
fn piece_owners(name: &str) -> impl Iterator<Item = &str> {
    let numbered = name.rsplit_once('-').filter(|(_, number)| {
        // numbers of pieces count from 1 and have no zeros in front
        number.bytes().all(|b| b.is_ascii_digit()) && !number.starts_with('0')
    });
    let of_piece = numbered.map(|(owner, _)| owner);
    let of_pin = of_piece.and_then(|owner| owner.strip_suffix("-pin"));
    of_piece.into_iter().chain(of_pin)
}

/// Requires that no two answers will be about the same thing. An exception for one of them would also
/// be for the other, and one answer cannot carry two limits
fn check_questions(
    fits: &[PartFit],
    resolved: &[[FitSide; 2]],
    requirements: &[Requirement],
) -> Result<()> {
    let of_fits = fits
        .iter()
        .zip(resolved)
        .map(|(fit, sides)| fit.question(sides));
    let of_parts = requirements.iter().filter_map(Requirement::question);
    let mut asked = HashSet::new();
    for question in of_fits.chain(of_parts) {
        if let Some(question) = asked.replace(question) {
            let fault = Fault::new(
                FaultCode::AskedTwice,
                question.to_string(),
                "the design asks for this twice, and one answer cannot have two limits",
            );
            return Err(fault.hint("keep one of the two"));
        }
    }
    Ok(())
}
