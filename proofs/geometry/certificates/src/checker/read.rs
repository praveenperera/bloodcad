//! Reads the bytes of a certificate, once
//!
//! All numbers have their lowest byte first. The parts in order:
//!
//! | What | Bytes |
//! | --- | --- |
//! | [`MARK`] | 8 |
//! | How the first part is moved, in steps of 2^-40 mm | 3 of 8 |
//! | For either part: more corners, in steps, for its ways out | a count of 4, then 3 of 8 for each |
//! | - more triangles over all corners, those of the part first | a count of 4, then 3 of 4 for each |
//! | - triangles in an order in which each hangs together with one before | a count of 4, then 4 for each |
//! | - the row of all triangles that the walk halves | a count of 4, then 4 for each |
//! | The walk, up to the end | see [`Step`] |

#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use {super::why::*, vstd::prelude::*};

use super::{MOST, No};

/// The first bytes of a certificate
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const MARK: [u8; 8] = *b"apart  1";

/// Three numbers of corners for each triangle
pub type Facets = Vec<[u32; 3]>;

/// What a certificate says about one of the parts
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct More {
    /// Corners of the ways out
    pub corners: Vec<[i64; 3]>,
    /// Triangles of the ways out, which can be flat
    pub facets: Facets,
    /// Each triangle hangs together with one before it, or reaches above the other part
    pub order: Vec<u32>,
    /// Every triangle, so that neighbors in space are mostly neighbors here
    pub row: Vec<u32>,
}

/// What to do with the last pair of pieces that is still open
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Halve the piece of the first part, and go on with the later half. The byte 0
    HalveFirst,
    /// Halve the piece of the second part, and go on with the later half. The byte 1
    HalveSecond,
    /// Seen along `way`, which is no longer than `long`, the second piece begins beyond the first one. The byte 2 and 4 numbers
    /// of 2 bytes, or the byte 3 and 4 numbers of 4 bytes. `long` has no sign
    Parted {
        /// Points from the first piece to the second
        way: [i64; 3],
        /// Its length, rounded up
        long: i64,
    },
}

/// A certificate that can be read. Whether it is right is another question
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Certificate {
    /// How the first part is moved before it is compared, in steps of 2^-40 mm
    pub by: [i64; 3],
    /// About the first part
    pub first: More,
    /// About the second part
    pub second: More,
    /// The walk through all pairs
    pub steps: Vec<Step>,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
struct Bytes<'a> {
    all: &'a [u8],
    at: usize,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Bytes<'_> {
    #[cfg_attr(verus_keep_ghost, verus_spec(b =>
        requires old(self).at <= old(self).all.len(),
        ensures
            final(self).all == old(self).all, old(self).at <= final(self).at <= final(self).all.len(),
            b is Ok ==> final(self).at == old(self).at + 1,
    ))]
    fn byte(&mut self) -> Result<u8, No> {
        if self.at >= self.all.len() {
            return Err(No::BadCertificate);
        }
        let b = self.all[self.at];
        self.at += 1;
        Ok(b)
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(n =>
        requires old(self).at <= old(self).all.len(),
        ensures
            final(self).all == old(self).all, old(self).at <= final(self).at <= final(self).all.len(),
            n is Ok ==> final(self).at == old(self).at + 2,
    ))]
    fn two(&mut self) -> Result<u16, No> {
        if self.all.len() - self.at < 2 {
            return Err(No::BadCertificate);
        }
        let (a, b) = (self.all[self.at], self.all[self.at + 1]);
        self.at += 2;
        Ok(a as u16 | (b as u16) << 8)
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(n =>
        requires old(self).at <= old(self).all.len(),
        ensures
            final(self).all == old(self).all, old(self).at <= final(self).at <= final(self).all.len(),
            n is Ok ==> final(self).at == old(self).at + 4,
    ))]
    fn four(&mut self) -> Result<u32, No> {
        let low = self.two()?;
        let high = self.two()?;
        Ok(low as u32 | (high as u32) << 16)
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(n =>
        requires old(self).at <= old(self).all.len(),
        ensures
            final(self).all == old(self).all, old(self).at <= final(self).at <= final(self).all.len(),
            n is Ok ==> final(self).at == old(self).at + 8,
    ))]
    fn eight(&mut self) -> Result<i64, No> {
        let low = self.four()?;
        let high = self.four()?;
        Ok((low as u64 | (high as u64) << 32) as i64)
    }

    /// A place or a move, no farther than 2^20 mm along each axis
    // the lint wants a method that Verus does not know
    #[allow(clippy::manual_range_contains)]
    #[cfg_attr(verus_keep_ghost, verus_spec(p =>
        requires old(self).at <= old(self).all.len(),
        ensures
            final(self).all == old(self).all, old(self).at <= final(self).at <= final(self).all.len(),
            p matches Ok(p) ==> is_small_move(p) && final(self).at == old(self).at + 24,
    ))]
    fn place(&mut self) -> Result<[i64; 3], No> {
        let (x, y, z) = match (self.eight(), self.eight(), self.eight()) {
            (Ok(x), Ok(y), Ok(z)) => (x, y, z),
            _ => return Err(No::BadCertificate),
        };
        const FAR: i64 = 0x1000_0000_0000_0000;
        if x < -FAR || x > FAR || y < -FAR || y > FAR || z < -FAR || z > FAR {
            return Err(No::BadCertificate);
        }
        Ok([x, y, z])
    }

    /// How many entries of `size` bytes follow. They are there
    #[cfg_attr(verus_keep_ghost, verus_spec(n =>
        requires old(self).at <= old(self).all.len(), 0 < size <= 24,
        ensures
            final(self).all == old(self).all, old(self).at <= final(self).at <= final(self).all.len(),
            n matches Ok(n) ==> n <= MOST && n * size <= final(self).all.len() - final(self).at,
    ))]
    fn count(&mut self, size: usize) -> Result<usize, No> {
        let n = self.four()? as usize;
        if n > MOST {
            return Err(No::TooLarge);
        }
        proof! { assert(n * size <= 0x400_0000 * 24) by (nonlinear_arith) requires n <= 0x400_0000, 0 < size <= 24; }
        if n * size > self.all.len() - self.at {
            return Err(No::BadCertificate);
        }
        Ok(n)
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(list =>
        requires old(self).at <= old(self).all.len(),
        ensures
            final(self).all == old(self).all, old(self).at <= final(self).at <= final(self).all.len(),
            list matches Ok(list) ==> list.len() <= MOST,
    ))]
    fn numbers(&mut self) -> Result<Vec<u32>, No> {
        let n = self.count(4)?;
        let mut list = Vec::with_capacity(n);
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant self.all == old(self).all, old(self).at <= self.at <= self.all.len(), list.len() <= n <= MOST,
            decreases n - list.len(),
        ))]
        while list.len() < n {
            list.push(self.four()?);
        }
        Ok(list)
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(more =>
        requires old(self).at <= old(self).all.len(),
        ensures
            final(self).all == old(self).all, old(self).at <= final(self).at <= final(self).all.len(),
            more matches Ok(more) ==> is_small_more(more),
    ))]
    fn more(&mut self) -> Result<More, No> {
        let n = self.count(24)?;
        let mut corners: Vec<[i64; 3]> = Vec::with_capacity(n);
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                self.all == old(self).all, old(self).at <= self.at <= self.all.len(), corners.len() <= n <= MOST,
                forall|k: int| 0 <= k < corners.len() ==> is_small_move(#[trigger] corners[k]),
            decreases n - corners.len(),
        ))]
        while corners.len() < n {
            corners.push(self.place()?);
        }
        let n = self.count(12)?;
        let mut facets: Facets = Vec::with_capacity(n);
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant self.all == old(self).all, old(self).at <= self.at <= self.all.len(), facets.len() <= n <= MOST,
            decreases n - facets.len(),
        ))]
        while facets.len() < n {
            match (self.four(), self.four(), self.four()) {
                (Ok(a), Ok(b), Ok(c)) => facets.push([a, b, c]),
                _ => return Err(No::BadCertificate),
            }
        }
        let order = self.numbers()?;
        let row = self.numbers()?;
        Ok(More {
            corners,
            facets,
            order,
            row,
        })
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(step =>
        requires old(self).at < old(self).all.len(),
        ensures
            final(self).all == old(self).all, final(self).at <= final(self).all.len(),
            step matches Ok(step) ==> old(self).at < final(self).at && is_small_step(step),
    ))]
    fn step(&mut self) -> Result<Step, No> {
        match self.byte() {
            Ok(0) => Ok(Step::HalveFirst),
            Ok(1) => Ok(Step::HalveSecond),
            Ok(2) => match (self.two(), self.two(), self.two(), self.two()) {
                (Ok(x), Ok(y), Ok(z), Ok(long)) => Ok(Step::Parted {
                    way: [x as i16 as i64, y as i16 as i64, z as i16 as i64],
                    long: long as i64,
                }),
                _ => Err(No::BadCertificate),
            },
            Ok(3) => match (self.four(), self.four(), self.four(), self.four()) {
                (Ok(x), Ok(y), Ok(z), Ok(long)) => Ok(Step::Parted {
                    way: [x as i32 as i64, y as i32 as i64, z as i32 as i64],
                    long: long as i64,
                }),
                _ => Err(No::BadCertificate),
            },
            _ => Err(No::BadCertificate),
        }
    }
}

/// Reads all bytes, or tells why they are no certificate
#[cfg_attr(verus_keep_ghost, verus_spec(c =>
    ensures c matches Ok(c) ==> {
        &&& is_small_move(c.by) && is_small_more(c.first) && is_small_more(c.second)
        &&& forall|i: int| 0 <= i < c.steps.len() ==> is_small_step(#[trigger] c.steps[i])
    },
))]
pub fn certificate(all: &[u8]) -> Result<Certificate, No> {
    let mut bytes = Bytes { all, at: 0 };
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= 8, bytes.at <= bytes.all.len(),
        decreases 8 - i,
    ))]
    while i < 8 {
        match bytes.byte() {
            Ok(b) if b == MARK[i] => {}
            _ => return Err(No::BadCertificate),
        }
        i += 1;
    }
    let by = bytes.place()?;
    let first = bytes.more()?;
    let second = bytes.more()?;
    let mut steps: Vec<Step> = Vec::new();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            bytes.at <= bytes.all.len(),
            forall|i: int| 0 <= i < steps.len() ==> is_small_step(#[trigger] steps[i]),
        decreases bytes.all.len() - bytes.at,
    ))]
    while bytes.at < bytes.all.len() {
        steps.push(bytes.step()?);
    }
    Ok(Certificate {
        by,
        first,
        second,
        steps,
    })
}
