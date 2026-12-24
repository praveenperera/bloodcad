//! The numbering of corners in `Solid::from_open_sides`, proven for solids of every size
//!
//! `verus verus/fans.rs`. This is a copy of the loop without the points and faces that go along with it, so it says
//! nothing about the kernel itself once the two differ

use vstd::prelude::*;

verus! {

spec fn next(h: int) -> int {
    if h % 3 == 2 { h - 2 } else { h + 1 }
}

/// Every side has one other side across from it
spec fn is_paired(pair: Seq<usize>) -> bool {
    pair.len() % 3 == 0
        && (forall|h: int| 0 <= h < pair.len() ==> 0 <= #[trigger] pair[h] < pair.len())
        && (forall|h: int| 0 <= h < pair.len() ==> #[trigger] pair[pair[h] as int] == h)
}

/// The next corner around the same point
spec fn turn(pair: Seq<usize>, h: int) -> int {
    next(pair[h] as int)
}

spec fn turns(pair: Seq<usize>, h: int, times: nat) -> int
    decreases times,
{
    if times == 0 { h } else { turn(pair, turns(pair, h, (times - 1) as nat)) }
}

spec fn is_corner(pair: Seq<usize>, h: int) -> bool {
    0 <= h < pair.len()
}

proof fn turn_stays(pair: Seq<usize>, h: int)
    requires is_paired(pair), is_corner(pair, h),
    ensures is_corner(pair, turn(pair, h)),
{
    let g = pair[h] as int;
    assert(0 <= g < pair.len());
}

/// No two corners turn to the same one
proof fn turn_is_one_to_one(pair: Seq<usize>, h: int, g: int)
    requires is_paired(pair), is_corner(pair, h), is_corner(pair, g), turn(pair, h) == turn(pair, g),
    ensures h == g,
{
    let (a, b) = (pair[h] as int, pair[g] as int);
    assert(a == b);
    assert(pair[a] == h && pair[b] == g);
}

fn after(h: usize) -> (r: usize)
    requires h < usize::MAX,
    ensures r == next(h as int),
{
    if h % 3 == 2 { h - 2 } else { h + 1 }
}

/// Each corner has a number, corners of one fan have the same, and a number belongs to the fan of one corner alone
spec fn is_numbered(pair: Seq<usize>, fresh: Seq<usize>, first: Seq<int>) -> bool {
    fresh.len() == pair.len()
        && (forall|i: int| is_corner(pair, i) ==> #[trigger] fresh[i] < first.len())
        && (forall|i: int| is_corner(pair, i) ==> fresh[turn(pair, i)] == #[trigger] fresh[i])
        && (forall|i: int| is_corner(pair, i) ==> is_from(pair, first, #[trigger] fresh[i] as int, i))
}

/// Whether turns lead from the first corner with a number to this one
spec fn is_from(pair: Seq<usize>, first: Seq<int>, number: int, i: int) -> bool {
    0 <= number < first.len() && exists|times: nat| #[trigger] turns(pair, first[number], times) == i
}

fn numbered(pair: &Vec<usize>) -> (r: (Vec<usize>, Ghost<Seq<int>>))
    requires is_paired(pair@), pair.len() < usize::MAX,
    ensures is_numbered(pair@, r.0@, r.1@),
{
    let none = pair.len();
    let mut fresh: Vec<usize> = vec![none; pair.len()];
    let mut count: usize = 0;
    let ghost mut first: Seq<int> = Seq::empty();
    let mut h: usize = 0;
    while h < pair.len()
        invariant
            is_paired(pair@),
            pair.len() < usize::MAX,
            none == pair.len(),
            fresh.len() == pair.len(),
            count <= h <= pair.len(),
            count == first.len(),
            forall|i: int| 0 <= i < h ==> #[trigger] fresh[i] != none,
            forall|i: int| is_corner(pair@, i) && #[trigger] fresh[i] != none ==> is_from(pair@, first, fresh[i] as int, i),
            forall|i: int| is_corner(pair@, i) ==> fresh[turn(pair@, i)] == #[trigger] fresh[i],
        decreases pair.len() - h,
    {
        if fresh[h] != none {
            h += 1;
            continue;
        }
        let id = count;
        count += 1;
        let ghost old_first = first;
        proof { first = first.push(h as int); }
        let ghost before = fresh@;
        let mut k = h;
        let ghost mut times: nat = 0;
        // corners without a number yet
        let ghost mut left: Set<int> = Set::range(0, pair.len() as int).filter(|i: int| before[i] == none);
        proof {
            assert(left.contains(h as int));
        }
        loop
            invariant_except_break
                is_paired(pair@),
                pair.len() < usize::MAX,
                none == pair.len(),
                id < none,
                h < pair.len(),
                k < pair.len(),
                fresh.len() == pair.len(),
                before.len() == pair.len(),
                before[h as int] == none,
                before[k as int] == none,
                fresh[k as int] == none,
                forall|i: int| #[trigger] left.contains(i) <==> is_corner(pair@, i) && fresh[i] == none,
                turns(pair@, h as int, times) == k,
                times > 0 ==> k != h,
                times > 0 ==> fresh[h as int] == id,
                forall|i: int| is_corner(pair@, i) && #[trigger] before[i] != none ==> before[i] < id,
                forall|i: int| is_corner(pair@, i) ==> before[turn(pair@, i)] == #[trigger] before[i],
                forall|i: int| is_corner(pair@, i) && before[i] != none ==> #[trigger] fresh[i] == before[i],
                forall|i: int| is_corner(pair@, i) && before[i] == none ==> #[trigger] fresh[i] == none || fresh[i] == id,
                forall|i: int| is_corner(pair@, i) && #[trigger] fresh[i] == id ==> exists|n: nat| #[trigger] turns(pair@, h as int, n) == i,
                // the corner after a numbered one has the number too, or is the one that comes next
                forall|i: int| is_corner(pair@, i) && #[trigger] fresh[i] == id ==> fresh[turn(pair@, i)] == id || turn(pair@, i) == k,
                // and so has the one before it, but for the first
                forall|i: int| is_corner(pair@, i) && fresh[turn(pair@, i)] == id && turn(pair@, i) != h ==> #[trigger] fresh[i] == id,
                times > 0 ==> exists|last: int| is_corner(pair@, last) && #[trigger] fresh[last] == id && turn(pair@, last) == k,
            ensures
                fresh.len() == pair.len(),
                fresh[h as int] == id,
                forall|i: int| is_corner(pair@, i) && before[i] != none ==> #[trigger] fresh[i] == before[i],
                forall|i: int| is_corner(pair@, i) && before[i] == none ==> #[trigger] fresh[i] == none || fresh[i] == id,
                forall|i: int| is_corner(pair@, i) && #[trigger] fresh[i] == id ==> exists|n: nat| #[trigger] turns(pair@, h as int, n) == i,
                forall|i: int| is_corner(pair@, i) ==> fresh[turn(pair@, i)] == #[trigger] fresh[i],
            decreases left.len(),
        {
            let ghost was = fresh@;
            let ghost own = k as int;
            fresh[k] = id;
            proof {
                turn_stays(pair@, own);
                let whole = left;
                left = left.remove(own);
                assert forall|i: int| #[trigger] left.contains(i) <==> is_corner(pair@, i) && fresh[i] == none by {
                    assert(left.contains(i) <==> whole.contains(i) && i != own);
                    if is_corner(pair@, i) && i != own { assert(fresh[i] == was[i]); }
                }
                assert(whole.contains(own));
                assert(left.len() < whole.len());
                assert(turns(pair@, h as int, times + 1) == turn(pair@, own));
                times = times + 1;
            }
            k = after(pair[k]);
            proof {
                assert(k == turn(pair@, own));
                assert forall|i: int| is_corner(pair@, i) && #[trigger] fresh[i] == id implies fresh[turn(pair@, i)] == id || turn(pair@, i) == k by {
                    turn_stays(pair@, i);
                    if i != own { assert(was[i] == id); }
                }
                assert forall|i: int| is_corner(pair@, i) && fresh[turn(pair@, i)] == id && turn(pair@, i) != h implies #[trigger] fresh[i] == id by {
                    turn_stays(pair@, i);
                    if turn(pair@, i) == own {
                        // `own` is not the first, so a corner before it was numbered
                        let last = choose|last: int| is_corner(pair@, last) && #[trigger] was[last] == id && turn(pair@, last) == own;
                        turn_is_one_to_one(pair@, i, last);
                    } else {
                        assert(was[turn(pair@, i)] == id);
                        assert(was[i] == id);
                    }
                }
                assert(fresh[own] == id);
            }
            if k == h {
                proof {
                    assert forall|i: int| is_corner(pair@, i) implies fresh[turn(pair@, i)] == #[trigger] fresh[i] by {
                        turn_stays(pair@, i);
                        let j = turn(pair@, i);
                        if fresh[i] == id {
                        } else if fresh[j] == id {
                            assert(j == h);
                            turn_is_one_to_one(pair@, i, own);
                        } else {
                            assert(before[j] == before[i]);
                        }
                    }
                }
                break;
            }
            proof {
                // a corner that has the number already would have the one before it twice
                if fresh[k as int] == id {
                    assert(k != h);
                    if k == own {
                        assert(false) by {
                            if times > 1 {
                                let last = choose|last: int| is_corner(pair@, last) && #[trigger] was[last] == id && turn(pair@, last) == own;
                                turn_is_one_to_one(pair@, own, last);
                            }
                        }
                    } else {
                        assert(was[turn(pair@, own)] == id);
                        assert(was[own] == id);
                    }
                }
                assert(before[turn(pair@, own)] == before[own]);
            }
        }
        proof {
            assert forall|i: int| is_corner(pair@, i) && #[trigger] fresh[i] != none implies is_from(pair@, first, fresh[i] as int, i) by {
                if fresh[i] == id {
                    assert(first[id as int] == h);
                } else {
                    assert(before[i] == fresh[i]);
                    assert(is_from(pair@, old_first, before[i] as int, i));
                    assert(first[before[i] as int] == old_first[before[i] as int]);
                }
            }
            assert forall|i: int| 0 <= i < h implies #[trigger] fresh[i] != none by { assert(before[i] != none); }
        }
        h += 1;
    }
    (fresh, Ghost(first))
}

fn main() {}

} // verus!
