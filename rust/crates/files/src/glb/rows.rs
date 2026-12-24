//! Numbers in the binary part of a GLB file

use bloodcad_kernel::{V3, v3};

use super::chunks::word;

/// How a number is written
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NumberKind {
    Signed8,
    Unsigned8,
    Signed16,
    Unsigned16,
    Unsigned32,
    Float32,
}

impl NumberKind {
    /// By its number in the format
    pub(super) fn from_code(code: usize) -> Option<Self> {
        Some(match code {
            5120 => Self::Signed8,
            5121 => Self::Unsigned8,
            5122 => Self::Signed16,
            5123 => Self::Unsigned16,
            5125 => Self::Unsigned32,
            5126 => Self::Float32,
            _ => return None,
        })
    }

    pub(super) fn bytes(self) -> usize {
        match self {
            Self::Signed8 | Self::Unsigned8 => 1,
            Self::Signed16 | Self::Unsigned16 => 2,
            Self::Unsigned32 | Self::Float32 => 4,
        }
    }
}

/// Rows of numbers in the binary part, all of them inside it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rows {
    pub(super) start: usize,
    /// The way from one row to the next
    pub(super) stride: usize,
    pub(super) count: usize,
    pub(super) kind: NumberKind,
    /// Whole numbers stand for shares of the largest one
    pub(super) are_shares: bool,
}

/// Rows of three numbers, which are never written as large whole ones
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PlaceRows(Rows);

/// Rows of one number without a sign or fraction
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct IndexRows(Rows);

impl std::ops::Deref for PlaceRows {
    type Target = Rows;

    fn deref(&self) -> &Rows {
        &self.0
    }
}

impl std::ops::Deref for IndexRows {
    type Target = Rows;

    fn deref(&self) -> &Rows {
        &self.0
    }
}

impl PlaceRows {
    pub(super) fn new(rows: Rows) -> Option<Self> {
        (rows.kind != NumberKind::Unsigned32).then_some(Self(rows))
    }

    pub(super) fn place(&self, body: &[u8], row: usize) -> V3 {
        let number = |column| self.number(body, row, column);
        v3(number(0), number(1), number(2))
    }
}

impl IndexRows {
    pub(super) fn new(rows: Rows) -> Option<Self> {
        use NumberKind::{Unsigned8, Unsigned16, Unsigned32};
        matches!(rows.kind, Unsigned8 | Unsigned16 | Unsigned32).then_some(Self(rows))
    }

    /// The number in a row. The largest one of its kind means a new strip to some programs and a
    /// corner to others, so no file may use it
    pub(super) fn index(&self, body: &[u8], row: usize) -> Option<usize> {
        let at = self.0.start + row * self.0.stride;
        let (n, largest) = match self.0.kind.bytes() {
            1 => (u32::from(body[at]), u32::from(u8::MAX)),
            2 => (half_word(body, at).into(), u32::from(u16::MAX)),
            _ => (word(body, at), u32::MAX),
        };
        (n != largest).then_some(n as usize)
    }
}

impl Rows {
    fn number(&self, body: &[u8], row: usize, column: usize) -> f64 {
        let at = self.start + row * self.stride + column * self.kind.bytes();
        let share = |x: f64, largest: f64| {
            if self.are_shares {
                (x / largest).max(-1.0)
            } else {
                x
            }
        };
        match self.kind {
            NumberKind::Signed8 => share(f64::from(body[at] as i8), 127.0),
            NumberKind::Unsigned8 => share(f64::from(body[at]), 255.0),
            NumberKind::Signed16 => share(f64::from(half_word(body, at) as i16), 32767.0),
            NumberKind::Unsigned16 => share(f64::from(half_word(body, at)), 65535.0),
            NumberKind::Unsigned32 => f64::from(word(body, at)),
            NumberKind::Float32 => f64::from(f32::from_bits(word(body, at))),
        }
    }
}

fn half_word(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}
