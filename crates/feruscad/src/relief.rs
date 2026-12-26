//! A narrower first layer, since a printer squeezes it wider than the rest

use feruscad_kernel::{
    BoxPosition, CornerJoin, Direction, Drawing, ON_BED, Plane, ShapeError, Solid, Tolerance,
    block, v3,
};
use feruscad_units::Length;

use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, FaultPlace, InStep, Result};
use crate::printer::Printer;

/// How much narrower the first layer of a part gets on each side, around its holes too
///
/// Many slicers narrow the first layer on their own, and doing it twice is too much
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Relief {
    /// As much as the printer spreads it, see
    /// [`Printer::first_layer_spread`](crate::Printer::first_layer_spread)
    ByPrinter,
    /// So much, up to 1 mm
    By(Length),
}

impl Digested for Relief {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::ByPrinter => d.text("by printer"),
            Self::By(width) => {
                d.text("by");
                width.digest_into(d);
            }
        }
    }
}

/// The most that a first layer may lose on each side, in mm. No printer spreads one farther
const MOST: f64 = 1.0;

/// What has to be left of a place in the first layer, in mm. Edges that come closer make no solid
const LEAST_LEFT: f64 = 0.001;

/// Two areas are the same up to this share, as rounding leaves less
const SAME_AREA: f64 = 1e-6;

/// A wall counts as vertical when its normal tilts from level by at most this share
const VERTICAL: f64 = 1e-6;

/// Refuses a width that no first layer needs
pub(crate) fn check_relief(relief: Relief) -> Result<()> {
    match relief {
        Relief::By(width) if !(0.0..=MOST).contains(&width.in_mm()) => {
            let reason = format!("a first layer gets from 0 to {MOST} mm narrower on each side");
            let near = Length::mm(if width.in_mm() < 0.0 { 0.0 } else { MOST });
            Err(Fault::new(FaultCode::OutOfRange, "relief", reason).measured(width, near))
        }
        Relief::By(_) | Relief::ByPrinter => Ok(()),
    }
}

/// The step around a first layer, with the sizes that it has for one printer, in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Step {
    height: f64,
    width: f64,
}

impl Relief {
    /// None where nothing has to go, as on a printer whose first layer does not spread
    pub(crate) fn step(self, printer: &Printer) -> Option<Step> {
        let width = match self {
            Self::ByPrinter => printer.first_layer_spread(),
            Self::By(width) => width,
        };
        (width > Length::ZERO).then(|| Step {
            height: printer.first_layer().in_mm(),
            width: width.in_mm(),
        })
    }
}

impl Step {
    /// How much narrower the first layer gets on each side
    pub(crate) fn width(self) -> Length {
        Length::mm(self.width)
    }

    /// What has to go from a part that lies on z = 0, with places in the coordinates of its bed
    ///
    /// Up to the height of the first layer, the part keeps only what a slicer would print there, a
    /// step narrower. A slicer cuts a layer through its middle, so the outline there counts, and a
    /// part with bevels or a round bottom loses no more than one with upright walls
    pub(crate) fn tool(self, lying: &Solid) -> Result<Solid> {
        let (_, _, kept) = self.outlines(lying)?;
        self.around(lying, kept)
    }

    /// The contact in mm² that is left of a part which lies on z = 0 and touches the bed with
    /// `contact`. Fails where [`tool`](Self::tool) does
    pub(crate) fn contact_left(self, lying: &Solid, contact: f64) -> Result<f64> {
        let (outline, z, kept) = self.outlines(lying)?;
        // over upright walls the outline is the contact, and a cut would take most of the time
        if is_upright_to(lying, z) && (outline.area() - contact).abs() <= SAME_AREA * contact {
            return Ok(kept.area());
        }
        let left = lying.cut(&self.around(lying, kept)?).step("relief")?;
        Ok(left.bed_contact())
    }

    /// The outline of the first layer, the height where it was taken, and what the relief keeps
    fn outlines(self, lying: &Solid) -> Result<(Drawing, f64, Drawing)> {
        let step = "relief";
        let around = lying.bounds();
        if around.high.z <= self.height {
            let reason =
                "it is no higher than the first layer, so relief would make all of it smaller";
            let fault = Fault::new(FaultCode::BadOptions, step, reason);
            return Err(fault
                .measured(Length::mm(around.high.z), Length::mm(self.height))
                .hint("leave out the relief"));
        }
        let (outline, z) = self.outline(lying)?;
        let kept = self.narrowed(&outline)?;
        Ok((outline, z, kept))
    }

    /// Everything in the first layer around what it keeps
    fn around(self, lying: &Solid, kept: Drawing) -> Result<Solid> {
        let step = "relief";
        let around = lying.bounds();
        let (size, middle) = (around.size(), around.center());
        // from below the bed, so that only the wall and the top of the step cut the part
        let slab = block(
            v3(size.x + 2.0, size.y + 2.0, self.height + 1.0),
            BoxPosition::Center(v3(middle.x, middle.y, (self.height - 1.0) / 2.0)),
        );
        let below = level(-2.0).step(step)?;
        let kept = kept
            .on(below)
            .extrude(self.height + 3.0, Tolerance::STANDARD);
        slab.and_then(|slab| slab.cut(&kept?)).step(step)
    }

    /// What a slicer prints as the first layer, and the height where it was taken
    fn outline(self, lying: &Solid) -> Result<(Drawing, f64)> {
        let at = |z: f64| -> std::result::Result<Option<(Drawing, f64)>, ShapeError> {
            let sheet = lying.section(level(z)?)?;
            Ok(sheet.map(|s| (s.drawing().clone(), z)))
        };
        let middle = self.height / 2.0;
        // outlines can touch at one height alone, so another one close by stands for it
        let found = match at(middle) {
            Err(e) if !e.is_over_budget() => at(0.9 * middle),
            found => found,
        };
        found.step("relief")?.ok_or_else(|| {
            let reason = "nothing of it is in the middle of the first layer";
            Fault::new(FaultCode::NothingLeft, "relief", reason)
        })
    }

    /// The outline moved into the material on every side and around every hole
    fn narrowed(self, outline: &Drawing) -> Result<Drawing> {
        let step = "relief";
        let least = 2.0 * self.width + LEAST_LEFT;
        let narrow = outline
            .stroke_below(least, Tolerance::STANDARD)
            .step(step)?;
        let too_narrow = || {
            let reason = format!(
                "the first layer has a place that is too narrow to lose {} on each side",
                self.width()
            );
            Fault::new(FaultCode::TooThin, step, reason)
                .hint("widen it there, or leave out the relief")
        };
        if let Some(stroke) = narrow {
            let at = level(0.0).step(step)?.to_world(stroke.at);
            return Err(too_narrow()
                .at_least(Length::mm(stroke.width), Length::mm(least))
                .at(FaultPlace::Space(at.into())));
        }
        let kept = outline.offset(-self.width, CornerJoin::Miter).step(step)?;
        // each area stays one, with all of its holes. Whatever got lost was narrower than it looked
        let is_same = kept.profiles().len() == outline.profiles().len()
            && kept.loops().count() == outline.loops().count();
        if is_same { Ok(kept) } else { Err(too_narrow()) }
    }
}

/// Whether the cross section at `height` has the same 2D footprint as the bed contact at z = 0
///
/// True only when every triangle reaching `z <= height` is either a flat downward face on the bed
/// or a vertical wall, so no step, overhang or slant can shift or replace the footprint below
/// `height`
fn is_upright_to(lying: &Solid, height: f64) -> bool {
    if height <= 2.0 * ON_BED {
        return false;
    }
    let above = height + ON_BED;
    let mut has_bed = false;
    for t in lying.triangles() {
        let corners = lying.triangle(t);
        if corners.iter().all(|p| p.z > above) {
            continue;
        }
        let n = lying.normal(t);
        let len = n.len();
        if len <= 1e-12 {
            return false;
        }
        if corners.iter().all(|p| p.z.abs() <= ON_BED) {
            if -n.z < (1.0 - VERTICAL) * len {
                return false;
            }
            has_bed = true;
        } else if n.z.abs() > VERTICAL * len {
            return false;
        }
    }
    has_bed
}

/// The plane at a height above the bed, in which a drawing has the x and y of the bed
fn level(z: f64) -> std::result::Result<Plane, ShapeError> {
    Plane::new(v3(0.0, 0.0, z), Direction::X, Direction::Z)
}
