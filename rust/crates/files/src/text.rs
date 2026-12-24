//! Lines, words and numbers of text files

use std::str::from_utf8;

use bloodcad_kernel::{
    ShapeErrorKind::OutOfReach,
    {V3, v3},
};

use crate::error::{ImportError, ImportErrorKind};

/// Most bytes of a file, or of a file inside an archive
pub const MOST_BYTES: usize = 536_870_912;

/// Refuses files beyond [`MOST_BYTES`]
pub(crate) fn check_length(data: &[u8]) -> Result<(), ImportError> {
    if data.len() > MOST_BYTES {
        return Err(ImportErrorKind::TooLong {
            bytes: data.len(),
            most: MOST_BYTES,
        }
        .into());
    }
    Ok(())
}

/// The text without the mark that some editors put in front of UTF-8
pub(crate) fn without_mark(data: &[u8]) -> &[u8] {
    data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data)
}

/// The lines of a text without their ends, which may be those of Windows. An empty rest after the
/// last end is no line
pub(crate) fn lines(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    data.split_inclusive(|&b| b == b'\n').map(|line| {
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        line.strip_suffix(b"\r").unwrap_or(line)
    })
}

/// A line that is read word by word. Words are split by blanks and tabs
#[derive(Clone, Copy, Debug)]
pub(crate) struct Words<'a> {
    rest: &'a [u8],
    number: usize,
}

impl<'a> Words<'a> {
    pub(crate) fn new(line: &'a [u8], number: usize) -> Self {
        Self { rest: line, number }
    }

    /// The next word, or nothing at the end of the line
    pub(crate) fn next(&mut self) -> &'a [u8] {
        let is_blank = |b: &u8| matches!(b, b' ' | b'\t');
        let start = self.rest.iter().position(|b| !is_blank(b));
        let rest = &self.rest[start.unwrap_or(self.rest.len())..];
        let end = rest.iter().position(is_blank).unwrap_or(rest.len());
        let (word, rest) = rest.split_at(end);
        self.rest = rest;
        word
    }

    /// Everything after the last word
    pub(crate) fn rest(self) -> &'a [u8] {
        self.rest
    }

    pub(crate) fn fault(self, kind: ImportErrorKind) -> ImportError {
        kind.on_line(self.number)
    }

    /// Three numbers as they stand in the file, which may be far out in its own unit
    pub(crate) fn numbers(&mut self) -> Result<V3, ImportError> {
        let mut next = || number(self.next()).ok_or(self.fault(ImportErrorKind::BadNumber));
        Ok(v3(next()?, next()?, next()?))
    }

    /// Three numbers as a point in millimeters
    pub(crate) fn point(&mut self, scale: f64) -> Result<V3, ImportError> {
        let p = self.numbers()? * scale;
        if !p.is_in_reach() {
            return Err(self.fault(ImportErrorKind::Shape(OutOfReach.into())));
        }
        Ok(p)
    }
}

/// The finite number that fills a word
pub(crate) fn number(word: &[u8]) -> Option<f64> {
    // the parser knows words such as inf and nan, which no format here allows
    let is_part = |b: &u8| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E');
    if !word.iter().all(is_part) {
        return None;
    }
    let x: f64 = from_utf8(word).ok()?.parse().ok()?;
    x.is_finite().then_some(x)
}

/// The name in a file as text. Bytes that are not UTF-8 are replaced, as old tools write other
/// encodings
pub(crate) fn name(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw.trim_ascii()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_in_full_or_refused() {
        for (word, wanted) in [
            ("1", 1.0),
            ("-2.5e1", -25.0),
            ("+.5", 0.5),
            ("7.", 7.0),
            ("1.e5", 1e5),
        ] {
            assert_eq!(number(word.as_bytes()), Some(wanted), "{word}");
        }
        for bad in [
            "", "nan", "inf", "1e999", "1,5", "0x10", "1.2.3", "--1", "+-1", "-", "e5", ".", "1_0",
        ] {
            assert_eq!(number(bad.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn lines_end_as_in_any_system() {
        let all = |text: &'static [u8]| lines(text).collect::<Vec<_>>();
        let parts: [&[u8]; 4] = [b"a", b"b\rc", b"", b"d"];
        assert_eq!(all(b"a\r\nb\rc\n\nd\r"), parts);
        assert_eq!(all(b"a\n"), [b"a"]);
        assert_eq!(all(b"").len(), 0);
    }

    #[test]
    fn words_are_split_by_blanks_and_tabs() {
        let mut line = Words::new(b" v\t1 2  3 four ", 7);
        assert_eq!(line.next(), b"v");
        assert_eq!(line.numbers(), Ok(v3(1.0, 2.0, 3.0)));
        assert_eq!(line.rest(), b" four ");
        assert_eq!(line.numbers(), Err(ImportErrorKind::BadNumber.on_line(7)));
        assert_eq!(line.next(), b"");
    }

    #[test]
    fn names_in_other_encodings_stay_readable() {
        assert_eq!(name(b" clip \xe4 "), "clip \u{fffd}");
    }
}
