//! Parts of an assembly on the bed of a printer

use super::Assembly;
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::placement::Placement;
use crate::solid::Solid;
use crate::vector::{ORIGIN, v3};

/// A part the way it goes to a printer
#[derive(Clone, Debug)]
pub struct PrintPart {
    /// The name of its node
    pub name: String,
    /// Lies the way it prints, with its underside at z = 0
    pub mesh: Solid,
    /// Where the mesh goes on its plate
    pub on_plate: Placement,
    /// Where the mesh goes in the finished object
    pub in_assembly: Placement,
}

impl Assembly {
    /// Prints every part of the tree where it sits in the tree, for parts that all stand on the bed
    /// when they are together
    #[must_use]
    pub fn printed_together(self) -> Self {
        self.printed_below(Placement::STILL)
    }

    fn printed_below(mut self, above: Placement) -> Self {
        let here = self.placement.then(above);
        self.on_plate = here;
        self.children = self
            .children
            .into_iter()
            .map(|c| c.printed_below(here))
            .collect();
        self
    }

    /// Every solid laid on the bed by its print placement, with the way back to its place in the
    /// finished object
    pub fn print_parts(&self) -> Result<Vec<PrintPart>, ShapeError> {
        self.walk()
            .filter_map(|v| Some((v, v.node.shape()?)))
            .map(|(v, shape)| {
                let map = v.node.on_plate.map();
                let turned = shape.moved(Affine {
                    origin: ORIGIN,
                    ..map
                })?;
                let down = v3(0.0, 0.0, -turned.bounds().low.z);
                let laid = Placement::of_rigid(Affine {
                    origin: down,
                    ..map
                });
                let sideways = v3(map.origin.x, map.origin.y, 0.0);
                Ok(PrintPart {
                    name: v.node.name().to_owned(),
                    mesh: turned.moved(Affine::shift(down))?,
                    on_plate: Placement::of_rigid(Affine::shift(sideways)),
                    in_assembly: laid.inverse().then(v.world),
                })
            })
            .collect()
    }
}
