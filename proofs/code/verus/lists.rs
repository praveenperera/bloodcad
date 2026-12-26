//! Models for Verus of the lists of parts that an export writes
//!
//! `fill` and `spread` follow `Way::pack` and `Plates::of` in `crates/feruscad/src/plates`, without
//! the geometry: which plate a part takes comes from outside. The indices for `spread`
//! are in file order, which is the design order for a fresh layout. `followed_by` is that of
//! `Order` there, with numbers for the names of parts. They are copies and no proofs of the
//! production code. The tests in `crates/feruscad/src/plates/order/tests.rs` run both and compare every
//! list

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use vstd::prelude::*;

#[cfg(not(verus_keep_ghost))]
macro_rules! verus {
    ($($ghost:tt)*) => {};
}
#[cfg(not(verus_keep_ghost))]
macro_rules! proof {
    ($($ghost:tt)*) => {};
}
#[cfg(not(verus_keep_ghost))]
macro_rules! proof_decl {
    ($($ghost:tt)*) => {};
}

/// A part that files list, with the plate that it is on
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Known {
    pub id: u64,
    pub plate: usize,
    /// Stands for the place on the plate
    pub spot: u64,
}

verus! {

pub open spec fn is_same(a: Known, b: Known) -> bool {
    a.id == b.id && a.plate == b.plate
}

/// Whether each number of a list is that of one more part on this plate
pub open spec fn is_part_of(list: Seq<usize>, spots: Seq<usize>, plate: int) -> bool {
    &&& forall|i: int| 0 <= i < list.len() ==> (#[trigger] list[i]) < spots.len() && spots[list[i] as int] == plate + 1
    &&& forall|i: int, j: int| 0 <= i < j < list.len() ==> #[trigger] list[i] < #[trigger] list[j]
}

} // verus!

/// The plate of each part, in the order of the parts. The parts with a place go first
///
/// `stays` has the plates of those that keep their place, and `chosen` where each other one goes
#[cfg_attr(verus_keep_ghost, verus_spec(spots =>
    requires stays.len() == chosen.len(),
    ensures
        // no part is missing, so the numbers of the others do not move
        spots.len() == stays.len(),
        forall|i: int| 0 <= i < stays.len() ==> #[trigger] spots[i] == (match stays[i] { Some(p) => p, None => chosen[i] }),
))]
pub fn fill(stays: &[Option<usize>], chosen: &[usize]) -> Vec<usize> {
    let n = stays.len();
    let mut found: Vec<Option<usize>> = Vec::new();
    let mut order: Vec<usize> = Vec::new();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= n, n == stays.len(), found.len() == i,
            forall|k: int| 0 <= k < i ==> #[trigger] found[k] == stays[k],
            forall|k: int| 0 <= k < i && (#[trigger] stays[k]).is_none() ==> order@.contains(k as usize),
            forall|j: int| 0 <= j < order.len() ==> (#[trigger] order[j]) < i && stays[order[j] as int].is_none(),
        decreases n - i,
    ))]
    while i < n {
        found.push(stays[i]);
        if stays[i].is_none() {
            proof! { assert(order@.push(i)[order.len() as int] == i); }
            proof! {
                assert forall|k: usize| #[trigger] order@.contains(k) implies order@.push(i).contains(k) by {
                    assert(order@.push(i)[order@.index_of(k)] == k);
                }
            }
            order.push(i);
        }
        i += 1;
    }
    let mut at = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            at <= order.len(), n == stays.len(), n == chosen.len(), found.len() == n,
            forall|j: int| 0 <= j < order.len() ==> (#[trigger] order[j]) < n && stays[order[j] as int].is_none(),
            forall|k: int| 0 <= k < n && (#[trigger] stays[k]).is_some() ==> found[k] == stays[k],
            forall|j: int| 0 <= j < at ==> found[#[trigger] order[j] as int] == Some(chosen[order[j] as int]),
        decreases order.len() - at,
    ))]
    while at < order.len() {
        let i = order[at];
        found[i] = Some(chosen[i]);
        at += 1;
    }
    proof! {
        assert forall|k: int| 0 <= k < n implies (#[trigger] found[k]) == Some(match stays[k] { Some(p) => p, None => chosen[k] }) by {
            if stays[k].is_none() {
                assert(order@.contains(k as usize));
                assert(order[order@.index_of(k as usize)] == k);
            }
        }
    }
    let mut spots = Vec::new();
    let mut k = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            k <= n, n == stays.len(), n == chosen.len(), found.len() == n, spots.len() == k,
            forall|x: int| 0 <= x < n ==> (#[trigger] found[x]) == Some(match stays[x] { Some(p) => p, None => chosen[x] }),
            forall|x: int| 0 <= x < k ==> #[trigger] spots[x] == (match stays[x] { Some(p) => p, None => chosen[x] }),
        decreases n - k,
    ))]
    while k < n {
        if let Some(spot) = found[k] {
            spots.push(spot);
        }
        k += 1;
    }
    spots
}

/// The parts on each plate, by their numbers
#[cfg_attr(verus_keep_ghost, verus_spec(plates =>
    requires forall|i: int| 0 <= i < spots.len() ==> 1 <= #[trigger] spots[i] <= count,
    ensures
        plates.len() == count,
        // each part is on its plate, once and in order, and nothing else is
        forall|p: int| 0 <= p < count ==> is_part_of(#[trigger] plates[p]@, spots@, p),
        forall|i: int| 0 <= i < spots.len() ==> plates[#[trigger] spots[i] - 1]@.contains(i as usize),
))]
pub fn spread(spots: &[usize], count: usize) -> Vec<Vec<usize>> {
    let mut plates: Vec<Vec<usize>> = Vec::new();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            plates.len() <= count,
            forall|p: int| 0 <= p < plates.len() ==> (#[trigger] plates[p])@.len() == 0,
        decreases count - plates.len(),
    ))]
    while plates.len() < count {
        plates.push(Vec::new());
    }
    let mut piece = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            piece <= spots.len(), plates.len() == count,
            forall|i: int| 0 <= i < spots.len() ==> 1 <= #[trigger] spots[i] <= count,
            forall|p: int| 0 <= p < count ==> is_part_of(#[trigger] plates[p]@, spots@, p),
            forall|p: int, i: int| 0 <= p < count && 0 <= i < plates[p].len() ==> #[trigger] plates[p]@[i] < piece,
            forall|i: int| 0 <= i < piece ==> plates[#[trigger] spots[i] - 1]@.contains(i as usize),
        decreases spots.len() - piece,
    ))]
    while piece < spots.len() {
        proof_decl! { let ghost before = plates@; }
        let on = spots[piece] - 1;
        plates[on].push(piece);
        proof! {
            assert forall|i: int| 0 <= i < piece + 1 implies plates[#[trigger] spots[i] - 1]@.contains(i as usize) by {
                let p = spots[i] - 1;
                if i < piece {
                    let j = before[p]@.index_of(i as usize);
                    assert(plates[p]@[j] == i);
                } else {
                    assert(plates[p]@[before[p].len() as int] == piece);
                }
            }
        }
        piece += 1;
    }
    plates
}

/// The order of the files after an export, or nothing when a part would change its place
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        // refused exactly when a place in both lists has another part or another plate
        r.is_none() == (exists|i: int| 0 <= i < before.len() && i < now.len() && !#[trigger] is_same(before[i], now[i])),
        r.is_some() ==> {
            let all = r.unwrap()@;
            // every part that the files ever had keeps its place in the list, and so does every new one
            &&& all.len() == (if now.len() < before.len() { before.len() } else { now.len() })
            &&& forall|i: int| 0 <= i < now.len() ==> #[trigger] all[i] == now[i]
            &&& forall|i: int| 0 <= i < before.len() ==> (#[trigger] all[i]).id == before[i].id && all[i].plate == before[i].plate
            &&& forall|i: int| now.len() <= i < before.len() ==> #[trigger] all[i] == before[i]
        },
))]
pub fn followed_by(before: &[Known], now: &[Known]) -> Option<Vec<Known>> {
    let mut all: Vec<Known> = Vec::new();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            all.len() <= now.len(),
            forall|i: int| 0 <= i < all.len() ==> #[trigger] all[i] == now[i],
            forall|i: int| 0 <= i < all.len() && i < before.len() ==> #[trigger] is_same(before[i], now[i]),
        decreases now.len() - all.len(),
    ))]
    while all.len() < now.len() {
        let i = all.len();
        if i < before.len() && (before[i].id != now[i].id || before[i].plate != now[i].plate) {
            proof! { assert(!is_same(before[i as int], now[i as int])); }
            return None;
        }
        all.push(now[i]);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            all.len() >= now.len(),
            all.len() == now.len() || all.len() <= before.len(),
            forall|i: int| 0 <= i < now.len() ==> #[trigger] all[i] == now[i],
            forall|i: int| now.len() <= i < all.len() ==> #[trigger] all[i] == before[i],
            forall|i: int| 0 <= i < now.len() && i < before.len() ==> #[trigger] is_same(before[i], now[i]),
        decreases before.len() - all.len(),
    ))]
    while all.len() < before.len() {
        all.push(before[all.len()]);
    }
    proof! {
        assert forall|i: int| 0 <= i < before.len() implies (#[trigger] all[i]).id == before[i].id && all[i].plate == before[i].plate by {
            if i < now.len() { assert(is_same(before[i], now[i])); }
        }
    }
    Some(all)
}
