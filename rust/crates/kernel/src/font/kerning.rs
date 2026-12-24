//! How much closer or farther two neighbors stand than their widths say

use super::data::{Data, Entries, KeySize, Span, Tag};
use super::directory::Directory;
use super::{FontError, GlyphId};

/// Most lookups for kerning in one font, and most subtables in one of them. Large fonts have a few
/// dozen
const MOST_LOOKUPS: usize = 128;
const MOST_SUBTABLES: u64 = 512;

/// Where the distances between pairs of letters are
#[derive(Clone, Debug)]
pub(super) enum Kerning {
    None,
    /// The older table of pairs
    Pairs(Span),
    /// The lookups with these numbers
    Lookups {
        table: Span,
        chosen: Vec<u64>,
    },
}

impl Kerning {
    /// Lookups win over the older table of pairs, as in other programs
    pub(super) fn read(d: &Directory) -> Result<Self, FontError> {
        if let Some(table) = d.find(b"GPOS") {
            let chosen = chosen_lookups(table.of(d.file))?;
            if !chosen.is_empty() {
                let table = table.clone();
                return Ok(Self::Lookups { table, chosen });
            }
        }
        Ok(d.find(b"kern").cloned().map_or(Self::None, Self::Pairs))
    }

    /// In font units
    pub(super) fn between(
        &self,
        file: Data,
        left: GlyphId,
        right: GlyphId,
    ) -> Result<i64, FontError> {
        let pair = Pair {
            left: left.number(),
            right: right.number(),
        };
        match self {
            Self::None => Ok(0),
            Self::Pairs(table) => pair.in_pairs(table.of(file)),
            Self::Lookups { table, chosen } => {
                let lookups = table.of(file).follow(8)?;
                let count = lookups.u16(0)?;
                chosen.iter().try_fold(0, |sum, &i| {
                    if i >= count {
                        return Err(FontError::Broken);
                    }
                    let lookup = lookups.follow(2 + 2 * i)?;
                    Ok(sum + i64::from(pair.in_lookup(lookup)?))
                })
            }
        }
    }
}

/// The lookups that the default language of the Latin script uses for kerning
///
/// A font without Latin rules gives them in its default script. If a font has both, only the Latin
/// ones are complete for Latin letters
fn chosen_lookups(t: Data) -> Result<Vec<u64>, FontError> {
    if t.u16(0)? != 1 {
        return Err(FontError::Broken);
    }
    let scripts = t.follow(4)?;
    let features = t.follow(6)?;
    let feature_count = features.u16(0)?;
    let mut chosen = Vec::new();
    let Some(script) = default_script(scripts)? else {
        return Ok(chosen);
    };
    if script.u16(0)? == 0 {
        return Ok(chosen);
    }
    let language = script.follow(0)?;
    for k in 0..language.u16(4)? {
        let number = language.u16(6 + 2 * k)?;
        if number >= feature_count {
            return Err(FontError::Broken);
        }
        if features.tag(2 + 6 * number)? != Tag(*b"kern") {
            continue;
        }
        let feature = features.follow(6 + 6 * number)?;
        let count = feature.u16(2)?;
        if chosen.len() as u64 + count > MOST_LOOKUPS as u64 {
            return Err(FontError::TooComplex);
        }
        for m in 0..count {
            chosen.push(feature.u16(4 + 2 * m)?);
        }
    }
    chosen.sort_unstable();
    chosen.dedup();
    Ok(chosen)
}

/// The rules for Latin letters, or else those for every script
fn default_script(scripts: Data) -> Result<Option<Data>, FontError> {
    for wanted in [Tag(*b"latn"), Tag(*b"DFLT")] {
        for i in 0..scripts.u16(0)? {
            if scripts.tag(2 + 6 * i)? == wanted {
                return scripts.follow(6 + 6 * i).map(Some);
            }
        }
    }
    Ok(None)
}

/// The numbers of two glyphs that stand next to each other
#[derive(Clone, Copy)]
struct Pair {
    left: u64,
    right: u64,
}

impl Pair {
    /// The first subtable that knows the pair decides
    fn in_lookup(self, lookup: Data) -> Result<i16, FontError> {
        let count = lookup.u16(4)?;
        if count > MOST_SUBTABLES {
            return Err(FontError::TooComplex);
        }
        for i in 0..count {
            let mut kind = lookup.u16(0)?;
            let mut sub = lookup.follow(6 + 2 * i)?;
            if kind == 9 {
                // an extension only adds a longer offset
                kind = sub.u16(2)?;
                sub = sub.tail(sub.u32(4)?)?;
            }
            if kind != 2 {
                continue;
            }
            if let Some(by) = self.in_subtable(sub)? {
                return Ok(by);
            }
        }
        Ok(0)
    }

    fn in_subtable(self, t: Data) -> Result<Option<i16>, FontError> {
        let Some(place) = covered(t.follow(2)?, self.left)? else {
            return Ok(None);
        };
        let (first, second) = (Adjustment(t.u16(4)?), Adjustment(t.u16(6)?));
        let step = first.size() + second.size();
        match t.u16(0)? {
            1 => {
                if place >= t.u16(8)? {
                    return Err(FontError::Broken);
                }
                let pairs = t.follow(10 + 2 * place)?;
                let list = Entries {
                    at: 2,
                    count: pairs.u16(0)?,
                    step: 2 + step,
                    key: KeySize::Short,
                };
                match pairs.search(list, self.right)? {
                    Some(at) if pairs.u16(at)? == self.right => {
                        first.width(pairs, at + 2).map(Some)
                    }
                    _ => Ok(None),
                }
            }
            2 => {
                let a = class_of(t.follow(8)?, self.left)?;
                let b = class_of(t.follow(10)?, self.right)?;
                let columns = t.u16(14)?;
                if a >= t.u16(12)? || b >= columns {
                    return Ok(None);
                }
                first.width(t, 16 + (a * columns + b) * step).map(Some)
            }
            _ => Err(FontError::Broken),
        }
    }

    /// Sums the horizontal pairs of the older table, in its Microsoft and its Apple form
    fn in_pairs(self, t: Data) -> Result<i64, FontError> {
        let is_apple = t.u16(0)? == 1;
        let (count, mut at, header) = if is_apple {
            (t.u32(4)?, 8, 8)
        } else {
            (t.u16(2)?, 4, 6)
        };
        let mut sum = 0;
        for i in 0..count {
            let length = if is_apple { t.u32(at)? } else { t.u16(at + 2)? };
            let coverage = t.u16(at + 4)?;
            // pairs along the line only, neither limits nor shifts across it
            let is_wanted = if is_apple {
                coverage & 0xe0ff == 0
            } else {
                coverage & 0xff07 == 1
            };
            if is_wanted {
                let key = self.left * 65536 + self.right;
                let list = Entries {
                    at: at + header + 8,
                    count: t.u16(at + header)?,
                    step: 6,
                    key: KeySize::Long,
                };
                if let Some(pair) = t.search(list, key)?
                    && t.u32(pair)? == key
                {
                    sum += i64::from(t.i16(pair + 4)?);
                }
            }
            // a long table overflows its 16 bit length, so nothing can follow it
            if length < header {
                return Err(FontError::Broken);
            }
            if i + 1 < count {
                at += length;
            }
        }
        Ok(sum)
    }
}

/// Which numbers a change of a glyph consists of. Each set bit adds one of 16 bits
#[derive(Clone, Copy)]
struct Adjustment(u64);

impl Adjustment {
    /// The bit of the change of width
    const WIDTH: u64 = 4;

    /// In bytes
    fn size(self) -> u64 {
        2 * u64::from((self.0 & 0xff).count_ones())
    }

    /// The change of width in the adjustment at `at`
    fn width(self, t: Data, at: u64) -> Result<i16, FontError> {
        if self.0 & Self::WIDTH == 0 {
            return Ok(0);
        }
        let before = Self(self.0 & (Self::WIDTH - 1));
        t.i16(at + before.size())
    }
}

/// Finds the range of three numbers, first, last and a value, that holds a glyph
fn range_of(t: Data, glyph: u64) -> Result<Option<u64>, FontError> {
    let ranges = Entries {
        at: 4,
        count: t.u16(2)?,
        step: 6,
        key: KeySize::Short,
    };
    match t.search(ranges, glyph)? {
        Some(entry) if glyph <= t.u16(entry + 2)? => Ok(Some(entry)),
        _ => Ok(None),
    }
}

/// The place of a glyph in the list of those that a subtable covers
fn covered(t: Data, glyph: u64) -> Result<Option<u64>, FontError> {
    match t.u16(0)? {
        1 => {
            let glyphs = Entries {
                at: 4,
                count: t.u16(2)?,
                step: 2,
                key: KeySize::Short,
            };
            match t.search(glyphs, glyph)? {
                Some(entry) if t.u16(entry)? == glyph => Ok(Some((entry - 4) / 2)),
                _ => Ok(None),
            }
        }
        2 => match range_of(t, glyph)? {
            Some(entry) => Ok(Some(t.u16(entry + 4)? + glyph - t.u16(entry)?)),
            None => Ok(None),
        },
        _ => Err(FontError::Broken),
    }
}

/// The class of a glyph, which is 0 for one that the table leaves out
fn class_of(t: Data, glyph: u64) -> Result<u64, FontError> {
    match t.u16(0)? {
        1 => {
            let first = t.u16(2)?;
            match glyph.checked_sub(first) {
                Some(i) if i < t.u16(4)? => t.u16(6 + 2 * i),
                _ => Ok(0),
            }
        }
        2 => match range_of(t, glyph)? {
            Some(entry) => t.u16(entry + 4),
            None => Ok(0),
        },
        _ => Err(FontError::Broken),
    }
}
