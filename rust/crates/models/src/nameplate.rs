//! A plate with a name on it

use bloodcad::{
    Body, Color, Design, Drawing, Filament, Font, Length, Loop, Part, Printer, Result, Solid,
    TextAlign, TextOptions, mm,
};

use crate::{Inputs, Model};

/// How the letters look
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lettering {
    /// They stand out
    Raised,
    /// They go in
    Engraved,
    /// They fill a second color in
    Inlaid,
}

/// A plate with a line of text on it
#[derive(Clone, Debug)]
pub struct Nameplate {
    /// On the plate
    pub text: String,
    /// How the letters look
    pub lettering: Lettering,
    /// Of the font. Capitals are about 0.7 of it
    pub size: Length,
    /// How far the letters stand out or go in
    pub relief: Length,
}

const FONT: &[u8] = include_bytes!("../../../../fonts/inter/Inter-Bold-subset.ttf");

/// Free space around the letters, in mm
const MARGIN: f64 = 5.0;

/// Thickness of the plate, in mm
const THICK: f64 = 2.4;

/// The letters as a solid between two heights
fn standing(words: &Drawing, from: Length, to: Length) -> Result<Solid> {
    words
        .extrude(to - from)?
        .moved((Length::ZERO, Length::ZERO, from))
}

impl Nameplate {
    fn engraved(&self, plate: &Solid, words: &Drawing) -> Result<Solid> {
        let thick = mm(THICK);
        // the letters end 1 mm above the face of the plate, so that no skin stays over them
        plate.cut(&standing(words, thick - self.relief, thick + mm(1.0))?)
    }
}

impl Model for Nameplate {
    const NAME: &str = "nameplate";

    fn read(inputs: &mut Inputs) -> Result<Self> {
        use Lettering::{Engraved, Inlaid, Raised};
        let looks = [
            ("raised", Raised),
            ("engraved", Engraved),
            ("inlaid", Inlaid),
        ];
        Ok(Self {
            text: inputs.text("text", "Workshop", 20)?,
            lettering: inputs.choice("lettering", "raised", &looks)?,
            size: inputs.length("size", mm(14.0), mm(8.0)..=mm(40.0))?,
            relief: inputs.length("relief", mm(0.8), mm(0.4)..=mm(1.6))?,
        })
    }

    fn build(&self, printer: &Printer) -> Result<Design> {
        let thick = mm(THICK);
        let options = TextOptions {
            align: TextAlign::Center,
            ..TextOptions::default()
        };
        let words = Font::parse(FONT)?
            .draw_with(&self.text, self.size, &options)?
            .centered()?;
        let around = words.bounds();
        let margin = 2.0 * mm(MARGIN);
        let plate = Loop::rounded_rectangle(
            around.width() + margin,
            around.height() + margin,
            mm(3.0),
        )?
        .drawing()
        .extrude(thick)?;

        let part = match self.lettering {
            // the letters begin 1 mm inside of the plate, so that both become one body
            Lettering::Raised => {
                let letters = standing(&words, thick - mm(1.0), thick + self.relief)?;
                Part::new("plate", &plate.join(&letters)?)?
            }
            Lettering::Engraved => Part::new("plate", &self.engraved(&plate, &words)?)?,
            // flush with the face, in a filament of their own
            Lettering::Inlaid => {
                let letters = standing(&words, thick - self.relief, thick)?;
                let white = Filament::new(1, "white", Color::rgb(240, 240, 240))?;
                let blue = Filament::new(2, "blue", Color::rgb(30, 80, 180))?;
                Part::of_bodies(
                    "plate",
                    vec![
                        Body::new("base", &self.engraved(&plate, &words)?, &white)?,
                        Body::new("letters", &letters, &blue)?,
                    ],
                )?
            }
        };
        Design::new(printer, vec![part], vec![], vec![])
    }
}
