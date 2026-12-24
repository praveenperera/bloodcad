//! Pieces of a second color or material in a part, flush with its surface

use std::sync::Arc;

use bloodcad_kernel::{self as kernel, Tolerance};
use bloodcad_units::Length;

use super::fault::{Made, SIZE_STEP, Step};
use super::{Projection, Skin};
use crate::drawing::Drawing;
use crate::fault::{Fault, FaultCode, FaultPlace, InStep, Result};
use crate::solid::Solid;

/// A lip under the surface that holds an inlay in the body. It goes down to the floor
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InlayLip {
    /// How much wider than the drawing it is all around
    pub width: Length,
    /// How far under the surface it begins
    pub below: Length,
}

/// How an inlay meets the body
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum InlayFit {
    /// Straight sides without a gap, held by the bond of the two materials
    #[default]
    Bonded,
    /// A lip under the surface keeps it in, also when the materials do not stick to each other
    Lip(InlayLip),
    /// This much room at all sides and at the floor, for a piece that is printed on its own and goes
    /// in later. At the sides it is measured along the surface
    Gap(Length),
}

/// The sizes of an inlay
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inlay {
    /// How thick it is everywhere, measured square to the surface
    pub depth: Length,
    /// How it stays in the body
    pub fit: InlayFit,
}

impl Inlay {
    /// One with straight sides and no gap
    pub fn new(depth: Length) -> Self {
        Self {
            depth,
            fit: InlayFit::Bonded,
        }
    }

    /// The same with a lip
    #[must_use]
    pub fn with_lip(self, lip: InlayLip) -> Self {
        Self {
            fit: InlayFit::Lip(lip),
            ..self
        }
    }

    /// The same with room around it, for a piece that goes in later
    #[must_use]
    pub fn with_gap(self, gap: Length) -> Self {
        Self {
            fit: InlayFit::Gap(gap),
            ..self
        }
    }

    /// Makes the body and the piece, with `make` for a drawing down to a depth in mm
    fn made(
        &self,
        step: Step,
        drawing: &Drawing,
        make: impl Fn(&kernel::Drawing, f64, Option<kernel::InlayLip>) -> Made<kernel::Inlay>,
    ) -> Result<Inlaid> {
        let made = match self.fit {
            InlayFit::Bonded => step.at_depth(self.depth, |mm| make(&drawing.0, mm, None))?,
            InlayFit::Lip(lip) => {
                self.check_lip(lip)?;
                let foot = kernel::InlayLip {
                    width: lip.width.in_mm(),
                    below: lip.below.in_mm(),
                };
                step.at_depth_over(lip.below, self.depth, |mm| make(&drawing.0, mm, Some(foot)))?
            }
            InlayFit::Gap(gap) => {
                self.check_gap(gap)?;
                let small = with_room(drawing, gap)?;
                step.at_depth_over(gap, self.depth, |mm| {
                    let room = make(&drawing.0, mm, None)?;
                    let piece = make(&small.0, mm - gap.in_mm(), None)?;
                    Ok(kernel::Inlay {
                        body: room.body,
                        inlay: piece.inlay,
                    })
                })?
            }
        };
        Ok(Inlaid {
            body: Solid(Arc::new(made.body)),
            inlay: Solid(Arc::new(made.inlay)),
        })
    }

    /// Fails unless the lip lies between the surface and the floor
    fn check_lip(&self, lip: InlayLip) -> Result<()> {
        const LIP: &str = "lip of an inlay";
        let is_shape = lip.width > Length::mm(0.0) && lip.below > Length::mm(0.0);
        if !is_shape {
            let reason = format!(
                "a lip {} wider than the drawing, {} under the surface, is none",
                lip.width, lip.below
            );
            return Err(Fault::new(FaultCode::NotPositive, LIP, reason)
                .hint("give both sizes of the lip above zero"));
        }
        if lip.below < self.depth {
            return Ok(());
        }
        let reason = "a lip begins above the floor of the inlay";
        Err(Fault::new(FaultCode::OutOfRange, LIP, reason)
            .at_most(lip.below, self.depth - Length::mm(SIZE_STEP))
            .hint("let the lip begin higher up, or make the inlay deeper"))
    }

    /// Fails unless something is left of the inlay below a gap
    fn check_gap(&self, gap: Length) -> Result<()> {
        let is_gap = gap > Length::mm(0.0);
        if !is_gap {
            let reason = format!("a gap of {gap} is none");
            return Err(Fault::new(FaultCode::NotPositive, GAP, reason)
                .hint("give a gap above zero, or none for an inlay that prints in the part"));
        }
        if gap < self.depth {
            return Ok(());
        }
        let reason = "the gap at the floor takes up all of the inlay";
        Err(Fault::new(FaultCode::OutOfRange, GAP, reason)
            .at_most(gap, self.depth - Length::mm(SIZE_STEP))
            .hint("use a smaller gap, or make the inlay deeper"))
    }
}

const GAP: &str = "gap of an inlay";

/// The drawing of a piece that goes into a room with a gap at all sides. Fails when a stroke is too
/// thin for that, as it would get lost without a word
fn with_room(drawing: &Drawing, gap: Length) -> Result<Drawing> {
    let kernel = &drawing.0;
    let thinnest = kernel
        .widths(Tolerance::STANDARD)
        .step(GAP)?
        .thinnest_stroke;
    let (width, least) = (Length::mm(thinnest.width), 2.0 * gap);
    let too_thin = || {
        Fault::new(
            FaultCode::InsetTooLarge,
            GAP,
            "a stroke of the drawing is thinner than the gap at both sides of it",
        )
        .hint("use a smaller gap or a wider drawing")
    };
    if width <= least {
        return Err(too_thin()
            .at(FaultPlace::Drawing(thinnest.at.into()))
            .at_most(gap, 0.5 * width - Length::mm(SIZE_STEP)));
    }
    let small = drawing.offset(-gap).map_err(|f| f.about(GAP))?;
    // a neck between two corners has no stroke of its own, and an area can part there
    let count = |d: &kernel::Drawing| (d.profiles().len(), d.loops().count());
    if count(&small.0) == count(kernel) {
        Ok(small)
    } else {
        Err(too_thin())
    }
}

/// A part made of two materials. Together both pieces have the outside of the part, but for a gap
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Inlaid {
    /// The part without the room for the inlay
    pub body: Solid,
    /// What fills the room, or all of it but the gap
    pub inlay: Solid,
}

/// Inlays
impl Solid {
    /// Lays a drawing into a face as a piece of its own, for a second color or material
    ///
    /// The inlay ends flush with the face. It shares its sides and its floor with the body, without
    /// an overlap or a gap, for parts that a printer makes in one go. Give both pieces to one part as
    /// two bodies. With [`InlayFit::Gap`] there is room between them instead
    pub fn inlaid(&self, drawing: &Drawing, on: &Skin, inlay: Inlay) -> Result<Inlaid> {
        inlay.made(Step::Inlay, drawing, |d, mm, lip| {
            self.0.inlaid(d, &on.0, mm, lip, Tolerance::STANDARD)
        })
    }

    /// Lays a drawing into a part of any shape, such as a handle. The drawing falls onto it as in
    /// [`Solid::engraved_along`], on the first surface below the plane
    ///
    /// The sides go on straight in that direction, and the depth is the same everywhere, square to
    /// the surface
    pub fn inlaid_along(
        &self,
        drawing: &Drawing,
        by: impl Into<Projection>,
        inlay: Inlay,
    ) -> Result<Inlaid> {
        let Projection {
            plane,
            most_stretch,
        } = by.into();
        inlay.made(Step::InlayAlong, drawing, |d, mm, lip| {
            let usual = Tolerance::STANDARD;
            self.0
                .inlaid_along(d, plane.0, mm, lip, most_stretch, usual)
        })
    }
}
