//! A model of `Weaving::of` and `part_fans` in `crates/kernel/src/solid.rs`, for Verus
//!
//! It is a copy and no proof of the production code. Places are whole numbers here, tables are plain
//! lists, and a search through all sides stands for the hash map. `crates/kernel/src/solid/tests.rs` runs both on the same sides and compares every
//! number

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

verus! {

/// The next side of the same triangle
pub open spec fn next_side(h: int) -> int {
    if h % 3 == 2 { h - 2 } else { h + 1 }
}

/// The next side that starts at the same corner, around its fan
pub open spec fn around(pair: Seq<usize>, h: int) -> int {
    next_side(pair[h] as int)
}

/// Whether the sides are those of whole triangles, each with another one in the opposite direction
pub open spec fn is_woven(pair: Seq<usize>) -> bool {
    &&& pair.len() % 3 == 0
    &&& forall|h: int| 0 <= h < pair.len() ==> (#[trigger] pair[h]) < pair.len()
    &&& forall|h: int| 0 <= h < pair.len() ==> pair[#[trigger] pair[h] as int] == h
}

/// The side after so many steps around a fan
pub open spec fn walk(pair: Seq<usize>, h: int, steps: nat) -> int
    decreases steps,
{
    if steps == 0 { h } else { around(pair, walk(pair, h, (steps - 1) as nat)) }
}

/// Whether a walk around the fan of `h` comes to `k`
pub open spec fn reaches(pair: Seq<usize>, h: int, k: int) -> bool {
    exists|steps: nat| #[trigger] walk(pair, h, steps) == k
}

/// Whether nobody said that the point has a single fan
pub open spec fn is_loose(loose: Seq<bool>, point: usize) -> bool {
    point >= loose.len() || loose[point as int]
}

proof fn around_is_one_to_one(pair: Seq<usize>)
    requires is_woven(pair),
    ensures
        forall|h: int| 0 <= h < pair.len() ==> 0 <= #[trigger] around(pair, h) < pair.len(),
        forall|a: int, b: int| 0 <= a < pair.len() && 0 <= b < pair.len() && #[trigger] around(pair, a) == #[trigger] around(pair, b) ==> a == b,
{
    assert forall|a: int, b: int| 0 <= a < pair.len() && 0 <= b < pair.len() && #[trigger] around(pair, a) == #[trigger] around(pair, b) implies a == b by {
        let (p, q) = (pair[a] as int, pair[b] as int);
        assert(p == q);
        assert(pair[p] == a && pair[q] == b);
    }
}

/// Different numbers below `n` are at most `n`
proof fn few_are_different(all: Seq<int>, n: nat)
    requires
        all.no_duplicates(),
        forall|i: int| 0 <= i < all.len() ==> 0 <= #[trigger] all[i] < n,
    ensures all.len() <= n,
{
    let below = vstd::set_lib::set_int_range(0, n as int);
    vstd::set_lib::lemma_int_range(0, n as int);
    all.unique_seq_to_set();
    assert(all.to_set().subset_of(below));
    vstd::set_lib::lemma_len_subset(all.to_set(), below);
}

} // verus!

#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires h < 0xffff_fffe,
    ensures r == next_side(h as int),
))]
fn after(h: usize) -> usize {
    if h % 3 == 2 { h - 2 } else { h + 1 }
}

/// Gives each fan a point of its own, and returns their places
#[cfg_attr(verus_keep_ghost, verifier::rlimit(40))]
#[cfg_attr(verus_keep_ghost, verus_spec(kept =>
    requires
        is_woven(pair@),
        pair.len() < 0xffff_ffff,
        old(corners).len() == pair.len(),
        forall|h: int| 0 <= h < pair.len() ==> (#[trigger] old(corners)[h]) < points.len(),
        // both sides of an edge have the same two corners
        forall|h: int| 0 <= h < pair.len() ==> old(corners)[#[trigger] around(pair@, h)] == old(corners)[h],
        // a point that is not loose has one fan
        forall|a: int, b: int| 0 <= a < pair.len() && 0 <= b < pair.len()
            && #[trigger] old(corners)[a] == #[trigger] old(corners)[b] && !is_loose(loose@, old(corners)[a]) ==> reaches(pair@, a, b),
    ensures
        final(corners).len() == old(corners).len(),
        // every side has a point where it was before
        forall|h: int| 0 <= h < pair.len() ==> (#[trigger] final(corners)[h]) < kept.len()
            && kept[final(corners)[h] as int] == points[old(corners)[h] as int],
        // all sides of a fan have the same one
        forall|h: int| 0 <= h < pair.len() ==> final(corners)[#[trigger] around(pair@, h)] == final(corners)[h],
        // and no other fan has it
        forall|a: int, b: int| 0 <= a < pair.len() && 0 <= b < pair.len()
            && #[trigger] final(corners)[a] == #[trigger] final(corners)[b] ==> exists|h: int| #[trigger] reaches(pair@, h, a) && reaches(pair@, h, b),
))]
pub fn part_fans(
    points: &[i64],
    corners: &mut [usize],
    pair: &[usize],
    loose: &[bool],
) -> Vec<i64> {
    let n = pair.len();
    let mut kept: Vec<i64> = Vec::new();
    let mut number: Vec<Option<usize>> = Vec::new();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            number.len() <= loose.len(),
            forall|i: int| 0 <= i < number.len() ==> (#[trigger] number[i]).is_none(),
        decreases loose.len() - number.len(),
    ))]
    while number.len() < loose.len() {
        number.push(None);
    }
    let mut is_done: Vec<bool> = Vec::new();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            is_done.len() <= n,
            forall|i: int| 0 <= i < is_done.len() ==> !#[trigger] is_done[i],
        decreases n - is_done.len(),
    ))]
    while is_done.len() < n {
        is_done.push(false);
    }
    proof_decl! {
        let ghost was = corners@;
        // the side from which each point got its number
        let ghost mut owner: Seq<int> = Seq::empty();
    }
    proof! { around_is_one_to_one(pair@); }
    let mut h = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            h <= n, n == pair.len(), n < 0xffff_ffff,
            is_woven(pair@),
            was.len() == n, corners.len() == n, is_done.len() == n, number.len() == loose.len(),
            owner.len() == kept.len(), kept.len() <= h,
            forall|x: int| 0 <= x < n ==> (#[trigger] was[x]) < points.len(),
            forall|x: int| 0 <= x < n ==> was[#[trigger] around(pair@, x)] == was[x],
            forall|a: int, b: int| 0 <= a < n && 0 <= b < n && #[trigger] was[a] == #[trigger] was[b] && !is_loose(loose@, was[a]) ==> reaches(pair@, a, b),
            forall|x: int| 0 <= x < n ==> 0 <= #[trigger] around(pair@, x) < n,
            forall|a: int, b: int| 0 <= a < n && 0 <= b < n && #[trigger] around(pair@, a) == #[trigger] around(pair@, b) ==> a == b,
            // whole fans are done, and only those of loose points
            forall|x: int| 0 <= x < n ==> is_done[#[trigger] around(pair@, x)] == is_done[x],
            forall|x: int| 0 <= x < n && #[trigger] is_done[x] ==> is_loose(loose@, was[x]),
            forall|x: int| 0 <= x < h && is_loose(loose@, was[x]) ==> #[trigger] is_done[x],
            forall|x: int| h <= x < n && !is_done[x] ==> #[trigger] corners[x] == was[x],
            // what has a number already
            forall|x: int| 0 <= x < n && (is_done[x] || x < h) ==> (#[trigger] corners[x]) < kept.len()
                && kept[corners[x] as int] == points[was[x] as int] && reaches(pair@, owner[corners[x] as int], x),
            forall|x: int| 0 <= x < n && is_done[x] ==> corners[#[trigger] around(pair@, x)] == corners[x],
            forall|x: int| 0 <= x < h && !is_loose(loose@, was[x]) ==> number[was[x] as int] == Some(#[trigger] corners[x]),
            forall|i: int| 0 <= i < number.len() && (#[trigger] number[i]).is_some() ==> number[i].unwrap() < kept.len()
                && !loose[i] && kept[number[i].unwrap() as int] == points[i]
                && 0 <= owner[number[i].unwrap() as int] < n && was[owner[number[i].unwrap() as int]] == i,
        decreases n - h,
    ))]
    while h < n {
        if is_done[h] {
            h += 1;
            continue;
        }
        let old = corners[h];
        if old < loose.len() && !loose[old] {
            let id = match number[old] {
                Some(id) => id,
                None => {
                    kept.push(points[old]);
                    number[old] = Some(kept.len() - 1);
                    proof! {
                        owner = owner.push(h as int);
                        assert(walk(pair@, h as int, 0) == h);
                    }
                    kept.len() - 1
                }
            };
            corners[h] = id;
            h += 1;
            continue;
        }
        let id = kept.len();
        kept.push(points[old]);
        proof! { owner = owner.push(h as int); }
        proof_decl! {
            let ghost done = is_done@;
            let ghost numbered = corners@;
            // the sides of this fan so far
            let ghost mut fan: Seq<int> = Seq::empty();
        }
        let mut k = h;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                0 <= k < n, h < n, n == pair.len(), n < 0xffff_ffff,
                is_woven(pair@),
                corners.len() == n, is_done.len() == n, done.len() == n, numbered.len() == n,
                !done[h as int],
                forall|x: int| 0 <= x < n ==> 0 <= #[trigger] around(pair@, x) < n,
                forall|a: int, b: int| 0 <= a < n && 0 <= b < n && #[trigger] around(pair@, a) == #[trigger] around(pair@, b) ==> a == b,
                forall|x: int| 0 <= x < n ==> done[#[trigger] around(pair@, x)] == done[x],
                fan.no_duplicates(),
                forall|i: int| 0 <= i < fan.len() ==> 0 <= #[trigger] fan[i] < n && !done[fan[i]] && fan[i] == walk(pair@, h as int, i as nat),
                forall|x: int| 0 <= x < n ==> #[trigger] is_done[x] == (done[x] || fan.contains(x)),
                forall|x: int| 0 <= x < n ==> #[trigger] corners[x] == (if fan.contains(x) { id } else { numbered[x] }),
            invariant_except_break
                k == walk(pair@, h as int, fan.len()),
                fan.len() == 0 ==> k == h,
                fan.len() > 0 ==> k == around(pair@, fan.last()) && k != h,
            ensures
                fan.len() > 0,
                around(pair@, fan.last()) == h,
            decreases n - fan.len(),
        ))]
        loop {
            proof! {
                // the walk never comes back into itself, except to its start
                assert(!fan.contains(k as int)) by {
                    if fan.contains(k as int) {
                        let i = fan.index_of(k as int);
                        if i > 0 {
                            assert(fan[i] == around(pair@, fan[i - 1]));
                            assert(fan[i - 1] == fan.last());
                        }
                    }
                }
                assert(!done[k as int]);
            }
            corners[k] = id;
            is_done[k] = true;
            proof! {
                let before = fan;
                fan = fan.push(k as int);
                assert(fan.last() == k);
                assert forall|x: int| fan.contains(x) == (before.contains(x) || x == k) by {
                    if before.contains(x) { assert(fan[before.index_of(x)] == x); }
                    if x == k { assert(fan[before.len() as int] == x); }
                }
                few_are_different(fan, n as nat);
            }
            k = after(pair[k]);
            if k == h {
                break;
            }
        }
        proof! {
            assert forall|x: int| 0 <= x < n implies fan.contains(#[trigger] around(pair@, x)) == fan.contains(x) by {
                let y = around(pair@, x);
                if fan.contains(x) {
                    let i = fan.index_of(x);
                    if i == fan.len() - 1 { assert(y == h && fan[0] == h); } else { assert(fan[i + 1] == y); }
                }
                if fan.contains(y) {
                    let i = fan.index_of(y);
                    if i == 0 { assert(y == h); assert(x == fan.last()); } else { assert(fan[i] == around(pair@, fan[i - 1])); assert(x == fan[i - 1]); }
                }
            }
            assert forall|i: int| 0 <= i < fan.len() implies was[#[trigger] fan[i]] == was[h as int] by {
                same_corner(pair@, was, h as int, i as nat);
            }
            assert(fan[0] == h);
        }
        h += 1;
    }
    kept
}

verus! {

/// A walk around a fan stays at its corner
proof fn same_corner(pair: Seq<usize>, corners: Seq<usize>, h: int, steps: nat)
    requires
        0 <= h < corners.len(), corners.len() == pair.len(),
        forall|x: int| 0 <= x < pair.len() ==> 0 <= #[trigger] around(pair, x) < pair.len(),
        forall|x: int| 0 <= x < pair.len() ==> corners[#[trigger] around(pair, x)] == corners[x],
    ensures
        0 <= walk(pair, h, steps) < pair.len(),
        corners[walk(pair, h, steps)] == corners[h],
    decreases steps,
{
    if steps > 0 {
        same_corner(pair, corners, h, (steps - 1) as nat);
    }
}

} // verus!

verus! {

/// Whether side `h` runs from one point to the other
pub open spec fn runs(corners: Seq<usize>, h: int, from: usize, to: usize) -> bool {
    corners[h] == from && corners[next_side(h)] == to
}

/// Whether each side has two different ends, no other side runs the same way, and one runs back
pub open spec fn is_closed(corners: Seq<usize>) -> bool {
    &&& forall|h: int| 0 <= h < corners.len() ==> #[trigger] corners[h] != corners[next_side(h)]
    &&& forall|a: int, b: int| 0 <= a < b < corners.len() ==> !(#[trigger] corners[a] == #[trigger] corners[b] && corners[next_side(a)] == corners[next_side(b)])
    &&& forall|h: int| 0 <= h < corners.len() ==> has_back(corners, h)
}

pub open spec fn has_back(corners: Seq<usize>, h: int) -> bool {
    exists|k: int| 0 <= k < corners.len() && #[trigger] runs(corners, k, corners[next_side(h)], corners[h])
}

} // verus!

/// The first of the sides before `end` that runs from one point to the other
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires end <= corners.len(), corners.len() % 3 == 0, corners.len() < 0xffff_ffff,
    ensures match r {
        Some(k) => k < end && runs(corners@, k as int, from, to),
        None => forall|k: int| 0 <= k < end ==> !#[trigger] runs(corners@, k, from, to),
    },
))]
fn side_between(corners: &[usize], end: usize, from: usize, to: usize) -> Option<usize> {
    let mut k = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            k <= end, end <= corners.len(), corners.len() % 3 == 0, corners.len() < 0xffff_ffff,
            forall|i: int| 0 <= i < k ==> !#[trigger] runs(corners@, i, from, to),
        decreases end - k,
    ))]
    while k < end {
        if corners[k] == from && corners[after(k)] == to {
            return Some(k);
        }
        k += 1;
    }
    None
}

/// Finds the other side of every edge, or nothing unless each joins two triangles in opposite
/// directions
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires corners.len() % 3 == 0, corners.len() < 0xffff_ffff,
    ensures
        r.is_some() == is_closed(corners@),
        r.is_some() ==> {
            let pair = r.unwrap()@;
            &&& pair.len() == corners.len()
            &&& is_woven(pair)
            &&& forall|h: int| 0 <= h < pair.len() ==> #[trigger] pair[h] != h
            // so all that `part_fans` asks for holds
            &&& forall|h: int| 0 <= h < pair.len() ==> corners[#[trigger] around(pair, h)] == corners[h]
        },
))]
pub fn weave(corners: &[usize]) -> Option<Vec<usize>> {
    let n = corners.len();
    let mut h = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            h <= n, n == corners.len(), n % 3 == 0, n < 0xffff_ffff,
            forall|x: int| 0 <= x < h ==> #[trigger] corners[x] != corners[next_side(x)],
            forall|a: int, b: int| 0 <= a < b < h ==> !(#[trigger] corners[a] == #[trigger] corners[b] && corners[next_side(a)] == corners[next_side(b)]),
        decreases n - h,
    ))]
    while h < n {
        let (from, to) = (corners[h], corners[after(h)]);
        if from == to {
            return None;
        }
        if side_between(corners, h, from, to).is_some() {
            return None;
        }
        proof! {
            assert forall|a: int| 0 <= a < h implies !(#[trigger] corners[a] == corners[h as int] && corners[next_side(a)] == corners[next_side(h as int)]) by {
                assert(!runs(corners@, a, from, to));
            }
        }
        h += 1;
    }
    let mut pair: Vec<usize> = Vec::new();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            pair.len() <= n, n == corners.len(), n % 3 == 0, n < 0xffff_ffff,
            forall|x: int| 0 <= x < pair.len() ==> (#[trigger] pair[x]) < n && runs(corners@, pair[x] as int, corners[next_side(x)], corners[x]),
        decreases n - pair.len(),
    ))]
    while pair.len() < n {
        let h = pair.len();
        match side_between(corners, n, corners[after(h)], corners[h]) {
            Some(k) => pair.push(k),
            None => {
                proof! { assert(!has_back(corners@, h as int)); }
                return None;
            }
        }
    }
    proof! {
        assert forall|x: int| 0 <= x < n implies has_back(corners@, x) by {
            assert(runs(corners@, pair[x] as int, corners[next_side(x)], corners[x]));
        }
        assert forall|x: int| 0 <= x < n implies pair[#[trigger] pair[x] as int] == x && pair[x] != x by {
            let y = pair[x] as int;
            let z = pair[y] as int;
            assert(runs(corners@, z, corners[next_side(y)], corners[y]));
            assert(corners[z] == corners[x] && corners[next_side(z)] == corners[next_side(x)]);
            assert(corners[x] != corners[next_side(x)]);
        }
    }
    Some(pair)
}
