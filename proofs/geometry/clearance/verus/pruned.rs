//! Whether a branch that a search leaves out can have held what it looks for
//!
//! Models of `least_gap2` in `kernel/src/gap.rs`, and of `BoxTree::collect_few`, `collect_unless`
//! and `any_meeting_unless` in `kernel/src/tree.rs`. The trees are the rows of nodes that the
//! functions walk, with the order in which they do. Distances are whole numbers here: the
//! functions only compare them, so any others in the same order do the same
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub enum Kind {
    Leaf { first: u32, count: u32 },
    Branch { right: u32 },
}

pub struct Tree {
    pub nodes: Vec<Kind>,
    /// The boxes in the order of the leaves
    pub order: Vec<u32>,
    /// From where to where in that order each node reaches
    pub from: Ghost<Seq<int>>,
    pub to: Ghost<Seq<int>>,
}

/// Why it ended without an answer
pub struct Limit;

impl Tree {
    pub open spec fn is_node(&self, i: int) -> bool {
        let (from, to) = (self.from@, self.to@);
        &&& 0 <= from[i] <= to[i] <= self.order@.len()
        &&& match self.nodes@[i] {
            Kind::Leaf { first, count } => from[i] == first && to[i] == first + count,
            Kind::Branch { right } => {
                &&& i + 1 < right < self.nodes@.len()
                &&& from[i + 1] == from[i]
                &&& to[i + 1] == from[right as int]
                &&& to[right as int] == to[i]
            },
        }
    }

    pub open spec fn is_tree(&self) -> bool {
        &&& self.nodes@.len() < 0xffff_ffff
        &&& self.order@.len() < 0xffff_ffff
        &&& self.from@.len() == self.nodes@.len()
        &&& self.to@.len() == self.nodes@.len()
        &&& forall|i: int| 0 <= i < self.nodes@.len() ==> #[trigger] self.is_node(i)
        &&& self.nodes@.len() == 0 ==> self.order@.len() == 0
        &&& self.nodes@.len() > 0 ==> self.from@[0] == 0 && self.to@[0] == self.order@.len()
    }

    /// Whether the box at this place of the order is below a node
    pub open spec fn has(&self, node: int, at: int) -> bool {
        self.from@[node] <= at < self.to@[node]
    }

    pub open spec fn is_one(&self, node: u32) -> bool {
        node < self.nodes@.len()
    }

    /// Whether some node of a list has it
    pub open spec fn is_left(&self, stack: Seq<u32>, at: int) -> bool {
        exists|k: int| 0 <= k < stack.len() && self.has(#[trigger] stack[k] as int, at)
    }
}

/// What the searches ask about two trees. A box around others is no farther away than they are,
/// which is all that has to hold for the boxes
pub trait Gaps {
    /// The square of the distance between two triangles, by their places in the order
    spec fn gap(&self, x: int, y: int) -> u64;

    spec fn first(&self) -> Tree;

    spec fn second(&self) -> Tree;

    fn of_nodes(&self, i: u32, j: u32) -> (r: u64)
        requires
            self.first().is_one(i),
            self.second().is_one(j),
        ensures
            forall|x: int, y: int|
                self.first().has(i as int, x) && self.second().has(j as int, y) ==> r <= #[trigger] self.gap(x, y),
    ;

    fn of_boxes(&self, x: u32, y: u32) -> (r: u64)
        ensures
            r <= self.gap(x as int, y as int),
    ;

    fn of_triangles(&self, x: u32, y: u32) -> (r: u64)
        ensures
            r == self.gap(x as int, y as int),
    ;

    /// Which node of two branches is opened. Either will do
    fn is_first_larger(&self, i: u32, j: u32) -> bool;
}

pub open spec fn is_waiting(p: Tree, q: Tree, work: Seq<(u32, u32, u64)>, x: int, y: int) -> bool {
    exists|k: int| 0 <= k < work.len() && p.has((#[trigger] work[k]).0 as int, x) && q.has(work[k].1 as int, y)
}

/// `least_gap2`, with a budget of so many steps
///
/// What it returns is the least gap of all pairs, or the gap of a pair that is `enough`. A budget
/// that is used up is never an answer
pub fn least_gap<G: Gaps>(g: &G, p: &Tree, q: &Tree, enough: u64, budget: u64) -> (r: Result<u64, Limit>)
    requires
        g.first() == *p,
        g.second() == *q,
        p.is_tree(),
        q.is_tree(),
        p.nodes@.len() > 0,
        q.nodes@.len() > 0,
    ensures
        r matches Ok(best) ==> {
            ||| best <= enough
            ||| forall|x: int, y: int|
                0 <= x < p.order@.len() && 0 <= y < q.order@.len() ==> best <= #[trigger] g.gap(x, y)
        },
        r matches Ok(best) ==> best == u64::MAX || exists|x: int, y: int|
            0 <= x < p.order@.len() && 0 <= y < q.order@.len() && best == #[trigger] g.gap(x, y),
{
    let mut best = u64::MAX;
    let mut left = budget;
    let mut work: Vec<(u32, u32, u64)> = Vec::new();
    work.push((0, 0, g.of_nodes(0, 0)));
    proof {
        assert(p.is_node(0) && q.is_node(0));
        assert(work@[0].0 == 0);
    }
    while work.len() > 0
        invariant
            g.first() == *p,
            g.second() == *q,
            p.is_tree(),
            q.is_tree(),
            forall|k: int| 0 <= k < work@.len() ==> p.is_one((#[trigger] work@[k]).0) && q.is_one(work@[k].1),
            forall|k: int, x: int, y: int|
                0 <= k < work@.len() && p.has((#[trigger] work@[k]).0 as int, x) && q.has(work@[k].1 as int, y)
                    ==> work@[k].2 <= #[trigger] g.gap(x, y),
            forall|x: int, y: int|
                0 <= x < p.order@.len() && 0 <= y < q.order@.len() ==> best <= #[trigger] g.gap(x, y)
                    || is_waiting(*p, *q, work@, x, y),
            best == u64::MAX || exists|x: int, y: int|
                0 <= x < p.order@.len() && 0 <= y < q.order@.len() && best == #[trigger] g.gap(x, y),
        decreases left,
    {
        let ghost had = work@;
        let (i, j, near) = work.pop().unwrap();
        let ghost rest = work@;
        assert(had == rest.push((i, j, near)));
        assert(had[had.len() - 1] == (i, j, near));
        assert forall|x: int, y: int| is_waiting(*p, *q, had, x, y) implies is_waiting(*p, *q, rest, x, y) || (p.has(
            i as int,
            x,
        ) && q.has(j as int, y)) by {
            let k = choose|k: int| 0 <= k < had.len() && p.has((#[trigger] had[k]).0 as int, x) && q.has(had[k].1 as int, y);
            if k < rest.len() {
                assert(rest[k] == had[k]);
            }
        }
        assert forall|k: int| 0 <= k < rest.len() implies p.is_one((#[trigger] rest[k]).0) && q.is_one(rest[k].1) by {
            assert(had[k] == rest[k]);
        }
        assert forall|k: int, x: int, y: int|
            0 <= k < rest.len() && p.has((#[trigger] rest[k]).0 as int, x) && q.has(rest[k].1 as int, y) implies rest[k].2
            <= #[trigger] g.gap(x, y) by {
            assert(had[k] == rest[k]);
        }
        if left == 0 {
            return Err(Limit);
        }
        left -= 1;
        if near >= best {
            continue;
        }
        assert(p.is_node(i as int) && q.is_node(j as int));
        let (a, b) = (p.nodes[i as usize], q.nodes[j as usize]);
        let halves = match (a, b) {
            (Kind::Leaf { first, count }, Kind::Leaf { first: other, count: others }) => {
                let mut x = first;
                while x < first + count
                    invariant
                        g.first() == *p,
                        g.second() == *q,
                        first <= x <= first + count <= p.order@.len(),
                        first + count < 0xffff_ffff,
                        other + others <= q.order@.len() < 0xffff_ffff,
                        work@ == rest,
                        forall|s: int, t: int|
                            0 <= s < p.order@.len() && 0 <= t < q.order@.len() ==> best <= #[trigger] g.gap(s, t)
                                || is_waiting(*p, *q, rest, s, t) || (x <= s < first + count && other <= t < other
                                + others),
                        best == u64::MAX || exists|s: int, t: int|
                            0 <= s < p.order@.len() && 0 <= t < q.order@.len() && best == #[trigger] g.gap(s, t),
                    decreases first + count - x,
                {
                    let mut y = other;
                    while y < other + others
                        invariant
                            g.first() == *p,
                            g.second() == *q,
                            first <= x < first + count <= p.order@.len(),
                            other <= y <= other + others <= q.order@.len(),
                            other + others < 0xffff_ffff,
                            work@ == rest,
                            forall|s: int, t: int|
                                0 <= s < p.order@.len() && 0 <= t < q.order@.len() ==> best <= #[trigger] g.gap(s, t)
                                    || is_waiting(*p, *q, rest, s, t) || (x < s < first + count && other <= t < other
                                    + others) || (s == x && y <= t < other + others),
                            best == u64::MAX || exists|s: int, t: int|
                                0 <= s < p.order@.len() && 0 <= t < q.order@.len() && best == #[trigger] g.gap(s, t),
                        decreases other + others - y,
                    {
                        if g.of_boxes(x, y) >= best {
                            y += 1;
                            continue;
                        }
                        let own = g.of_triangles(x, y);
                        if own < best {
                            best = own;
                            assert(best == g.gap(x as int, y as int));
                        }
                        if best <= enough {
                            return Ok(best);
                        }
                        y += 1;
                    }
                    x += 1;
                }
                continue;
            },
            (Kind::Branch { right }, Kind::Leaf { .. }) => [(i + 1, j), (right, j)],
            (Kind::Leaf { .. }, Kind::Branch { right }) => [(i, j + 1), (i, right)],
            (Kind::Branch { right }, Kind::Branch { right: far }) => {
                if g.is_first_larger(i, j) {
                    [(i + 1, j), (right, j)]
                } else {
                    [(i, j + 1), (i, far)]
                }
            },
        };
        let (one, other) = (halves[0], halves[1]);
        proof {
            assert(p.is_node(one.0 as int) && q.is_node(one.1 as int));
            assert(p.is_node(other.0 as int) && q.is_node(other.1 as int));
            assert forall|x: int, y: int| p.has(i as int, x) && q.has(j as int, y) implies (p.has(one.0 as int, x)
                && q.has(one.1 as int, y)) || (p.has(other.0 as int, x) && q.has(other.1 as int, y)) by {}
        }
        let one = (one.0, one.1, g.of_nodes(one.0, one.1));
        let other = (other.0, other.1, g.of_nodes(other.0, other.1));
        if one.2 <= other.2 {
            work.push(other);
            work.push(one);
        } else {
            work.push(one);
            work.push(other);
        }
        proof {
            let n = rest.len() as int;
            assert(work@.len() == n + 2);
            assert forall|x: int, y: int| 0 <= x < p.order@.len() && 0 <= y < q.order@.len() implies best
                <= #[trigger] g.gap(x, y) || is_waiting(*p, *q, work@, x, y) by {
                if !(best <= g.gap(x, y)) {
                    if is_waiting(*p, *q, rest, x, y) {
                        let k = choose|k: int|
                            0 <= k < rest.len() && p.has((#[trigger] rest[k]).0 as int, x) && q.has(rest[k].1 as int, y);
                        assert(work@[k] == rest[k]);
                    } else {
                        assert(p.has(work@[n].0 as int, x) && q.has(work@[n].1 as int, y) || p.has(
                            work@[n + 1].0 as int,
                            x,
                        ) && q.has(work@[n + 1].1 as int, y));
                    }
                }
            }
            assert forall|k: int| 0 <= k < work@.len() implies p.is_one((#[trigger] work@[k]).0) && q.is_one(work@[k].1) by {
                if k < n {
                    assert(work@[k] == rest[k]);
                }
            }
            assert forall|k: int, x: int, y: int|
                0 <= k < work@.len() && p.has((#[trigger] work@[k]).0 as int, x) && q.has(work@[k].1 as int, y) implies
                work@[k].2 <= #[trigger] g.gap(x, y) by {
                if k < n {
                    assert(work@[k] == rest[k]);
                }
            }
        }
    }
    Ok(best)
}

/// What a search with one box asks
pub trait Probe {
    spec fn tree(&self) -> Tree;

    /// Whether the box at this place of the order meets the probe
    spec fn meets(&self, at: int) -> bool;

    /// Whether something below this node is no answer to who asks
    spec fn is_unwanted(&self, node: int) -> bool;

    /// `!node.bounds.touches(probe)`
    fn is_off(&self, node: u32) -> (r: bool)
        ensures
            r ==> forall|at: int| self.tree().has(node as int, at) ==> !#[trigger] self.meets(at),
    ;

    /// `skips`
    fn skips(&self, node: u32) -> (r: bool)
        ensures
            r ==> self.is_unwanted(node as int),
    ;

    fn touches(&self, at: u32) -> (r: bool)
        ensures
            r == self.meets(at as int),
    ;
}

/// `collect_few` with `skips` as in `collect_unless`. Gives places in the order in place of numbers
///
/// When it says that it has all, each box that meets the probe is there, but for those below a node
/// that was to be skipped. When it gives up, it says so
pub fn collect_few<P: Probe>(probe: &P, tree: &Tree, most: usize, steps: usize) -> (r: (bool, Vec<u32>))
    requires
        probe.tree() == *tree,
        tree.is_tree(),
    ensures
        r.0 ==> forall|at: int|
            0 <= at < tree.order@.len() && #[trigger] probe.meets(at) ==> r.1@.contains(at as u32) || exists|n: int|
                0 <= n < tree.nodes@.len() && tree.has(n, at) && #[trigger] probe.is_unwanted(n),
        forall|k: int| 0 <= k < r.1@.len() ==> probe.meets(#[trigger] r.1@[k] as int),
{
    let mut found: Vec<u32> = Vec::new();
    let mut stack: Vec<u32> = Vec::new();
    let mut left = steps;
    if tree.nodes.len() > 0 {
        stack.push(0);
        assert(tree.is_node(0));
        assert(stack@[0] == 0);
    }
    while stack.len() > 0
        invariant
            probe.tree() == *tree,
            tree.is_tree(),
            forall|k: int| 0 <= k < stack@.len() ==> tree.is_one(#[trigger] stack@[k]),
            forall|k: int| 0 <= k < found@.len() ==> probe.meets(#[trigger] found@[k] as int),
            forall|at: int|
                0 <= at < tree.order@.len() && #[trigger] probe.meets(at) ==> found@.contains(at as u32)
                    || tree.is_left(stack@, at) || exists|n: int|
                    0 <= n < tree.nodes@.len() && tree.has(n, at) && #[trigger] probe.is_unwanted(n),
        decreases left,
    {
        let ghost had = stack@;
        let i = stack.pop().unwrap();
        let ghost rest = stack@;
        assert(had == rest.push(i));
        assert(had[had.len() - 1] == i);
        assert(tree.is_node(i as int));
        assert forall|at: int| tree.is_left(had, at) implies tree.is_left(rest, at) || tree.has(i as int, at) by {
            let k = choose|k: int| 0 <= k < had.len() && tree.has(#[trigger] had[k] as int, at);
            if k < rest.len() {
                assert(rest[k] == had[k]);
            }
        }
        assert forall|k: int| 0 <= k < rest.len() implies tree.is_one(#[trigger] rest[k]) by {
            assert(had[k] == rest[k]);
        }
        if left == 0 {
            return (false, found);
        }
        left -= 1;
        if probe.is_off(i) || probe.skips(i) {
            continue;
        }
        match tree.nodes[i as usize] {
            Kind::Leaf { first, count } => {
                let ghost before = found@;
                let mut at = first;
                while at < first + count
                    invariant
                        probe.tree() == *tree,
                        first <= at <= first + count <= tree.order@.len() < 0xffff_ffff,
                        stack@ == rest,
                        forall|k: int| 0 <= k < found@.len() ==> probe.meets(#[trigger] found@[k] as int),
                        forall|x: int|
                            0 <= x < tree.order@.len() && #[trigger] probe.meets(x) ==> found@.contains(x as u32)
                                || tree.is_left(rest, x) || at <= x < first + count || exists|n: int|
                                0 <= n < tree.nodes@.len() && tree.has(n, x) && #[trigger] probe.is_unwanted(n),
                    decreases first + count - at,
                {
                    let ghost old = found@;
                    if probe.touches(at) {
                        found.push(at);
                        assert(found@[old.len() as int] == at);
                        assert forall|x: u32| old.contains(x) implies found@.contains(x) by {
                            let k = choose|k: int| 0 <= k < old.len() && old[k] == x;
                            assert(found@[k] == x);
                        }
                    }
                    at += 1;
                }
                if found.len() > most {
                    return (false, found);
                }
            },
            Kind::Branch { right } => {
                stack.push(right);
                stack.push(i + 1);
                proof {
                    let n = rest.len() as int;
                    assert(stack@[n] == right && stack@[n + 1] == i + 1);
                    assert(tree.is_node(right as int) && tree.is_node(i + 1));
                    assert forall|at: int| tree.is_left(rest, at) || tree.has(i as int, at) implies tree.is_left(
                        stack@,
                        at,
                    ) by {
                        if tree.is_left(rest, at) {
                            let k = choose|k: int| 0 <= k < rest.len() && tree.has(#[trigger] rest[k] as int, at);
                            assert(stack@[k] == rest[k]);
                        } else {
                            assert(tree.has(stack@[n] as int, at) || tree.has(stack@[n + 1] as int, at));
                        }
                    }
                }
            },
        }
    }
    (true, found)
}

/// What a search for pairs within one tree asks
pub trait Pairs {
    spec fn tree(&self) -> Tree;

    spec fn meets(&self, x: int, y: int) -> bool;

    spec fn holds(&self, x: int, y: int) -> bool;

    spec fn is_unwanted(&self, i: int, j: int) -> bool;

    fn is_off(&self, i: u32, j: u32) -> (r: bool)
        ensures
            r ==> forall|x: int, y: int|
                self.tree().has(i as int, x) && self.tree().has(j as int, y) ==> !#[trigger] self.meets(x, y),
    ;

    fn is_off_node(&self, x: u32, j: u32) -> (r: bool)
        ensures
            r ==> forall|y: int| self.tree().has(j as int, y) ==> !#[trigger] self.meets(x as int, y),
    ;

    fn skips(&self, i: u32, j: u32) -> (r: bool)
        ensures
            r ==> self.is_unwanted(i as int, j as int),
    ;

    fn touches(&self, x: u32, y: u32) -> (r: bool)
        ensures
            r == self.meets(x as int, y as int),
    ;

    fn is_held(&self, x: u32, y: u32) -> (r: Result<bool, Limit>)
        ensures
            r matches Ok(b) ==> b == self.holds(x as int, y as int),
    ;

    fn is_first_larger(&self, i: u32, j: u32) -> bool;
}

/// Whether two places in the order are left to two nodes. Of a node with itself, each pair counts
/// once, the lower place first
pub open spec fn has_two(t: Tree, i: int, j: int, x: int, y: int) -> bool {
    t.has(i, x) && t.has(j, y) && (i == j ==> x < y)
}

pub open spec fn is_due(t: Tree, work: Seq<(u32, u32)>, x: int, y: int) -> bool {
    exists|k: int| 0 <= k < work.len() && has_two(t, (#[trigger] work[k]).0 as int, work[k].1 as int, x, y)
}

pub open spec fn is_left_out<P: Pairs>(all: &P, x: int, y: int) -> bool {
    exists|i: int, j: int|
        0 <= i < all.tree().nodes@.len() && 0 <= j < all.tree().nodes@.len() && all.tree().has(i, x) && all.tree().has(j, y)
            && #[trigger] all.is_unwanted(i, j)
}

/// `any_meeting_unless`. When it says no, `holds` is false for each two boxes that meet, but for
/// those of two nodes that were to be skipped
pub fn any_meeting_unless<P: Pairs>(all: &P, tree: &Tree, budget: u64) -> (r: Result<bool, Limit>)
    requires
        all.tree() == *tree,
        tree.is_tree(),
    ensures
        r matches Ok(false) ==> forall|x: int, y: int|
            0 <= x < y < tree.order@.len() && #[trigger] all.meets(x, y) ==> !all.holds(x, y) || is_left_out(all, x, y),
        r matches Ok(true) ==> exists|x: int, y: int| #[trigger] all.meets(x, y) && all.holds(x, y),
{
    if tree.nodes.len() == 0 {
        return Ok(false);
    }
    let mut left = budget;
    let mut work: Vec<(u32, u32)> = Vec::new();
    work.push((0, 0));
    proof {
        assert(tree.is_node(0));
        assert(work@[0].0 == 0);
    }
    while work.len() > 0
        invariant
            all.tree() == *tree,
            tree.is_tree(),
            forall|k: int| 0 <= k < work@.len() ==> tree.is_one((#[trigger] work@[k]).0) && tree.is_one(work@[k].1),
            forall|x: int, y: int|
                0 <= x < y < tree.order@.len() && #[trigger] all.meets(x, y) ==> !all.holds(x, y) || is_left_out(
                    all,
                    x,
                    y,
                ) || is_due(*tree, work@, x, y),
        decreases left,
    {
        let ghost had = work@;
        let (i, j) = work.pop().unwrap();
        let ghost rest = work@;
        assert(had == rest.push((i, j)));
        assert(had[had.len() - 1] == (i, j));
        assert forall|x: int, y: int| is_due(*tree, had, x, y) implies is_due(*tree, rest, x, y) || has_two(
            *tree,
            i as int,
            j as int,
            x,
            y,
        ) by {
            let k = choose|k: int|
                0 <= k < had.len() && has_two(*tree, (#[trigger] had[k]).0 as int, had[k].1 as int, x, y);
            if k < rest.len() {
                assert(rest[k] == had[k]);
            }
        }
        assert forall|k: int| 0 <= k < rest.len() implies tree.is_one((#[trigger] rest[k]).0) && tree.is_one(
            rest[k].1,
        ) by {
            assert(had[k] == rest[k]);
        }
        if left == 0 {
            return Err(Limit);
        }
        left -= 1;
        if (i != j && all.is_off(i, j)) || all.skips(i, j) {
            continue;
        }
        assert(tree.is_node(i as int) && tree.is_node(j as int));
        let (a, b) = (tree.nodes[i as usize], tree.nodes[j as usize]);
        match (a, b) {
            (Kind::Leaf { first, count }, Kind::Leaf { first: other, count: others }) => {
                let mut x = first;
                while x < first + count
                    invariant
                        all.tree() == *tree,
                        tree.is_tree(),
                        tree.is_one(j),
                        i == j ==> first == other && count == others,
                        tree.from@[j as int] == other && tree.to@[j as int] == other + others,
                        first <= x <= first + count <= tree.order@.len() < 0xffff_ffff,
                        other + others <= tree.order@.len(),
                        work@ == rest,
                        forall|s: int, t: int|
                            0 <= s < t < tree.order@.len() && #[trigger] all.meets(s, t) ==> !all.holds(s, t)
                                || is_left_out(all, s, t) || is_due(*tree, rest, s, t) || (x <= s < first + count
                                && other <= t < other + others),
                    decreases first + count - x,
                {
                    if all.is_off_node(x, j) {
                        x += 1;
                        continue;
                    }
                    let mut y = if i == j { x + 1 } else { other };
                    while y < other + others
                        invariant
                            all.tree() == *tree,
                            i == j ==> first == other && count == others,
                            first <= x < first + count <= tree.order@.len() < 0xffff_ffff,
                            other <= y <= other + others <= tree.order@.len(),
                            work@ == rest,
                            forall|s: int, t: int|
                                0 <= s < t < tree.order@.len() && #[trigger] all.meets(s, t) ==> !all.holds(s, t)
                                    || is_left_out(all, s, t) || is_due(*tree, rest, s, t) || (x < s < first + count
                                    && other <= t < other + others) || (s == x && y <= t < other + others),
                        decreases other + others - y,
                    {
                        if all.touches(x, y) && all.is_held(x, y)? {
                            return Ok(true);
                        }
                        y += 1;
                    }
                    x += 1;
                }
                continue;
            },
            (Kind::Branch { right }, Kind::Branch { right: far }) => {
                if i == j {
                    work.push((right, right));
                    work.push((i + 1, right));
                    work.push((i + 1, i + 1));
                } else if all.is_first_larger(i, j) {
                    work.push((right, j));
                    work.push((i + 1, j));
                } else {
                    work.push((i, far));
                    work.push((i, j + 1));
                }
            },
            (Kind::Branch { right }, Kind::Leaf { .. }) => {
                work.push((right, j));
                work.push((i + 1, j));
            },
            (Kind::Leaf { .. }, Kind::Branch { right }) => {
                work.push((i, right));
                work.push((i, j + 1));
            },
        }
        proof {
            let n = rest.len() as int;
            assert forall|k: int| 0 <= k < work@.len() implies tree.is_one((#[trigger] work@[k]).0) && tree.is_one(
                work@[k].1,
            ) by {
                if k < n {
                    assert(work@[k] == rest[k]);
                }
            }
            assert forall|x: int, y: int|
                0 <= x < y < tree.order@.len() && #[trigger] all.meets(x, y) implies !all.holds(x, y) || is_left_out(
                all,
                x,
                y,
            ) || is_due(*tree, work@, x, y) by {
                if is_due(*tree, rest, x, y) {
                    let k = choose|k: int|
                        0 <= k < rest.len() && has_two(*tree, (#[trigger] rest[k]).0 as int, rest[k].1 as int, x, y);
                    assert(work@[k] == rest[k]);
                } else if has_two(*tree, i as int, j as int, x, y) {
                    let w = work@;
                    if i == j {
                        assert(has_two(*tree, w[n].0 as int, w[n].1 as int, x, y) || has_two(
                            *tree,
                            w[n + 1].0 as int,
                            w[n + 1].1 as int,
                            x,
                            y,
                        ) || has_two(*tree, w[n + 2].0 as int, w[n + 2].1 as int, x, y));
                    } else {
                        assert(has_two(*tree, w[n].0 as int, w[n].1 as int, x, y) || has_two(
                            *tree,
                            w[n + 1].0 as int,
                            w[n + 1].1 as int,
                            x,
                            y,
                        ));
                    }
                }
            }
        }
    }
    Ok(false)
}

} // verus!
