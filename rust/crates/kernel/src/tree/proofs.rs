//! Proofs that Kani checks about the search tree. What holds for a tree of any size is proven for a
//! model, see `rust/proofs/code`

use super::turn_of;

/// The row is parted into two that are both shorter, so the tree has an end
#[kani::proof]
#[kani::unwind(8)]
fn a_row_is_parted_inside_of_itself() {
    let keys: [u64; 6] = kani::any();
    for i in 1..6 {
        kani::assume(keys[i - 1] <= keys[i]);
    }
    let keyed: [(u64, u32); 6] = std::array::from_fn(|i| (keys[i], i as u32));
    let (first, end): (usize, usize) = (kani::any(), kani::any());
    kani::assume(end <= 6 && first < end && end - first >= 2);
    let middle = turn_of(&keyed, first, end);
    assert!(first < middle && middle < end);
    kani::cover!(keys[first] == keys[end - 1]);
    kani::cover!(middle == end - 1 && end - first == 6);
}
