//! The list of tables at the start of a font

use super::FontError;
use super::data::{Data, Span, Tag};

/// The tables of a font file by name
pub(super) struct Directory<'a> {
    pub(super) file: Data<'a>,
    tables: Vec<(Tag, Span)>,
}

impl<'a> Directory<'a> {
    pub(super) fn read(bytes: &'a [u8]) -> Result<Self, FontError> {
        let file = Data(bytes);
        if bytes.len() < 12 {
            return Err(FontError::NotAFont);
        }
        match &file.tag(0)?.0 {
            b"wOFF" | b"wOF2" | b"ttcf" => return Err(FontError::Packed),
            [0, 1, 0, 0] | b"true" | b"OTTO" => {}
            _ => return Err(FontError::NotAFont),
        }
        let read = |i: u64| {
            let entry = 12 + 16 * i;
            let span = file.span(file.u32(entry + 8)?, file.u32(entry + 12)?)?;
            Ok((file.tag(entry)?, span))
        };
        let tables = (0..file.u16(4)?).map(read).collect::<Result<_, _>>()?;
        Ok(Self { file, tables })
    }

    pub(super) fn find(&self, name: &[u8; 4]) -> Option<&Span> {
        self.tables
            .iter()
            .find(|(tag, _)| tag.0 == *name)
            .map(|(_, span)| span)
    }

    pub(super) fn need(&self, name: &[u8; 4]) -> Result<&Span, FontError> {
        self.find(name).ok_or(FontError::MissingTable)
    }
}
