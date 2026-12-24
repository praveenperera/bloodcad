//! Whether the smallest gap that a search tells is the smallest one of the whole way
//!
//! A model of `Search::hunt` in `kernel/src/motion/search.rs` for its goal `SmallestGap`. The loops,
//! the order of the list and every place where a pair is dropped are those of the function. What it
//! asks the geometry is a trait: each answer has to be true, and nothing more is known of it.
//! A gap counts when it is under `below`, and without one all are proven to be above `kept`. No
//! pair that comes closer than `clear` is ever left out. A `best` that is infinite is the same as one
//! above all gaps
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

pub open spec fn min(a: real, b: real) -> real {
    if a <= b { a } else { b }
}

/// Parts farther apart than this need no closer look
pub open spec fn enough_of(best: real, kept: real, accuracy: real, clear: real) -> real {
    let least = min(best - accuracy, kept);
    if least >= clear { least } else { clear }
}

/// Everything that the function asks about the two parts and their way
pub trait Parts {
    spec fn world(&self) -> World;

    /// `(best - accuracy).min(kept).max(NO_TOUCH)`
    fn enough(&self, best: Num, kept: Num, accuracy: Num, clear: Num) -> (r: Num)
        ensures
            r.is() == enough_of(best.is(), kept.is(), accuracy.is(), clear.is()),
    ;

    /// `best.min(below)`
    fn of_use(&self, best: Num, below: Num) -> (r: Num)
        ensures
            r.is() == min(best.is(), below.is()),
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
            r matches Close::At(gap) ==> gap.is() >= 0real && is_seen(self.world(), gap.is(), middle.is()),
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

/// Whether two triangles have this gap at this moment
pub open spec fn is_seen(w: World, gap: real, t: real) -> bool {
    exists|k: int| #[trigger] (w.gap)(k, t) == gap
}

pub open spec fn low(s: Stretch) -> real {
    s.middle.is() - s.half.is()
}

pub open spec fn high(s: Stretch) -> real {
    s.middle.is() + s.half.is()
}

pub open spec fn within(s: Stretch, t: real) -> bool {
    low(s) <= t <= high(s)
}

/// Whether a stretch is part of the way. A single moment is one too, but proves nothing
pub open spec fn is_part(s: Stretch, from: real) -> bool {
    s.half.is() >= 0real && from <= low(s) && high(s) <= 1real
}

/// Whether some stretch in the list still has this pair of triangles at this moment. Single moments
/// do not count
pub open spec fn is_open(w: World, open: Seq<Stretch>, k: int, t: real) -> bool {
    exists|i: int|
        0 <= i < open.len() && within(#[trigger] open[i], t) && open[i].half.is() > 0real && is_in(w, k, open[i].pairs@)
}

/// What the function never loses: at each moment, each pair is proven farther apart than what is
/// enough by now, or still in the list
pub open spec fn is_known(w: World, open: Seq<Stretch>, from: real, enough: real) -> bool {
    forall|k: int, t: real|
        from <= t <= 1real ==> #[trigger] (w.gap)(k, t) > enough || is_open(w, open, k, t)
}

/// The same while the pairs of one stretch are looked at
pub open spec fn is_known_within(
    w: World,
    rest: Seq<Stretch>,
    span: Stretch,
    pairs: Seq<Pair>,
    left: Seq<Pair>,
    from: real,
    enough: real,
) -> bool {
    forall|k: int, t: real|
        from <= t <= 1real ==> #[trigger] (w.gap)(k, t) > enough || is_open(w, rest, k, t) || (within(span, t)
            && span.half.is() > 0real && (is_in(w, k, pairs) || is_in(w, k, left)))
}

/// With an exact limit, no answer means that all gaps are above it. Without one it only means that
/// they are above the limit less the accuracy. In both cases they are above `clear`
proof fn what_no_answer_means(best: real, kept: real, accuracy: real, clear: real)
    requires
        kept >= clear,
        accuracy >= 0real,
        best - accuracy >= clear,
    ensures
        best - accuracy >= kept ==> enough_of(best, kept, accuracy, clear) == kept,
        best <= kept ==> enough_of(best, kept, accuracy, clear) == best - accuracy,
        enough_of(best, kept, accuracy, clear) >= clear,
{
}

} // verus!

/// The same questions without what is proven about them, for the tests that run this on real parts
#[cfg(not(verus_keep_ghost))]
pub trait Parts {
    fn enough(&self, best: Num, kept: Num, accuracy: Num, clear: Num) -> Num;
    fn of_use(&self, best: Num, below: Num) -> Num;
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

/// The function. `clear`, `touch` and `zero` are the constants of its file, `most` is its effort
///
/// Without a gap, all pairs are farther apart than what was enough from the start. With one, two
/// triangles are that far apart at a moment of the way, and no gap is smaller by the accuracy or
/// more, or smaller than `clear`, unless the parts touch
///
/// Neither the limit nor the gap to beat may be smaller than `clear`, as `is_kept` drops what stays
/// farther apart than those
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires
        zero.is() == 0real,
        best_at_first.is() >= clear.is(),
        below.is() >= clear.is(),
        below.is() >= kept.is(),
        touch.is() >= clear.is(),
        accuracy.is() >= 0real,
        clear.is() >= 0real,
        forall|i: int| 0 <= i < first@.len() ==> is_part(#[trigger] first@[i], from.is()),
        is_known(parts.world(), first@, from.is(), enough_of(best_at_first.is(), kept.is(), accuracy.is(), clear.is())),
    ensures
        r matches Ok(None) ==> forall|k: int, t: real|
            from.is() <= t <= 1real ==> #[trigger] (parts.world().gap)(k, t) > enough_of(best_at_first.is(), kept.is(), accuracy.is(), clear.is()),
        r matches Ok(Some(gap)) ==> gap.is() < min(best_at_first.is(), below.is()),
        r matches Ok(Some(gap)) ==> exists|t: real| from.is() <= t <= 1real && #[trigger] is_seen(parts.world(), gap.is(), t),
        r matches Ok(Some(gap)) ==> gap.is() > touch.is() ==> forall|k: int, t: real|
            from.is() <= t <= 1real ==> #[trigger] (parts.world().gap)(k, t) > enough_of(gap.is(), kept.is(), accuracy.is(), clear.is()),
))]
pub fn nearest<P: Parts>(
    parts: &P,
    first: Vec<Stretch>,
    from: Num,
    best_at_first: Num,
    below: Num,
    kept: Num,
    accuracy: Num,
    clear: Num,
    touch: Num,
    zero: Num,
    most: u64,
) -> Result<Option<Num>, Stop> {
    proof_decl! {
        let ghost w = parts.world();
    }
    let mut open = first;
    let mut best = best_at_first;
    let mut found: Option<Num> = None;
    let mut done: u64 = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            w == parts.world(),
            zero.is() == 0real,
            best.is() >= clear.is(),
            below.is() >= clear.is(),
            below.is() >= kept.is(),
            touch.is() >= clear.is(),
            clear.is() >= 0real,
            accuracy.is() >= 0real,
            done <= most,
            found is None ==> best.is() == best_at_first.is(),
            found matches Some(gap) ==> gap.is() == best.is() && gap.is() < min(best_at_first.is(), below.is()) && exists|t: real|
                from.is() <= t <= 1real && #[trigger] is_seen(w, gap.is(), t),
            forall|i: int| 0 <= i < open@.len() ==> is_part(#[trigger] open@[i], from.is()),
            is_known(w, open@, from.is(), enough_of(best.is(), kept.is(), accuracy.is(), clear.is())),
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
        proof! {
            assert(all[all.len() - 1] == now);
        }
        proof! {
            assert(is_part(now, from.is()));
        }
        proof! {
            assert forall|i: int| 0 <= i < rest.len() implies is_part(#[trigger] rest[i], from.is()) by {
                assert(all[i] == rest[i]);
            };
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
            assert(is_known_within(w, rest, span, now.pairs@, left@, from.is(), enough_of(best.is(), kept.is(), accuracy.is(), clear.is()))) by {
                assert forall|k: int, t: real|
                    from.is() <= t <= 1real implies #[trigger] (w.gap)(k, t) > enough_of(best.is(), kept.is(), accuracy.is(), clear.is())
                    || is_open(w, rest, k, t) || (within(span, t) && span.half.is() > 0real && (is_in(w, k, now.pairs@) || is_in(w, k, left@))) by {
                    if is_open(w, all, k, t) {
                        let i = choose|i: int|
                            0 <= i < all.len() && within(#[trigger] all[i], t) && all[i].half.is() > 0real && is_in(w, k, all[i].pairs@);
                        if i < rest.len() {
                            assert(rest[i] == all[i]);
                        } else {
                            assert(all[i] == now);
                        }
                    }
                }
            };
        }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                w == parts.world(),
                zero.is() == 0real,
                best.is() >= clear.is(),
                below.is() >= clear.is(),
                below.is() >= kept.is(),
                touch.is() >= clear.is(),
                clear.is() >= 0real,
                accuracy.is() >= 0real,
                before <= done <= most,
                open@ == rest,
                span.middle == middle,
                span.half == half,
                is_part(span, from.is()),
                found is None ==> best.is() == best_at_first.is(),
                found matches Some(gap) ==> gap.is() == best.is() && gap.is() < min(best_at_first.is(), below.is()) && exists|t: real|
                    from.is() <= t <= 1real && #[trigger] is_seen(w, gap.is(), t),
                left@.len() > 0 ==> done > before,
                is_known_within(w, rest, span, now.pairs@, left@, from.is(), enough_of(best.is(), kept.is(), accuracy.is(), clear.is())),
            decreases most - done,
        ))]
        while !now.pairs.is_empty() {
            proof_decl! {
                let ghost had = now.pairs@;
            }
            proof_decl! {
                let ghost waiting = left@;
            }
            proof_decl! {
                let ghost earlier = enough_of(best.is(), kept.is(), accuracy.is(), clear.is());
            }
            let pair = now.pairs.pop().unwrap();
            proof! {
                assert(had == now.pairs@.push(pair));
            }
            if done >= most {
                return Err(Stop::TooMuch);
            }
            done += 1;
            let mut enough = parts.enough(best, kept, accuracy, clear);
            let of_use = parts.of_use(best, below);
            proof_decl! {
                let ghost mut is_done = false;
            }
            if parts.is_kept(pair, of_use) {
                proof! { is_done = true; }
            } else {
                match pair {
                    Pair::Nodes { .. } => match parts.look_into(middle, half, pair, enough) {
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
                                assert forall|k: int| #[trigger] (w.holds)(pair).contains(k) implies is_in(w, k, now.pairs@)
                                    || keeps(w, k, middle.is(), half.is(), enough.is()) by {
                                    if !keeps(w, k, middle.is(), half.is(), enough.is()) {
                                        let i = choose|i: int|
                                            0 <= i < added.len() && #[trigger] (w.holds)(added[i]).contains(k);
                                        assert(now.pairs@[others.len() + i] == added[i]);
                                        assert((w.holds)(now.pairs@[others.len() + i]).contains(k));
                                    }
                                }
                            }
                        }
                    },
                    Pair::Facets { .. } => match parts.unclear(middle, half, pair, enough) {
                        Close::Away => {
                            proof! { is_done = true; }
                        }
                        Close::At(gap) => {
                            let is_still = parts.is_most(half, zero);
                            if !parts.is_most(of_use, gap) {
                                best = gap;
                                found = Some(gap);
                                proof! {
                                    assert(from.is() <= middle.is() <= 1real && is_seen(w, gap.is(), middle.is()));
                                }
                                if parts.is_most(gap, touch) {
                                    return Ok(found);
                                }
                                enough = parts.enough(best, kept, accuracy, clear);
                            }
                            if !is_still {
                                if !parts.stays_apart(middle, half, pair, enough) {
                                    left.push(pair);
                                } else {
                                    proof! { is_done = true; }
                                }
                            }
                        }
                    },
                }
            }
            proof! {
                assert(is_known_within(w, rest, span, now.pairs@, left@, from.is(), enough_of(best.is(), kept.is(), accuracy.is(), clear.is()))) by {
                    let least = enough_of(best.is(), kept.is(), accuracy.is(), clear.is());
                    assert(least <= earlier);
                    assert forall|k: int, t: real|
                        from.is() <= t <= 1real implies #[trigger] (w.gap)(k, t) > least || is_open(w, rest, k, t) || (within(span, t)
                        && span.half.is() > 0real && (is_in(w, k, now.pairs@) || is_in(w, k, left@))) by {
                        if !((w.gap)(k, t) > least) && !is_open(w, rest, k, t) {
                            assert(!((w.gap)(k, t) > earlier));
                            assert(within(span, t) && span.half.is() > 0real);
                            if is_in(w, k, waiting) {
                                let i = choose|i: int| 0 <= i < waiting.len() && #[trigger] (w.holds)(waiting[i]).contains(k);
                                assert(left@[i] == waiting[i]);
                            } else {
                                let i = choose|i: int| 0 <= i < had.len() && #[trigger] (w.holds)(had[i]).contains(k);
                                if i < had.len() - 1 {
                                    assert(now.pairs@[i] == had[i]);
                                } else {
                                    assert(had[i] == pair);
                                    assert((w.holds)(pair).contains(k));
                                    assert(!is_done);
                                    if left@.len() > waiting.len() {
                                        assert(left@[left@.len() - 1] == pair);
                                    }
                                }
                            }
                        }
                    }
                };
            }
        }
        proof_decl! {
            let ghost least = enough_of(best.is(), kept.is(), accuracy.is(), clear.is());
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
                    from.is() <= t <= 1real implies #[trigger] (w.gap)(k, t) > least || is_open(w, open@, k, t) by {
                    if is_open(w, rest, k, t) {
                        let i = choose|i: int|
                            0 <= i < rest.len() && within(#[trigger] rest[i], t) && rest[i].half.is() > 0real && is_in(
                                w,
                                k,
                                rest[i].pairs@,
                            );
                        assert(open@[i] == rest[i]);
                    } else if !((w.gap)(k, t) > least) {
                        assert(is_in(w, k, pairs));
                        if t >= middle.is() {
                            assert(within(open@[n], t));
                        } else {
                            assert(within(open@[n + 1], t));
                        }
                    }
                }
                assert forall|i: int| 0 <= i < open@.len() implies is_part(#[trigger] open@[i], from.is()) by {
                    if i < n {
                        assert(rest[i] == open@[i]);
                    }
                }
            }
        } else {
            proof! {
                assert forall|k: int, t: real|
                    from.is() <= t <= 1real implies #[trigger] (w.gap)(k, t) > least || is_open(w, open@, k, t) by {}
            }
        }
    }
    proof_decl! {
        let ghost least = enough_of(best.is(), kept.is(), accuracy.is(), clear.is());
    }
    proof! {
        assert forall|k: int, t: real| from.is() <= t <= 1real implies #[trigger] (w.gap)(k, t) > least by {
            assert(!is_open(w, open@, k, t));
        };
    }
    Ok(found)
}
