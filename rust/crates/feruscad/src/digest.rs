//! A number that tells whether files belong to a design

use std::fmt;

use feruscad_kernel::{Affine, V3};
use feruscad_strength::{InPieces, Pieces};
use feruscad_units::{Angle, Area, Density, Force, Length, Mass, Positive, Typed, Volume};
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

    /// Takes in a value that a design did not have from the start, and nothing where it is not set. So
    /// the digests of all earlier designs stay as they are
    ///
    /// Its name starts with a word and a space, which no name of a part and no count does, so what
    /// follows is never taken for it
    pub(crate) fn added(&mut self, name: &str, value: Option<&impl Digested>) {
        if let Some(value) = value {
            self.text(&format!("with {name}"));
            value.digest_into(self);
        }
    }

    /// Takes in one value after the other. Their order is part of the digest
    pub(crate) fn all(&mut self, values: &[&dyn Digested]) {
        values.iter().for_each(|value| value.digest_into(self));
    }

    /// Takes in what a question or a profile is made of
    pub(crate) fn pieces(&mut self, values: &[&dyn InPieces]) {
        values.iter().for_each(|value| value.in_pieces(self));
    }

    pub(crate) fn end(self) -> Digest {
        Digest(self.0.finalize().into())
    }
}

impl Pieces for Digester {
    fn text(&mut self, text: &str) {
        Digester::text(self, text);
    }

    fn count(&mut self, n: usize) {
        Digester::count(self, n);
    }

    fn number(&mut self, x: f64) {
        Digester::number(self, x);
    }
}

/// A value that is part of what a design is
///
/// Files keep the digest, so it has to stay the same when only the code changes. An implementation
/// writes out each field, takes the value apart without `..`, and gives each case a name of its own.
/// So a new field does not compile until it is part of the digest, and a new name of a field or a
/// case changes none. Whatever changes the digest of a design that is there already needs another
/// [`MARK`]
pub(crate) trait Digested {
    fn digest_into(&self, d: &mut Digester);
}

/// Comes first in every digest, with the number of the way that values are written into it
// kept from BloodCAD so pre-rename export folders stay current
pub(crate) const MARK: &str = "bloodcad design 2";

impl Digested for usize {
    fn digest_into(&self, d: &mut Digester) {
        d.count(*self);
    }
}

impl Digested for bool {
    fn digest_into(&self, d: &mut Digester) {
        d.count(usize::from(*self));
    }
}

impl Digested for String {
    fn digest_into(&self, d: &mut Digester) {
        d.text(self);
    }
}

impl<T: Digested> Digested for Option<T> {
    fn digest_into(&self, d: &mut Digester) {
        self.as_slice().digest_into(d);
    }
}

impl<T: Digested> Digested for Vec<T> {
    fn digest_into(&self, d: &mut Digester) {
        self.as_slice().digest_into(d);
    }
}

impl<T: Digested, const N: usize> Digested for [T; N] {
    fn digest_into(&self, d: &mut Digester) {
        self.as_slice().digest_into(d);
    }
}

impl<T: Digested> Digested for [T] {
    fn digest_into(&self, d: &mut Digester) {
        d.count(self.len());
        self.iter().for_each(|value| value.digest_into(d));
    }
}

impl<A: Digested, B: Digested> Digested for (A, B) {
    fn digest_into(&self, d: &mut Digester) {
        let (a, b) = self;
        d.all(&[a, b]);
    }
}

impl Digested for Length {
    fn digest_into(&self, d: &mut Digester) {
        d.number(self.in_mm());
    }
}

impl Digested for Angle {
    fn digest_into(&self, d: &mut Digester) {
        d.number(self.in_degrees());
    }
}

impl Digested for Force {
    fn digest_into(&self, d: &mut Digester) {
        d.number(self.in_newtons());
    }
}

impl Digested for Area {
    fn digest_into(&self, d: &mut Digester) {
        d.number(self.in_mm2());
    }
}

impl Digested for Volume {
    fn digest_into(&self, d: &mut Digester) {
        d.number(self.in_mm3());
    }
}

impl Digested for Mass {
    fn digest_into(&self, d: &mut Digester) {
        d.number(self.in_grams());
    }
}

impl Digested for Density {
    fn digest_into(&self, d: &mut Digester) {
        d.number(self.in_grams_per_cm3());
    }
}

impl<Q: Typed + Digested> Digested for Positive<Q> {
    fn digest_into(&self, d: &mut Digester) {
        self.get().digest_into(d);
    }
}

impl Digested for V3 {
    fn digest_into(&self, d: &mut Digester) {
        let Self { x, y, z } = self;
        [x, y, z].into_iter().for_each(|&x| d.number(x));
    }
}

impl Digested for Affine {
    fn digest_into(&self, d: &mut Digester) {
        let Self { x, y, z, origin } = self;
        d.all(&[x, y, z, origin]);
    }
}
