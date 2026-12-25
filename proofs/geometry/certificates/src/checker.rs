//! Tells whether a certificate shows that two finished parts are apart, or only touch
//!
//! Nothing here comes from the engine. A yes means that every condition was checked, and Verus proves on this very code that
//! the conditions give the claim in `meaning.rs`, that no input makes it panic, and that it ends. Each look at a triangle in
//! the walk is paid from [`LOOKS`]. Without Verus the marks for the proof are gone and this is plain Rust that needs nothing else

#[cfg(not(verus_keep_ghost))]
macro_rules! proof {
    ($($ghost:tt)*) => {};
}
#[cfg(not(verus_keep_ghost))]
macro_rules! proof_decl {
    ($($ghost:tt)*) => {};
}

#[cfg(verus_keep_ghost)]
pub mod meaning;
#[cfg(verus_keep_ghost)]
mod numbers;
#[cfg(verus_keep_ghost)]
mod places;
pub mod read;
#[cfg(verus_keep_ghost)]
mod why;

#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use {meaning::*, numbers::*, places::*, vstd::prelude::*, why::*};

pub use read::Certificate;
use read::{Facets, More, Step};

/// The triangles of a part, with corners in mm as the bits of `f64`
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mesh {
    /// Each corner once or several times
    pub corners: Vec<[u64; 3]>,
    /// Three numbers of corners for each triangle
    pub facets: Vec<[u32; 3]>,
}

/// What the certificate has to show, in mm as the bits of `f64`
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Claim {
    /// Every place of one body is at least so far from every place of the other
    Apart(u64),
    /// No ball that is as wide as this fits into both bodies
    Touch(u64),
}

/// Why there is no yes. It says nothing about the parts: they can be apart nevertheless
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// A part or a list has nothing in it
    Empty,
    /// A part or the certificate has more than [`MOST`] of something
    TooLarge,
    /// A corner is no number, or farther than 2^20 mm from the origin
    CornerOutOfReach,
    /// A triangle has a corner that is not there
    NoSuchCorner,
    /// The gap or width is no number, not above zero or too large
    BadClaim,
    /// The bytes are no certificate, or stop too early or late
    BadCertificate,
    /// Parts with a gap have to be shown where they are, and touching ones no farther away than the claim says
    Moved,
    /// A list names a triangle that is not there
    NoSuchFacet,
    /// A triangle is missing from the walk
    LeftOut,
    /// A triangle of the way out hangs together with none before it
    LooseEnd,
    /// No way out is shown for some triangle
    Enclosed,
    /// No direction parts these triangles as far as the claim says
    NotParted,
    /// A piece of one triangle cannot be halved
    NothingToHalve,
    /// The walk stops before all triangles are compared, or goes on after that
    WrongLength,
    /// Looking further would take too long
    TooManyLooks,
}

/// Most corners or triangles of a part, and most of each list in a certificate
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const MOST: usize = 0x400_0000;

/// So many looks at a triangle the walk may have, for each triangle that there is. They are for all triangles together, so a single
/// one can be looked at more often
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const LOOKS: u64 = 4096;

/// A part with the ways out that the certificate adds, in whole steps of 2^-40 mm. The true place of a corner is
/// less than one step beyond the one here, along each axis
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(crate) struct Placed {
    pub(crate) corners: Vec<[i64; 3]>,
    pub(crate) facets: Vec<[u32; 3]>,
    /// So many corners and triangles at the start of the lists are those of the part
    pub(crate) own_corners: usize,
    pub(crate) own_facets: usize,
}

/// Whether the certificate shows the claim about these two parts
#[cfg_attr(verus_keep_ghost, verus_spec(yes => ensures yes is Ok ==> holds(*a, *b, claim)))]
pub fn check(a: &Mesh, b: &Mesh, claim: Claim, certificate: &[u8]) -> Result<(), No> {
    let c = read::certificate(certificate)?;
    let gap = gap_in_steps(claim, c.by)?;
    let first = placed(a, &c.first, c.by)?;
    let second = placed(b, &c.second, [0, 0, 0])?;
    let top = top_of(&second);
    leads_out(&first, &c.first.order, top)?;
    let other_top = top_of(&first);
    leads_out(&second, &c.second.order, other_top)?;
    has_all(&c.first.row, first.facets.len())?;
    has_all(&c.second.row, second.facets.len())?;
    walk(&first, &c.first.row, &second, &c.second.row, gap, &c.steps)?;
    proof! {
        assert(goes_above(first, second, top));
        assert(goes_above(second, first, other_top));
        all_is_shown(*a, *b, claim, c, first, second, gap as int);
    }
    Ok(())
}

/// The gap that directions have to show, rounded up to whole steps
#[cfg_attr(verus_keep_ghost, verus_spec(gap =>
    requires is_small_move(by),
    ensures gap matches Ok(gap) ==> 0 < gap <= 0x1000_0000_0000_0001 && is_right_gap(claim, by, gap as int),
))]
fn gap_in_steps(claim: Claim, by: [i64; 3]) -> Result<i64, No> {
    match claim {
        Claim::Apart(gap) => {
            if by[0] != 0 || by[1] != 0 || by[2] != 0 {
                return Err(No::Moved);
            }
            match steps_of(gap) {
                Some(steps) if steps > 0 => Ok(steps + 1),
                _ => Err(No::BadClaim),
            }
        }
        Claim::Touch(width) => {
            let steps = match steps_of(width) {
                Some(steps) if steps > 0 => steps as i128,
                _ => return Err(No::BadClaim),
            };
            let (x, y, z) = (by[0] as i128, by[1] as i128, by[2] as i128);
            proof! {
                small_product(x as int, x as int, 0x1000_0000_0000_0000, 0x1000_0000_0000_0000);
                small_product(y as int, y as int, 0x1000_0000_0000_0000, 0x1000_0000_0000_0000);
                small_product(z as int, z as int, 0x1000_0000_0000_0000, 0x1000_0000_0000_0000);
                small_product(steps as int, steps as int, 0x1000_0000_0000_0000, 0x1000_0000_0000_0000);
            }
            if x * x + y * y + z * z > steps * steps {
                return Err(No::Moved);
            }
            proof! { a_short_move(by, width, steps as int); }
            Ok(1)
        }
    }
}

/// The whole step below a number of mm. None for what is no number or beyond 2^20 mm
#[cfg_attr(verus_keep_ghost, verus_spec(steps =>
    ensures steps matches Some(x) ==> {
        &&& -0x1000_0000_0000_0000 <= x <= 0x1000_0000_0000_0000
        &&& is_number(bits)
        &&& is_step_below(x as int, value(bits))
    },
))]
pub fn steps_of(bits: u64) -> Option<i64> {
    let exponent = (bits >> 52) & 0x7ff;
    let tail = bits & 0xf_ffff_ffff_ffff;
    if exponent > 1042 {
        return None;
    }
    proof! { assert(bits & 0xf_ffff_ffff_ffff < 0x10_0000_0000_0000) by (bit_vector); }
    let (digits, power) = if exponent == 0 {
        (tail, 1)
    } else {
        (tail + 0x10_0000_0000_0000, exponent)
    };
    // the number is digits * 2^(power - 1075), and a step is 2^-40
    let (whole, has_rest) = if power >= 1035 {
        let times = 1u64 << (power - 1035);
        proof! {
            power_is_shift((power - 1035) as u64);
            assert(power - 1035 <= 7);
            two_grows(power - 1035, 7);
            assert(times <= 128);
            assert(digits * times <= 0x1000_0000_0000_0000) by (nonlinear_arith)
                requires digits < 0x20_0000_0000_0000, times <= 128;
            steps_up(digits as int, power as int, times as int);
        }
        (digits * times, false)
    } else if power + 63 >= 1035 {
        let part = 1u64 << (1035 - power);
        proof! {
            power_is_shift((1035 - power) as u64);
            two_is_positive(1035 - power);
            steps_down(digits as int, power as int, part as int);
        }
        (digits / part, digits % part != 0)
    } else {
        proof! { steps_far_down(digits as int, power as int); }
        (0, digits != 0)
    };
    let below = if has_rest { 1 } else { 0 };
    proof! {
        let size = digits as real * two(power - 1075);
        assert(value(bits) == if bits >> 63 == 0 { size } else { -size });
        assert(is_step_below(whole as int, size));
        assert(!has_rest ==> size == mm(whole as int));
        assert(has_rest ==> size > mm(whole as int));
        assert(whole <= 0x1000_0000_0000_0000);
    }
    let whole = whole as i64;
    if bits >> 63 == 0 {
        Some(whole)
    } else {
        Some(-whole - below)
    }
}

/// Moves a part, and adds what the certificate has for ways out
#[cfg_attr(verus_keep_ghost, verus_spec(placed =>
    requires is_small_move(by), is_small_more(*more),
    ensures placed matches Ok(p) ==> is_mesh(*mesh) && is_placed(p, *mesh, *more, by),
))]
fn placed(mesh: &Mesh, more: &More, by: [i64; 3]) -> Result<Placed, No> {
    let (own_corners, own_facets) = (mesh.corners.len(), mesh.facets.len());
    if own_corners == 0 || own_facets == 0 {
        return Err(No::Empty);
    }
    if own_corners > MOST || own_facets > MOST {
        return Err(No::TooLarge);
    }
    let mut corners: Vec<[i64; 3]> = Vec::with_capacity(own_corners + more.corners.len());
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= own_corners == mesh.corners.len(), corners.len() == i, is_small_move(by),
            forall|k: int| 0 <= k < i ==> is_corner_placed(#[trigger] corners[k], mesh.corners[k], by),
        decreases own_corners - i,
    ))]
    while i < own_corners {
        let c = mesh.corners[i];
        let (x, y, z) = match (steps_of(c[0]), steps_of(c[1]), steps_of(c[2])) {
            (Some(x), Some(y), Some(z)) => (x, y, z),
            _ => return Err(No::CornerOutOfReach),
        };
        corners.push([x + by[0], y + by[1], z + by[2]]);
        i += 1;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= more.corners.len(), corners.len() == own_corners + i, own_corners == mesh.corners.len(), is_small_more(*more),
            forall|k: int| 0 <= k < own_corners ==> is_corner_placed(#[trigger] corners[k], mesh.corners[k], by),
            forall|k: int| own_corners <= k < own_corners + i ==> #[trigger] corners[k] == more.corners[k - own_corners],
        decreases more.corners.len() - i,
    ))]
    while i < more.corners.len() {
        corners.push(more.corners[i]);
        i += 1;
    }
    let mut facets: Facets = Vec::with_capacity(own_facets + more.facets.len());
    add_facets(&mut facets, &mesh.facets, own_corners)?;
    add_facets(&mut facets, &more.facets, corners.len())?;
    proof! {
        assert forall|i: int, k: int| 0 <= i < mesh.corners.len() && 0 <= k < 3 implies is_number(#[trigger] mesh.corners[i][k]) by {
            assert(is_corner_placed(corners[i], mesh.corners[i], by));
        }
        assert forall|i: int, k: int| 0 <= i < facets.len() && 0 <= k < 3 implies (#[trigger] facets[i][k]) < corners.len() by {
            if i < own_facets {
                assert(facets[i] == mesh.facets[i]);
                assert(mesh.facets[i][k] < own_corners);
            } else {
                assert(facets[i] == more.facets[i - own_facets]);
                assert(more.facets[i - own_facets][k] < corners.len());
            }
        }
        assert forall|i: int, k: int| 0 <= i < own_facets && 0 <= k < 3 implies (#[trigger] facets[i][k]) < own_corners by {
            assert(facets[i] == mesh.facets[i]);
            assert(mesh.facets[i][k] < own_corners);
        }
        assert forall|i: int| 0 <= i < corners.len() implies is_small_corner(#[trigger] corners[i]) by {
            if i < own_corners {
                assert(is_corner_placed(corners[i], mesh.corners[i], by));
            } else {
                assert(corners[i] == more.corners[i - own_corners]);
                assert(is_small_move(more.corners[i - own_corners]));
            }
        }
    }
    Ok(Placed {
        corners,
        facets,
        own_corners,
        own_facets,
    })
}

/// Adds triangles to a list, if all of their corners are there
#[cfg_attr(verus_keep_ghost, verus_spec(done =>
    ensures done is Ok ==> {
        &&& final(to)@ == old(to)@ + from@
        &&& forall|i: int, k: int| 0 <= i < from.len() && 0 <= k < 3 ==> (#[trigger] from[i][k]) < corners
    },
))]
fn add_facets(to: &mut Facets, from: &[[u32; 3]], corners: usize) -> Result<(), No> {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= from.len(), to@ =~= old(to)@ + from@.take(i as int),
            forall|j: int, k: int| 0 <= j < i && 0 <= k < 3 ==> (#[trigger] from[j][k]) < corners,
        decreases from.len() - i,
    ))]
    while i < from.len() {
        let f = from[i];
        if f[0] as usize >= corners || f[1] as usize >= corners || f[2] as usize >= corners {
            return Err(No::NoSuchCorner);
        }
        to.push(f);
        i += 1;
    }
    proof! { assert(from@.take(i as int) =~= from@); }
    Ok(())
}

/// The highest corner of a part, without the ways out
#[cfg_attr(verus_keep_ghost, verus_spec(top =>
    requires is_sound(*p),
    ensures forall|i: int| 0 <= i < p.own_corners ==> (#[trigger] p.corners[i])[2] <= top,
))]
fn top_of(p: &Placed) -> i64 {
    let mut top = i64::MIN;
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= p.own_corners <= p.corners.len(),
            forall|k: int| 0 <= k < i ==> (#[trigger] p.corners[k])[2] <= top,
        decreases p.own_corners - i,
    ))]
    while i < p.own_corners {
        let z = p.corners[i][2];
        if z > top {
            top = z;
        }
        i += 1;
    }
    top
}

/// Shows that each triangle of a part hangs together with some corner above `top`
///
/// `order` goes from triangle to triangle, where each has a corner in common with one before it or with a place above `top`
#[cfg_attr(verus_keep_ghost, verus_spec(done =>
    requires is_sound(*p),
    ensures done is Ok ==> forall|i: int| 0 <= i < p.own_facets ==> leads_up(*p, (#[trigger] p.facets[i])[0] as int, top as int),
))]
fn leads_out(p: &Placed, order: &[u32], top: i64) -> Result<(), No> {
    let mut is_out: Vec<bool> = Vec::with_capacity(p.corners.len());
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= p.corners.len(), is_out.len() == i,
            forall|v: int| 0 <= v < i && #[trigger] is_out[v] ==> leads_up(*p, v, top as int),
        decreases p.corners.len() - i,
    ))]
    while i < p.corners.len() {
        let is_above = p.corners[i][2] > top;
        proof! { if is_above { starts_above(*p, i as int, top as int); } }
        is_out.push(is_above);
        i += 1;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= order.len(), is_out.len() == p.corners.len(), is_sound(*p),
            forall|v: int| 0 <= v < is_out.len() && #[trigger] is_out[v] ==> leads_up(*p, v, top as int),
        decreases order.len() - i,
    ))]
    while i < order.len() {
        let t = order[i] as usize;
        if t >= p.facets.len() {
            return Err(No::NoSuchFacet);
        }
        let f = p.facets[t];
        proof! { assert(p.facets[t as int][0] < p.corners.len() && p.facets[t as int][1] < p.corners.len() && p.facets[t as int][2] < p.corners.len()); }
        let (a, b, c) = (f[0] as usize, f[1] as usize, f[2] as usize);
        if !is_out[a] && !is_out[b] && !is_out[c] {
            return Err(No::LooseEnd);
        }
        proof! {
            let from = if is_out[a as int] { 0 } else if is_out[b as int] { 1 } else { 2 };
            goes_on(*p, t as int, 0, from, top as int);
            goes_on(*p, t as int, 1, from, top as int);
            goes_on(*p, t as int, 2, from, top as int);
        }
        is_out[a] = true;
        is_out[b] = true;
        is_out[c] = true;
        i += 1;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= p.own_facets, is_out.len() == p.corners.len(), is_sound(*p),
            forall|v: int| 0 <= v < is_out.len() && #[trigger] is_out[v] ==> leads_up(*p, v, top as int),
            forall|k: int| 0 <= k < i ==> leads_up(*p, (#[trigger] p.facets[k])[0] as int, top as int),
        decreases p.own_facets - i,
    ))]
    while i < p.own_facets {
        proof! { assert(p.facets[i as int][0] < p.corners.len()); }
        if !is_out[p.facets[i][0] as usize] {
            return Err(No::Enclosed);
        }
        i += 1;
    }
    Ok(())
}

/// Shows that every number below `count` is in the row, and nothing else
#[cfg_attr(verus_keep_ghost, verus_spec(done => ensures done is Ok ==> is_full_row(row@, count as int)))]
fn has_all(row: &[u32], count: usize) -> Result<(), No> {
    let mut is_there: Vec<bool> = Vec::with_capacity(count);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant is_there.len() <= count, forall|k: int| 0 <= k < is_there.len() ==> !#[trigger] is_there[k],
        decreases count - is_there.len(),
    ))]
    while is_there.len() < count {
        is_there.push(false);
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= row.len(), is_there.len() == count,
            forall|k: int| 0 <= k < i ==> (#[trigger] row[k]) < count,
            forall|t: int| 0 <= t < count && #[trigger] is_there[t] ==> row@.contains(t as u32),
        decreases row.len() - i,
    ))]
    while i < row.len() {
        let t = row[i] as usize;
        if t >= count {
            return Err(No::NoSuchFacet);
        }
        proof! { assert(row@[i as int] == t as u32); }
        is_there[t] = true;
        i += 1;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= count == is_there.len(),
            forall|k: int| 0 <= k < i ==> #[trigger] is_there[k],
        decreases count - i,
    ))]
    while i < count {
        if !is_there[i] {
            return Err(No::LeftOut);
        }
        i += 1;
    }
    proof! {
        assert forall|t: int| 0 <= t < count implies #[trigger] row@.contains(t as u32) by { assert(is_there[t]); }
    }
    Ok(())
}

/// A piece of the row of either part. Each triangle of the one is still to be compared with each of the other
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub(crate) struct Pair {
    pub(crate) first: usize,
    pub(crate) first_end: usize,
    pub(crate) second: usize,
    pub(crate) second_end: usize,
}

/// Goes through all pairs of triangles, in pieces of the rows that get smaller, until a direction parts the two pieces
#[cfg_attr(verus_keep_ghost, verus_spec(done =>
    requires
        is_sound(*a), is_sound(*b),
        is_full_row(row@, a.facets.len() as int), is_full_row(other_row@, b.facets.len() as int),
        0 < gap <= 0x1000_0000_0000_0001,
        forall|k: int| 0 <= k < steps.len() ==> is_small_step(#[trigger] steps[k]),
    ensures
        done is Ok ==> forall|i: int, j: int| 0 <= i < row.len() && 0 <= j < other_row.len() ==>
            #[trigger] are_parted(*a, row[i] as int, *b, other_row[j] as int, gap as int),
))]
fn walk(
    a: &Placed,
    row: &[u32],
    b: &Placed,
    other_row: &[u32],
    gap: i64,
    steps: &[Step],
) -> Result<(), No> {
    if row.is_empty() || other_row.is_empty() {
        return Err(No::Empty);
    }
    if row.len() > 2 * MOST || other_row.len() > 2 * MOST {
        return Err(No::TooLarge);
    }
    // not by the rows, which can name a triangle again and again
    let count = (a.facets.len() + b.facets.len()) as u64;
    proof! { assert(LOOKS * count <= 4096 * 0x1000_0000) by (nonlinear_arith) requires LOOKS == 4096, count <= 0x1000_0000; }
    let mut looks = LOOKS * count;
    let mut open: Vec<Pair> = Vec::new();
    open.push(Pair {
        first: 0,
        first_end: row.len(),
        second: 0,
        second_end: other_row.len(),
    });
    let mut i = 0;
    proof! { assert forall|k: int, l: int| 0 <= k < row.len() && 0 <= l < other_row.len() implies #[trigger] is_open_pair(open@, k, l) by { assert(has_pair(open[0], k, l)); } }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= steps.len(),
            row.len() <= 0x800_0000, other_row.len() <= 0x800_0000,
            forall|k: int| 0 <= k < steps.len() ==> is_small_step(#[trigger] steps[k]),
            is_sound(*a), is_sound(*b),
            is_full_row(row@, a.facets.len() as int), is_full_row(other_row@, b.facets.len() as int),
            0 < gap <= 0x1000_0000_0000_0001,
            forall|k: int| 0 <= k < open.len() ==> is_piece(#[trigger] open[k], row.len() as int, other_row.len() as int),
            forall|k: int, l: int| 0 <= k < row.len() && 0 <= l < other_row.len() ==>
                #[trigger] are_parted(*a, row[k] as int, *b, other_row[l] as int, gap as int) || is_open_pair(open@, k, l),
        decreases steps.len() - i,
    ))]
    while i < steps.len() {
        proof_decl! { let ghost before = open@; }
        let now = match open.pop() {
            Some(now) => now,
            None => return Err(No::WrongLength),
        };
        proof! { assert(is_piece(before.last(), row.len() as int, other_row.len() as int)); assert(is_small_step(steps[i as int])); }
        let step = steps[i];
        i += 1;
        let halves = match step {
            Step::HalveFirst => {
                let count = now.first_end - now.first;
                if count < 2 {
                    return Err(No::NothingToHalve);
                }
                let middle = now.first + count / 2;
                (
                    Pair {
                        first_end: middle,
                        ..now
                    },
                    Pair {
                        first: middle,
                        ..now
                    },
                )
            }
            Step::HalveSecond => {
                let count = now.second_end - now.second;
                if count < 2 {
                    return Err(No::NothingToHalve);
                }
                let middle = now.second + count / 2;
                (
                    Pair {
                        second_end: middle,
                        ..now
                    },
                    Pair {
                        second: middle,
                        ..now
                    },
                )
            }
            Step::Parted { way, long } => {
                let cost = ((now.first_end - now.first) + (now.second_end - now.second)) as u64;
                if cost > looks {
                    return Err(No::TooManyLooks);
                }
                if !parts(a, row, b, other_row, now, way, long, gap, &mut looks) {
                    return Err(No::NotParted);
                }
                proof! { one_less(*a, row@, *b, other_row@, gap as int, before, open@); }
                continue;
            }
        };
        open.push(halves.0);
        open.push(halves.1);
        proof! { two_for_one(*a, row@, *b, other_row@, gap as int, before, open@); }
    }
    if !open.is_empty() {
        return Err(No::WrongLength);
    }
    Ok(())
}

/// Whether all triangles of one piece lie so far behind those of the other, seen along `way`. No triangle is looked at but by
/// [`highest`], which takes each look from `looks`
#[cfg_attr(verus_keep_ghost, verus_spec(yes =>
    requires
        is_sound(*a), is_sound(*b),
        is_full_row(row@, a.facets.len() as int), is_full_row(other_row@, b.facets.len() as int),
        is_piece(pair, row.len() as int, other_row.len() as int),
        0 < gap <= 0x1000_0000_0000_0001,
        0 <= long <= 0xffff_ffff,
        is_small_way(way),
        *old(looks) >= (pair.first_end - pair.first) + (pair.second_end - pair.second),
    ensures
        *final(looks) <= *old(looks),
        yes ==> *final(looks) == *old(looks) - (pair.first_end - pair.first) - (pair.second_end - pair.second),
        yes ==> forall|k: int, l: int| has_pair(pair, k, l) ==> #[trigger] are_parted(*a, row[k] as int, *b, other_row[l] as int, gap as int),
))]
#[allow(clippy::too_many_arguments)]
fn parts(
    a: &Placed,
    row: &[u32],
    b: &Placed,
    other_row: &[u32],
    pair: Pair,
    way: [i64; 3],
    long: i64,
    gap: i64,
    looks: &mut u64,
) -> bool {
    let (x, y, z) = (way[0] as i128, way[1] as i128, way[2] as i128);
    proof! {
        small_product(x as int, x as int, 0x8000_0000, 0x8000_0000);
        small_product(y as int, y as int, 0x8000_0000, 0x8000_0000);
        small_product(z as int, z as int, 0x8000_0000, 0x8000_0000);
        small_product(long as int, long as int, 0xffff_ffff, 0xffff_ffff);
        small_product(gap as int, long as int, 0x1000_0000_0000_0001, 0xffff_ffff);
    }
    // `long` is at least the length of `way`
    let long = long as i128;
    if long <= 0 || long * long < x * x + y * y + z * z {
        return false;
    }
    let near = highest(a, row, pair.first, pair.first_end, way, looks);
    let far = -highest(
        b,
        other_row,
        pair.second,
        pair.second_end,
        [-way[0], -way[1], -way[2]],
        looks,
    );
    // the true corners lie up to a step beyond, along each axis
    let blur = size_of(x) + size_of(y) + size_of(z);
    let yes = far - near >= gap as i128 * long + blur;
    proof! {
        if yes {
            assert forall|k: int, l: int| has_pair(pair, k, l) implies #[trigger] are_parted(*a, row[k] as int, *b, other_row[l] as int, gap as int) by {
                let (s, t) = (a.facets[row[k] as int], b.facets[other_row[l] as int]);
                assert forall|c: int, d: int| 0 <= c < 3 && 0 <= d < 3 implies
                    #[trigger] along(way, b.corners[t[d] as int]) - #[trigger] along(way, a.corners[s[c] as int]) >= gap * long + blur by {
                    turned(way, b.corners[t[d] as int]);
                }
                assert(shows(*a, row[k] as int, *b, other_row[l] as int, gap as int, way, long as int));
            }
        }
    }
    yes
}

/// How far the triangles of a piece reach along `way`. Takes one of `looks` for each triangle
#[cfg_attr(verus_keep_ghost, verus_spec(most =>
    requires
        is_sound(*p), is_full_row(row@, p.facets.len() as int), from < end <= row.len(), is_small_way(way),
        *old(looks) >= end - from,
    ensures
        *final(looks) == *old(looks) - (end - from),
        -0x1000_0000_0000_0000_0000_0000_0000 <= most <= 0x1000_0000_0000_0000_0000_0000_0000,
        forall|k: int, c: int| from <= k < end && 0 <= c < 3 ==> along(way, p.corners[#[trigger] p.facets[row[k] as int][c] as int]) <= most,
))]
fn highest(
    p: &Placed,
    row: &[u32],
    from: usize,
    end: usize,
    way: [i64; 3],
    looks: &mut u64,
) -> i128 {
    let mut most: i128 = -0x1000_0000_0000_0000_0000_0000_0000;
    let mut i = from;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            from <= i <= end <= row.len(), *looks == *old(looks) - (i - from), *old(looks) >= end - from, is_sound(*p), is_full_row(row@, p.facets.len() as int), is_small_way(way),
            -0x1000_0000_0000_0000_0000_0000_0000 <= most <= 0x1000_0000_0000_0000_0000_0000_0000,
            forall|k: int, c: int| from <= k < i && 0 <= c < 3 ==> along(way, p.corners[#[trigger] p.facets[row[k] as int][c] as int]) <= most,
        decreases end - i,
    ))]
    while i < end {
        *looks -= 1;
        proof! { assert(row[i as int] < p.facets.len()); }
        let f = p.facets[row[i] as usize];
        proof! { assert(p.facets[row[i as int] as int][0] < p.corners.len() && p.facets[row[i as int] as int][1] < p.corners.len() && p.facets[row[i as int] as int][2] < p.corners.len()); }
        let (a, b, c) = (
            step_along(way, p.corners[f[0] as usize]),
            step_along(way, p.corners[f[1] as usize]),
            step_along(way, p.corners[f[2] as usize]),
        );
        if a > most {
            most = a;
        }
        if b > most {
            most = b;
        }
        if c > most {
            most = c;
        }
        i += 1;
    }
    most
}

#[cfg_attr(verus_keep_ghost, verus_spec(far =>
    requires is_small_way(way), is_small_corner(corner),
    ensures far == along(way, corner), -0x1000_0000_0000_0000_0000_0000_0000 <= far <= 0x1000_0000_0000_0000_0000_0000_0000,
))]
fn step_along(way: [i64; 3], corner: [i64; 3]) -> i128 {
    proof! {
        small_product(way[0] as int, corner[0] as int, 0x8000_0000, 0x2000_0000_0000_0000);
        small_product(way[1] as int, corner[1] as int, 0x8000_0000, 0x2000_0000_0000_0000);
        small_product(way[2] as int, corner[2] as int, 0x8000_0000, 0x2000_0000_0000_0000);
    }
    way[0] as i128 * corner[0] as i128
        + way[1] as i128 * corner[1] as i128
        + way[2] as i128 * corner[2] as i128
}

#[cfg_attr(verus_keep_ghost, verus_spec(s => requires -0x8000_0000 <= x <= 0x8000_0000, ensures s == size(x as int)))]
fn size_of(x: i128) -> i128 {
    if x < 0 { -x } else { x }
}
