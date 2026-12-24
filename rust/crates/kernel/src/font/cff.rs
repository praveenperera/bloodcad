//! Glyphs as programs that draw them, as CFF stores them

mod dict;
mod pen;

use super::data::{Data, Entries, KeySize, Span};
use super::outline::Contour;
use super::{FontError, GlyphId};
use dict::{Key, one, two, values};
use pen::{Pen, Routines};

/// Most numbers that may wait for an operator
const MOST_VALUES: usize = 48;

/// A list of pieces of data, as CFF stores glyphs and subroutines
#[derive(Clone, Debug)]
struct Index {
    /// From the list to the end of the table
    list: Span,
    count: u64,
    /// The bytes of each place in the list
    width: u64,
}

impl Index {
    /// Reads the list at `at`, and says where it ends
    fn read(file: Data, table: &Span, at: u64) -> Result<(Self, u64), FontError> {
        let list = table.tail(at)?;
        let t = list.of(file);
        let count = t.u16(0)?;
        if count == 0 {
            let empty = Self {
                list,
                count,
                width: 1,
            };
            return Ok((empty, at + 2));
        }
        let width = t.u8(2)?;
        if !(1..=4).contains(&width) {
            return Err(FontError::Broken);
        }
        let index = Self { list, count, width };
        let end = at + index.place(file, count)?;
        Ok((index, end))
    }

    fn place(&self, file: Data, i: u64) -> Result<u64, FontError> {
        let t = self.list.of(file);
        let offset = (0..self.width).try_fold(0, |offset, k| {
            Ok(offset * 256 + t.u8(3 + i * self.width + k)?)
        })?;
        // places count from the byte before the data
        if offset == 0 {
            return Err(FontError::Broken);
        }
        Ok(2 + (self.count + 1) * self.width + offset)
    }

    fn item(&self, file: Data, i: u64) -> Result<Span, FontError> {
        if i >= self.count {
            return Err(FontError::Broken);
        }
        let from = self.place(file, i)?;
        let to = self.place(file, i + 1)?;
        let length = to.checked_sub(from).ok_or(FontError::Broken)?;
        self.list.part(from, length)
    }
}

/// Where the font says which dictionary names the subroutines of a glyph
#[derive(Clone, Debug)]
enum Parts {
    /// The same for all glyphs
    One(Span),
    /// A font of several parts, with a list that tells the part of each glyph
    Several { choice: Span, parts: Index },
}

/// The outlines of a CFF table
#[derive(Clone, Debug)]
pub(super) struct Cff {
    table: Span,
    glyphs: Index,
    shared: Index,
    parts: Parts,
}

impl Cff {
    pub(super) fn read(file: Data, table: &Span, units: u16) -> Result<Self, FontError> {
        let t = table.of(file);
        if t.u8(0)? != 1 {
            return Err(FontError::Unsupported);
        }
        let (_, names_end) = Index::read(file, table, t.u8(2)?)?;
        let (tops, tops_end) = Index::read(file, table, names_end)?;
        let (_, texts_end) = Index::read(file, table, tops_end)?;
        let (shared, _) = Index::read(file, table, texts_end)?;
        if tops.count != 1 {
            return Err(FontError::Broken);
        }
        let top = tops.item(file, 0)?;
        let find = |key| values(top.of(file), key);
        if find(Key::PROGRAM_KIND)?.is_some_and(|kind| kind != [2.0]) {
            return Err(FontError::Unsupported);
        }
        if let Some(matrix) = find(Key::MATRIX)? {
            let &[xx, xy, yx, yy, _, _] = matrix.as_slice() else {
                return Err(FontError::Broken);
            };
            // the matrix repeats the units of the font, and slanted or stretched ones are very
            // rare
            let is_off = |x: f64| (x * f64::from(units) - 1.0).abs() > 1e-3;
            if is_off(xx) || is_off(yy) || xy != 0.0 || yx != 0.0 {
                return Err(FontError::Unsupported);
            }
        }
        let place = offset(one(find(Key::GLYPHS)?)?)?;
        let (glyphs, _) = Index::read(file, table, place)?;
        let parts = if find(Key::SEVERAL_PARTS)?.is_some() {
            let (list, choice) = (find(Key::PARTS)?, find(Key::CHOICE)?);
            let (list, choice) = (one(list)?, one(choice)?);
            Parts::Several {
                choice: table.tail(offset(choice)?)?,
                parts: Index::read(file, table, offset(list)?)?.0,
            }
        } else {
            Parts::One(top)
        };
        Ok(Self {
            table: table.clone(),
            glyphs,
            shared,
            parts,
        })
    }

    pub(super) fn glyph_count(&self) -> u64 {
        self.glyphs.count
    }

    /// The dictionary that names the subroutines of a glyph
    fn dictionary(&self, file: Data, glyph: GlyphId) -> Result<Span, FontError> {
        let (choice, parts) = match &self.parts {
            Parts::One(top) => return Ok(top.clone()),
            Parts::Several { choice, parts } => (choice.of(file), parts),
        };
        let part = match choice.u8(0)? {
            0 => choice.u8(1 + glyph.number())?,
            3 => {
                let ranges = Entries {
                    at: 3,
                    count: choice.u16(1)?,
                    step: 3,
                    key: KeySize::Short,
                };
                let range = choice.search(ranges, glyph.number())?;
                choice.u8(range.ok_or(FontError::Broken)? + 2)?
            }
            _ => return Err(FontError::Broken),
        };
        parts.item(file, part)
    }

    /// The subroutines of the part of the font that a glyph belongs to, if it has any
    fn own_routines(&self, file: Data, glyph: GlyphId) -> Result<Option<Index>, FontError> {
        let dictionary = self.dictionary(file, glyph)?;
        let (length, at) = two(values(dictionary.of(file), Key::PRIVATE)?)?;
        let (length, at) = (offset(length)?, offset(at)?);
        let private = self.table.part(at, length)?;
        let Some(routines) = values(private.of(file), Key::ROUTINES)? else {
            return Ok(None);
        };
        // the offset counts from the start of this dictionary, but the list lies behind it
        let at = at + offset(one(Some(routines))?)?;
        Ok(Some(Index::read(file, &self.table, at)?.0))
    }

    /// The outline of a glyph
    pub(super) fn contours(&self, file: Data, glyph: GlyphId) -> Result<Vec<Contour>, FontError> {
        let own = self.own_routines(file, glyph)?;
        let routines = Routines {
            file,
            shared: &self.shared,
            own: own.as_ref(),
        };
        let program = self.glyphs.item(file, glyph.number())?;
        Pen::draw(routines, program.of(file))
    }
}

/// Offset, length or number of a piece from a dictionary or a program
fn offset(x: f64) -> Result<u64, FontError> {
    if (0.0..4_294_967_296.0).contains(&x) {
        Ok(x as u64)
    } else {
        Err(FontError::Broken)
    }
}
