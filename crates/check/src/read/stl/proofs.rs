//! Proofs that Kani checks about the numbers of a binary STL file

use super::{HEAD, RECORD, binary};

/// The bytes of a file with one triangle
const N: usize = HEAD + RECORD;

/// A file is refused unless its number of triangles asks for exactly its bytes, and every coordinate
/// is the number that stands at its place
#[kani::proof]
#[kani::unwind(6)]
fn a_file_is_read_as_it_stands_or_refused() {
    let bytes: [u8; N] = kani::any();
    let number = |k: usize| {
        let at = HEAD + 12 + 4 * k;
        f64::from(f32::from_le_bytes([
            bytes[at],
            bytes[at + 1],
            bytes[at + 2],
            bytes[at + 3],
        ]))
    };
    let (corner, axis): (usize, usize) = (kani::any(), kani::any());
    kani::assume(corner < 3 && axis < 3);
    let Ok(all) = binary(&bytes, 1) else {
        kani::cover!(bytes[80] == 1 && bytes[81] == 0);
        return;
    };
    assert_eq!(bytes[80..84], [1, 0, 0, 0]);
    assert_eq!(all.len(), 1);
    let p = all[0][corner];
    let found = [p.x, p.y, p.z][axis];
    assert!(found.is_finite());
    assert!(found == number(3 * corner + axis));
    kani::cover!(found != 0.0);
}
