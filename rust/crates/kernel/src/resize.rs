//! A solid stretched to sizes that are known, in place of factors

use crate::affine::Affine;
use crate::error::{ShapeError, ShapeErrorKind::BadSize};
use crate::solid::Solid;
use crate::tolerance::{REACH, SPECK};
use crate::vector::ORIGIN;

/// New sizes for one axis or more, in mm. The other axes keep theirs, unless they follow
/// [in proportion](Self::in_proportion)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resize {
    /// The axis that the others follow in proportion
    first: Along,
    /// At least that of `first` is there
    sizes: [Option<f64>; 3],
    others_follow: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Along {
    X,
    Y,
    Z,
}

impl Resize {
    fn first(first: Along, size: f64) -> Self {
        let mut sizes = [None; 3];
        sizes[first as usize] = Some(size);
        Self {
            first,
            sizes,
            others_follow: false,
        }
    }

    fn with(mut self, along: Along, size: f64) -> Self {
        self.sizes[along as usize] = Some(size);
        self
    }

    /// A new size along x
    pub fn x(size: f64) -> Self {
        Self::first(Along::X, size)
    }

    /// A new size along y
    pub fn y(size: f64) -> Self {
        Self::first(Along::Y, size)
    }

    /// A new size along z
    pub fn z(size: f64) -> Self {
        Self::first(Along::Z, size)
    }

    /// Another one along x
    pub fn and_x(self, size: f64) -> Self {
        self.with(Along::X, size)
    }

    /// Another one along y
    pub fn and_y(self, size: f64) -> Self {
        self.with(Along::Y, size)
    }

    /// Another one along z
    pub fn and_z(self, size: f64) -> Self {
        self.with(Along::Z, size)
    }

    /// The axes without a size grow or shrink as much as the one that was named first
    pub fn in_proportion(self) -> Self {
        Self {
            others_follow: true,
            ..self
        }
    }
}

impl Solid {
    /// Stretches a solid to sizes along x, y and z, measured on its bounds. The origin stays where
    /// it is
    ///
    /// Fails with `BadSize` for a size that no part can have, and like [`moved`](Self::moved)
    pub fn resized(&self, to: Resize) -> Result<Self, ShapeError> {
        let now = self.bounds().size();
        let mut factors = [None; 3];
        for ((factor, want), size) in factors.iter_mut().zip(to.sizes).zip([now.x, now.y, now.z]) {
            let Some(want) = want else { continue };
            let is_a_size = want > SPECK && want <= REACH;
            if !is_a_size {
                return Err(BadSize.into());
            }
            *factor = Some(want / size);
        }
        let rest = factors[to.first as usize].filter(|_| to.others_follow);
        let [x, y, z] = factors.map(|f| f.or(rest).unwrap_or(1.0));
        self.moved(Affine::scale(x, y, z, ORIGIN))
    }
}
