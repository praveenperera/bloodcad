//! The parts of a GLB file

use std::str::from_utf8;

use crate::error::{ImportError, ImportErrorKind};

/// Most bytes of the text that describes the scene. An entry of a few bytes takes many times that
/// in memory
const MOST_TEXT: usize = 67_108_864;

/// A GLB file taken apart
pub(super) struct Chunks<'a> {
    /// The text that describes the scene
    pub(super) text: &'a str,
    /// The binary part, or empty
    pub(super) body: &'a [u8],
}

pub(super) fn split(data: &[u8]) -> Result<Chunks<'_>, ImportError> {
    let syntax = ImportErrorKind::BadSyntax;
    if !data.starts_with(b"glTF") {
        return Err(syntax.on_line(1));
    }
    let wrong = |wanted: usize| ImportErrorKind::WrongLength {
        wanted: wanted as u64,
        found: data.len() as u64,
    };
    if data.len() < 20 {
        return Err(wrong(20).into());
    }
    if word(data, 4) != 2 {
        return Err(ImportErrorKind::Unsupported.into());
    }
    let whole = word(data, 8) as usize;
    if whole != data.len() {
        return Err(wrong(whole).into());
    }
    let mut end = 12;
    // the kind of the next chunk and its content
    let mut next = || {
        let head = data.get(end..end + 8).ok_or(wrong(end + 8))?;
        let start = end + 8;
        end = start + word(head, 0) as usize;
        let content = data.get(start..end).ok_or(wrong(end))?;
        Ok::<_, ImportErrorKind>((&head[4..], content, end < data.len()))
    };
    let (kind, text, mut has_more) = next()?;
    if kind != b"JSON" {
        return Err(syntax.on_line(1));
    }
    if text.len() > MOST_TEXT {
        let (bytes, most) = (text.len(), MOST_TEXT);
        return Err(ImportErrorKind::TooLong { bytes, most }.into());
    }
    // other kinds of chunks may follow, but the binary part is always the second one
    let mut body: Option<&[u8]> = None;
    while has_more {
        let (kind, content, more) = next()?;
        body = body.or(Some(if kind == b"BIN\0" { content } else { &[] }));
        has_more = more;
    }
    let text = from_utf8(text).map_err(|e| {
        let before = &text[..e.valid_up_to()];
        syntax.on_line(1 + before.iter().filter(|&&b| b == b'\n').count())
    })?;
    Ok(Chunks {
        text,
        body: body.unwrap_or_default(),
    })
}

/// Four bytes as a whole number
pub(super) fn word(data: &[u8], at: usize) -> u32 {
    let bytes = [data[at], data[at + 1], data[at + 2], data[at + 3]];
    u32::from_le_bytes(bytes)
}

#[cfg(kani)]
mod proofs;
