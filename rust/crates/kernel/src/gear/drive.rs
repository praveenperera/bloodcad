//! Two parts with teeth that run together

use crate::assembly::{Assembly, AssemblyError};
use crate::motion::{Motion, MotionError, PartMove};
use crate::placement::Placement;
use crate::plane::Axis;
use crate::solid::Solid;

/// Two parts with teeth that run together, such as a gear with its rack
///
/// Both solids are given the way they print: they stand on z = 0 and need no support, unless the
/// function that makes them says something else
#[derive(Clone, Debug)]
pub struct GearDrive {
    /// A gear around the z axis, which stays where it is
    pub first: Solid,
    /// What it moves
    pub second: Solid,
    /// Where the second part goes, with a tooth in a space of the first
    pub place: Placement,
    /// How the second part follows for each degree that the first one turns around z
    pub follow: PartMove,
    /// The degrees from one tooth of the first part to the next
    pub tooth: f64,
    /// The average number of teeth that touch, which should be at least 1.2
    pub contact: f64,
}

impl GearDrive {
    /// The drive in motion while the first part turns from one angle to another, in degrees, with
    /// the parts `first` and `second`
    ///
    /// What is proven with it holds for that range and no farther. So with parts of your own it has
    /// to be all that the drive does in use: a whole turn where nothing stops it, and for a rack the
    /// way that it travels, see [`GearDrive::turn_for`]. [`GearDrive::check`] is enough for the teeth
    pub fn motion(&self, from: f64, to: f64) -> Result<Motion, MotionError> {
        let turn = PartMove::Turn {
            around: Axis::default(),
            ratio: 1.0,
        };
        Motion::new(from, to)?
            .with_part("first", self.first.clone(), &[turn])?
            .with_part(
                "second",
                self.second.moved(self.place.map())?,
                &[self.follow],
            )
    }

    /// How far the first part turns while the second one slides by `travel` mm, in degrees, or none
    /// for a second part that turns
    pub fn turn_for(&self, travel: f64) -> Option<f64> {
        match self.follow {
            PartMove::Slide { ratio, .. } => Some(travel / ratio),
            PartMove::Turn { .. } => None,
        }
    }

    /// Proves that the teeth keep `gap` mm apart while they pass each other
    ///
    /// Every tooth meets the other part in the same way, so this looks at one of them. That says
    /// nothing about parts beside the drive
    pub fn check(&self, gap: f64) -> Result<(), MotionError> {
        self.motion(0.0, self.tooth)?.check_gap(gap)
    }

    /// Both parts in place, as an assembly that also knows how they print
    ///
    /// The names of the parts start with that of the drive, such as `lift-first` and `lift-second`
    pub fn assembly(&self, name: &str) -> Result<Assembly, AssemblyError> {
        Assembly::new(name)?
            .with_child(Assembly::new(&format!("{name}-first"))?.with_shape(self.first.clone()))?
            .with_child(
                Assembly::new(&format!("{name}-second"))?
                    .with_shape(self.second.clone())
                    .with_placement(self.place),
            )
    }
}
