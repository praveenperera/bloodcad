//! Every wall, offset, plate and move of random parts

use bloodcad_kernel::{
    Affine, BoxPosition, ChosenFaces, ORIGIN, OffsetError, RingOptions, RoundOptions, ShapeError,
    Solid, Tolerance, Triangle, block, cone, cylinder, sphere, v3,
};

use super::{WallCase, WallWork};
use crate::dice::Dice;

/// A box, rod, ball or cone around the origin. Whole sizes let some faces lie in one plane, and
/// turned ones have none
pub fn round_or_square(d: &mut Dice, is_turned: bool) -> Result<Solid, ShapeError> {
    let sizes = [(4.0, 14.0), (4.0, 14.0), (4.0, 20.0)].map(|(low, high)| d.between(low, high));
    let [a, b, c] = if is_turned {
        sizes
    } else {
        sizes.map(|x| 2.0 * (x / 2.0).round())
    };
    let upright = RoundOptions {
        centered: true,
        ..RoundOptions::default()
    };
    match d.pick(4) {
        0 => block(v3(a, b, c), BoxPosition::Center(ORIGIN)),
        1 => cylinder(a / 2.0, c, upright),
        2 => sphere(a / 2.0 + 1.0, RingOptions::default()),
        _ => cone(a / 2.0 + 1.0, b / 4.0, c, upright),
    }
}

/// Two such shapes joined, what faces up on them, and the wall for it
#[derive(Clone, Debug)]
pub struct MixedPart {
    /// The part
    pub solid: Solid,
    /// All that faces up
    pub top: ChosenFaces,
    /// How thick a wall is, in mm
    pub wall: f64,
}

impl MixedPart {
    /// The part of a seed
    pub fn new(seed: u64) -> Result<Self, ShapeError> {
        let mut d = Dice::new(seed);
        let is_turned = d.one_in(2);
        let p = round_or_square(&mut d, is_turned)?;
        let q = round_or_square(&mut d, is_turned)?.moved(Affine::shift(d.shift(5.0)))?;
        let solid = p.union(&q)?;
        let wall = d.between(0.4, 1.6);
        let up: Vec<Triangle> = solid
            .triangles()
            .filter(|&t| solid.normal(t).unit().z > 0.94)
            .collect();
        let top = solid.choose_faces(&up)?;
        Ok(Self { solid, top, wall })
    }

    /// The part after each operation
    pub fn made(&self) -> [Result<Solid, OffsetError>; 9] {
        let Self { solid, top, wall } = self;
        let (wall, fine) = (*wall, Tolerance::STANDARD);
        [
            solid.hollow(wall, fine),
            solid.offset(wall, fine),
            solid.offset(-wall, fine),
            solid.shell(top, wall, fine),
            solid.shell_around(top, wall, fine),
            solid.thicken(top, wall, fine),
            solid.thicken(top, -wall, fine),
            solid.move_faces(top, wall, 0.0),
            solid.move_faces(top, 0.0, -0.5 * wall),
        ]
    }
}

/// Two such shapes turned any way and joined, one part to hollow out, one to grow and one to shrink
///
/// Coarse cells find more trouble, and take less time
pub fn random_walls(seed: u64) -> Result<Vec<WallCase>, ShapeError> {
    let mut d = Dice::new(seed);
    [WallWork::Inside, WallWork::Grown, WallWork::Shrunk]
        .into_iter()
        .map(|work| {
            let turn = d.turn();
            let p = round_or_square(&mut d, true)?.moved(turn)?;
            let q = round_or_square(&mut d, true)?.moved(d.turn())?;
            let part = p.union(&q.moved(Affine::shift(d.shift(5.0)))?)?;
            let wall = d.between(0.8, 1.6);
            Ok(WallCase {
                part,
                open: Vec::new(),
                work,
                wall,
                cell: Some(wall / 2.5),
                label: format!("random {seed} {work:?}"),
            })
        })
        .collect()
}
