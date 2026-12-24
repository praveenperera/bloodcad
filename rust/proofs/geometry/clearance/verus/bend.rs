//! How far a place of a moving part can leave the straight way that it is on
//!
//! A model of `Frame::bend` in `kernel/src/motion/leg.rs`, over real numbers. The proof is that
//! what it adds up is never less than how fast the velocity of any place of the box changes, at any
//! moment of the time of the frame, for any number of moves one after the other, around any axes
use vstd::prelude::*;

verus! {

pub struct V {
    pub x: real,
    pub y: real,
    pub z: real,
}

pub open spec fn add(a: V, b: V) -> V {
    V { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z }
}

pub open spec fn sub(a: V, b: V) -> V {
    V { x: a.x - b.x, y: a.y - b.y, z: a.z - b.z }
}

pub open spec fn times(a: V, k: real) -> V {
    V { x: a.x * k, y: a.y * k, z: a.z * k }
}

pub open spec fn dot(a: V, b: V) -> real {
    a.x * b.x + a.y * b.y + a.z * b.z
}

pub open spec fn cross(a: V, b: V) -> V {
    V {
        x: a.y * b.z - a.z * b.y,
        y: a.z * b.x - a.x * b.z,
        z: a.x * b.y - a.y * b.x,
    }
}

/// Whether a vector is no longer than this
pub open spec fn within(a: V, far: real) -> bool {
    far >= 0real && dot(a, a) <= far * far
}

/// A turn, as the three directions that it takes x, y and z to
pub struct Turn {
    pub x: V,
    pub y: V,
    pub z: V,
}

pub open spec fn turned(t: Turn, a: V) -> V {
    add(add(times(t.x, a.x), times(t.y, a.y)), times(t.z, a.z))
}

/// Whether it keeps all lengths
pub open spec fn is_rigid(t: Turn) -> bool {
    &&& dot(t.x, t.x) == 1real
    &&& dot(t.y, t.y) == 1real
    &&& dot(t.z, t.z) == 1real
    &&& dot(t.x, t.y) == 0real
    &&& dot(t.x, t.z) == 0real
    &&& dot(t.y, t.z) == 0real
}

/// One move of the part, as `Link`: a turn with `spin` around `center`, or a slide
pub struct Link {
    pub spin: V,
    pub center: V,
    pub slide: V,
}

/// What `bend` measures of a link. Each may be more than the length that it stands for, so numbers
/// that are rounded up do too
pub struct Size {
    /// Of the spin
    pub rate: real,
    /// How fast the middle of the box goes around the axis in the middle of the time
    pub fast: real,
    /// Of the slide
    pub slide: real,
}

/// The two sums of the loop in `bend`: the most speed so far, and the most that it changes
pub struct Sums {
    pub speed: real,
    pub turn: real,
}

pub open spec fn next(s: Sums, l: Size, around: real, half: real) -> Sums {
    if l.rate > 0real {
        let speed = s.speed + l.slide + l.fast + l.rate * (around + s.speed * half);
        Sums { speed, turn: s.turn + l.rate * (speed + s.speed) }
    } else {
        Sums { speed: s.speed + l.slide, turn: s.turn }
    }
}

pub open spec fn sums(sizes: Seq<Size>, count: nat, around: real, half: real) -> Sums
    decreases count,
{
    if count == 0 {
        Sums { speed: 0real, turn: 0real }
    } else {
        next(sums(sizes, (count - 1) as nat, around, half), sizes[count - 1], around, half)
    }
}

/// How a place moves: where it is at a moment, its velocity, and how that changes
pub struct Way {
    pub at: spec_fn(real) -> V,
    pub speed: spec_fn(real) -> V,
    pub pull: spec_fn(real) -> V,
}

/// The rules for a place on a body that turns around an axis or slides, while it moves on that body
pub open spec fn follows(before: Way, after: Way, l: Link, turn: Turn, t: real) -> bool {
    let off = sub((before.at)(t), l.center);
    let v = (before.speed)(t);
    &&& (after.speed)(t) == add(turned(turn, add(cross(l.spin, off), v)), l.slide)
    &&& (after.pull)(t) == turned(
        turn,
        add(add(cross(l.spin, cross(l.spin, off)), times(cross(l.spin, v), 2real)), (before.pull)(t)),
    )
}

/// Whether a place is never faster than this during the time
pub open spec fn is_never_faster(w: Way, most: real, half: real) -> bool {
    forall|t: real| -half <= t <= half ==> #[trigger] within((w.speed)(t), most)
}

/// Whether it is never farther than this from where it is in the middle of the time
pub open spec fn stays_within(w: Way, far: real, half: real) -> bool {
    forall|t: real| -half <= t <= half ==> within(sub(#[trigger] (w.at)(t), (w.at)(0real)), far)
}

/// A place whose speed is never more than `most` is never farther than `most` times the time from
/// where it was. This is the mean value theorem, which the proof is given and does not show
pub open spec fn goes_no_farther(w: Way, half: real) -> bool {
    forall|most: real| #[trigger] is_never_faster(w, most, half) ==> stays_within(w, most * half, half)
}

proof fn squares_keep_order(a: real, b: real)
    requires
        b >= 0real,
        a * a <= b * b,
    ensures
        a <= b,
{
    if a > b {
        assert(a * a > b * b) by (nonlinear_arith)
            requires
                a > b,
                b >= 0real,
        ;
    }
}

proof fn square_of_difference(a: real, b: real)
    ensures
        (a - b) * (a - b) == a * a + b * b - 2real * (a * b),
{
    assert((a - b) * (a - b) == a * a + b * b - 2real * (a * b)) by (nonlinear_arith);
}

proof fn sum_times(a: real, b: real, c: real, k: real)
    ensures
        (a + b + c) * k == a * k + b * k + c * k,
        k * (a + b + c) == k * a + k * b + k * c,
{
    assert((a + b + c) * k == a * k + b * k + c * k) by (nonlinear_arith);
    assert(k * (a + b + c) == k * a + k * b + k * c) by (nonlinear_arith);
}

proof fn lagrange(a: V, b: V)
    ensures
        dot(cross(a, b), cross(a, b)) + dot(a, b) * dot(a, b) == dot(a, a) * dot(b, b),
{
    let (p, q, r, s, t, u) = (a.x, a.y, a.z, b.x, b.y, b.z);
    square_of_difference(q * u, r * t);
    square_of_difference(r * s, p * u);
    square_of_difference(p * t, q * s);
    square_of_three(p * s, q * t, r * u);
    mixed(q, u, r, t);
    mixed(r, s, p, u);
    mixed(p, t, q, s);
    mixed(p, s, q, t);
    mixed(q, t, r, u);
    mixed(r, u, p, s);
    mixed(r, t, r, t);
    mixed(p, u, p, u);
    mixed(q, s, q, s);
    // the mixed products of both sides are the same ones
    assert((q * u) * (r * t) == (q * t) * (r * u)) by (nonlinear_arith);
    assert((r * s) * (p * u) == (p * s) * (r * u)) by (nonlinear_arith);
    assert((p * t) * (q * s) == (p * s) * (q * t)) by (nonlinear_arith);
    let (x, y, z) = (s * s, t * t, u * u);
    sum_times(p * p, q * q, r * r, x + y + z);
    sum_times(x, y, z, p * p);
    sum_times(x, y, z, q * q);
    sum_times(x, y, z, r * r);
}

proof fn square(a: real)
    ensures
        a * a >= 0real,
{
    assert(a * a >= 0real) by (nonlinear_arith);
}

proof fn product_of_bounds(p: real, q: real, s: real, t: real)
    requires
        0real <= p <= s * s,
        0real <= q <= t * t,
    ensures
        p * q <= (s * t) * (s * t),
{
    assert(p * q <= (s * s) * q) by (nonlinear_arith)
        requires
            p <= s * s,
            q >= 0real,
    ;
    square(s);
    assert((s * s) * q <= (s * s) * (t * t)) by (nonlinear_arith)
        requires
            q <= t * t,
            s * s >= 0real,
    ;
    assert((s * s) * (t * t) == (s * t) * (s * t)) by (nonlinear_arith);
}

proof fn lengths(a: V)
    ensures
        dot(a, a) >= 0real,
{
    square(a.x);
    square(a.y);
    square(a.z);
}

proof fn cross_within(a: V, b: V, s: real, t: real)
    requires
        within(a, s),
        within(b, t),
    ensures
        within(cross(a, b), s * t),
{
    lagrange(a, b);
    lengths(a);
    lengths(b);
    square(dot(a, b));
    product_of_bounds(dot(a, a), dot(b, b), s, t);
    assert(s * t >= 0real) by (nonlinear_arith)
        requires
            s >= 0real,
            t >= 0real,
    ;
}

proof fn sum_within(a: V, b: V, s: real, t: real)
    requires
        within(a, s),
        within(b, t),
    ensures
        within(add(a, b), s + t),
{
    lagrange(a, b);
    lengths(a);
    lengths(b);
    lengths(cross(a, b));
    product_of_bounds(dot(a, a), dot(b, b), s, t);
    assert(s * t >= 0real) by (nonlinear_arith)
        requires
            s >= 0real,
            t >= 0real,
    ;
    squares_keep_order(dot(a, b), s * t);
    let c = add(a, b);
    let (p, q, r, x, y, z) = (a.x, a.y, a.z, b.x, b.y, b.z);
    assert((p + x) * (p + x) + (q + y) * (q + y) + (r + z) * (r + z) == (p * p + q * q + r * r) + (x
        * x + y * y + z * z) + 2real * (p * x + q * y + r * z)) by (nonlinear_arith);
    assert((s + t) * (s + t) == s * s + t * t + 2real * (s * t)) by (nonlinear_arith);
}

proof fn wider(a: V, s: real, t: real)
    requires
        within(a, s),
        s <= t,
    ensures
        within(a, t),
{
    assert(s * s <= t * t) by (nonlinear_arith)
        requires
            0real <= s <= t,
    ;
}

proof fn double_within(a: V, s: real)
    requires
        within(a, s),
    ensures
        within(times(a, 2real), 2real * s),
{
    sum_within(a, a, s, s);
    assert(add(a, a) == times(a, 2real));
}

proof fn square_of_three(a: real, b: real, c: real)
    ensures
        (a + b + c) * (a + b + c) == a * a + b * b + c * c + 2real * (a * b) + 2real * (a * c)
            + 2real * (b * c),
{
    assert((a + b + c) * (a + b + c) == a * a + b * b + c * c + 2real * (a * b) + 2real * (a * c)
        + 2real * (b * c)) by (nonlinear_arith);
}

proof fn mixed(p: real, a: real, q: real, b: real)
    ensures
        (p * a) * (p * a) == (p * p) * (a * a),
        (p * a) * (q * b) == (p * q) * (a * b),
{
    assert((p * a) * (p * a) == (p * p) * (a * a)) by (nonlinear_arith);
    assert((p * a) * (q * b) == (p * q) * (a * b)) by (nonlinear_arith);
}

/// A turn keeps lengths
proof fn turns_keep_lengths(t: Turn, a: V)
    requires
        is_rigid(t),
    ensures
        dot(turned(t, a), turned(t, a)) == dot(a, a),
{
    square_of_three(t.x.x * a.x, t.y.x * a.y, t.z.x * a.z);
    square_of_three(t.x.y * a.x, t.y.y * a.y, t.z.y * a.z);
    square_of_three(t.x.z * a.x, t.y.z * a.y, t.z.z * a.z);
    let (i, j, k) = (a.x * a.x, a.y * a.y, a.z * a.z);
    let (l, m, n) = (a.x * a.y, a.x * a.z, a.y * a.z);
    mixed(t.x.x, a.x, t.y.x, a.y);
    mixed(t.x.y, a.x, t.y.y, a.y);
    mixed(t.x.z, a.x, t.y.z, a.y);
    mixed(t.y.x, a.y, t.z.x, a.z);
    mixed(t.y.y, a.y, t.z.y, a.z);
    mixed(t.y.z, a.y, t.z.z, a.z);
    mixed(t.z.x, a.z, t.x.x, a.x);
    mixed(t.z.y, a.z, t.x.y, a.x);
    mixed(t.z.z, a.z, t.x.z, a.x);
    mixed(t.x.x, a.x, t.z.x, a.z);
    mixed(t.x.y, a.x, t.z.y, a.z);
    mixed(t.x.z, a.x, t.z.z, a.z);
    assert(dot(turned(t, a), turned(t, a)) == dot(t.x, t.x) * i + dot(t.y, t.y) * j + dot(t.z, t.z)
        * k + 2real * (dot(t.x, t.y) * l) + 2real * (dot(t.x, t.z) * m) + 2real * (dot(t.y, t.z)
        * n)) by {
        let f = |a: real, b: real, c: real, k: real| (a + b + c) * k == a * k + b * k + c * k;
        assert forall|a: real, b: real, c: real, k: real| #[trigger] f(a, b, c, k) by {
            assert((a + b + c) * k == a * k + b * k + c * k) by (nonlinear_arith);
        }
        assert(f(t.x.x * t.x.x, t.x.y * t.x.y, t.x.z * t.x.z, i));
        assert(f(t.y.x * t.y.x, t.y.y * t.y.y, t.y.z * t.y.z, j));
        assert(f(t.z.x * t.z.x, t.z.y * t.z.y, t.z.z * t.z.z, k));
        assert(f(t.x.x * t.y.x, t.x.y * t.y.y, t.x.z * t.y.z, l));
        assert(f(t.x.x * t.z.x, t.x.y * t.z.y, t.x.z * t.z.z, m));
        assert(f(t.y.x * t.z.x, t.y.y * t.z.y, t.y.z * t.z.z, n));
    }
}

/// A place of a part with moves that come one after the other
pub struct Ride {
    pub links: Seq<Link>,
    pub sizes: Seq<Size>,
    /// How the place moves after so many links. Before the first one it stands still
    pub ways: Seq<Way>,
    /// Where the middle of its box is then, in the middle of the time
    pub middles: Seq<V>,
    /// How far each link has turned at a moment
    pub turns: Seq<spec_fn(real) -> Turn>,
    pub around: real,
    pub half: real,
}

pub open spec fn has_size(l: Link, s: Size, middle: V) -> bool {
    &&& within(l.spin, s.rate)
    &&& within(cross(sub(middle, l.center), l.spin), s.fast)
    &&& within(l.slide, s.slide)
}

pub open spec fn is_ride(r: Ride) -> bool {
    &&& r.around >= 0real && r.half >= 0real
    &&& r.links.len() == r.sizes.len() == r.turns.len()
    &&& r.ways.len() == r.middles.len() == r.links.len() + 1
    &&& forall|t: real| (#[trigger] (r.ways[0].speed)(t)) == V { x: 0real, y: 0real, z: 0real }
    &&& forall|t: real| (#[trigger] (r.ways[0].pull)(t)) == V { x: 0real, y: 0real, z: 0real }
    &&& forall|i: int, t: real|
        0 <= i < r.links.len() && -r.half <= t <= r.half ==> is_rigid(#[trigger] (r.turns[i])(t))
            && follows(r.ways[i], r.ways[i + 1], r.links[i], (r.turns[i])(t), t)
    &&& forall|i: int| 0 <= i < r.links.len() ==> #[trigger] has_size(r.links[i], r.sizes[i], r.middles[i])
    // the box is as large as `around` tells, and moves as one piece
    &&& forall|i: int| 0 <= i < r.ways.len() ==> #[trigger] within(sub((r.ways[i].at)(0real), r.middles[i]), r.around)
    &&& forall|i: int| 0 <= i < r.ways.len() ==> goes_no_farther(#[trigger] r.ways[i], r.half)
}

proof fn sums_are_positive(r: Ride, count: nat)
    requires
        is_ride(r),
        count <= r.links.len(),
    ensures
        sums(r.sizes, count, r.around, r.half).speed >= 0real,
        sums(r.sizes, count, r.around, r.half).turn >= 0real,
    decreases count,
{
    if count > 0 {
        let i = count - 1;
        sums_are_positive(r, i as nat);
        let s = sums(r.sizes, i as nat, r.around, r.half);
        let l = r.sizes[i];
        assert(has_size(r.links[i], l, r.middles[i]));
        assert(s.speed * r.half >= 0real) by (nonlinear_arith)
            requires
                s.speed >= 0real,
                r.half >= 0real,
        ;
        let room = r.around + s.speed * r.half;
        assert(l.rate * room >= 0real) by (nonlinear_arith)
            requires
                l.rate >= 0real,
                room >= 0real,
        ;
        let speed = s.speed + l.slide + l.fast + l.rate * room;
        assert(l.rate * (speed + s.speed) >= 0real) by (nonlinear_arith)
            requires
                l.rate >= 0real,
                speed + s.speed >= 0real,
        ;
    }
}

/// How fast a turn takes the place around its axis, at any moment
proof fn around_the_axis(w: V, off: V, middle: V, stray: V, moved: V, l: Size, around: real, gone: real)
    requires
        within(w, l.rate),
        within(cross(middle, w), l.fast),
        within(stray, around),
        within(moved, gone),
        off == add(add(middle, stray), moved),
    ensures
        within(cross(w, off), l.fast + l.rate * (around + gone)),
{
    // seen from the axis: the middle of the box, from there to the place, and what that moved since
    let back = cross(w, middle);
    let there = cross(middle, w);
    assert(dot(back, back) == dot(there, there)) by {
        assert(back.x == -there.x && back.y == -there.y && back.z == -there.z);
        assert((-there.x) * (-there.x) == there.x * there.x) by (nonlinear_arith);
        assert((-there.y) * (-there.y) == there.y * there.y) by (nonlinear_arith);
        assert((-there.z) * (-there.z) == there.z * there.z) by (nonlinear_arith);
    }
    cross_within(w, stray, l.rate, around);
    cross_within(w, moved, l.rate, gone);
    sum_within(back, cross(w, stray), l.fast, l.rate * around);
    sum_within(add(back, cross(w, stray)), cross(w, moved), l.fast + l.rate * around, l.rate * gone);
    assert(add(add(back, cross(w, stray)), cross(w, moved)) == cross(w, off)) by {
        let g = |a: real, x: real, y: real, z: real| a * (x + y + z) == a * x + a * y + a * z;
        assert forall|a: real, x: real, y: real, z: real| #[trigger] g(a, x, y, z) by {
            assert(a * (x + y + z) == a * x + a * y + a * z) by (nonlinear_arith);
        }
        assert(g(w.x, middle.y, stray.y, moved.y) && g(w.x, middle.z, stray.z, moved.z));
        assert(g(w.y, middle.x, stray.x, moved.x) && g(w.y, middle.z, stray.z, moved.z));
        assert(g(w.z, middle.x, stray.x, moved.x) && g(w.z, middle.y, stray.y, moved.y));
    }
    assert(l.rate * around + l.rate * gone == l.rate * (around + gone)) by (nonlinear_arith);
}

/// At every moment, the place is no faster than the first sum tells, and its velocity changes no
/// faster than the second one
pub proof fn no_place_bends_more(r: Ride, count: nat, t: real)
    requires
        is_ride(r),
        count <= r.links.len(),
        -r.half <= t <= r.half,
    ensures
        within((r.ways[count as int].speed)(t), sums(r.sizes, count, r.around, r.half).speed),
        within((r.ways[count as int].pull)(t), sums(r.sizes, count, r.around, r.half).turn),
    decreases count,
{
    if count == 0 {
        assert(dot(V { x: 0real, y: 0real, z: 0real }, V { x: 0real, y: 0real, z: 0real }) == 0real);
        assert(0real * 0real == 0real);
        return;
    }
    let i = count - 1;
    let s = sums(r.sizes, i as nat, r.around, r.half);
    let (before, after) = (r.ways[i], r.ways[i + 1]);
    let (link, l) = (r.links[i], r.sizes[i]);
    let turn = (r.turns[i])(t);
    assert forall|u: real| -r.half <= u <= r.half implies #[trigger] within((before.speed)(u), s.speed) by {
        no_place_bends_more(r, i as nat, u);
    }
    no_place_bends_more(r, i as nat, t);
    sums_are_positive(r, i as nat);
    assert(has_size(link, l, r.middles[i]));
    assert(goes_no_farther(before, r.half));
    assert(is_never_faster(before, s.speed, r.half));
    assert(stays_within(before, s.speed * r.half, r.half));
    assert(is_rigid(turn) && follows(before, after, link, turn, t));
    let gone = s.speed * r.half;
    assert(within(sub((before.at)(t), (before.at)(0real)), gone));
    let off = sub((before.at)(t), link.center);
    let v = (before.speed)(t);
    let middle = sub(r.middles[i], link.center);
    let stray = sub((before.at)(0real), r.middles[i]);
    let moved = sub((before.at)(t), (before.at)(0real));
    assert(within(stray, r.around));
    assert(off == add(add(middle, stray), moved));
    around_the_axis(link.spin, off, middle, stray, moved, l, r.around, gone);
    let fast = l.fast + l.rate * (r.around + gone);
    let own = cross(link.spin, off);

    // the speed
    sum_within(own, v, fast, s.speed);
    turns_keep_lengths(turn, add(own, v));
    sum_within(turned(turn, add(own, v)), link.slide, fast + s.speed, l.slide);

    // and how it changes
    cross_within(link.spin, own, l.rate, fast);
    cross_within(link.spin, v, l.rate, s.speed);
    double_within(cross(link.spin, v), l.rate * s.speed);
    let (inward, across) = (cross(link.spin, own), times(cross(link.spin, v), 2real));
    sum_within(inward, across, l.rate * fast, 2real * (l.rate * s.speed));
    let most = l.rate * fast + 2real * (l.rate * s.speed);
    sum_within(add(inward, across), (before.pull)(t), most, s.turn);
    turns_keep_lengths(turn, add(add(inward, across), (before.pull)(t)));
    let now = sums(r.sizes, count, r.around, r.half);
    assert(now == next(s, l, r.around, r.half));
    if l.rate > 0real {
        assert(now.speed == fast + s.speed + l.slide);
        assert(l.rate * (now.speed + s.speed) == l.rate * fast + 2real * (l.rate * s.speed) + l.rate
            * l.slide) by (nonlinear_arith)
            requires
                now.speed == fast + s.speed + l.slide,
        ;
        assert(l.rate * l.slide >= 0real) by (nonlinear_arith)
            requires
                l.rate >= 0real,
                l.slide >= 0real,
        ;
        wider((after.pull)(t), most + s.turn, now.turn);
    } else {
        // a link that only slides. It has no spin, so nothing goes around it
        assert(l.rate == 0real);
        assert(l.rate * fast == 0real && l.rate * s.speed == 0real) by (nonlinear_arith)
            requires
                l.rate == 0real,
        ;
        let zero = link.spin;
        assert(dot(zero, zero) <= 0real) by (nonlinear_arith)
            requires
                dot(zero, zero) <= l.rate * l.rate,
                l.rate == 0real,
        ;
        square(zero.x);
        square(zero.y);
        square(zero.z);
        nothing(zero.x);
        nothing(zero.y);
        nothing(zero.z);
        assert(own == V { x: 0real, y: 0real, z: 0real }) by {
            assert(zero.x == 0real && zero.y == 0real && zero.z == 0real);
            assert(own.x == 0real * off.z - 0real * off.y);
        }
        assert(add(own, v) == v);
        turns_keep_lengths(turn, v);
        sum_within(turned(turn, v), link.slide, s.speed, l.slide);
    }
}

proof fn nothing(a: real)
    ensures
        a * a <= 0real ==> a == 0real,
{
    if a != 0real {
        assert(a * a > 0real) by (nonlinear_arith)
            requires
                a != 0real,
        ;
    }
}

} // verus!
