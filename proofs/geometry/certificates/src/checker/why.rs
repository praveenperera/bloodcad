//! Why a yes gives the claim: from what the checker looked at to the geometry in `meaning.rs`

use super::meaning::*;
use super::numbers::*;
use super::read::{More, Step};
use super::{Claim, Mesh, Pair, Placed};
use vstd::prelude::*;

verus! {

// ---- the claim ----

/// The place of a corner, exactly as the bits have it
pub open spec fn corner_of(c: [u64; 3]) -> Place {
    Place { x: value(c[0]), y: value(c[1]), z: value(c[2]) }
}

/// The triangles of a part
pub open spec fn skin_of(m: Mesh) -> Seq<Facet> {
    Seq::new(m.facets.len() as nat, |i: int| Facet {
        a: corner_of(m.corners[m.facets[i][0] as int]),
        b: corner_of(m.corners[m.facets[i][1] as int]),
        c: corner_of(m.corners[m.facets[i][2] as int]),
    })
}

/// Has a triangle, all corners that it names, and only numbers
pub open spec fn is_mesh(m: Mesh) -> bool {
    &&& m.facets.len() > 0
    &&& forall|i: int, k: int| 0 <= i < m.facets.len() && 0 <= k < 3 ==> (#[trigger] m.facets[i][k]) < m.corners.len()
    &&& forall|i: int, k: int| 0 <= i < m.corners.len() && 0 <= k < 3 ==> is_number(#[trigger] m.corners[i][k])
}

/// What a yes means
pub open spec fn holds(a: Mesh, b: Mesh, claim: Claim) -> bool {
    &&& is_mesh(a) && is_mesh(b)
    &&& match claim {
        Claim::Apart(gap) => is_number(gap) && value(gap) > 0real && are_apart(skin_of(a), skin_of(b), value(gap)),
        Claim::Touch(width) => is_number(width) && value(width) > 0real && only_touch(skin_of(a), skin_of(b), value(width)),
    }
}

// ---- limits, so that no sum or product is too large ----

pub open spec fn is_small_move(p: [i64; 3]) -> bool {
    forall|k: int| 0 <= k < 3 ==> -0x1000_0000_0000_0000 <= #[trigger] p[k] <= 0x1000_0000_0000_0000
}

pub open spec fn is_small_corner(p: [i64; 3]) -> bool {
    forall|k: int| 0 <= k < 3 ==> -0x2000_0000_0000_0000 <= #[trigger] p[k] <= 0x2000_0000_0000_0000
}

pub open spec fn is_small_way(p: [i64; 3]) -> bool {
    forall|k: int| 0 <= k < 3 ==> -0x8000_0000 <= #[trigger] p[k] <= 0x8000_0000
}

pub open spec fn is_small_more(m: More) -> bool {
    &&& m.corners.len() <= 0x400_0000 && m.facets.len() <= 0x400_0000
    &&& forall|k: int| 0 <= k < m.corners.len() ==> is_small_move(#[trigger] m.corners[k])
}

pub open spec fn is_small_step(s: Step) -> bool {
    s matches Step::Parted { way, long } ==> 0 <= long <= 0xffff_ffff
        && (forall|k: int| 0 <= k < 3 ==> -0x8000_0000 <= #[trigger] way[k] <= 0x7fff_ffff)
}

pub proof fn small_product(x: int, y: int, p: int, q: int)
    requires -p <= x <= p, -q <= y <= q,
    ensures -(p * q) <= x * y <= p * q, x * y == y * x,
{
    assert(-(p * q) <= x * y <= p * q) by (nonlinear_arith) requires -p <= x <= p, -q <= y <= q;
    assert(x * y == y * x) by (nonlinear_arith);
}

// ---- parts in whole steps ----

pub(crate) open spec fn is_corner_placed(p: [i64; 3], from: [u64; 3], by: [i64; 3]) -> bool {
    &&& is_small_corner(p)
    &&& is_number(from[0]) && is_number(from[1]) && is_number(from[2])
    &&& is_step_below(p[0] - by[0], value(from[0]))
    &&& is_step_below(p[1] - by[1], value(from[1]))
    &&& is_step_below(p[2] - by[2], value(from[2]))
}

pub(crate) open spec fn is_sound(p: Placed) -> bool {
    &&& 0 < p.own_corners <= p.corners.len() <= 0x800_0000
    &&& 0 < p.own_facets <= p.facets.len() <= 0x800_0000
    &&& forall|i: int| 0 <= i < p.corners.len() ==> is_small_corner(#[trigger] p.corners[i])
    &&& forall|i: int, k: int| 0 <= i < p.facets.len() && 0 <= k < 3 ==> (#[trigger] p.facets[i][k]) < p.corners.len()
    &&& forall|i: int, k: int| 0 <= i < p.own_facets && 0 <= k < 3 ==> (#[trigger] p.facets[i][k]) < p.own_corners
}

pub(crate) open spec fn is_placed(p: Placed, m: Mesh, more: More, by: [i64; 3]) -> bool {
    &&& is_sound(p)
    &&& p.own_corners == m.corners.len() && p.own_facets == m.facets.len()
    &&& p.facets@ == m.facets@ + more.facets@
    &&& forall|i: int| 0 <= i < p.own_corners ==> is_corner_placed(#[trigger] p.corners[i], m.corners[i], by)
}

pub(crate) open spec fn is_full_row(row: Seq<u32>, count: int) -> bool {
    &&& forall|i: int| 0 <= i < row.len() ==> (#[trigger] row[i]) < count
    &&& forall|t: int| 0 <= t < count ==> #[trigger] row.contains(t as u32)
}

// ---- directions ----

/// How far a corner lies along a way, times the length of the way
pub(crate) open spec fn along(way: [i64; 3], c: [i64; 3]) -> int {
    way[0] * c[0] + way[1] * c[1] + way[2] * c[2]
}

pub(crate) open spec fn size(x: int) -> int {
    if x < 0 { -x } else { x }
}

/// This way parts two triangles. The last sum is for corners that lie a little beyond their step
pub(crate) open spec fn shows(a: Placed, s: int, b: Placed, t: int, gap: int, way: [i64; 3], long: int) -> bool {
    &&& long > 0
    &&& long * long >= way[0] * way[0] + way[1] * way[1] + way[2] * way[2]
    &&& forall|c: int, d: int| 0 <= c < 3 && 0 <= d < 3 ==>
        #[trigger] along(way, b.corners[b.facets[t][d] as int]) - #[trigger] along(way, a.corners[a.facets[s][c] as int])
            >= gap * long + size(way[0] as int) + size(way[1] as int) + size(way[2] as int)
}

pub(crate) open spec fn are_parted(a: Placed, s: int, b: Placed, t: int, gap: int) -> bool {
    exists|way: [i64; 3], long: int| #[trigger] shows(a, s, b, t, gap, way, long)
}

pub(crate) proof fn turned(way: [i64; 3], c: [i64; 3])
    requires is_small_way(way),
    ensures along([(-way[0]) as i64, (-way[1]) as i64, (-way[2]) as i64], c) == -along(way, c),
{
    let (x, y, z) = (way[0] as int, way[1] as int, way[2] as int);
    let (u, v, w) = (c[0] as int, c[1] as int, c[2] as int);
    assert((-x) * u == -(x * u)) by (nonlinear_arith);
    assert((-y) * v == -(y * v)) by (nonlinear_arith);
    assert((-z) * w == -(z * w)) by (nonlinear_arith);
}

// ---- the walk ----

pub(crate) open spec fn has_pair(p: Pair, k: int, l: int) -> bool {
    p.first <= k < p.first_end && p.second <= l < p.second_end
}

pub(crate) open spec fn is_open_pair(open: Seq<Pair>, k: int, l: int) -> bool {
    exists|i: int| 0 <= i < open.len() && has_pair(#[trigger] open[i], k, l)
}

pub(crate) open spec fn is_piece(p: Pair, first: int, second: int) -> bool {
    p.first < p.first_end <= first && p.second < p.second_end <= second
}

/// The last pair of pieces was parted
pub(crate) proof fn one_less(a: Placed, row: Seq<u32>, b: Placed, other_row: Seq<u32>, gap: int, before: Seq<Pair>, after: Seq<Pair>)
    requires
        before.len() > 0,
        after == before.drop_last(),
        forall|k: int, l: int| has_pair(before.last(), k, l) ==> #[trigger] are_parted(a, row[k] as int, b, other_row[l] as int, gap),
        forall|k: int, l: int| 0 <= k < row.len() && 0 <= l < other_row.len() ==>
            #[trigger] are_parted(a, row[k] as int, b, other_row[l] as int, gap) || is_open_pair(before, k, l),
    ensures
        forall|k: int, l: int| 0 <= k < row.len() && 0 <= l < other_row.len() ==>
            #[trigger] are_parted(a, row[k] as int, b, other_row[l] as int, gap) || is_open_pair(after, k, l),
{
    assert forall|k: int, l: int| 0 <= k < row.len() && 0 <= l < other_row.len() implies
        #[trigger] are_parted(a, row[k] as int, b, other_row[l] as int, gap) || is_open_pair(after, k, l) by {
        if !are_parted(a, row[k] as int, b, other_row[l] as int, gap) {
            let i = choose|i: int| 0 <= i < before.len() && has_pair(#[trigger] before[i], k, l);
            assert(i < before.len() - 1);
            assert(after[i] == before[i]);
        }
    }
}

/// The last pair of pieces was halved, and nothing fell between the halves
pub(crate) proof fn two_for_one(a: Placed, row: Seq<u32>, b: Placed, other_row: Seq<u32>, gap: int, before: Seq<Pair>, after: Seq<Pair>)
    requires
        before.len() > 0,
        after.len() == before.len() + 1,
        forall|i: int| 0 <= i < before.len() - 1 ==> #[trigger] after[i] == before[i],
        forall|k: int, l: int| #[trigger] has_pair(before.last(), k, l) ==>
            has_pair(after[before.len() - 1], k, l) || has_pair(after[before.len() as int], k, l),
        forall|k: int, l: int| 0 <= k < row.len() && 0 <= l < other_row.len() ==>
            #[trigger] are_parted(a, row[k] as int, b, other_row[l] as int, gap) || is_open_pair(before, k, l),
    ensures
        forall|k: int, l: int| 0 <= k < row.len() && 0 <= l < other_row.len() ==>
            #[trigger] are_parted(a, row[k] as int, b, other_row[l] as int, gap) || is_open_pair(after, k, l),
{
    assert forall|k: int, l: int| 0 <= k < row.len() && 0 <= l < other_row.len() implies
        #[trigger] are_parted(a, row[k] as int, b, other_row[l] as int, gap) || is_open_pair(after, k, l) by {
        if !are_parted(a, row[k] as int, b, other_row[l] as int, gap) {
            let i = choose|i: int| 0 <= i < before.len() && has_pair(#[trigger] before[i], k, l);
            if i < before.len() - 1 {
                assert(after[i] == before[i]);
            } else {
                assert(has_pair(before.last(), k, l));
            }
        }
    }
}

// ---- ways out ----

/// Both corners belong to the same triangle
pub(crate) open spec fn share(p: Placed, t: int, v: int, w: int) -> bool {
    &&& 0 <= t < p.facets.len()
    &&& exists|i: int| 0 <= i < 3 && #[trigger] p.facets[t][i] == v
    &&& exists|i: int| 0 <= i < 3 && #[trigger] p.facets[t][i] == w
}

pub(crate) open spec fn are_linked(p: Placed, v: int, w: int) -> bool {
    exists|t: int| #[trigger] share(p, t, v, w)
}

/// From corner to corner along triangles, up to one above `top`
pub(crate) open spec fn is_chain(p: Placed, chain: Seq<int>, top: int) -> bool {
    &&& chain.len() > 0
    &&& forall|i: int| 0 <= i < chain.len() ==> 0 <= #[trigger] chain[i] < p.corners.len()
    &&& forall|i: int| 0 <= i < chain.len() - 1 ==> are_linked(p, #[trigger] chain[i], chain[i + 1])
    &&& p.corners[chain.last()][2] > top
}

pub(crate) open spec fn leads_up(p: Placed, v: int, top: int) -> bool {
    exists|chain: Seq<int>| #[trigger] is_chain(p, chain, top) && chain[0] == v
}

pub(crate) proof fn starts_above(p: Placed, v: int, top: int)
    requires 0 <= v < p.corners.len(), p.corners[v][2] > top,
    ensures leads_up(p, v, top),
{
    let chain = seq![v];
    assert(is_chain(p, chain, top));
}

/// What leads up from one corner of a triangle does so from all of them
pub(crate) proof fn goes_on(p: Placed, t: int, to: int, from: int, top: int)
    requires is_sound(p), 0 <= t < p.facets.len(), 0 <= to < 3, 0 <= from < 3, leads_up(p, p.facets[t][from] as int, top),
    ensures leads_up(p, p.facets[t][to] as int, top),
{
    let v = p.facets[t][to] as int;
    let chain = choose|chain: Seq<int>| #[trigger] is_chain(p, chain, top) && chain[0] == p.facets[t][from] as int;
    let longer = seq![v] + chain;
    assert(p.facets[t][to] < p.corners.len());
    assert(share(p, t, v, chain[0]));
    assert forall|i: int| 0 <= i < longer.len() - 1 implies are_linked(p, #[trigger] longer[i], longer[i + 1]) by {
        if i == 0 {
            assert(share(p, t, longer[i], longer[i + 1]));
        } else {
            assert(longer[i] == chain[i - 1] && longer[i + 1] == chain[i - 1 + 1]);
        }
    }
    assert forall|i: int| 0 <= i < longer.len() implies 0 <= #[trigger] longer[i] < p.corners.len() by {
        if i > 0 {
            assert(longer[i] == chain[i - 1]);
        }
    }
    assert(longer.last() == chain.last());
    assert(p.corners[longer.last()][2] > top);
    assert(is_chain(p, longer, top));
}

// ---- the claim about the gap ----

pub(crate) open spec fn move_of(by: [i64; 3]) -> Place {
    Place { x: mm(by[0] as int), y: mm(by[1] as int), z: mm(by[2] as int) }
}

/// What the claim says about the gap that the walk shows, and how the first part may be moved
pub(crate) open spec fn is_right_gap(claim: Claim, by: [i64; 3], gap: int) -> bool {
    let m = move_of(by);
    match claim {
        Claim::Apart(wanted) => {
            &&& by[0] == 0 && by[1] == 0 && by[2] == 0
            &&& is_number(wanted) && 0real < value(wanted) <= mm(gap)
        },
        Claim::Touch(width) => {
            &&& is_number(width) && 0real < value(width)
            &&& m.x * m.x + m.y * m.y + m.z * m.z <= value(width) * value(width)
        },
    }
}

proof fn square_in_steps(x: int)
    ensures mm(x) * mm(x) == (x * x) as real * (mm(1) * mm(1)),
{
    product_of_whole(x, x);
    let (a, s) = (x as real, mm(1));
    assert(mm(x) == a * s) by (nonlinear_arith) requires mm(x) == a / 1099511627776real, s == 1real / 1099511627776real, a == x as real;
    assert((a * s) * (a * s) == (a * a) * (s * s)) by (nonlinear_arith);
}

pub(crate) proof fn a_short_move(by: [i64; 3], width: u64, steps: int)
    requires
        steps > 0,
        is_number(width),
        is_step_below(steps, value(width)),
        by[0] * by[0] + by[1] * by[1] + by[2] * by[2] <= steps * steps,
    ensures is_right_gap(Claim::Touch(width), by, 1),
{
    let m = move_of(by);
    let (x, y, z) = (by[0] as int, by[1] as int, by[2] as int);
    square_in_steps(x);
    square_in_steps(y);
    square_in_steps(z);
    square_in_steps(steps);
    let s2 = mm(1) * mm(1);
    assert(s2 >= 0real) by (nonlinear_arith) requires s2 == mm(1) * mm(1);
    let (a, b, c, d) = ((x * x) as real, (y * y) as real, (z * z) as real, (steps * steps) as real);
    assert(a * s2 + b * s2 + c * s2 <= d * s2) by (nonlinear_arith) requires a + b + c <= d, s2 >= 0real;
    let (low, v) = (mm(steps), value(width));
    assert(low * low <= v * v) by (nonlinear_arith) requires 0real <= low <= v;
}

} // verus!
