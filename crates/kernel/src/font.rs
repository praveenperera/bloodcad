//! TrueType and OpenType fonts: characters, widths, kerning and the curves of glyphs

mod cff;
mod characters;
mod data;
mod directory;
mod kerning;
mod outline;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;
mod truetype;

use std::fmt;
use std::sync::Arc;

use cff::Cff;
use characters::Characters;
use data::{Data, Span};
use directory::Directory;
use kerning::Kerning;
use truetype::{PlaceSize, TrueType};

pub(crate) use outline::{Contour, bounds_of};

/// Why a font cannot be used
///
/// Fonts often come from the internet, so every offset, length and count in one is checked
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontError {
    /// The data does not start like a TrueType or OpenType font
    NotAFont,
    /// A web font (WOFF) or a collection (TTC). Convert it to a single TTF or OTF file first
    Packed,
    /// A table that every font needs is not there
    MissingTable,
    /// An offset or a length leads out of the data
    Truncated,
    /// Numbers in the font contradict each other
    Broken,
    /// No Unicode character map in format 4 or 12
    NoCharacterMap,
    /// A glyph number that the font does not have
    StrayGlyph,
    /// A valid part of the format that the engine cannot read, such as accents built by character
    /// codes
    Unsupported,
    /// Glyphs made of glyphs, or subroutines within subroutines, beyond any real font
    TooDeep,
    /// A glyph with more points, parts or steps than any real font has
    TooComplex,
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAFont => "the data is not a TrueType or OpenType font",
            Self::Packed => "the data is a web font or a collection, and not a single TTF or OTF",
            Self::MissingTable => "a table that every font needs is not there",
            Self::Truncated => "an offset or a length in the font leads out of its data",
            Self::Broken => "numbers in the font contradict each other",
            Self::NoCharacterMap => "the font has no map of Unicode characters",
            Self::StrayGlyph => "the font names a glyph that it does not have",
            Self::Unsupported => "the font uses a part of the format that is not supported",
            Self::TooDeep => "a glyph of the font is nested too deep",
            Self::TooComplex => "a glyph of the font has too many points, parts or steps",
        })
    }
}

impl std::error::Error for FontError {}

/// The number of a glyph that the font has. [`Glyphs::glyph`] makes them
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GlyphId(u16);

impl GlyphId {
    fn number(self) -> u64 {
        self.0.into()
    }
}

/// How many glyphs a font has
#[derive(Clone, Copy, Debug)]
struct Glyphs(u16);

impl Glyphs {
    fn glyph(self, number: u64) -> Result<GlyphId, FontError> {
        let known = u16::try_from(number).ok().filter(|&n| n < self.0);
        known.map(GlyphId).ok_or(FontError::StrayGlyph)
    }
}

/// Where the outlines are
#[derive(Clone, Debug)]
enum Outlines {
    TrueType(TrueType),
    Cff(Cff),
}

/// How far each glyph moves the pen
#[derive(Clone, Debug)]
struct Advances {
    table: Span,
    /// At least 1. The last one holds for all glyphs beyond the list
    count: u64,
}

/// A TrueType or OpenType font. Cheap to clone
///
/// Reading a font checks its tables. A glyph is read when text uses it, so a broken glyph fails
/// there
#[derive(Clone, Debug)]
pub struct Font {
    bytes: Arc<[u8]>,
    units: u16,
    ascender: i16,
    descender: i16,
    line_gap: i16,
    glyphs: Glyphs,
    advances: Advances,
    characters: Characters,
    outlines: Outlines,
    kerning: Kerning,
}

impl Font {
    /// Reads the content of a TTF or OTF file
    ///
    /// Outlines may be TrueType or CFF. A variable font gives its default style
    pub fn parse(bytes: impl Into<Arc<[u8]>>) -> Result<Self, FontError> {
        let bytes = bytes.into();
        let d = Directory::read(&bytes)?;
        let table = |name| Ok(d.need(name)?.of(d.file));
        let head = table(b"head")?;
        let units = head.u16(18)?;
        if head.u32(12)? != 0x5f0f_3cf5 || !(16..=16384).contains(&units) {
            return Err(FontError::Broken);
        }
        let units = units as u16;
        let glyph_count = table(b"maxp")?.u16(4)?;
        let hhea = table(b"hhea")?;
        let advances = Advances {
            table: d.need(b"hmtx")?.clone(),
            count: hhea.u16(34)?,
        };
        if glyph_count == 0 || advances.count == 0 || advances.count > glyph_count {
            return Err(FontError::Broken);
        }
        if advances.table.len() < 4 * advances.count {
            return Err(FontError::Truncated);
        }
        let outlines = if let Some(glyphs) = d.find(b"glyf") {
            let places = d.need(b"loca")?;
            let size = match head.u16(50)? {
                0 => PlaceSize::Short,
                1 => PlaceSize::Long,
                _ => return Err(FontError::Broken),
            };
            if places.len() < (glyph_count + 1) * size.bytes() {
                return Err(FontError::Truncated);
            }
            Outlines::TrueType(TrueType {
                places: places.clone(),
                size,
                glyphs: glyphs.clone(),
            })
        } else {
            let cff = Cff::read(d.file, d.need(b"CFF ")?, units)?;
            if cff.glyph_count() != glyph_count {
                return Err(FontError::Broken);
            }
            Outlines::Cff(cff)
        };
        // the first version of this table is shorter and has no gap
        let line_gap = match d.find(b"OS/2").map(|t| t.of(d.file)) {
            Some(t) if t.len() >= 74 => t.i16(72)?,
            _ => 0,
        };
        let characters = Characters::read(&d)?;
        let kerning = Kerning::read(&d)?;
        let (ascender, descender) = (hhea.i16(4)?, hhea.i16(6)?);
        Ok(Self {
            units,
            ascender,
            descender,
            line_gap,
            glyphs: Glyphs(glyph_count as u16),
            advances,
            characters,
            outlines,
            kerning,
            bytes,
        })
    }

    /// The content of the file
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Whether the font has a glyph for a character
    pub fn has(&self, character: char) -> Result<bool, FontError> {
        Ok(self.glyph(character)?.is_some())
    }

    fn file(&self) -> Data<'_> {
        Data(&self.bytes)
    }

    /// The glyph of a character, or nothing when the font has none for it
    pub(crate) fn glyph(&self, character: char) -> Result<Option<GlyphId>, FontError> {
        let number = self.characters.glyph(self.file(), character)?;
        // glyph 0 stands for a missing character
        let glyph = self.glyphs.glyph(number)?;
        Ok((number != 0).then_some(glyph))
    }

    /// How far the next letter starts from this one, in font units
    pub(crate) fn advance(&self, glyph: GlyphId) -> Result<u16, FontError> {
        let i = glyph.number().min(self.advances.count - 1);
        let width = self.advances.table.of(self.file()).u16(4 * i)?;
        Ok(width as u16)
    }

    /// How much closer or farther two neighbors stand than their widths say, in font units
    pub(crate) fn kerning(&self, left: GlyphId, right: GlyphId) -> Result<i64, FontError> {
        self.kerning.between(self.file(), left, right)
    }

    /// The outline of a glyph. A space has none
    pub(crate) fn contours(&self, glyph: GlyphId) -> Result<Vec<Contour>, FontError> {
        match &self.outlines {
            Outlines::TrueType(t) => t.contours(self.file(), self.glyphs, glyph),
            Outlines::Cff(c) => c.contours(self.file(), glyph),
        }
    }

    /// How many units of the font make up its size
    pub fn units_per_em(&self) -> u16 {
        self.units
    }

    /// From the baseline to the top of tall letters with accents, in font units
    pub(crate) fn ascender(&self) -> i32 {
        self.ascender.into()
    }

    /// From the baseline to the bottom of letters such as g, in font units. It is negative
    pub(crate) fn descender(&self) -> i32 {
        self.descender.into()
    }

    /// From one baseline to the next, in font units
    pub(crate) fn line_height(&self) -> i32 {
        self.ascender() - self.descender() + i32::from(self.line_gap)
    }
}
