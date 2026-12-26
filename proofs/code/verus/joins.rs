//! A model of `settle_joins` in `crates/kernel/src/clip.rs`, for Verus
//!
//! It is a copy and no proof of the production code. The two sides of an edge are the numbers `2 e`
//! and `2 e + 1` here. The tests in `crates/kernel/src/clip/tests.rs` run both on the same joins and
//! compare every link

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

/// What lies on one end of a join
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seam {
    /// One of the two sides of an edge or a vanished sliver
    Edge(usize),
    /// A side of a triangle
    Side(usize),
}

verus! {

pub type Joins = Seq<(Seam, Seam)>;

pub open spec fn row_of(s: Seam) -> usize {
    match s { Seam::Edge(row) => row, Seam::Side(_) => 0 }
}

pub open spec fn side_of(s: Seam) -> usize {
    match s { Seam::Side(h) => h, Seam::Edge(_) => 0 }
}

/// The ends of all joins in a row, two for each
pub open spec fn seam(joins: Joins, k: int) -> Seam {
    if k % 2 == 0 { joins[k / 2].0 } else { joins[k / 2].1 }
}

/// The other end of the same join
pub open spec fn mate(k: int) -> int {
    if k % 2 == 0 { k + 1 } else { k - 1 }
}

pub open spec fn other_side(row: usize) -> int {
    if row % 2 == 0 { row + 1 } else { row - 1 }
}

pub open spec fn is_end(joins: Joins, k: int) -> bool {
    0 <= k < 2 * joins.len()
}

/// Whether no seam is joined twice, and with a side of an edge its other side is joined too
pub open spec fn is_whole(joins: Joins) -> bool {
    &&& forall|a: int, b: int| is_end(joins, a) && is_end(joins, b) && #[trigger] seam(joins, a) == #[trigger] seam(joins, b) ==> a == b
    &&& forall|a: int| is_end(joins, a) ==> #[trigger] is_paired(joins, a)
}

/// Whether the other side of an edge is joined too
pub open spec fn is_paired(joins: Joins, k: int) -> bool {
    match seam(joins, k) {
        Seam::Edge(row) => row < 0xffff_fffe && has(joins, Seam::Edge(other_side(row) as usize)),
        Seam::Side(_) => true,
    }
}

pub open spec fn has(joins: Joins, s: Seam) -> bool {
    exists|k: int| is_end(joins, k) && #[trigger] seam(joins, k) == s
}

/// Where a seam is among the ends
pub open spec fn place(joins: Joins, s: Seam) -> int {
    choose|k: int| is_end(joins, k) && #[trigger] seam(joins, k) == s
}

/// The end on the far side of the edge that the end `k` lies at
pub open spec fn across(joins: Joins, k: int) -> int {
    place(joins, Seam::Edge(other_side(row_of(seam(joins, k))) as usize))
}

/// Whether these ends follow each other from the one that is joined with `from`, through edges only,
/// up to a side of a triangle
pub open spec fn is_way(joins: Joins, from: int, way: Seq<int>) -> bool {
    &&& way.len() > 0
    &&& way[0] == mate(from)
    &&& forall|t: int| 0 <= t < way.len() ==> is_end(joins, #[trigger] way[t])
    &&& forall|t: int| 0 <= t < way.len() - 1 ==> #[trigger] goes_on(joins, way, t)
}

/// Whether the way goes over an edge there, and on with what is joined to its other side
pub open spec fn goes_on(joins: Joins, way: Seq<int>, t: int) -> bool {
    seam(joins, way[t]) is Edge && way[t + 1] == mate(across(joins, way[t]))
}

/// Whether the joins lead from one side of a triangle to another
pub open spec fn leads(joins: Joins, from: int, to: int) -> bool {
    &&& is_end(joins, from) && seam(joins, from) is Side
    &&& is_end(joins, to) && seam(joins, to) is Side
    &&& exists|way: Seq<int>| #[trigger] is_way(joins, from, way) && way.last() == to
}

proof fn across_twice(joins: Joins, k: int)
    requires is_whole(joins), is_end(joins, k), seam(joins, k) is Edge,
    ensures
        is_end(joins, across(joins, k)),
        seam(joins, across(joins, k)) == Seam::Edge(other_side(row_of(seam(joins, k))) as usize),
        across(joins, k) != k,
        across(joins, across(joins, k)) == k,
{
    let row = row_of(seam(joins, k));
    assert(is_paired(joins, k));
    let there = across(joins, k);
    assert(seam(joins, there) == Seam::Edge(other_side(row) as usize));
    assert(is_paired(joins, there));
    assert(other_side(other_side(row) as usize) == row);
}

proof fn way_is_the_only_one(joins: Joins, from: int, one: Seq<int>, other: Seq<int>, t: int)
    requires is_way(joins, from, one), is_way(joins, from, other), 0 <= t < one.len(), t < other.len(),
    ensures one[t] == other[t],
    decreases t,
{
    if t > 0 {
        way_is_the_only_one(joins, from, one, other, t - 1);
        assert(goes_on(joins, one, t - 1));
        assert(goes_on(joins, other, t - 1));
    }
}

/// The way from the far end goes over the other sides of the same edges
pub open spec fn way_back(joins: Joins, from: int, way: Seq<int>) -> Seq<int> {
    Seq::new(way.len(), |t: int| if t == way.len() - 1 { from } else { across(joins, way[way.len() - 2 - t]) })
}

proof fn it_leads_back(joins: Joins, from: int, way: Seq<int>)
    requires is_whole(joins), is_end(joins, from), is_way(joins, from, way),
    ensures is_way(joins, way.last(), way_back(joins, from, way)),
{
    let back = way_back(joins, from, way);
    let n = way.len() as int;
    assert forall|t: int| 0 <= t < n - 1 implies is_end(joins, #[trigger] back[t]) && seam(joins, back[t]) is Edge
        && across(joins, back[t]) == way[n - 2 - t] by {
        assert(goes_on(joins, way, n - 2 - t));
        across_twice(joins, way[n - 2 - t]);
    }
    if n > 1 {
        assert(goes_on(joins, way, n - 2));
    }
    assert forall|t: int| 0 <= t < n - 1 implies #[trigger] goes_on(joins, back, t) by {
        let k = n - 2 - t;
        assert(across(joins, back[t]) == way[k]);
        if k > 0 {
            assert(goes_on(joins, way, k - 1));
        }
    }
}

/// No side of a triangle is joined to itself
proof fn it_leads_elsewhere(joins: Joins, from: int, way: Seq<int>)
    requires is_whole(joins), is_end(joins, from), is_way(joins, from, way), seam(joins, from) is Side,
    ensures way.last() != from,
{
    if way.last() == from {
        let back = way_back(joins, from, way);
        it_leads_back(joins, from, way);
        let n = way.len() as int;
        assert forall|t: int| 0 <= t < n implies way[t] == back[t] by {
            way_is_the_only_one(joins, from, way, back, t);
        }
        if n > 1 {
            // in the middle, the way would have to turn around
            let t = (n - 2) / 2;
            assert(way[t] == back[t]);
            assert(goes_on(joins, way, t));
            across_twice(joins, way[t]);
            if n % 2 != 0 {
                assert(goes_on(joins, way, t));
                assert(way[t + 1] == back[t + 1]);
                assert(n - 2 - t == t + 1);
                assert(way[t] == across(joins, way[t + 1]));
                assert(goes_on(joins, way, t + 1));
                across_twice(joins, way[t + 1]);
            }
        }
    }
}

/// The ends of a way are all different, so it is no longer than their number
proof fn way_is_short(joins: Joins, from: int, way: Seq<int>)
    requires is_whole(joins), is_end(joins, from), seam(joins, from) is Side, is_way(joins, from, way),
    ensures way.no_duplicates(), way.len() <= 2 * joins.len(),
{
    assert forall|a: int, b: int| 0 <= a < b < way.len() implies way[a] != way[b] by {
        never_twice(joins, from, way, a, b);
    }
    let below = vstd::set_lib::set_int_range(0, 2 * joins.len() as int);
    vstd::set_lib::lemma_int_range(0, 2 * joins.len() as int);
    way.unique_seq_to_set();
    assert(way.to_set().subset_of(below));
    vstd::set_lib::lemma_len_subset(way.to_set(), below);
}

proof fn never_twice(joins: Joins, from: int, way: Seq<int>, a: int, b: int)
    requires is_whole(joins), is_end(joins, from), seam(joins, from) is Side, is_way(joins, from, way), 0 <= a < b < way.len(),
    ensures way[a] != way[b],
    decreases a,
{
    assert(goes_on(joins, way, b - 1));
    across_twice(joins, way[b - 1]);
    if way[a] == way[b] {
        if a > 0 {
            assert(goes_on(joins, way, a - 1));
            across_twice(joins, way[a - 1]);
            never_twice(joins, from, way, a - 1, b - 1);
        } else {
            assert(across(joins, way[b - 1]) == from);
        }
    }
}

} // verus!

#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires k < 2 * joins.len(), joins.len() < 0x7fff_ffff,
    ensures r == seam(joins@, k as int),
))]
fn end(joins: &[(Seam, Seam)], k: usize) -> Seam {
    let join = joins[k / 2];
    match k % 2 {
        0 => join.0,
        _ => join.1,
    }
}

/// The number of the other one of two
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires k < usize::MAX,
    ensures r == other_side(k), r == mate(k as int),
))]
fn beside(k: usize) -> usize {
    match k % 2 {
        0 => k + 1,
        _ => k - 1,
    }
}

/// Links the sides of triangles that the joins connect, each pair from either side
#[cfg_attr(verus_keep_ghost, verus_spec(links =>
    requires
        is_whole(joins@),
        joins.len() < 0x7fff_ffff,
    ensures
        // every side has a link, and each link is where its joins lead
        forall|k: int| is_end(joins@, k) && (#[trigger] seam(joins@, k)) is Side ==> exists|c: int| 0 <= c < links.len() && (#[trigger] links[c]).0 == side_of(seam(joins@, k)),
        forall|c: int| 0 <= c < links.len() ==> is_link(joins@, #[trigger] links[c]),
        // no side is linked with itself, and the partner of the partner is the side
        forall|c: int| 0 <= c < links.len() ==> (#[trigger] links[c]).0 != links[c].1,
        forall|c: int, d: int| 0 <= c < links.len() && 0 <= d < links.len() && (#[trigger] links[c]).1 == (#[trigger] links[d]).0 ==> links[d].1 == links[c].0,
))]
pub fn settle_joins(joins: &[(Seam, Seam)]) -> Vec<(usize, usize)> {
    let ends = 2 * joins.len();
    let mut beyond: Vec<Seam> = Vec::new();
    let mut k = 0;
    // room for both sides of every edge
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            k <= ends, ends == 2 * joins.len(), joins.len() < 0x7fff_ffff, is_whole(joins@),
            beyond.len() % 2 == 0,
            forall|a: int| 0 <= a < k ==> match #[trigger] seam(joins@, a) { Seam::Edge(row) => row < beyond.len(), Seam::Side(_) => true },
        decreases ends - k,
    ))]
    while k < ends {
        if let Seam::Edge(row) = end(joins, k) {
            proof! { assert(is_paired(joins@, k as int)); }
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    row < 0xffff_fffe, beyond.len() % 2 == 0, k < ends, ends == 2 * joins.len(),
                    forall|a: int| 0 <= a < k ==> match #[trigger] seam(joins@, a) { Seam::Edge(row) => row < beyond.len(), Seam::Side(_) => true },
                ensures row < beyond.len(),
                decreases row + 2 - beyond.len(),
            ))]
            while beyond.len() <= row {
                beyond.push(Seam::Edge(0));
                beyond.push(Seam::Edge(0));
            }
        }
        k += 1;
    }
    let mut k = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            k <= ends, ends == 2 * joins.len(), joins.len() < 0x7fff_ffff, is_whole(joins@),
            beyond.len() % 2 == 0,
            forall|a: int| 0 <= a < ends ==> match #[trigger] seam(joins@, a) { Seam::Edge(row) => row < beyond.len(), Seam::Side(_) => true },
            forall|a: int| 0 <= a < k ==> match #[trigger] seam(joins@, a) { Seam::Edge(row) => beyond[row as int] == seam(joins@, mate(a)), Seam::Side(_) => true },
        decreases ends - k,
    ))]
    while k < ends {
        if let Seam::Edge(row) = end(joins, k) {
            beyond[row] = end(joins, beside(k));
        }
        k += 1;
    }
    let mut links = Vec::new();
    let mut k = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            k <= ends, ends == 2 * joins.len(), joins.len() < 0x7fff_ffff, is_whole(joins@),
            beyond.len() % 2 == 0,
            forall|a: int| 0 <= a < ends ==> match #[trigger] seam(joins@, a) { Seam::Edge(row) => row < beyond.len() && beyond[row as int] == seam(joins@, mate(a)), Seam::Side(_) => true },
            forall|a: int| 0 <= a < k && (#[trigger] seam(joins@, a)) is Side ==> exists|c: int| 0 <= c < links.len() && (#[trigger] links[c]).0 == side_of(seam(joins@, a)),
            forall|c: int| 0 <= c < links.len() ==> is_link(joins@, #[trigger] links[c]),
        decreases ends - k,
    ))]
    while k < ends {
        if let Seam::Side(h) = end(joins, k) {
            let far = end_of(joins, &beyond, k);
            proof_decl! { let ghost before = links@; }
            links.push((h, far));
            proof! {
                assert forall|a: int| 0 <= a < k + 1 && (#[trigger] seam(joins@, a)) is Side implies exists|c: int| 0 <= c < links.len() && (#[trigger] links[c]).0 == side_of(seam(joins@, a)) by {
                    if a == k {
                        assert(links[before.len() as int].0 == h);
                    } else {
                        let c = choose|c: int| 0 <= c < before.len() && (#[trigger] before[c]).0 == side_of(seam(joins@, a));
                        assert(links[c] == before[c]);
                    }
                }
            }
        }
        k += 1;
    }
    proof! {
        assert forall|c: int| 0 <= c < links.len() implies (#[trigger] links[c]).0 != links[c].1 by {
            assert(is_link(joins@, links[c]));
            let (from, to) = choose|from: int, to: int| #[trigger] leads(joins@, from, to) && seam(joins@, from) == Seam::Side(links[c].0) && seam(joins@, to) == Seam::Side(links[c].1);
            let way = choose|way: Seq<int>| #[trigger] is_way(joins@, from, way) && way.last() == to;
            it_leads_elsewhere(joins@, from, way);
        }
        assert forall|c: int, d: int| 0 <= c < links.len() && 0 <= d < links.len() && (#[trigger] links[c]).1 == (#[trigger] links[d]).0 implies links[d].1 == links[c].0 by {
            assert(is_link(joins@, links[c]) && is_link(joins@, links[d]));
            let (from, to) = choose|from: int, to: int| #[trigger] leads(joins@, from, to) && seam(joins@, from) == Seam::Side(links[c].0) && seam(joins@, to) == Seam::Side(links[c].1);
            let (from2, to2) = choose|from: int, to: int| #[trigger] leads(joins@, from, to) && seam(joins@, from) == Seam::Side(links[d].0) && seam(joins@, to) == Seam::Side(links[d].1);
            assert(to == from2);
            let way = choose|way: Seq<int>| #[trigger] is_way(joins@, from, way) && way.last() == to;
            let way2 = choose|way: Seq<int>| #[trigger] is_way(joins@, from2, way) && way.last() == to2;
            it_leads_back(joins@, from, way);
            same_end(joins@, to, way_back(joins@, from, way), way2);
        }
    }
    links
}

verus! {

/// Whether the joins lead from the first side to the second
pub open spec fn is_link(joins: Joins, link: (usize, usize)) -> bool {
    exists|from: int, to: int| #[trigger] leads(joins, from, to) && seam(joins, from) == Seam::Side(link.0) && seam(joins, to) == Seam::Side(link.1)
}

/// Two ways from one end to sides of triangles are the same
proof fn same_end(joins: Joins, from: int, one: Seq<int>, other: Seq<int>)
    requires
        is_way(joins, from, one), is_way(joins, from, other),
        seam(joins, one.last()) is Side, seam(joins, other.last()) is Side,
    ensures one.last() == other.last(),
{
    if one.len() < other.len() {
        way_is_the_only_one(joins, from, one, other, one.len() - 1);
        assert(goes_on(joins, other, one.len() - 1));
    } else if other.len() < one.len() {
        way_is_the_only_one(joins, from, one, other, other.len() - 1);
        assert(goes_on(joins, one, other.len() - 1));
    } else {
        way_is_the_only_one(joins, from, one, other, one.len() - 1);
    }
}

} // verus!

/// The side of a triangle that the joins lead to from the end `from`
#[cfg_attr(verus_keep_ghost, verus_spec(far =>
    requires
        is_whole(joins@), joins.len() < 0x7fff_ffff, from < 2 * joins.len(),
        seam(joins@, from as int) is Side,
        beyond.len() % 2 == 0,
        forall|a: int| 0 <= a < 2 * joins.len() ==> match #[trigger] seam(joins@, a) { Seam::Edge(row) => row < beyond.len() && beyond[row as int] == seam(joins@, mate(a)), Seam::Side(_) => true },
    ensures is_link(joins@, (side_of(seam(joins@, from as int)), far)),
))]
fn end_of(joins: &[(Seam, Seam)], beyond: &[Seam], from: usize) -> usize {
    let mut at = end(joins, beside(from));
    proof_decl! { let ghost mut way: Seq<int> = seq![mate(from as int)]; }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            is_whole(joins@), joins.len() < 0x7fff_ffff, from < 2 * joins.len(),
            seam(joins@, from as int) is Side,
            beyond.len() % 2 == 0,
            forall|a: int| 0 <= a < 2 * joins.len() ==> match #[trigger] seam(joins@, a) { Seam::Edge(row) => row < beyond.len() && beyond[row as int] == seam(joins@, mate(a)), Seam::Side(_) => true },
            is_way(joins@, from as int, way),
            at == seam(joins@, way.last()),
        decreases 2 * joins.len() - way.len(),
    ))]
    loop {
        match at {
            Seam::Side(h) => {
                proof! { assert(leads(joins@, from as int, way.last())); }
                return h;
            }
            Seam::Edge(row) => {
                proof! {
                    across_twice(joins@, way.last());
                    let far = across(joins@, way.last());
                    assert(seam(joins@, far) == Seam::Edge(other_side(row) as usize));
                }
                at = beyond[beside(row)];
                proof! {
                    let before = way;
                    way = way.push(mate(across(joins@, way.last())));
                    assert forall|t: int| 0 <= t < way.len() - 1 implies #[trigger] goes_on(joins@, way, t) by {
                        if t < before.len() - 1 { assert(goes_on(joins@, before, t)); }
                    }
                    way_is_short(joins@, from as int, way);
                }
            }
        }
    }
}
