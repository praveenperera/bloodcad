//! Which glyph stands where on its line

use super::{MOST_CHARACTERS, TextError};
use crate::budget::check_budget;
use crate::font::{Font, GlyphId};

/// A glyph with its place on the line and the place where its own room ends, in font units
#[derive(Clone, Copy, Debug)]
pub(super) struct Set {
    pub(super) glyph: GlyphId,
    pub(super) x: i64,
    pub(super) end: i64,
}

/// One line of glyphs
#[derive(Clone, Debug, Default)]
pub(super) struct Line {
    pub(super) glyphs: Vec<Set>,
}

impl Line {
    /// Where the next letter would start without kerning, in font units
    fn width(&self) -> i64 {
        self.glyphs.last().map_or(0, |g| g.end)
    }

    /// How wide the line gets with extra room between its letters. Every letter has to start after
    /// the one before it
    pub(super) fn width_at(&self, scale: f64, spacing: f64) -> Result<f64, TextError> {
        if spacing == 0.0 {
            return Ok(self.width() as f64 * scale);
        }
        for pair in self.glyphs.windows(2) {
            if (pair[1].x - pair[0].x) as f64 * scale + spacing <= 0.0 {
                return Err(TextError::BadSize);
            }
        }
        // a wide letter can reach beyond a narrow one that moves into it
        let ends = self.glyphs.iter().enumerate();
        Ok(ends.fold(0.0, |width, (k, g)| {
            width.max(g.end as f64 * scale + spacing * k as f64)
        }))
    }
}

/// The extra room between letters, after a check
pub(super) fn checked_letter_spacing(spacing: f64, size: f64) -> Result<f64, TextError> {
    if (-10.0 * size..=10.0 * size).contains(&spacing) {
        Ok(spacing)
    } else {
        Err(TextError::BadSize)
    }
}

/// Whether letters of this script join, stack or run from right to left, or the character is an
/// accent on its own
fn needs_shaping(c: char) -> bool {
    matches!(
        u32::from(c),
        0x0300..=0x036f
            | 0x0590..=0x109f
            | 0x1780..=0x18af
            | 0x1ab0..=0x1aff
            | 0x1dc0..=0x1dff
            | 0x200d
            | 0x202a..=0x202e
            | 0x20d0..=0x20ff
            | 0xa800..=0xabff
            | 0xfb1d..=0xfdff
            | 0xfe00..=0xfe2f
            | 0xfe70..=0xfeff
            | 0x10800..=0x11fff
            | 0x1e800..=0x1efff
    )
}

/// The lines of a text with their glyphs. There is always at least one
pub(super) fn lines_of(font: &Font, text: &str) -> Result<Vec<Line>, TextError> {
    let mut lines = Vec::new();
    let mut line = Line::default();
    // files from Windows break lines with two characters
    let mut characters = text.chars().peekable();
    let mut count = 0;
    while let Some(c) = characters.next() {
        if c == '\r' && characters.peek() == Some(&'\n') {
            continue;
        }
        count += 1;
        if count > MOST_CHARACTERS {
            return Err(TextError::TooLong);
        }
        if c == '\n' {
            lines.push(std::mem::take(&mut line));
            continue;
        }
        // a font can make every one of them search through large tables
        check_budget()?;
        if c.is_control() {
            return Err(TextError::Control(c));
        }
        if needs_shaping(c) {
            return Err(TextError::NeedsShaping(c));
        }
        let glyph = font.glyph(c)?.ok_or(TextError::Missing(c))?;
        let mut x = line.width();
        if let Some(before) = line.glyphs.last() {
            x += font.kerning(before.glyph, glyph)?;
        }
        let end = x + i64::from(font.advance(glyph)?);
        line.glyphs.push(Set { glyph, x, end });
    }
    lines.push(line);
    Ok(lines)
}
