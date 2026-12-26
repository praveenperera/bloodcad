//! Lists of any length: every place, every test and every requirement is looked at, and the worst
//! one decides
//!
//! These are copies of the loops, not the loops of the program. A number is its bits here: for
//! numbers from zero up to infinity, `f64::to_bits` keeps the order, which Kani proves for all of
//! them (`bits_keep_the_order`). The ties compare the copies with the program

use vstd::prelude::*;

verus! {

/// A range of a finite demand, as bits
#[derive(Clone, Copy)]
pub struct Range {
    pub low: u64,
    pub high: u64,
}

/// The range that a part is judged by, from those of all of its places: the largest low end, as
/// that much is asked somewhere for sure, and the largest high end. Nothing for no places
pub fn highest(places: &[Range]) -> (worst: Option<Range>)
    ensures
        worst.is_none() <==> places.len() == 0,
        worst matches Some(w) ==> {
            // no place asks for more, and both ends are those of a place
            &&& forall|i: int| 0 <= i < places.len() ==> places[i].low <= w.low && places[i].high <= w.high
            &&& exists|i: int| 0 <= i < places.len() && places[i].low == w.low
            &&& exists|i: int| 0 <= i < places.len() && places[i].high == w.high
        },
        // and it is still a range, if all of them are
        (forall|i: int| 0 <= i < places.len() ==> places[i].low <= places[i].high)
            ==> (worst matches Some(w) ==> w.low <= w.high),
{
    if places.len() == 0 {
        return None;
    }
    let mut worst = places[0];
    let mut i = 1;
    while i < places.len()
        invariant
            1 <= i <= places.len(),
            forall|j: int| 0 <= j < i ==> places[j].low <= worst.low && places[j].high <= worst.high,
            exists|j: int| 0 <= j < i && places[j].low == worst.low,
            exists|j: int| 0 <= j < i && places[j].high == worst.high,
        decreases places.len() - i,
    {
        let next = places[i];
        let ghost before = worst;
        if next.low > worst.low {
            worst.low = next.low;
        }
        if next.high > worst.high {
            worst.high = next.high;
        }
        proof {
            let a = choose|j: int| 0 <= j < i && places[j].low == before.low;
            let b = choose|j: int| 0 <= j < i && places[j].high == before.high;
            assert(places[if next.low > before.low { i as int } else { a }].low == worst.low);
            assert(places[if next.high > before.high { i as int } else { b }].high == worst.high);
        }
        i += 1;
    }
    Some(worst)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Holds,
    Fails,
    NotClear,
    NotSupported,
}

pub open spec fn some_is(all: Seq<Verdict>, v: Verdict) -> bool {
    exists|i: int| 0 <= i < all.len() && all[i] == v
}

/// One verdict for many requirements
pub fn together(all: &[Verdict]) -> (one: Verdict)
    ensures
        one == Verdict::Holds <==> all.len() > 0 && forall|i: int| 0 <= i < all.len() ==> all[i] == Verdict::Holds,
        one == Verdict::Fails <==> some_is(all@, Verdict::Fails),
        some_is(all@, Verdict::NotSupported) && !some_is(all@, Verdict::Fails) ==> one == Verdict::NotSupported,
{
    let (mut fails, mut unsupported, mut unclear) = (false, false, false);
    let mut i = 0;
    while i < all.len()
        invariant
            0 <= i <= all.len(),
            fails <==> exists|j: int| 0 <= j < i && all[j] == Verdict::Fails,
            unsupported <==> exists|j: int| 0 <= j < i && all[j] == Verdict::NotSupported,
            unclear <==> exists|j: int| 0 <= j < i && all[j] == Verdict::NotClear,
        decreases all.len() - i,
    {
        match all[i] {
            Verdict::Fails => fails = true,
            Verdict::NotSupported => unsupported = true,
            Verdict::NotClear => unclear = true,
            Verdict::Holds => {}
        }
        i += 1;
    }
    if fails {
        Verdict::Fails
    } else if unsupported || all.len() == 0 {
        Verdict::NotSupported
    } else if unclear {
        Verdict::NotClear
    } else {
        proof {
            assert forall|j: int| 0 <= j < all.len() implies all[j] == Verdict::Holds by {
                let v = all[j];
                assert(v != Verdict::Fails && v != Verdict::NotSupported && v != Verdict::NotClear);
            }
        }
        Verdict::Holds
    }
}

/// How a bar came out of a test with a load that stayed, with bits for its stress and its time
#[derive(Clone, Copy)]
pub struct Test {
    pub stress: u64,
    pub time: u64,
    pub broke: bool,
}

/// It carried this for at least so long
pub open spec fn carried_it(t: Test, time: u64) -> bool {
    !t.broke && t.time >= time
}

/// It broke before the time was over, or just then
pub open spec fn broke_by_then(t: Test, time: u64) -> bool {
    t.broke && t.time <= time
}

/// Whether `stress` is allowed at `time`: at least one qualifying held test reaches it and no bar
/// that broke by `time` sits below it
pub open spec fn allows(tests: Seq<Test>, time: u64, stress: u64) -> bool {
    &&& exists|i: int| 0 <= i < tests.len() && carried_it(tests[i], time) && stress <= tests[i].stress
    &&& forall|i: int| 0 <= i < tests.len() && broke_by_then(tests[i], time) ==> stress <= tests[i].stress
}

/// Exact specification of `carried`: `None` when no test lasted long enough, otherwise the greatest
/// stress allowed by the tests at `time` (the best qualifying held test capped by every bar that
/// broke by `time`)
pub open spec fn is_carried_result(tests: Seq<Test>, time: u64, most: Option<u64>) -> bool {
    match most {
        None => forall|i: int| 0 <= i < tests.len() ==> !carried_it(tests[i], time),
        Some(m) => allows(tests, time, m) && forall|s: u64| allows(tests, time, s) ==> s <= m,
    }
}

/// The most that bars carried for at least so long, and no more than what broke one by then
pub fn carried(tests: &[Test], time: u64) -> (most: Option<u64>)
    ensures
        is_carried_result(tests@, time, most),
{
    let mut held: Option<u64> = None;
    let mut broke: u64 = u64::MAX;
    let mut i = 0;
    while i < tests.len()
        invariant
            0 <= i <= tests.len(),
            held.is_none() <==> forall|j: int| 0 <= j < i ==> !carried_it(tests[j], time),
            held matches Some(h) ==> exists|j: int| 0 <= j < i && carried_it(tests[j], time) && h == tests[j].stress,
            held matches Some(h) ==> forall|j: int| 0 <= j < i && carried_it(tests[j], time) ==> tests[j].stress <= h,
            forall|j: int| 0 <= j < i && broke_by_then(tests[j], time) ==> broke <= tests[j].stress,
            broke == u64::MAX || exists|j: int| 0 <= j < i && broke_by_then(tests[j], time) && broke == tests[j].stress,
        decreases tests.len() - i,
    {
        let t = tests[i];
        if t.broke {
            if t.time <= time && t.stress < broke {
                broke = t.stress;
                assert(broke_by_then(tests[i as int], time));
            }
        } else if t.time >= time {
            let is_more = match held {
                None => true,
                Some(h) => t.stress > h,
            };
            if is_more {
                held = Some(t.stress);
            }
            assert(carried_it(tests[i as int], time));
        }
        i += 1;
    }
    match held {
        None => None,
        Some(h) => {
            let m = if h < broke { h } else { broke };
            proof {
                assert(allows(tests@, time, m));
                assert forall|s: u64| allows(tests@, time, s) implies s <= m by {
                    let j = choose|j: int| 0 <= j < tests.len() && carried_it(tests[j], time) && s <= tests[j].stress;
                    assert(tests[j].stress <= h);
                    if broke != u64::MAX {
                        let k = choose|k: int| 0 <= k < tests.len() && broke_by_then(tests[k], time) && broke == tests[k].stress;
                        assert(s <= tests[k].stress);
                    }
                }
            }
            Some(m)
        }
    }
}

/// **More time never raises what counts**, for any tests: whatever a longer time allows, a shorter
/// one allows as well
pub proof fn more_time_is_never_better(tests: Seq<Test>, short: u64, long: u64, stress: u64)
    requires
        short <= long,
        allows(tests, long, stress),
    ensures
        allows(tests, short, stress),
{
    let i = choose|i: int| 0 <= i < tests.len() && carried_it(tests[i], long) && stress <= tests[i].stress;
    assert(carried_it(tests[i], short));
    assert forall|i: int| 0 <= i < tests.len() && broke_by_then(tests[i], short) implies stress <= tests[i].stress by {
        assert(broke_by_then(tests[i], long));
    }
}

/// **The result of `carried` itself never rises with time**: for any `short <= long`, if `carried`
/// returns `Some(ml)` at `long` then it returns `Some(ms)` at `short` with `ml <= ms`
pub proof fn carried_never_rises_with_time(
    tests: Seq<Test>,
    short: u64,
    long: u64,
    at_short: Option<u64>,
    at_long: Option<u64>,
)
    requires
        short <= long,
        is_carried_result(tests, short, at_short),
        is_carried_result(tests, long, at_long),
    ensures
        at_long.is_some() ==> at_short.is_some(),
        at_long matches Some(ml) ==> at_short matches Some(ms) && ml <= ms,
{
    if let Some(ml) = at_long {
        more_time_is_never_better(tests, short, long, ml);
        let i = choose|i: int| 0 <= i < tests.len() && carried_it(tests[i], short) && ml <= tests[i].stress;
        assert(carried_it(tests[i], short));
    }
}

/// **One more bar that broke never raises what counts**, and if it broke by then, it is a cap as well
pub proof fn a_broken_bar_never_helps(tests: Seq<Test>, one: Test, time: u64, stress: u64)
    requires
        one.broke,
        allows(tests.push(one), time, stress),
    ensures
        allows(tests, time, stress),
        one.time <= time ==> stress <= one.stress,
{
    let all = tests.push(one);
    let i = choose|i: int| 0 <= i < all.len() && carried_it(all[i], time) && stress <= all[i].stress;
    // the test that carried it is an old one, as the new one broke
    assert(i < tests.len() && all[i] == tests[i]);
    assert forall|j: int| 0 <= j < tests.len() && broke_by_then(tests[j], time) implies stress <= tests[j].stress by {
        assert(all[j] == tests[j]);
    }
    assert(all[tests.len() as int] == one);
}

/// The conditions above are met by some tests, so nothing is said about an empty set
pub proof fn some_tests_allow_something()
    ensures
        allows(seq![Test { stress: 9, time: 200, broke: false }, Test { stress: 3, time: 100, broke: true }], 100, 3),
        !allows(seq![Test { stress: 9, time: 200, broke: false }, Test { stress: 3, time: 100, broke: true }], 100, 4),
        allows(seq![Test { stress: 9, time: 200, broke: false }, Test { stress: 3, time: 100, broke: true }], 99, 9),
{
    let tests = seq![Test { stress: 9, time: 200, broke: false }, Test { stress: 3, time: 100, broke: true }];
    assert(tests[0].stress == 9 && tests[1].stress == 3);
    assert(carried_it(tests[0], 100) && carried_it(tests[0], 99));
    assert(broke_by_then(tests[1], 100));
}

fn main() {
}

} // verus!
