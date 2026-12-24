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
    /// The drive in motion while the first part turns by one tooth, with the parts `first` and
    /// `second`
    ///
    /// Every tooth meets the other part in the same way, so this shows all that can happen. Add
    /// your own parts to see whether they stay clear too
    pub fn motion(&self) -> Result<Motion, MotionError> {
        let turn = PartMove::Turn {
            around: Axis::default(),
            ratio: 1.0,
        };
        Motion::new(0.0, self.tooth)?
            .with_part("first", self.first.clone(), &[turn])?
            .with_part(
                "second",
                self.second.moved(self.place.map())?,
                &[self.follow],
            )
    }

    /// Proves that the teeth keep `gap` mm apart while they pass each other
    pub fn check(&self, gap: f64) -> Result<(), MotionError> {
        self.motion()?.check_gap(gap)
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
