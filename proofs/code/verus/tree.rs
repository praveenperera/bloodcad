//! A model of the search tree in `crates/kernel/src/tree.rs`, for Verus
//!
//! It is a copy and no proof of the production code. The coordinates are whole numbers here, and
//! the row of boxes comes sorted from outside. `crates/kernel/src/tree/tests.rs` runs both on the
//! same boxes and compares every node and every answer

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

/// A box, by its lowest and its highest corner
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub low: (i64, i64, i64),
    pub high: (i64, i64, i64),
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Leaf { first: u32, count: u32 },
    Branch { right: u32 },
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub bounds: Bounds,
    pub kind: Kind,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct BoxTree {
    pub boxes: Vec<Bounds>,
    pub order: Vec<u32>,
    pub nodes: Vec<Node>,
}

verus! {

pub open spec fn meets(a: Bounds, b: Bounds) -> bool {
    &&& a.low.0 <= b.high.0 && b.low.0 <= a.high.0
    &&& a.low.1 <= b.high.1 && b.low.1 <= a.high.1
    &&& a.low.2 <= b.high.2 && b.low.2 <= a.high.2
}

/// Whether `a` gets nowhere farther than `b`, also when one of them is empty
pub open spec fn within(a: Bounds, b: Bounds) -> bool {
    &&& b.low.0 <= a.low.0 && b.low.1 <= a.low.1 && b.low.2 <= a.low.2
    &&& a.high.0 <= b.high.0 && a.high.1 <= b.high.1 && a.high.2 <= b.high.2
}

/// Whether every number in a stretch of the row names a box
pub open spec fn names_boxes(order: Seq<u32>, boxes: Seq<Bounds>) -> bool {
    forall|k: int| 0 <= k < order.len() ==> (#[trigger] order[k]) < boxes.len()
}

/// Marks a place to look for, where a row is parted
pub open spec fn cut(middle: int) -> bool {
    true
}

/// Whether the nodes from `at` to `next` are one tree over the row from `first` to `end`, and the
/// box of each holds all below it
pub open spec fn covers(nodes: Seq<Node>, order: Seq<u32>, boxes: Seq<Bounds>, at: int, next: int, first: int, end: int) -> bool
    decreases next - at,
{
    &&& 0 <= at < next <= nodes.len()
    &&& 0 <= first <= end <= order.len()
    &&& forall|k: int| first <= k < end ==> within(boxes[(#[trigger] order[k]) as int], nodes[at].bounds)
    &&& match nodes[at].kind {
        Kind::Leaf { first: f, count } => next == at + 1 && f == first && f + count == end,
        Kind::Branch { right } => exists|middle: int| {
            &&& #[trigger] cut(middle)
            &&& at + 1 < right < next
            &&& first <= middle <= end
            &&& covers(nodes, order, boxes, at + 1, right as int, first, middle)
            &&& covers(nodes, order, boxes, right as int, next, middle, end)
        },
    }
}

/// What a search should find in a stretch of the row, in the order of the row
pub open spec fn wanted(order: Seq<u32>, boxes: Seq<Bounds>, probe: Bounds, first: int, end: int) -> Seq<u32>
    decreases end - first,
{
    if first >= end {
        Seq::empty()
    } else {
        let before = wanted(order, boxes, probe, first, end - 1);
        if meets(boxes[order[end - 1] as int], probe) { before.push(order[end - 1]) } else { before }
    }
}

proof fn covers_the_same(a: Seq<Node>, b: Seq<Node>, order: Seq<u32>, boxes: Seq<Bounds>, at: int, next: int, first: int, end: int)
    requires
        covers(a, order, boxes, at, next, first, end),
        next <= b.len(),
        forall|i: int| at <= i < next ==> a[i] == b[i],
    ensures covers(b, order, boxes, at, next, first, end),
    decreases next - at,
{
    if let Kind::Branch { right } = a[at].kind {
        let middle = choose|middle: int| {
            &&& #[trigger] cut(middle)
            &&& at + 1 < right < next
            &&& first <= middle <= end
            &&& covers(a, order, boxes, at + 1, right as int, first, middle)
            &&& covers(a, order, boxes, right as int, next, middle, end)
        };
        covers_the_same(a, b, order, boxes, at + 1, right as int, first, middle);
        covers_the_same(a, b, order, boxes, right as int, next, middle, end);
        assert(cut(middle));
    }
}

proof fn wanted_in_two(order: Seq<u32>, boxes: Seq<Bounds>, probe: Bounds, first: int, middle: int, end: int)
    requires first <= middle <= end,
    ensures wanted(order, boxes, probe, first, end) =~= wanted(order, boxes, probe, first, middle) + wanted(order, boxes, probe, middle, end),
    decreases end - middle,
{
    if middle < end {
        wanted_in_two(order, boxes, probe, first, middle, end - 1);
    }
}

proof fn nothing_wanted(order: Seq<u32>, boxes: Seq<Bounds>, probe: Bounds, first: int, end: int)
    requires forall|k: int| first <= k < end ==> !meets(boxes[(#[trigger] order[k]) as int], probe),
    ensures wanted(order, boxes, probe, first, end) =~= Seq::<u32>::empty(),
    decreases end - first,
{
    if first < end {
        nothing_wanted(order, boxes, probe, first, end - 1);
    }
}

/// So a box is found exactly when it meets the probe, and only once
proof fn each_box_once(order: Seq<u32>, boxes: Seq<Bounds>, probe: Bounds, first: int, end: int)
    requires
        0 <= first <= end <= order.len(),
        order.no_duplicates(),
    ensures
        wanted(order, boxes, probe, first, end).no_duplicates(),
        forall|id: u32| #[trigger] wanted(order, boxes, probe, first, end).contains(id) <==> (exists|k: int| first <= k < end && #[trigger] order[k] == id && meets(boxes[id as int], probe)),
    decreases end - first,
{
    if first < end {
        each_box_once(order, boxes, probe, first, end - 1);
        let before = wanted(order, boxes, probe, first, end - 1);
        let last = order[end - 1];
        if meets(boxes[last as int], probe) {
            assert(!before.contains(last));
            let all = before.push(last);
            assert forall|id: u32| #[trigger] all.contains(id) <==> (exists|k: int| first <= k < end && #[trigger] order[k] == id && meets(boxes[id as int], probe)) by {
                if all.contains(id) {
                    let i = all.index_of(id);
                    if i < before.len() {
                        assert(before[i] == id);
                        assert(before.contains(id));
                    }
                }
                if before.contains(id) {
                    let i = before.index_of(id);
                    assert(all[i] == id);
                }
                assert(all[before.len() as int] == last);
            }
        }
    }
}

/// The trees that wait on the stack, from its top down, with `left` nodes in all. They follow each other in the
/// row, and the last one ends with it
pub open spec fn waits(t: BoxTree, stack: Seq<u32>, done: int, left: int) -> bool
    decreases stack.len(),
{
    if stack.len() == 0 {
        done == t.order.len() && left == 0
    } else {
        exists|next: int, end: int| #[trigger] covers(t.nodes@, t.order@, t.boxes@, stack.last() as int, next, done, end)
            && waits(t, stack.drop_last(), end, left - (next - stack.last()))
    }
}

proof fn waits_for_some(t: BoxTree, stack: Seq<u32>, done: int, left: int)
    requires waits(t, stack, done, left),
    ensures 0 <= left, done <= t.order.len(),
    decreases stack.len(),
{
    if stack.len() > 0 {
        let (next, end) = choose|next: int, end: int| #[trigger] covers(t.nodes@, t.order@, t.boxes@, stack.last() as int, next, done, end)
            && waits(t, stack.drop_last(), end, left - (next - stack.last()));
        waits_for_some(t, stack.drop_last(), end, left - (next - stack.last()));
    }
}

} // verus!

#[cfg_attr(verus_keep_ghost, verus_verify)]
const LEAF: usize = 4;

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Bounds {
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == meets(self, b)))]
    pub fn touches(self, b: Self) -> bool {
        self.low.0 <= b.high.0
            && b.low.0 <= self.high.0
            && self.low.1 <= b.high.1
            && b.low.1 <= self.high.1
            && self.low.2 <= b.high.2
            && b.low.2 <= self.high.2
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures within(self, r), within(b, r)))]
    pub fn join(self, b: Self) -> Self {
        Self {
            low: (
                least(self.low.0, b.low.0),
                least(self.low.1, b.low.1),
                least(self.low.2, b.low.2),
            ),
            high: (
                most(self.high.0, b.high.0),
                most(self.high.1, b.high.1),
                most(self.high.2, b.high.2),
            ),
        }
    }

    pub fn none() -> Self {
        Self {
            low: (i64::MAX, i64::MAX, i64::MAX),
            high: (i64::MIN, i64::MIN, i64::MIN),
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r <= a, r <= b))]
fn least(a: i64, b: i64) -> i64 {
    if a < b { a } else { b }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r >= a, r >= b))]
fn most(a: i64, b: i64) -> i64 {
    if a > b { a } else { b }
}

/// The highest bit in which two numbers differ
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires low < high,
    ensures low & r == 0, high & r != 0,
))]
fn first_bit_apart(low: u64, high: u64) -> u64 {
    let apart = low ^ high;
    let mut k: u64 = 63;
    proof! {
        assert(apart >> 63 <= 1) by (bit_vector);
        assert(low != high ==> low ^ high != 0) by (bit_vector);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant apart != 0, apart >> k <= 1, k < 64,
        decreases k,
    ))]
    while apart >> k == 0 {
        proof! {
            assert(k == 0 && apart >> k == 0 ==> apart == 0) by (bit_vector);
            assert(0 < k && k < 64 && apart >> k == 0 ==> apart >> sub(k, 1) <= 1) by (bit_vector);
        }
        k -= 1;
    }
    proof! {
        assert(apart == low ^ high && apart >> k == 1 && k < 64 && low < high
            ==> low & (1u64 << k) == 0 && high & (1u64 << k) != 0) by (bit_vector);
    }
    1u64 << k
}

/// Where the row between `first` and `end` goes on to the next cell of the largest size that it
/// spans
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires
        first + 2 <= end <= keyed.len(),
        forall|i: int, j: int| 0 <= i <= j < keyed.len() ==> (#[trigger] keyed[i]).0 <= (#[trigger] keyed[j]).0,
    ensures first < r < end,
))]
pub fn turn_of(keyed: &[(u64, u32)], first: usize, end: usize) -> usize {
    let (low, high) = (keyed[first].0, keyed[end - 1].0);
    if low == high {
        return first + (end - first) / 2;
    }
    let bit = first_bit_apart(low, high);
    let mut at = first;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            first <= at < end <= keyed.len(),
            low == keyed[first as int].0, high == keyed[end - 1].0,
            low & bit == 0, high & bit != 0,
            forall|i: int| first <= i < at ==> (#[trigger] keyed[i]).0 & bit == 0,
        decreases end - at,
    ))]
    while keyed[at].0 & bit == 0 {
        at += 1;
    }
    at
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl BoxTree {
    /// Takes the row of boxes sorted by the curve
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires
            keyed.len() == boxes.len(),
            0 < boxes.len() <= 0x7fff_ffff,
            forall|i: int, j: int| 0 <= i <= j < keyed.len() ==> (#[trigger] keyed[i]).0 <= (#[trigger] keyed[j]).0,
            forall|i: int| 0 <= i < keyed.len() ==> (#[trigger] keyed[i]).1 < boxes.len(),
            forall|i: int, j: int| 0 <= i < j < keyed.len() ==> (#[trigger] keyed[i]).1 != (#[trigger] keyed[j]).1,
        ensures
            r.boxes@ == boxes@,
            names_boxes(r.order@, r.boxes@),
            r.order@.no_duplicates(),
            r.order.len() == r.boxes.len(),
            covers(r.nodes@, r.order@, r.boxes@, 0, r.nodes.len() as int, 0, r.order.len() as int),
    ))]
    pub fn new(boxes: Vec<Bounds>, keyed: &[(u64, u32)]) -> Self {
        let mut order: Vec<u32> = Vec::new();
        let mut i = 0;
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                i <= keyed.len(), order.len() == i,
                forall|k: int| 0 <= k < i ==> order[k] == (#[trigger] keyed[k]).1,
            decreases keyed.len() - i,
        ))]
        while i < keyed.len() {
            order.push(keyed[i].1);
            i += 1;
        }
        proof! {
            assert forall|k: int| 0 <= k < order.len() implies (#[trigger] order[k]) < boxes.len() by {
                assert(order[k] == keyed[k].1);
            }
            assert forall|i: int, j: int| 0 <= i < order.len() && 0 <= j < order.len() && i != j implies order[i] != order[j] by {
                assert(order[i] == keyed[i].1 && order[j] == keyed[j].1);
                assert(keyed[if i < j { i } else { j }].1 != keyed[if i < j { j } else { i }].1);
            }
        }
        let n = boxes.len();
        let mut tree = Self {
            boxes,
            order,
            nodes: Vec::new(),
        };
        tree.split(keyed, 0, n);
        tree
    }

    /// Adds the node over a piece of the row, and the nodes below it. Returns its box
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires
            first < end <= keyed.len(),
            keyed.len() == old(self).order.len() == old(self).boxes.len(),
            keyed.len() <= 0x7fff_ffff,
            old(self).nodes.len() + 2 * (end - first) <= 0xffff_ffff,
            names_boxes(old(self).order@, old(self).boxes@),
            forall|i: int, j: int| 0 <= i <= j < keyed.len() ==> (#[trigger] keyed[i]).0 <= (#[trigger] keyed[j]).0,
        ensures
            final(self).boxes == old(self).boxes,
            final(self).order == old(self).order,
            final(self).nodes.len() <= old(self).nodes.len() + 2 * (end - first) - 1,
            forall|i: int| 0 <= i < old(self).nodes.len() ==> final(self).nodes[i] == old(self).nodes[i],
            covers(final(self).nodes@, final(self).order@, final(self).boxes@, old(self).nodes.len() as int, final(self).nodes.len() as int, first as int, end as int),
            r == final(self).nodes[old(self).nodes.len() as int].bounds,
        decreases end - first,
    ))]
    fn split(&mut self, keyed: &[(u64, u32)], first: usize, end: usize) -> Bounds {
        let at = self.nodes.len();
        let count = end - first;
        if count <= LEAF {
            let mut bounds = Bounds::none();
            let mut k = first;
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant
                    first <= k <= end <= self.order.len(),
                    names_boxes(self.order@, self.boxes@),
                    forall|i: int| first <= i < k ==> within(self.boxes[(#[trigger] self.order[i]) as int], bounds),
                decreases end - k,
            ))]
            while k < end {
                bounds = bounds.join(self.boxes[self.order[k] as usize]);
                k += 1;
            }
            self.nodes.push(Node {
                bounds,
                kind: Kind::Leaf {
                    first: first as u32,
                    count: count as u32,
                },
            });
            return bounds;
        }
        self.nodes.push(Node {
            bounds: Bounds::none(),
            kind: Kind::Branch { right: 0 },
        });
        let middle = turn_of(keyed, first, end);
        let left = self.split(keyed, first, middle);
        let right = self.nodes.len() as u32;
        proof_decl! { let ghost with_left = self.nodes@; }
        let other = self.split(keyed, middle, end);
        proof_decl! { let ghost with_both = self.nodes@; }
        let bounds = left.join(other);
        self.nodes[at] = Node {
            bounds,
            kind: Kind::Branch { right },
        };
        proof! {
            let (order, boxes) = (self.order@, self.boxes@);
            covers_the_same(with_left, self.nodes@, order, boxes, at + 1, right as int, first as int, middle as int);
            covers_the_same(with_both, self.nodes@, order, boxes, right as int, self.nodes.len() as int, middle as int, end as int);
            assert(cut(middle as int));
        }
        bounds
    }

    /// Adds the number of every box that meets `probe` to `found`
    #[cfg_attr(verus_keep_ghost, verus_spec(
        requires
            self.order.len() <= 0x7fff_ffff,
            names_boxes(self.order@, self.boxes@),
            self.nodes.len() == 0 ==> self.order.len() == 0,
            self.nodes.len() > 0 ==> covers(self.nodes@, self.order@, self.boxes@, 0, self.nodes.len() as int, 0, self.order.len() as int),
        ensures
            final(found)@ == old(found)@ + wanted(self.order@, self.boxes@, probe, 0, self.order.len() as int),
    ))]
    pub fn collect(&self, probe: Bounds, stack: &mut Vec<u32>, found: &mut Vec<u32>) {
        if self.nodes.is_empty() {
            return;
        }
        stack.clear();
        stack.push(0);
        proof_decl! {
            let ghost mut done: int = 0;
            let ghost before = found@;
            let ghost n = self.order.len() as int;
            let ghost mut left: int = self.nodes.len() as int;
        }
        proof! {
            assert(stack@.drop_last() =~= Seq::<u32>::empty());
            assert(waits(*self, stack@.drop_last(), n, 0));
            assert(covers(self.nodes@, self.order@, self.boxes@, stack@.last() as int, self.nodes.len() as int, done, n));
            assert(before + wanted(self.order@, self.boxes@, probe, 0, 0) =~= before);
        }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant
                0 <= done <= n,
                0 <= left,
                n == self.order.len(),
                n <= 0x7fff_ffff,
                names_boxes(self.order@, self.boxes@),
                waits(*self, stack@, done, left),
                found@ == before + wanted(self.order@, self.boxes@, probe, 0, done),
            decreases left,
        ))]
        while !stack.is_empty() {
            proof_decl! { let ghost waiting = stack@; }
            let i = stack.pop().unwrap();
            let node = self.nodes[i as usize];
            proof_decl! {
                let ghost (next, end) = choose|next: int, end: int| #[trigger] covers(self.nodes@, self.order@, self.boxes@, waiting.last() as int, next, done, end)
                    && waits(*self, waiting.drop_last(), end, left - (next - waiting.last()));
            }
            proof! {
                assert(stack@ =~= waiting.drop_last());
                waits_for_some(*self, stack@, end, left - (next - waiting.last()));
                wanted_in_two(self.order@, self.boxes@, probe, 0, done, end);
            }
            if !node.bounds.touches(probe) {
                proof! {
                    nothing_wanted(self.order@, self.boxes@, probe, done, end);
                    assert(found@ =~= before + wanted(self.order@, self.boxes@, probe, 0, end));
                    left = left - (next - waiting.last());
                    done = end;
                }
                continue;
            }
            match node.kind {
                Kind::Leaf { first, count } => {
                    let mut k = first;
                    #[cfg_attr(verus_keep_ghost, verus_spec(
                        invariant
                            done == first, first <= k <= end, end == first + count, end <= self.order.len(),
                            self.order.len() <= 0x7fff_ffff,
                            names_boxes(self.order@, self.boxes@),
                            found@ == before + wanted(self.order@, self.boxes@, probe, 0, k as int),
                        decreases end - k,
                    ))]
                    while k < first + count {
                        let id = self.order[k as usize];
                        if self.boxes[id as usize].touches(probe) {
                            found.push(id);
                        }
                        k += 1;
                        proof! { assert(found@ =~= before + wanted(self.order@, self.boxes@, probe, 0, k as int)); }
                    }
                    proof! {
                        left = left - (next - waiting.last());
                        done = end;
                    }
                }
                Kind::Branch { right } => {
                    stack.push(right);
                    stack.push(i + 1);
                    proof! {
                        let middle = choose|middle: int| {
                            &&& #[trigger] cut(middle)
                            &&& i + 1 < right < next
                            &&& done <= middle <= end
                            &&& covers(self.nodes@, self.order@, self.boxes@, i + 1, right as int, done, middle)
                            &&& covers(self.nodes@, self.order@, self.boxes@, right as int, next, middle, end)
                        };
                        let lower = stack@.drop_last();
                        assert(lower.drop_last() =~= waiting.drop_last());
                        let rest = left - (next - i);
                        assert(covers(self.nodes@, self.order@, self.boxes@, lower.last() as int, next, middle, end));
                        assert(waits(*self, lower.drop_last(), end, rest));
                        assert(waits(*self, lower, middle, rest + (next - right)));
                        assert(covers(self.nodes@, self.order@, self.boxes@, stack@.last() as int, right as int, done, middle));
                        assert(rest + (next - right) == left - 1 - (right - (i + 1)));
                        left = left - 1;
                        assert(waits(*self, stack@, done, left));
                    }
                }
            }
        }
    }
}
