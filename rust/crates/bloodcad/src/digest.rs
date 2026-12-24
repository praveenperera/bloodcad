//! A number that tells whether files belong to a design

use std::fmt;

use bloodcad_kernel::{Id, Solid};
use sha2::{Digest as _, Sha256};

/// The SHA-256 digest of everything that decides what files hold
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Digest([u8; 32]);

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl fmt::Debug for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Digest({self})")
    }
}

/// Takes in values one after the other. Every text and list starts with its length, so no two
/// inputs look alike
#[derive(Default)]
pub(crate) struct Digester(Sha256);

impl Digester {
    pub(crate) fn bytes(&mut self, bytes: &[u8]) {
        self.count(bytes.len());
        self.0.update(bytes);
    }

    pub(crate) fn text(&mut self, text: &str) {
        self.bytes(text.as_bytes());
    }

    pub(crate) fn count(&mut self, n: usize) {
        self.0.update((n as u64).to_le_bytes());
    }

    pub(crate) fn number(&mut self, x: f64) {
        self.0.update(x.to_bits().to_le_bytes());
    }

    /// Every point and triangle, to the last digit
    pub(crate) fn solid(&mut self, s: &Solid) {
        self.count(s.points().len());
        for p in s.points() {
            [p.x, p.y, p.z].iter().for_each(|&x| self.number(x));
        }
        self.count(s.corners().len());
        for c in s.corners() {
            self.count(c.row());
        }
    }

    pub(crate) fn end(self) -> Digest {
        Digest(self.0.finalize().into())
    }
}
