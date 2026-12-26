//! Letters of an exact height

use super::TextError;
use crate::affine::Affine2;
use crate::font::{Contour, Font, FontError, bounds_of};
use crate::vector::v2;

/// What round letters reach beyond flat ones is at most this share of the size
const MOST_OVERSHOOT: f64 = 0.025;

impl Font {
    /// The height of capitals with a flat top, such as H, without what round ones reach beyond it
    ///
    /// Fails with [`TextError::Missing`] when the font has none of H, I, E, T, B and P
    pub fn capital_height(&self, size: f64) -> Result<f64, TextError> {
        let scale = self.scale(size)?;
        let height = self.flat_top("HIETBP")?.ok_or(TextError::Missing('H'))?;
        Ok(height * scale)
    }

    /// The size at which capitals with a flat top are so many mm high
    pub fn size_for_capitals(&self, height: f64) -> Result<f64, TextError> {
        let size = height / self.capital_height(1.0)?;
        self.scale(size)?;
        Ok(size)
    }

    /// The top in font units of the first of some characters that the font has
    fn flat_top(&self, characters: &str) -> Result<Option<f64>, FontError> {
        for c in characters.chars() {
            if let Some(glyph) = self.glyph(c)?
                && let Some(b) = bounds_of(&self.contours(glyph)?)
            {
                return Ok(Some(b.high().y));
            }
        }
        Ok(None)
    }
}

/// Where flat letters begin and end, in font units
pub(super) struct Levels {
    /// The baseline, and the flat tops of small letters, capitals and digits
    levels: Vec<f64>,
    /// How far a round letter reaches beyond them at most
    most: f64,
}

impl Levels {
    pub(super) fn of(font: &Font) -> Result<Self, FontError> {
        let mut levels = vec![0.0];
        for flat in ["xzvw", "HIETBP", "75"] {
            levels.extend(font.flat_top(flat)?);
        }
        Ok(Self {
            levels,
            most: MOST_OVERSHOOT * f64::from(font.units_per_em()),
        })
    }

    /// Stretches a glyph that reaches a little above one of the levels, or below the baseline, so
    /// that it ends there. What ends below a level, such as a colon, stays
    pub(super) fn fit(&self, contours: &[Contour]) -> Vec<Contour> {
        let m = self.stretch(contours).unwrap_or(Affine2::shift(0.0, 0.0));
        contours.iter().map(|c| c.moved(m)).collect()
    }

    fn stretch(&self, contours: &[Contour]) -> Option<Affine2> {
        let b = bounds_of(contours)?;
        let (bottom, most) = (b.low().y, self.most);
        let low = if bottom < 0.0 && bottom >= -most {
            0.0
        } else {
            bottom
        };
        let high = self.below(b.high().y);
        // a dash is thinner than the distance to a level
        let is_letter = b.height() > 2.0 * most && high > low;
        is_letter.then(|| {
            let k = (high - low) / b.height();
            Affine2 {
                x: v2(1.0, 0.0),
                y: v2(0.0, k),
                origin: v2(0.0, low - k * bottom),
            }
        })
    }

    /// The highest level a little below a height, or the height itself if there is none
    fn below(&self, y: f64) -> f64 {
        let near = self.levels.iter().copied();
        near.filter(|&l| l <= y && y - l <= self.most)
            .reduce(f64::max)
            .unwrap_or(y)
    }
}
