//! A box with a lid that drops in

use bloodcad::{
    Design, Direction, Fit, Length, Move, Part, PartFit, Printer, Result, Solid, degrees, mm,
};

use crate::{Inputs, Model};

/// A box with a lid that drops in
#[derive(Clone, Copy, Debug)]
pub struct Starter {
    /// Outside, from left to right
    pub width: Length,
    /// Outside, from front to back
    pub depth: Length,
    /// Outside, without the lid
    pub height: Length,
    /// Of the walls, the floor and the lid
    pub wall: Length,
    /// How tight the lid sits in the box
    pub fit: Fit,
}

/// How deep the lid reaches into the box, in mm
const LIP: f64 = 4.0;

/// A block around the z axis that starts at a height
fn block(width: Length, depth: Length, height: Length, from: Length) -> Result<Solid> {
    let middle = (Length::ZERO, Length::ZERO, from + height / 2.0);
    Solid::block(width, depth, height, middle)
}

impl Model for Starter {
    const NAME: &str = "starter";

    fn read(inputs: &mut Inputs) -> Result<Self> {
        Ok(Self {
            width: inputs.length("width", mm(60.0), mm(20.0)..=mm(250.0))?,
            // two parts of 125 mm fit behind each other on one plate
            depth: inputs.length("depth", mm(40.0), mm(20.0)..=mm(125.0))?,
            height: inputs.length("height", mm(25.0), mm(10.0)..=mm(200.0))?,
            wall: inputs.length("wall", mm(2.0), mm(0.8)..=mm(5.0))?,
            fit: inputs.fit("fit", Fit::Sliding)?,
        })
    }

    fn build(&self, printer: &Printer) -> Result<Design> {
        let &Self {
            width,
            depth,
            height,
            wall,
            fit,
        } = self;
        let lip = mm(LIP);
        let room = block(width - 2.0 * wall, depth - 2.0 * wall, height, wall)?;
        let base = block(width, depth, height, mm(0.0))?.cut(&room)?;

        // on every side, as the printer in use needs it
        let inset = 2.0 * (wall + printer.gap(fit));
        // the lip reaches a little into the plate, so that both become one body
        let tongue = block(width - inset, depth - inset, lip + wall / 2.0, height - lip)?;
        let lid = block(width, depth, wall, height)?.join(&tongue)?;

        let base = Part::new("base", &base)?;
        // modeled where it goes, and printed upside down
        let lid = Part::new("lid", &lid)?.with_print(Move::turn(degrees(180.0), Direction::X))?;
        let beside = match fit {
            Fit::Press => PartFit::press(&base, &lid)?,
            // the lid rests on the box, so the gap beside the lip shows after lifting it a little
            Fit::Snug | Fit::Sliding | Fit::Loose => {
                PartFit::clearance(&base, &lid, fit)?.pulled((mm(0.0), mm(0.0), lip / 2.0))?
            }
        };
        Design::new(printer, vec![base, lid], vec![beside], vec![])
    }
}
