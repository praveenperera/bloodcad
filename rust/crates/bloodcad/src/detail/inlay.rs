//! Pieces of a second color or material in a part, flush with its surface

use std::sync::Arc;

use bloodcad_kernel::{self as kernel, Tolerance};
use bloodcad_units::Length;

use super::fault::{Made, SIZE_STEP, Step};
use super::{Projection, Skin};
use crate::drawing::Drawing;
use crate::fault::{Fault, FaultCode, Result};
use crate::solid::Solid;

/// A lip under the surface that holds an inlay in the body. It goes down to the floor
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InlayLip {
    /// How much wider than the drawing it is all around
    pub width: Length,
    /// How far under the surface it begins
    pub below: Length,
}

/// The sizes of an inlay
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inlay {
    /// How thick it is everywhere, measured square to the surface
    pub depth: Length,
    /// What keeps it in the body. Without a lip only the bond of the two materials does
    pub lip: Option<InlayLip>,
}

impl Inlay {
    /// One with straight sides
    pub fn new(depth: Length) -> Self {
        Self { depth, lip: None }
    }

    /// The same with a lip
    #[must_use]
    pub fn with_lip(self, lip: InlayLip) -> Self {
        Self {
            lip: Some(lip),
            ..self
        }
    }

    /// Fails unless the lip lies between the surface and the floor
    fn check_lip(&self) -> Result<()> {
        const LIP: &str = "lip of an inlay";
        let Some(lip) = self.lip else {
            return Ok(());
        };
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
            .measured(lip.below, self.depth - Length::mm(SIZE_STEP))
            .hint("let the lip begin higher up, or make the inlay deeper"))
    }

    fn made(
        &self,
        step: Step,
        make: impl Fn(f64, Option<kernel::InlayLip>) -> Made<kernel::Inlay>,
    ) -> Result<Inlaid> {
        self.check_lip()?;
        let lip = self.lip.map(|l| kernel::InlayLip {
            width: l.width.in_mm(),
            below: l.below.in_mm(),
        });
        let over = self.lip.map_or(Length::mm(0.0), |l| l.below);
        let made = step.at_depth_over(over, self.depth, |mm| make(mm, lip))?;
        Ok(Inlaid {
            body: Solid(Arc::new(made.body)),
            inlay: Solid(Arc::new(made.inlay)),
        })
    }
}

/// A part made of two materials. Together both pieces have the outside of the part
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Inlaid {
    /// The part without the room for the inlay
    pub body: Solid,
    /// What fills the room
    pub inlay: Solid,
}

/// Inlays
impl Solid {
    /// Lays a drawing into a face as a piece of its own, for a second color or material
    ///
    /// The inlay ends flush with the face. It shares its sides and its floor with the body, without
    /// an overlap or a gap, for parts that a printer makes in one go. Give both pieces to one part as
    /// two bodies
    pub fn inlaid(&self, drawing: &Drawing, on: &Skin, inlay: Inlay) -> Result<Inlaid> {
        inlay.made(Step::Inlay, |mm, lip| {
            self.0
                .inlaid(&drawing.0, &on.0, mm, lip, Tolerance::STANDARD)
        })
    }

    /// Lays a drawing into a part of any shape, such as a handle. The drawing falls onto it as in
    /// [`Solid::engraved_along`]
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
        inlay.made(Step::InlayAlong, |mm, lip| {
            let usual = Tolerance::STANDARD;
            self.0
                .inlaid_along(&drawing.0, plane.0, mm, lip, most_stretch, usual)
        })
    }
}
