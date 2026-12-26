//! Proofs that Kani checks about the numbers of a binary STL file

use feruscad_kernel::REACH;

use super::{FACET, read_binary};

/// Triangles in the file
const T: usize = 1;
/// The millimeters in a unit. No file has this one, but the solver does not get through products with
/// the real ones, and half of a number is one that a place without its unit would not give
const HALF: f64 = 0.5;

/// Every number of a file is taken from its place and into mm, and one that is none or too large is
/// refused
#[kani::proof]
#[kani::unwind(4)]
fn corners_come_from_their_places_or_are_refused() {
    let bytes: [u8; T * FACET] = kani::any();
    let found = read_binary(&bytes, HALF);
    let (t, corner): (usize, usize) = (kani::any(), kani::any());
    kani::assume(t < T && corner < 3);
    // a normal of 12 bytes stands before the corners
    let at = |axis: usize| {
        let k = t * FACET + 12 + 12 * corner + 4 * axis;
        f64::from(f32::from_le_bytes([
            bytes[k],
            bytes[k + 1],
            bytes[k + 2],
            bytes[k + 3],
        ])) * HALF
    };
    let (x, y, z) = (at(0), at(1), at(2));
    let is_in_reach = [x, y, z].iter().all(|x| x.abs() <= REACH);
    match found {
        Ok(places) => {
            assert_eq!(places.len(), T);
            let p = places[t][corner];
            assert!(is_in_reach);
            assert!(p.x == x && p.y == y && p.z == z);
            kani::cover!(x != y && y != z);
        }
        Err(_) => kani::cover!(is_in_reach),
    }
    kani::cover!(!is_in_reach);
}
