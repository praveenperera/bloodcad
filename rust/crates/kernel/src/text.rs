//! Texts as drawings, letter by letter with kerning

mod facets;
mod fill;
mod heights;
mod line;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::fmt;

use crate::affine::Affine2;
use crate::budget::check_budget;
use crate::drawing::Drawing;
use crate::error::ShapeError;
use crate::font::{Contour, Font, FontError, GlyphId};
use crate::tolerance::Tolerance;
use crate::trig::sin_cos;
use crate::vector::{V2, v2};
use facets::spots_of;
use fill::{Spot, filled_area};
use heights::Levels;
use line::{checked_letter_spacing, lines_of};

/// Most characters in one text
const MOST_CHARACTERS: usize = 10_000;

/// Most points around all letters of one text
const MOST_TEXT_POINTS: usize = 500_000;

/// Why a text cannot become a drawing
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextError {
    /// A size outside 0.5 to 2000 mm, a line spacing outside 0.1 to 10, a letter spacing above 10
    /// sizes, or one that moves a letter back to the start of the one before it, or farther
    BadSize,
    /// A line that is longer than its circle, or a circle that is smaller than the letters
    BadBend,
    /// A letter that lies farther than 8000 mm from the origin
    TooLarge,
    /// The font has no glyph for a character. [`Font::has`] tells beforehand
    Missing(char),
    /// A tab or another character that controls instead of drawing. Only line breaks work
    Control(char),
    /// A letter that changes with its neighbors or stacks on them, or runs from right to left
    NeedsShaping(char),
    /// Nothing but spaces
    Blank,
    /// More than 10,000 characters, or more than 500,000 points around all letters. A coarser
    /// tolerance needs fewer points
    TooLong,
    /// Letters that overlap each other in one group of more than 10,000 points
    TooComplex,
    /// The font is broken, or uses something that the engine cannot read
    Font(FontError),
    /// The outlines do not make a sound drawing
    Shape(ShapeError),
}

impl From<FontError> for TextError {
    fn from(e: FontError) -> Self {
        Self::Font(e)
    }
}

impl From<ShapeError> for TextError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let named = |c: &char| format!("U+{:04X}", u32::from(*c));
        match self {
            Self::BadSize => f.write_str("the size or the spacing of a text is out of range"),
            Self::BadBend => f.write_str("a line does not fit on its circle"),
            Self::TooLarge => f.write_str("a letter lies farther than 8 m from the origin"),
            Self::Missing(c) => write!(f, "the font has no letter for {c:?} ({})", named(c)),
            Self::Control(c) => write!(f, "the character {} does not draw anything", named(c)),
            Self::NeedsShaping(c) => write!(
                f,
                "the letter {} joins, stacks or runs from right to left, which is not supported",
                named(c)
            ),
            Self::Blank => f.write_str("the text has nothing to draw"),
            Self::TooLong => f.write_str("the text has too many characters or points"),
            Self::TooComplex => f.write_str("too many letters overlap each other"),
            Self::Font(e) => e.fmt(f),
            Self::Shape(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for TextError {}

/// Which part of each line stands at the start position
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    /// How far a line moves, as a part of its width
    fn shift(self) -> f64 {
        match self {
            Self::Left => 0.0,
            Self::Center => -0.5,
            Self::Right => -1.0,
        }
    }
}

/// How tall round letters are
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoundLetters {
    /// As the font has them. O and 8 reach a little beyond B and X, so that they look as tall
    #[default]
    AsDrawn,
    /// As tall as flat ones, for text of an exact height. O and 8 end where B and X do, and o ends
    /// where x does. So do other round signs, such as & and ?. Accents and tails stay as they are
    Level,
}

/// How far lines and letters stand apart
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextSpacing {
    /// From one baseline to the next, as a multiple of what the font asks for
    pub lines: f64,
    /// Added between two letters, in mm. Letters that get bolder by an offset need twice the
    /// offset here. Less than 0 moves them together, but each has to start after the one before it
    pub letters: f64,
}

impl Default for TextSpacing {
    fn default() -> Self {
        Self {
            lines: 1.0,
            letters: 0.0,
        }
    }
}

/// How to set a text. The defaults are those of brepjs
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextOptions {
    /// Size of the letters in mm, as the height of a line without gaps. Capitals reach about 0.7
    /// of it, and [`Font::size_for_capitals`] gives the size for an exact height
    pub size: f64,
    /// Where the baseline of the first line starts, or its middle or end, as `align` says
    pub start: V2,
    /// Which part of each line stands there
    pub align: TextAlign,
    /// How far lines and letters stand apart
    pub spacing: TextSpacing,
    /// How tall round letters are
    pub round_letters: RoundLetters,
    /// Sets the text along a circle of this radius, for dials and cones. Letters turn with it and
    /// keep their shape. The first baseline touches the circle at `start`, with the center below
    /// it, or above it for a negative radius
    pub bend: Option<f64>,
    /// How closely lines follow the curves of the letters
    ///
    /// The points then go to a grid of 0.00006 mm, which turns very short facets a little more. A
    /// gap below 0.0001 mm is refused as `TooFine`, and so is a curve that needs more than 10,000
    /// facets. Bends within 0.0005 mm stay corners
    pub tolerance: Tolerance,
}

impl Default for TextOptions {
    fn default() -> Self {
        Self {
            size: 16.0,
            start: v2(0.0, 0.0),
            align: TextAlign::default(),
            spacing: TextSpacing::default(),
            round_letters: RoundLetters::default(),
            bend: None,
            tolerance: Tolerance::STANDARD,
        }
    }
}

/// Sizes that hold for every text in a font, in mm for the size they were asked for
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    /// From the baseline to the top of tall letters with accents
    pub ascender: f64,
    /// From the baseline to the bottom of letters such as g. It is negative
    pub descender: f64,
    /// From one baseline to the next
    pub line_height: f64,
}

/// The size of a text in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextMetrics {
    /// The widest line, with the free space around its letters
    pub width: f64,
    /// From the top of the first line to the bottom of the last, for any letters
    pub height: f64,
    /// From the first baseline to the top of the first line
    pub ascender: f64,
    /// From the last baseline to the bottom of the last line. It is negative
    pub descender: f64,
}

impl FontMetrics {
    /// From one baseline to the next
    fn line_step(self, spacing: f64) -> Result<f64, TextError> {
        if (0.1..=10.0).contains(&spacing) {
            Ok(self.line_height * spacing)
        } else {
            Err(TextError::BadSize)
        }
    }
}

impl Font {
    /// The mm of one font unit at a size
    fn scale(&self, size: f64) -> Result<f64, TextError> {
        if (0.5..=2000.0).contains(&size) {
            Ok(size / f64::from(self.units_per_em()))
        } else {
            Err(TextError::BadSize)
        }
    }

    /// Heights that hold for every text of a size in mm
    pub fn metrics(&self, size: f64) -> Result<FontMetrics, TextError> {
        let scale = self.scale(size)?;
        Ok(FontMetrics {
            ascender: f64::from(self.ascender()) * scale,
            descender: f64::from(self.descender()) * scale,
            line_height: f64::from(self.line_height()) * scale,
        })
    }

    /// Measures a text without drawing it. brepjs calls this `textMetrics`
    pub fn measure(
        &self,
        text: &str,
        size: f64,
        spacing: TextSpacing,
    ) -> Result<TextMetrics, TextError> {
        let scale = self.scale(size)?;
        let m = self.metrics(size)?;
        let step = m.line_step(spacing.lines)?;
        let lines = lines_of(self, text)?;
        let letters = checked_letter_spacing(spacing.letters, size)?;
        let mut width = f64::NEG_INFINITY;
        for l in &lines {
            width = width.max(l.width_at(scale, letters)?);
        }
        Ok(TextMetrics {
            width,
            height: m.ascender - m.descender + step * (lines.len() - 1) as f64,
            ascender: m.ascender,
            descender: m.descender,
        })
    }

    /// Draws a text in the sketch plane. brepjs calls this `drawText`, `textBlueprints` or
    /// `sketchText`
    ///
    /// Letters read along x. Kerning is applied. A letter with holes keeps them, and letters or
    /// parts of letters that overlap become one area. Parts that only touch in a point come
    /// 0.004 mm apart. A line break starts a new line below
    ///
    /// Each area has its outline and its holes, made of short lines. A sheet of the drawing raises
    /// them, ready for a union with a part or a cut from one. Let the letters reach into the part
    /// a little, and out of the face for a cut
    pub fn draw(&self, text: &str, options: &TextOptions) -> Result<Drawing, TextError> {
        let scale = self.scale(options.size)?;
        let step = self
            .metrics(options.size)?
            .line_step(options.spacing.lines)?;
        let spacing = checked_letter_spacing(options.spacing.letters, options.size)?;
        let mut glyphs = Glyphs::new(self, options.round_letters)?;
        let mut groups = Groups::default();
        for (i, line) in lines_of(self, text)?.iter().enumerate() {
            let down = step * i as f64;
            let width = line.width_at(scale, spacing)?;
            let origin = options.start + v2(options.align.shift() * width, -down);
            if let Some(radius) = options.bend {
                check_bend(radius, radius - down, width, options.size)?;
            }
            for (k, g) in line.glyphs.iter().enumerate() {
                check_budget()?;
                let half = 0.5 * scale * f64::from(self.advance(g.glyph)?);
                let along = g.x as f64 * scale + spacing * k as f64;
                let place = GlyphPlace {
                    at: origin + v2(along, 0.0),
                    half,
                    scale,
                };
                let place = place.on_line(options.start, options.bend);
                for c in glyphs.contours(g.glyph)? {
                    groups.add(spots_of(c, place, options.tolerance)?)?;
                }
            }
        }
        let mut profiles = Vec::new();
        for g in groups.groups {
            profiles.extend(filled_area(g.contours)?);
        }
        if profiles.is_empty() {
            return Err(TextError::Blank);
        }
        Ok(Drawing::checked(profiles)?)
    }
}

/// Fails for a line that is longer than its circle, or crosses the center and would turn around
///
/// `own` is the radius of the line itself, and `first` that of the first one
fn check_bend(first: f64, own: f64, width: f64, size: f64) -> Result<(), TextError> {
    let fits = own * first > 0.0 && own.abs() >= size && width <= std::f64::consts::TAU * own.abs();
    if fits {
        Ok(())
    } else {
        Err(TextError::BadBend)
    }
}

/// Where a glyph goes, `half` its width before its middle
struct GlyphPlace {
    at: V2,
    half: f64,
    scale: f64,
}

impl GlyphPlace {
    /// Takes the glyph from its own units to its place
    ///
    /// On a circle the middle of the glyph keeps its distance along the line and stands upright
    /// there
    fn on_line(self, start: V2, bend: Option<f64>) -> Affine2 {
        let Self { at, half, scale } = self;
        let Some(radius) = bend else {
            return Affine2 {
                x: v2(scale, 0.0),
                y: v2(0.0, scale),
                origin: at,
            };
        };
        let own = radius + at.y - start.y;
        let (s, c) = sin_cos((at.x + half - start.x) / own);
        let middle = start + v2(own * s, own * c - radius);
        Affine2 {
            x: v2(scale * c, -scale * s),
            y: v2(scale * s, scale * c),
            origin: middle - v2(half * c, -half * s),
        }
    }
}

/// The outlines that a text has used so far
struct Glyphs<'a> {
    font: &'a Font,
    levels: Option<Levels>,
    drawn: HashMap<GlyphId, Vec<Contour>>,
    /// All strokes and contours in `drawn`
    size: usize,
}

impl<'a> Glyphs<'a> {
    fn new(font: &'a Font, round_letters: RoundLetters) -> Result<Self, FontError> {
        let levels = match round_letters {
            RoundLetters::AsDrawn => None,
            RoundLetters::Level => Some(Levels::of(font)?),
        };
        Ok(Self {
            font,
            levels,
            drawn: HashMap::new(),
            size: 0,
        })
    }

    fn contours(&mut self, glyph: GlyphId) -> Result<&[Contour], TextError> {
        if !self.drawn.contains_key(&glyph) {
            let mut contours = self.font.contours(glyph)?;
            // a stroke gives a point unless it is far smaller than any real one, so only a font
            // made to fill the memory gets here before the limit of the points
            self.size += contours.iter().map(|c| 1 + c.strokes.len()).sum::<usize>();
            if self.size > MOST_TEXT_POINTS {
                return Err(TextError::TooLong);
            }
            if let Some(levels) = &self.levels {
                contours = levels.fit(&contours);
            }
            self.drawn.insert(glyph, contours);
        }
        Ok(&self.drawn[&glyph])
    }
}

/// Contours whose boxes overlap, so that they have to be filled together
struct Group {
    low: Spot,
    high: Spot,
    contours: Vec<Vec<Spot>>,
}

#[derive(Default)]
struct Groups {
    groups: Vec<Group>,
    points: usize,
}

impl Group {
    fn meets(&self, b: &Self) -> bool {
        self.low.x <= b.high.x
            && self.high.x >= b.low.x
            && self.low.y <= b.high.y
            && self.high.y >= b.low.y
    }
}

impl Groups {
    fn add(&mut self, spots: Vec<Spot>) -> Result<(), TextError> {
        if spots.len() < 3 {
            return Ok(());
        }
        self.points += spots.len();
        if self.points > MOST_TEXT_POINTS {
            return Err(TextError::TooLong);
        }
        let mut made = Group {
            low: spots.iter().copied().fold(spots[0], Spot::low),
            high: spots.iter().copied().fold(spots[0], Spot::high),
            contours: vec![spots],
        };
        // a larger box can reach more groups, so start over after each merge
        while let Some(i) = self.groups.iter().position(|g| g.meets(&made)) {
            let mut near = self.groups.swap_remove(i);
            near.low = near.low.low(made.low);
            near.high = near.high.high(made.high);
            near.contours.append(&mut made.contours);
            made = near;
        }
        self.groups.push(made);
        Ok(())
    }
}
