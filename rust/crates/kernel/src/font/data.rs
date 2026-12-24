//! Reads numbers and tables from the bytes of a font, where every read checks that it stays inside

use std::ops::Range;

use super::FontError;

/// The four letters that name a table, a script or a feature
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tag(pub(super) [u8; 4]);

/// Where a table lies in the file. Only [`Data::span`] and [`Span::tail`] make one, so it never
/// leads out of the file it was made for
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Span(Range<usize>);

impl Span {
    pub(super) fn len(&self) -> u64 {
        self.0.len() as u64
    }

    /// The bytes of the file that the span was made for
    pub(super) fn of<'a>(&self, file: Data<'a>) -> Data<'a> {
        Data(&file.0[self.0.clone()])
    }

    /// Everything from `at` on
    pub(super) fn tail(&self, at: u64) -> Result<Self, FontError> {
        let first = place(at)?
            .checked_add(self.0.start)
            .filter(|&first| first <= self.0.end)
            .ok_or(FontError::Truncated)?;
        Ok(Self(first..self.0.end))
    }

    /// The bytes from `at` on, `length` of them
    pub(super) fn part(&self, at: u64, length: u64) -> Result<Self, FontError> {
        let tail = self.tail(at)?;
        if length > tail.len() {
            return Err(FontError::Truncated);
        }
        Ok(Self(tail.0.start..tail.0.start + place(length)?))
    }
}

fn place(at: u64) -> Result<usize, FontError> {
    usize::try_from(at).map_err(|_| FontError::Truncated)
}

/// Part of a font file
///
/// Places and numbers are 64 bits wide. Fonts hold at most 32, so sums and products of a few of
/// them never overflow
#[derive(Clone, Copy, Debug)]
pub(super) struct Data<'a>(pub(super) &'a [u8]);

/// How wide the keys of a sorted list are
#[derive(Clone, Copy, Debug)]
pub(super) enum KeySize {
    /// 16 bits
    Short,
    /// 32 bits
    Long,
}

/// A sorted list whose entries begin with their key
#[derive(Clone, Copy, Debug)]
pub(super) struct Entries {
    /// Where the first one begins
    pub(super) at: u64,
    pub(super) count: u64,
    /// The bytes from one to the next
    pub(super) step: u64,
    pub(super) key: KeySize,
}

impl<'a> Data<'a> {
    pub(super) fn len(self) -> u64 {
        self.0.len() as u64
    }

    fn bytes<const N: usize>(self, at: u64) -> Result<[u8; N], FontError> {
        self.0
            .get(place(at)?..)
            .and_then(|rest| rest.first_chunk())
            .copied()
            .ok_or(FontError::Truncated)
    }

    pub(super) fn u8(self, at: u64) -> Result<u64, FontError> {
        self.bytes::<1>(at).map(|[b]| b.into())
    }

    pub(super) fn u16(self, at: u64) -> Result<u64, FontError> {
        self.bytes(at).map(|b| u16::from_be_bytes(b).into())
    }

    pub(super) fn u32(self, at: u64) -> Result<u64, FontError> {
        self.bytes(at).map(|b| u32::from_be_bytes(b).into())
    }

    pub(super) fn i8(self, at: u64) -> Result<i8, FontError> {
        self.bytes(at).map(i8::from_be_bytes)
    }

    pub(super) fn i16(self, at: u64) -> Result<i16, FontError> {
        self.bytes(at).map(i16::from_be_bytes)
    }

    pub(super) fn i32(self, at: u64) -> Result<i32, FontError> {
        self.bytes(at).map(i32::from_be_bytes)
    }

    pub(super) fn tag(self, at: u64) -> Result<Tag, FontError> {
        self.bytes(at).map(Tag)
    }

    /// Where a part of this data lies, which has to be a whole file
    pub(super) fn span(self, at: u64, length: u64) -> Result<Span, FontError> {
        Span(0..self.0.len()).part(at, length)
    }

    /// Everything from `at` on
    pub(super) fn tail(self, at: u64) -> Result<Self, FontError> {
        self.0
            .get(place(at)?..)
            .map(Self)
            .ok_or(FontError::Truncated)
    }

    /// Everything from the place on that is stored at `at` in 16 bits
    pub(super) fn follow(self, at: u64) -> Result<Self, FontError> {
        self.tail(self.u16(at)?)
    }

    /// Finds the last entry of a sorted list whose key is at most `wanted`, and says where it
    /// begins
    pub(super) fn search(self, list: Entries, wanted: u64) -> Result<Option<u64>, FontError> {
        let (mut low, mut high) = (0, list.count);
        while low < high {
            let middle = (low + high) / 2;
            let at = list.at + list.step * middle;
            let key = match list.key {
                KeySize::Short => self.u16(at)?,
                KeySize::Long => self.u32(at)?,
            };
            if key <= wanted {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        Ok(low.checked_sub(1).map(|last| list.at + list.step * last))
    }
}

#[cfg(kani)]
mod proofs;
