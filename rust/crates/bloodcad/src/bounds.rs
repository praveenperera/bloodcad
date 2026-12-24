//! The boxes around drawings and solids

use bloodcad_kernel as kernel;
use bloodcad_units::Length;

use crate::point::{Point2, Point3};

/// The smallest box around a drawing, along x and y
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds2(pub(crate) kernel::Bounds2);

impl Bounds2 {
    /// The corner with the lowest coordinates
    pub fn low(self) -> Point2 {
        self.0.low().into()
    }

    /// The corner with the highest coordinates
    pub fn high(self) -> Point2 {
        self.0.high().into()
    }

    /// The middle
    pub fn center(self) -> Point2 {
        self.0.center().into()
    }

    /// Size along x
    pub fn width(self) -> Length {
        Length::mm(self.0.width())
    }

    /// Size along y
    pub fn height(self) -> Length {
        Length::mm(self.0.height())
    }
}

/// The smallest box around a solid, along x, y and z
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds3(pub(crate) kernel::Bounds);

impl Bounds3 {
    /// The corner with the lowest coordinates
    pub fn low(self) -> Point3 {
        self.0.low.into()
    }

    /// The corner with the highest coordinates
    pub fn high(self) -> Point3 {
        self.0.high.into()
    }

    /// The middle
    pub fn center(self) -> Point3 {
        self.0.center().into()
    }

    /// The size along each axis
    pub fn size(self) -> Point3 {
        self.0.size().into()
    }
}
