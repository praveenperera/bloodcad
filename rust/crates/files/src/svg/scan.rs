//! Path data, point lists and transforms, byte by byte

use bloodcad_kernel::{V2, v2};

use crate::error::ImportErrorKind::{self, BadNumber};
use crate::text::number;

/// Walks through a text of numbers and letters
#[derive(Clone, Debug)]
pub(super) struct Scan<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Scan<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self { text, at: 0 }
    }

    pub(super) fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    /// Takes the next byte if it is one of these
    pub(super) fn take(&mut self, is_wanted: impl Fn(u8) -> bool) -> Option<u8> {
        let b = self.peek().filter(|&b| is_wanted(b))?;
        self.at += 1;
        Some(b)
    }

    /// Takes all bytes of a kind that come next
    pub(super) fn take_all(&mut self, is_wanted: impl Fn(u8) -> bool) -> &'a [u8] {
        let start = self.at;
        while self.take(&is_wanted).is_some() {}
        &self.text.as_bytes()[start..self.at]
    }

    pub(super) fn skip_blanks(&mut self) {
        self.take_all(|b| b.is_ascii_whitespace());
    }

    /// Goes on to what is no gap between two numbers, and says whether there is anything
    pub(super) fn has_more(&mut self) -> bool {
        self.take_all(|b| b.is_ascii_whitespace() || b == b',');
        self.at < self.text.len()
    }

    /// Whether a number may start here
    pub(super) fn has_number(&mut self) -> bool {
        self.has_more();
        self.peek()
            .is_some_and(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'+'))
    }

    /// The next number. A sign or a second point starts a new one, as in `1-2` and `1.5.5`
    pub(super) fn number(&mut self) -> Result<f64, ImportErrorKind> {
        self.has_more();
        let start = self.at;
        let is_sign = |b| matches!(b, b'-' | b'+');
        self.take(is_sign);
        self.take_all(|b| b.is_ascii_digit());
        if self.take(|b| b == b'.').is_some() {
            self.take_all(|b| b.is_ascii_digit());
        }
        if self.at > start && self.take(|b| matches!(b, b'e' | b'E')).is_some() {
            self.take(is_sign);
            self.take_all(|b| b.is_ascii_digit());
        }
        number(&self.text.as_bytes()[start..self.at]).ok_or(BadNumber)
    }

    /// A flag of an arc: one digit, which the next number may follow without a gap
    pub(super) fn flag(&mut self) -> Result<bool, ImportErrorKind> {
        self.has_more();
        let digit = self.take(|b| matches!(b, b'0' | b'1'));
        digit.map(|b| b == b'1').ok_or(BadNumber)
    }

    pub(super) fn point(&mut self) -> Result<V2, ImportErrorKind> {
        Ok(v2(self.number()?, self.number()?))
    }

    /// Everything from here on
    pub(super) fn rest(&self) -> &'a [u8] {
        &self.text.as_bytes()[self.at..]
    }
}
