//! Letters as drawings

use std::sync::Arc;

use bloodcad_kernel::{self as kernel, FontError, RoundLetters, TextAlign, TextError, TextSpacing};
use bloodcad_units::Length;

use crate::drawing::Drawing;
use crate::fault::{Fault, FaultCode, Result};

/// A TrueType or OpenType font
#[derive(Clone, Debug)]
pub struct Font(Arc<kernel::Font>);

/// How a text is set, for [`Font::draw_with`]. The defaults are those of [`Font::draw`]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextOptions {
    /// Which part of each line stands at the origin
    pub align: TextAlign,
    /// From one line to the next, as a multiple of what the font asks for
    pub line_spacing: f64,
    /// Added between two letters. Letters that grow by an offset need twice the offset here. Less
    /// than 0 moves them together
    pub letter_spacing: Length,
    /// How tall round letters are
    pub round_letters: RoundLetters,
    /// Sets the text along a circle of this radius, whose top is the origin. With a negative radius
    /// the origin is its bottom, and the letters stand inside
    pub bend: Option<Length>,
}

impl Default for TextOptions {
    fn default() -> Self {
        let TextSpacing { lines, letters } = TextSpacing::default();
        Self {
            align: TextAlign::default(),
            line_spacing: lines,
            letter_spacing: Length::mm(letters),
            round_letters: RoundLetters::default(),
            bend: None,
        }
    }
}

impl TextOptions {
    fn spacing(&self) -> TextSpacing {
        TextSpacing {
            lines: self.line_spacing,
            letters: self.letter_spacing.in_mm(),
        }
    }
}

/// The room that a text takes, which is the same for all letters of a font but for the width
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextRoom {
    /// The widest line, with the free space around its letters
    pub width: Length,
    /// From the top of the first line to the bottom of the last
    pub height: Length,
    /// From the first baseline up to the top of the first line
    pub above: Length,
    /// From the last baseline down to the bottom of the last line, as a length above zero
    pub below: Length,
}

impl Font {
    /// Takes the content of a font file, as the engine reads no files itself
    ///
    /// A glyph is looked at once a text uses it, so a broken one shows there
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        kernel::Font::parse(bytes)
            .map(|f| Self(Arc::new(f)))
            .map_err(|e| bad_font("font", e))
    }

    /// The content of the file, which is part of the digest of a design
    pub fn bytes(&self) -> &[u8] {
        self.0.bytes()
    }

    /// Whether the font has a letter for a character
    pub fn has(&self, character: char) -> Result<bool> {
        self.0.has(character).map_err(|e| bad_font("font", e))
    }

    /// A text that starts at the origin, with the letters of its first line on the x axis
    ///
    /// `size` is that of the font, as in a word processor. Capitals are about 0.7 of it, and
    /// [`Font::size_for_capitals`] gives the size for an exact height. A line break starts a new
    /// line below
    ///
    /// Let the letters reach into a part a little before they are joined to it, and out of its face
    /// before they are cut from it
    pub fn draw(&self, text: &str, size: Length) -> Result<Drawing> {
        self.draw_with(text, size, &TextOptions::default())
    }

    /// The same with other spacing and alignment, or along a circle
    pub fn draw_with(&self, text: &str, size: Length, options: &TextOptions) -> Result<Drawing> {
        let options = kernel::TextOptions {
            size: size.in_mm(),
            align: options.align,
            spacing: options.spacing(),
            round_letters: options.round_letters,
            bend: options.bend.map(Length::in_mm),
            ..kernel::TextOptions::default()
        };
        let made = self.0.draw(text, &options).map_err(refused)?;
        Ok(Drawing(Arc::new(made)))
    }

    /// The room that a text takes on a straight line, without drawing it
    pub fn measure(&self, text: &str, size: Length, options: &TextOptions) -> Result<TextRoom> {
        let m = self
            .0
            .measure(text, size.in_mm(), options.spacing())
            .map_err(refused)?;
        Ok(TextRoom {
            width: Length::mm(m.width),
            height: Length::mm(m.height),
            above: Length::mm(m.ascender),
            below: Length::mm(-m.descender),
        })
    }

    /// How tall flat capitals such as H are at a size
    pub fn capital_height(&self, size: Length) -> Result<Length> {
        let height = self.0.capital_height(size.in_mm()).map_err(refused)?;
        Ok(Length::mm(height))
    }

    /// The size at which flat capitals such as H have a height
    pub fn size_for_capitals(&self, height: Length) -> Result<Length> {
        let size = self.0.size_for_capitals(height.in_mm()).map_err(refused)?;
        Ok(Length::mm(size))
    }
}

fn bad_font(step: &str, e: FontError) -> Fault {
    let fault = Fault::new(FaultCode::BadFont, step, e.to_string());
    match e {
        FontError::Packed => fault.hint("convert the font to a single TTF or OTF file"),
        _ => fault.hint("use another font file, or save this one again with a font editor"),
    }
}

/// Says why a text cannot be drawn or measured, and what helps
fn refused(e: TextError) -> Fault {
    let (code, hint) = match e {
        TextError::Font(e) => return bad_font("text", e),
        TextError::Shape(e) => return Fault::of_shape("text", e),
        TextError::BadSize => (
            FaultCode::BadSize,
            "use a size from 0.5 to 2000 mm, a line spacing from 0.1 to 10, and a letter spacing \
             of less than 10 sizes that keeps the letters in order",
        ),
        TextError::BadBend => (
            FaultCode::BadSize,
            "use a larger radius, a smaller size or fewer letters",
        ),
        TextError::TooLarge => (FaultCode::OutOfReach, "use a smaller size or shorter lines"),
        TextError::Missing(_) => (
            FaultCode::MissingGlyph,
            "use a font that has the letter, or another letter",
        ),
        TextError::Control(_) => (
            FaultCode::BadText,
            "use spaces instead of tabs, and only \"\\n\" to start a new line",
        ),
        TextError::NeedsShaping(_) => (
            FaultCode::BadText,
            "use letters that stand on their own from left to right, and é as one character",
        ),
        TextError::Blank => (
            FaultCode::BadText,
            "leave the drawing out for an empty text",
        ),
        TextError::TooLong => (FaultCode::TooFine, "use fewer or simpler letters"),
        TextError::TooComplex => (
            FaultCode::TooFine,
            "move the letters apart with more letter spacing",
        ),
    };
    Fault::new(code, "text", e.to_string()).hint(hint)
}
