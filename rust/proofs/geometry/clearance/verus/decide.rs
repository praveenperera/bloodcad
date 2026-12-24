//! Whether a search that tells of no contact has looked at all of the way
//!
//! A model of `Search::hunt` in `kernel/src/motion/search.rs` for its goal `FirstContact`. The
//! loops, the order of the list and every place where a pair is dropped are those of the function.
//! What it asks the geometry is a trait: each answer has to be true, and nothing more is known of
//! it. `verus/bend.rs` is about the bound behind the answers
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

/// A moment of the way or a length. The tests run it as the `f64` that the function has, and the
/// proof takes the exact number beside it
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Num {
    pub v: f64,
    #[cfg(verus_keep_ghost)]
    pub exact: Ghost<real>,
}

/// Two nodes of the trees, or two triangles
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pair {
    Nodes { a: u32, b: u32 },
    Facets { a: u32, b: u32 },
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Stretch {
    pub middle: Num,
    pub half: Num,
    pub pairs: Vec<Pair>,
}

/// What a look at two nodes comes to
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Look {
    /// They stay far enough apart
    Away,
    /// Smaller ones in their place
    Into(Vec<Pair>),
    /// For a shorter time
    Later,
}

/// What a look at two triangles comes to
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Close {
    /// A plane or a box keeps them apart
    Away,
    /// Their gap in the middle of the time
    At(Num),
}

/// Why it ended without an answer
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Stop {
    TooMuch,
}

verus! {

impl Num {
    pub open spec fn is(self) -> real {
        self.exact@
    }
}

/// What is true of the two parts
pub struct World {
    /// The gap between two triangles, one of each part, at a moment
    pub gap: spec_fn(int, real) -> real,
    /// The pairs of triangles in two nodes, or the one that this is
    pub holds: spec_fn(Pair) -> Set<int>,
}

/// Everything that the function asks about the two parts and their way
pub trait Parts {
    spec fn world(&self) -> World;

    /// `middle - half >= until`
    fn is_at_least(&self, middle: Num, half: Num, until: Num) -> (r: bool)
        ensures
            r == (middle.is() - half.is() >= until.is()),
    ;

    /// `a <= b`
    fn is_most(&self, a: Num, b: Num) -> (r: bool)
        ensures
            r == (a.is() <= b.is()),
    ;

    /// `Stretch::halves`: the middle of the second half, that of the first one, and half the length of both
    fn halves(&self, middle: Num, half: Num) -> (r: (Num, Num, Num))
        ensures
            r.0.is() == middle.is() + half.is() / 2real,
            r.1.is() == middle.is() - half.is() / 2real,
            r.2.is() == half.is() / 2real,
    ;

    /// `Turning`: whether the two never come as close as this, wherever the turn is
    fn is_kept(&self, p: Pair, of_use: Num) -> (r: bool)
        ensures
            r ==> forall|k: int, t: real| (self.world().holds)(p).contains(k) ==> #[trigger] (self.world().gap)(k, t) > of_use.is(),
    ;

    /// `look_into`
    fn look_into(&self, middle: Num, half: Num, p: Pair, enough: Num) -> (r: Look)
        ensures
            r is Away ==> is_away(self.world(), p, middle.is(), half.is(), enough.is()),
            r matches Look::Into(all) ==> forall|k: int| #[trigger]
                (self.world().holds)(p).contains(k) ==> is_in(self.world(), k, all@) || keeps(
                    self.world(),
                    k,
                    middle.is(),
                    half.is(),
                    enough.is(),
                ),
    ;

    /// `unclear`, with the gap of the nearest points
    fn unclear(&self, middle: Num, half: Num, p: Pair, enough: Num) -> (r: Close)
        ensures
            r is Away ==> is_away(self.world(), p, middle.is(), half.is(), enough.is()),
            r matches Close::At(gap) ==> exists|k: int| #[trigger] (self.world().gap)(k, middle.is()) == gap.is(),
    ;

    /// `f.apart(..) <= enough`, turned around
    fn stays_apart(&self, middle: Num, half: Num, p: Pair, enough: Num) -> (r: bool)
        ensures
            r ==> is_away(self.world(), p, middle.is(), half.is(), enough.is()),
    ;
}

pub open spec fn keeps(w: World, k: int, middle: real, half: real, enough: real) -> bool {
    forall|t: real| middle - half <= t <= middle + half ==> #[trigger] (w.gap)(k, t) > enough
}

pub open spec fn is_away(w: World, p: Pair, middle: real, half: real, enough: real) -> bool {
    forall|k: int| #[trigger] (w.holds)(p).contains(k) ==> keeps(w, k, middle, half, enough)
}

pub open spec fn is_in(w: World, k: int, pairs: Seq<Pair>) -> bool {
    exists|i: int| 0 <= i < pairs.len() && #[trigger] (w.holds)(pairs[i]).contains(k)
}

/// Whether two triangles are as close as this at a moment
pub open spec fn meets(w: World, t: real, meet: real) -> bool {
    exists|k: int| #[trigger] (w.gap)(k, t) <= meet
}

pub open spec fn low(s: Stretch) -> real {
    s.middle.is() - s.half.is()
}

pub open spec fn high(s: Stretch) -> real {
    s.middle.is() + s.half.is()
}

/// Whether some stretch in the list still has this pair of triangles at this moment
pub open spec fn is_open(w: World, open: Seq<Stretch>, k: int, t: real) -> bool {
    exists|i: int|
        0 <= i < open.len() && low(#[trigger] open[i]) <= t <= high(open[i]) && is_in(w, k, open[i].pairs@)
}

pub open spec fn within(s: Stretch, t: real) -> bool {
    low(s) <= t <= high(s)
}

/// The moments that an answer is about: those more than an instant before the first contact so far.
/// Where the search is to go to the end of the way and has found no contact, these are all moments
pub open spec fn is_early(t: real, until: real, at_first: real, instant: real) -> bool {
    t <= 1real && (t < until - instant || (until == at_first && at_first >= 1real))
}

/// Whether a stretch is part of the way, and no single moment
pub open spec fn is_part(s: Stretch) -> bool {
    s.half.is() > 0real && high(s) <= 1real
}

/// What the function never loses: at each moment that counts, each pair is proven apart or still in
/// the list
pub open spec fn is_known(
    w: World,
    open: Seq<Stretch>,
    from: real,
    until: real,
    at_first: real,
    clear: real,
    instant: real,
) -> bool {
    forall|k: int, t: real|
        from <= t && is_early(t, until, at_first, instant) ==> #[trigger] (w.gap)(k, t) > clear || is_open(w, open, k, t)
}

} // verus!

/// The same questions without what is proven about them, for the tests that run this on real parts
#[cfg(not(verus_keep_ghost))]
pub trait Parts {
    fn is_at_least(&self, middle: Num, half: Num, until: Num) -> bool;
    fn is_most(&self, a: Num, b: Num) -> bool;
    fn halves(&self, middle: Num, half: Num) -> (Num, Num, Num);
    fn is_kept(&self, p: Pair, of_use: Num) -> bool;
    fn look_into(&self, middle: Num, half: Num, p: Pair, enough: Num) -> Look;
    fn unclear(&self, middle: Num, half: Num, p: Pair, enough: Num) -> Close;
    fn stays_apart(&self, middle: Num, half: Num, p: Pair, enough: Num) -> bool;
}

#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        r@ == pairs@,
))]
fn copy_of(pairs: &Vec<Pair>) -> Vec<Pair> {
    let mut out: Vec<Pair> = Vec::new();
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= pairs@.len(),
            out@ == pairs@.subrange(0, i as int),
        decreases pairs.len() - i,
    ))]
    while i < pairs.len() {
        out.push(pairs[i]);
        i += 1;
        proof! {
            assert(out@ == pairs@.subrange(0, i as int));
        }
    }
    out
}

/// The function. `instant` and `zero` are the constants of its file, `most` is its effort
///
/// It looks for a contact before `until_at_first`, which is 1 for all of the way. Without one, all
/// pairs are farther apart than `clear` at every moment of the way. If it was to look at less than
/// the way, they are so up to `instant` before that. With a contact, they are so up to `instant`
/// before it, and two triangles are `meet` apart or less there
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires
        zero.is() == 0real,
        instant.is() >= 0real,
        clear.is() <= meet.is(),
        forall|i: int| 0 <= i < first@.len() ==> is_part(#[trigger] first@[i]),
        is_known(parts.world(), first@, from.is(), until_at_first.is(), until_at_first.is(), clear.is(), instant.is()),
    ensures
        r matches Ok(None) ==> forall|k: int, t: real|
            from.is() <= t && is_early(t, until_at_first.is(), until_at_first.is(), instant.is()) ==> #[trigger] (parts.world().gap)(k, t) > clear.is(),
        r matches Ok(Some(at)) ==> forall|k: int, t: real|
            from.is() <= t <= 1real && t < at.is() - instant.is() ==> #[trigger] (parts.world().gap)(k, t) > clear.is(),
        r matches Ok(Some(at)) ==> at.is() < until_at_first.is(),
        r matches Ok(Some(at)) ==> meets(parts.world(), at.is(), meet.is()),
))]
pub fn decide<P: Parts>(
    parts: &P,
    first: Vec<Stretch>,
    from: Num,
    until_at_first: Num,
    clear: Num,
    meet: Num,
    instant: Num,
    zero: Num,
    most: u64,
) -> Result<Option<Num>, Stop> {
    let mut open = first;
    let mut until = until_at_first;
    let mut found: Option<Num> = None;
    let mut done: u64 = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            zero.is() == 0real,
            instant.is() >= 0real,
            clear.is() <= meet.is(),
            done <= most,
            until.is() <= until_at_first.is(),
            found is None ==> until.is() == until_at_first.is(),
            found matches Some(at) ==> at.is() == until.is() && until.is() < until_at_first.is() && meets(
                    parts.world(),
                    at.is(),
                    meet.is(),
                ),
            forall|i: int| 0 <= i < open@.len() ==> is_part(#[trigger] open@[i]),
            is_known(parts.world(), open@, from.is(), until.is(), until_at_first.is(), clear.is(), instant.is()),
        // each step is counted, and a stretch without pairs only leaves the list
        decreases most - done, open@.len(),
    ))]
    while !open.is_empty() {
        proof_decl! {
            let ghost all = open@;
        }
        let mut now = open.pop().unwrap();
        proof_decl! {
            let ghost rest = open@;
        }
        proof! {
            assert(all == rest.push(now));
        }
        if parts.is_at_least(now.middle, now.half, until) {
            proof! {
                assert(is_known(parts.world(), open@, from.is(), until.is(), until_at_first.is(), clear.is(), instant.is())) by {
                    assert forall|k: int, t: real|
                        from.is() <= t && is_early(t, until.is(), until_at_first.is(), instant.is()) implies #[trigger] (parts.world().gap)(k, t)
                        > clear.is() || is_open(parts.world(), rest, k, t) by {
                        if is_open(parts.world(), all, k, t) {
                            let i = choose|i: int|
                                0 <= i < all.len() && low(#[trigger] all[i]) <= t <= high(all[i]) && is_in(
                                    parts.world(),
                                    k,
                                    all[i].pairs@,
                                );
                            assert(i < rest.len());
                            assert(rest[i] == all[i]);
                        }
                    }
                };
            }
            continue;
        }
        let (middle, half) = (now.middle, now.half);
        proof_decl! {
            let ghost span = now;
        }
        let mut left: Vec<Pair> = Vec::new();
        proof_decl! {
            let ghost before = done;
        }
        proof! {
            assert(is_part(now)) by {
                assert(all[all.len() - 1] == now);
            };
        }
        // what the inner loop starts with
        proof! {
            assert forall|k: int, t: real|
                from.is() <= t && is_early(t, until.is(), until_at_first.is(), instant.is()) implies #[trigger] (parts.world().gap)(k, t) > clear.is()
                || is_open(parts.world(), rest, k, t) || (within(span, t) && (is_in(parts.world(), k, now.pairs@) || is_in(parts.world(), k, left@))) by {
                if is_open(parts.world(), all, k, t) {
                    let i = choose|i: int|
                        0 <= i < all.len() && low(#[trigger] all[i]) <= t <= high(all[i]) && is_in(parts.world(), k, all[i].pairs@);
                    if i < rest.len() {
                        assert(rest[i] == all[i]);
                    } else {
                        assert(all[i] == now);
                    }
                }
            };
        }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                zero.is() == 0real,
                instant.is() >= 0real,
                clear.is() <= meet.is(),
                half.is() > 0real,
                high(span) <= 1real,
                before <= done <= most,
                open@ == rest,
                span.middle == middle,
                span.half == half,
                until.is() <= until_at_first.is(),
                found is None ==> until.is() == until_at_first.is(),
                found matches Some(at) ==> at.is() == until.is() && until.is() < until_at_first.is() && meets(
                    parts.world(),
                    at.is(),
                    meet.is(),
                ),
                left@.len() > 0 ==> done > before,
                forall|k: int, t: real|
                    from.is() <= t && is_early(t, until.is(), until_at_first.is(), instant.is()) ==> #[trigger] (parts.world().gap)(k, t) > clear.is()
                        || is_open(parts.world(), rest, k, t) || (within(span, t) && (is_in(parts.world(), k, now.pairs@)
                        || is_in(parts.world(), k, left@))),
            decreases most - done,
        ))]
        while !now.pairs.is_empty() {
            proof_decl! {
                let ghost had = now.pairs@;
            }
            proof_decl! {
                let ghost kept = left@;
            }
            proof_decl! {
                let ghost earlier = until.is();
            }
            let pair = now.pairs.pop().unwrap();
            proof! {
                assert(had == now.pairs@.push(pair));
            }
            if done >= most {
                return Err(Stop::TooMuch);
            }
            done += 1;
            proof_decl! {
                let ghost mut is_done = false;
            }
            if parts.is_kept(pair, meet) {
                proof! { is_done = true; }
            } else {
                match pair {
                    Pair::Nodes { .. } => match parts.look_into(middle, half, pair, clear) {
                        Look::Away => {
                            proof! { is_done = true; }
                        }
                        Look::Later => left.push(pair),
                        Look::Into(more) => {
                            let mut more = more;
                            proof_decl! {
                                let ghost others = now.pairs@;
                            }
                            proof_decl! {
                                let ghost added = more@;
                            }
                            now.pairs.append(&mut more);
                            proof! {
                                assert forall|k: int| #[trigger] (parts.world().holds)(pair).contains(k) implies is_in(
                                    parts.world(),
                                    k,
                                    now.pairs@,
                                ) || keeps(parts.world(), k, middle.is(), half.is(), clear.is()) by {
                                    if !keeps(parts.world(), k, middle.is(), half.is(), clear.is()) {
                                        let all = added;
                                        let i = choose|i: int|
                                            0 <= i < all.len() && #[trigger] (parts.world().holds)(all[i]).contains(k);
                                        assert(now.pairs@[others.len() + i] == all[i]);
                                        assert((parts.world().holds)(now.pairs@[others.len() + i]).contains(k));
                                    }
                                }
                            }
                        }
                    },
                    Pair::Facets { .. } => {
                        match parts.unclear(middle, half, pair, clear) {
                            Close::Away => {
                                proof! { is_done = true; }
                            }
                            Close::At(gap) => {
                                let is_still = parts.is_most(half, zero);
                                if parts.is_most(gap, meet) {
                                    if !parts.is_most(until, middle) {
                                        until = middle;
                                        found = Some(middle);
                                    }
                                    if !parts.is_most(half, instant) {
                                        left.push(pair);
                                    }
                                    // the rest of a stretch that is no longer than an instant is
                                    // not before the contact
                                } else if !is_still {
                                    if !parts.stays_apart(middle, half, pair, clear) {
                                        left.push(pair);
                                    } else {
                                        proof! { is_done = true; }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            proof! {
                assert forall|k: int, t: real|
                    from.is() <= t && is_early(t, until.is(), until_at_first.is(), instant.is()) implies #[trigger] (parts.world().gap)(k, t) > clear.is()
                    || is_open(parts.world(), rest, k, t) || (within(span, t) && (is_in(parts.world(), k, now.pairs@)
                    || is_in(parts.world(), k, left@))) by {
                    if !((parts.world().gap)(k, t) > clear.is()) && !is_open(parts.world(), rest, k, t) {
                        assert(is_early(t, earlier, until_at_first.is(), instant.is()));
                        assert(within(span, t));
                        if is_in(parts.world(), k, kept) {
                            let i = choose|i: int| 0 <= i < kept.len() && #[trigger] (parts.world().holds)(kept[i]).contains(k);
                            assert(left@[i] == kept[i]);
                        } else {
                            let i = choose|i: int| 0 <= i < had.len() && #[trigger] (parts.world().holds)(had[i]).contains(k);
                            if i < had.len() - 1 {
                                assert(now.pairs@[i] == had[i]);
                            } else {
                                assert(had[i] == pair);
                                assert((parts.world().holds)(pair).contains(k));
                                assert(!is_done);
                                if left@.len() > kept.len() {
                                    assert(left@[left@.len() - 1] == pair);
                                }
                            }
                        }
                    }
                };
            }
        }
        if !left.is_empty() {
            let (late, early, quarter) = parts.halves(middle, half);
            proof_decl! {
                let ghost pairs = left@;
            }
            let copy = copy_of(&left);
            let second = Stretch {
                middle: late,
                half: quarter,
                pairs: copy,
            };
            let one = Stretch {
                middle: early,
                half: quarter,
                pairs: left,
            };
            open.push(second);
            open.push(one);
            proof! {
                let n = rest.len() as int;
                assert(open@[n] == second && open@[n + 1] == one);
                assert forall|k: int, t: real|
                    from.is() <= t && is_early(t, until.is(), until_at_first.is(), instant.is()) implies #[trigger] (parts.world().gap)(k, t)
                    > clear.is() || is_open(parts.world(), open@, k, t) by {
                    if is_open(parts.world(), rest, k, t) {
                        let i = choose|i: int|
                            0 <= i < rest.len() && low(#[trigger] rest[i]) <= t <= high(rest[i]) && is_in(
                                parts.world(),
                                k,
                                rest[i].pairs@,
                            );
                        assert(open@[i] == rest[i]);
                    } else if !((parts.world().gap)(k, t) > clear.is()) {
                        assert(is_in(parts.world(), k, pairs));
                        if t >= middle.is() {
                            assert(within(open@[n], t));
                        } else {
                            assert(within(open@[n + 1], t));
                        }
                    }
                }
                assert forall|i: int| 0 <= i < open@.len() implies is_part(#[trigger] open@[i]) by {
                    if i < n {
                        assert(all[i] == open@[i]);
                    }
                }
            }
        } else {
            proof! {
                assert forall|k: int, t: real|
                    from.is() <= t && is_early(t, until.is(), until_at_first.is(), instant.is()) implies #[trigger] (parts.world().gap)(k, t)
                    > clear.is() || is_open(parts.world(), open@, k, t) by {}
            }
        }
    }
    proof! {
        assert forall|k: int, t: real|
            from.is() <= t && is_early(t, until.is(), until_at_first.is(), instant.is()) implies #[trigger] (parts.world().gap)(k, t) > clear.is() by {
            assert(!is_open(parts.world(), open@, k, t));
        };
    }
    Ok(found)
}
