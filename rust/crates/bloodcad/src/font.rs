//! Letters as drawings

use std::sync::Arc;

use bloodcad_units::Length;

use crate::drawing::Drawing;
use crate::fault::{Fault, Result};

/// A TrueType or OpenType font
#[derive(Clone, Debug)]
pub struct Font {
    bytes: Arc<[u8]>,
}

impl Font {
    /// Takes the content of a font file, as the engine reads no files itself
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Ok(Self {
            bytes: bytes.into(),
        })
    }

    /// The content of the file, which is part of the digest of a design
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// One line of text that starts at the origin, with its letters on the x axis
    ///
    /// `size` is that of the font, as in a word processor. Capitals are about 0.7 of it
    pub fn draw(&self, _text: &str, _size: Length) -> Result<Drawing> {
        Err(Fault::not_ported("text"))
    }
}
