//! Placed meshes as GLB and 3MF files

mod glb;
mod threemf;

use feruscad_kernel::{Affine, v3};

use crate::dice::Dice;

pub(super) use glb::glb;
pub(super) use threemf::threemf;

/// A turn, a scale and a shift, with what they do to volumes
fn some_place(d: &mut Dice) -> (Affine, f64) {
    let mut size = || d.between(0.3, 2.0) * if d.one_in(5) { -1.0 } else { 1.0 };
    let (x, y, z) = (size(), size(), size());
    let scale = Affine {
        x: v3(x, 0.0, 0.0),
        y: v3(0.0, y, 0.0),
        z: v3(0.0, 0.0, z),
        ..Affine::IDENTITY
    };
    (scale.then(d.place(100.0)), (x * y * z).abs())
}

/// An object, or a list of others with their places
enum Thing {
    Prism(super::meshes::Prism),
    /// The rows of others before it
    Group(Vec<(usize, Affine, f64)>),
}

/// A few prisms, and groups of what comes before them
fn some_things(d: &mut Dice) -> Vec<Thing> {
    let prisms = 1 + d.row(3);
    let mut all: Vec<Thing> = (0..prisms)
        .map(|_| Thing::Prism(super::meshes::Prism::new(d)))
        .collect();
    for _ in 0..d.row(4) {
        let count = 1 + d.row(3);
        let members = (0..count)
            .map(|_| {
                let (place, grown) = some_place(d);
                (d.row(all.len()), place, grown)
            })
            .collect();
        all.push(Thing::Group(members));
    }
    all
}

/// How many meshes a thing places, and their volume
fn total(all: &[Thing], row: usize) -> (usize, f64) {
    match &all[row] {
        Thing::Prism(p) => (1, p.volume),
        Thing::Group(members) => members.iter().fold((0, 0.0), |sum, &(i, _, grown)| {
            let (count, volume) = total(all, i);
            (sum.0 + count, sum.1 + volume * grown)
        }),
    }
}
