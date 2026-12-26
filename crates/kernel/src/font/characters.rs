//! Which glyph draws a character

use super::FontError;
use super::data::{Data, Span};
use super::directory::Directory;

/// The map from characters to glyphs, in one of the two forms that hold Unicode
#[derive(Clone, Debug)]
pub(super) enum Characters {
    /// Format 4, for the first 65536 characters
    Segments(Span),
    /// Format 12, for all of them
    Groups(Span),
}

impl Characters {
    pub(super) fn read(d: &Directory) -> Result<Self, FontError> {
        let span = d.need(b"cmap")?;
        let cmap = span.of(d.file);
        let mut best = None;
        for i in 0..cmap.u16(2)? {
            // format 14 for variants sits at encoding 5 of the Unicode platform
            let is_unicode = match (cmap.u16(4 + 8 * i)?, cmap.u16(6 + 8 * i)?) {
                (0, encoding) => encoding != 5,
                (platform, encoding) => platform == 3 && matches!(encoding, 1 | 10),
            };
            if !is_unicode {
                continue;
            }
            let at = cmap.u32(8 + 8 * i)?;
            // groups reach every character, segments only the first 65536
            match cmap.u16(at)? {
                12 => best = Some(Self::Groups(span.tail(at)?)),
                4 if best.is_none() => best = Some(Self::Segments(span.tail(at)?)),
                _ => {}
            }
        }
        best.ok_or(FontError::NoCharacterMap)
    }

    /// The number of the glyph as the font gives it, which may lie beyond its glyphs. 0 stands for
    /// a character without one
    pub(super) fn glyph(&self, file: Data, character: char) -> Result<u64, FontError> {
        let c = u64::from(u32::from(character));
        match self {
            Self::Segments(span) => in_segments(span.of(file), c),
            Self::Groups(span) => in_groups(span.of(file), c),
        }
    }
}

fn in_segments(t: Data, c: u64) -> Result<u64, FontError> {
    if c > 0xffff {
        return Ok(0);
    }
    let twice = t.u16(6)?;
    if twice % 2 != 0 {
        return Err(FontError::Broken);
    }
    for i in 0..twice / 2 {
        if c > t.u16(14 + 2 * i)? {
            continue;
        }
        let start = t.u16(16 + twice + 2 * i)?;
        if c < start {
            return Ok(0);
        }
        let delta = t.u16(16 + 2 * twice + 2 * i)?;
        let offset_at = 16 + 3 * twice + 2 * i;
        let offset = t.u16(offset_at)?;
        // the last segment of many fonts holds an offset that leads nowhere
        if offset == 0 || offset == 0xffff {
            return Ok((c + delta) % 65536);
        }
        let glyph = t.u16(offset_at + offset + 2 * (c - start))?;
        return Ok(if glyph == 0 {
            0
        } else {
            (glyph + delta) % 65536
        });
    }
    Ok(0)
}

fn in_groups(t: Data, c: u64) -> Result<u64, FontError> {
    let (mut low, mut high) = (0, t.u32(12)?);
    while low < high {
        let middle = (low + high) / 2;
        let start = t.u32(16 + 12 * middle)?;
        if c < start {
            high = middle;
        } else if c > t.u32(20 + 12 * middle)? {
            low = middle + 1;
        } else {
            return Ok(t.u32(24 + 12 * middle)? + c - start);
        }
    }
    Ok(0)
}
