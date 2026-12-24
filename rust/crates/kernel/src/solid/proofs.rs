//! Proofs that Kani checks about the sides of a solid

use super::{Rest, Solid};
use crate::faces::Faces;
use crate::faces::blur::Blur;
use crate::ids::{Id, PointId, Side, Table};

/// The triangles in a proof here
const T: usize = 2;

impl Solid {
    /// A solid with these sides and no places, which the proof never looks at
    fn of_sides(corners: Table<Side, PointId>, pair: Table<Side, Side>) -> Self {
        Self {
            points: Table::new(),
            corners,
            pair,
            faces: Faces {
                of: Table::new(),
                surfaces: Table::new(),
                names: Vec::new(),
                sides: None,
                blur: Blur::default(),
            },
            rest: Rest::Unknown,
        }
    }
}

/// Whether each side has another one in the opposite direction that leads back to it
fn is_closed(corners: &Table<Side, PointId>, pair: &Table<Side, Side>) -> bool {
    pair.ids().all(|h| {
        let other = pair[h];
        other.row() < pair.len()
            && other != h
            && pair[other] == h
            && corners[other] == corners[h.after()]
            && corners[other.after()] == corners[h]
    })
}

/// The mirror image of a closed surface is closed, and each triangle has the same corners in the
/// other direction
#[kani::proof]
#[kani::unwind(8)]
fn a_mirror_image_has_its_sides_in_pairs() {
    let corners: [usize; 3 * T] = kani::any();
    let pairs: [usize; 3 * T] = kani::any();
    kani::assume(corners.iter().all(|&c| c < 3 * T));
    kani::assume(pairs.iter().all(|&h| h < 3 * T));
    let corners: Table<Side, PointId> = corners.iter().map(|&c| PointId::new(c)).collect();
    let pair: Table<Side, Side> = pairs.iter().map(|&h| Side::new(h)).collect();
    kani::assume(is_closed(&corners, &pair));
    let solid = Solid::of_sides(corners, pair);
    let mirror = solid.mirrored();
    assert_eq!(mirror.corners.len(), 3 * T);
    assert_eq!(mirror.pair.len(), 3 * T);
    assert!(is_closed(&mirror.corners, &mirror.pair));
    let t: usize = kani::any();
    kani::assume(t < T);
    let of = |all: &Table<Side, PointId>| [0, 1, 2].map(|k| all[Side::new(3 * t + k)]);
    let [a, b, c] = of(&solid.corners);
    assert_eq!(of(&mirror.corners), [a, c, b]);
    kani::cover!(a != b && b != c && c != a);
}
