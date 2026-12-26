//! What a yes of the checker means, and the geometry behind it, over the real numbers
//!
//! Only Verus reads this file. To trust a yes, read the part up to the first proof: it has all words
//! of the claims. Nothing in it speaks of certificates

use vstd::prelude::*;

verus! {

/// A place in space, in mm
pub struct Place {
    pub x: real,
    pub y: real,
    pub z: real,
}

/// A triangle, by its corners. It may be flat, and which way it faces does not matter
pub struct Facet {
    pub a: Place,
    pub b: Place,
    pub c: Place,
}

/// The place on the straight way from `p` to `q` after a part `s` of it
pub open spec fn between(p: Place, q: Place, s: real) -> Place {
    Place { x: p.x + s * (q.x - p.x), y: p.y + s * (q.y - p.y), z: p.z + s * (q.z - p.z) }
}

/// The square of the distance
pub open spec fn far2(p: Place, q: Place) -> real {
    (q.x - p.x) * (q.x - p.x) + (q.y - p.y) * (q.y - p.y) + (q.z - p.z) * (q.z - p.z)
}

pub open spec fn plus(p: Place, q: Place) -> Place {
    Place { x: p.x + q.x, y: p.y + q.y, z: p.z + q.z }
}

/// `p` is so far along the one side and the other side of a triangle
pub open spec fn lies(p: Place, t: Facet, u: real, v: real) -> bool {
    &&& 0real <= u && 0real <= v && u + v <= 1real
    &&& p.x == t.a.x + u * (t.b.x - t.a.x) + v * (t.c.x - t.a.x)
    &&& p.y == t.a.y + u * (t.b.y - t.a.y) + v * (t.c.y - t.a.y)
    &&& p.z == t.a.z + u * (t.b.z - t.a.z) + v * (t.c.z - t.a.z)
}

/// The triangle holds this place, inside or on its rim
pub open spec fn on_facet(p: Place, t: Facet) -> bool {
    exists|u: real, v: real| #[trigger] lies(p, t, u, v)
}

/// A skin is any list of triangles
pub open spec fn on_skin(p: Place, skin: Seq<Facet>) -> bool {
    exists|i: int| 0 <= i < skin.len() && on_facet(p, #[trigger] skin[i])
}

/// No place of the straight way from `p` to `q` is on the skin
pub open spec fn is_open(p: Place, q: Place, skin: Seq<Facet>) -> bool {
    forall|s: real| 0real <= s <= 1real ==> !on_skin(#[trigger] between(p, q, s), skin)
}

/// A way of straight pieces that never touches the skin
pub open spec fn is_way(way: Seq<Place>, skin: Seq<Facet>) -> bool {
    &&& way.len() > 0
    &&& !on_skin(way[0], skin)
    &&& forall|i: int| 0 <= i < way.len() - 1 ==> is_open(#[trigger] way[i], way[i + 1], skin)
}

/// Higher than all of the skin
pub open spec fn is_above(p: Place, skin: Seq<Facet>) -> bool {
    forall|q: Place| #[trigger] on_skin(q, skin) ==> q.z < p.z
}

pub open spec fn gets_out(p: Place, skin: Seq<Facet>) -> bool {
    exists|way: Seq<Place>| #[trigger] is_way(way, skin) && way[0] == p && is_above(way.last(), skin)
}

/// The body of a skin: the skin, and every place from which no way leads above it without touching it. A hollow without an
/// opening counts as a part of the body
pub open spec fn in_body(p: Place, skin: Seq<Facet>) -> bool {
    !gets_out(p, skin)
}

/// The claim about parts with a gap: no place of one body is closer than `gap` to a place of the other
pub open spec fn are_apart(a: Seq<Facet>, b: Seq<Facet>, gap: real) -> bool {
    forall|p: Place, q: Place| #[trigger] in_body(p, a) && #[trigger] in_body(q, b) ==> far2(p, q) >= gap * gap
}

/// The ball lies in the body, with all of its places
pub open spec fn holds_ball(center: Place, radius: real, skin: Seq<Facet>) -> bool {
    forall|p: Place| far2(center, p) <= radius * radius ==> #[trigger] in_body(p, skin)
}

/// The claim about parts that touch: no ball that is as wide as `width` lies in both bodies
pub open spec fn only_touch(a: Seq<Facet>, b: Seq<Facet>, width: real) -> bool {
    forall|center: Place, radius: real| 2real * radius >= width && radius >= 0real ==>
        !(#[trigger] holds_ball(center, radius, a) && holds_ball(center, radius, b))
}

// ---- from here on are proofs ----

/// Why the word body fits: whatever set of places has no way out but through this skin, and nothing above it, is a part of
/// `in_body`. So the claims hold for the solid between the triangles, however somebody defines it
pub proof fn every_solid_with_this_skin_is_in_the_body(solid: spec_fn(Place) -> bool, skin: Seq<Facet>, p: Place)
    requires
        solid(p),
        forall|q: Place| #[trigger] solid(q) ==> !is_above(q, skin),
        forall|q: Place, r: Place| #[trigger] solid(q) && !#[trigger] solid(r) ==> !is_open(q, r, skin),
    ensures
        in_body(p, skin),
{
    if gets_out(p, skin) {
        let way = choose|way: Seq<Place>| #[trigger] is_way(way, skin) && way[0] == p && is_above(way.last(), skin);
        never_leaves(solid, skin, way, way.len() - 1);
    }
}

proof fn never_leaves(solid: spec_fn(Place) -> bool, skin: Seq<Facet>, way: Seq<Place>, k: int)
    requires
        0 <= k < way.len(),
        is_way(way, skin),
        solid(way[0]),
        forall|q: Place, r: Place| #[trigger] solid(q) && !#[trigger] solid(r) ==> !is_open(q, r, skin),
    ensures solid(way[k]),
    decreases k,
{
    if k > 0 {
        never_leaves(solid, skin, way, k - 1);
        assert(is_open(way[k - 1], way[k - 1 + 1], skin));
    }
}

/// The same place, counted from the other end
proof fn turned_around(p: Place, q: Place, s: real)
    ensures between(p, q, s) == between(q, p, 1real - s),
{
    assert(p.x + s * (q.x - p.x) == q.x + (1real - s) * (p.x - q.x)) by(nonlinear_arith);
    assert(p.y + s * (q.y - p.y) == q.y + (1real - s) * (p.y - q.y)) by(nonlinear_arith);
    assert(p.z + s * (q.z - p.z) == q.z + (1real - s) * (p.z - q.z)) by(nonlinear_arith);
}

proof fn open_both_ways(p: Place, q: Place, skin: Seq<Facet>)
    requires is_open(p, q, skin),
    ensures is_open(q, p, skin),
{
    assert forall|s: real| 0real <= s <= 1real implies !on_skin(#[trigger] between(q, p, s), skin) by {
        turned_around(q, p, s);
        assert(!on_skin(between(p, q, 1real - s), skin));
    }
}

proof fn ends(p: Place, q: Place)
    ensures between(p, q, 0real) == p, between(p, q, 1real) == q,
{
}

/// A way out goes on from `q` to `p` when nothing is between them
pub proof fn out_by_neighbor(p: Place, q: Place, skin: Seq<Facet>)
    requires is_open(p, q, skin), gets_out(q, skin),
    ensures gets_out(p, skin),
{
    let way = choose|way: Seq<Place>| #[trigger] is_way(way, skin) && way[0] == q && is_above(way.last(), skin);
    let longer = seq![p] + way;
    ends(p, q);
    assert(!on_skin(between(p, q, 0real), skin));
    assert forall|i: int| 0 <= i < longer.len() - 1 implies is_open(#[trigger] longer[i], longer[i + 1], skin) by {
        if i > 0 {
            assert(longer[i] == way[i - 1] && longer[i + 1] == way[i - 1 + 1]);
        }
    }
    assert(is_way(longer, skin));
    assert(longer.last() == way.last());
}

/// Between a place of the body and one outside is a place of the skin
proof fn skin_between(p: Place, q: Place, skin: Seq<Facet>) -> (s: real)
    requires in_body(p, skin), gets_out(q, skin),
    ensures 0real <= s <= 1real, on_skin(between(p, q, s), skin),
{
    if is_open(p, q, skin) {
        out_by_neighbor(p, q, skin);
    }
    choose|s: real| 0real <= s <= 1real && on_skin(#[trigger] between(p, q, s), skin)
}

proof fn square(x: real)
    ensures x * x >= 0real,
{
    assert(x * x >= 0real) by(nonlinear_arith);
}

proof fn shorter(t: real, w: real)
    requires 0real <= t <= 1real,
    ensures (t * w) * (t * w) <= w * w,
{
    square(w);
    assert(t * t <= 1real) by(nonlinear_arith) requires 0real <= t <= 1real;
    assert((t * w) * (t * w) == (t * t) * (w * w)) by(nonlinear_arith);
    assert((t * t) * (w * w) <= 1real * (w * w)) by(nonlinear_arith) requires t * t <= 1real, w * w >= 0real;
}

/// A place between two others is no farther from one than they are from each other
proof fn nearer(p: Place, q: Place, s: real)
    requires 0real <= s <= 1real,
    ensures
        far2(p, between(p, q, s)) <= far2(p, q),
        far2(between(p, q, s), p) <= far2(p, q),
        far2(q, between(p, q, s)) <= far2(p, q),
        far2(between(p, q, s), q) <= far2(p, q),
{
    let (x, y, z) = (q.x - p.x, q.y - p.y, q.z - p.z);
    let f = far2(p, q);
    square(x);
    square(y);
    square(z);
    shorter(s, x);
    shorter(s, y);
    shorter(s, z);
    shorter(1real - s, x);
    shorter(1real - s, y);
    shorter(1real - s, z);
    let r = between(p, q, s);
    let t = 1real - s;
    assert(r.x - p.x == s * x && r.y - p.y == s * y && r.z - p.z == s * z);
    assert(q.x - r.x == t * x && q.y - r.y == t * y && q.z - r.z == t * z) by(nonlinear_arith)
        requires r.x - p.x == s * x, r.y - p.y == s * y, r.z - p.z == s * z, t == 1real - s, x == q.x - p.x, y == q.y - p.y, z == q.z - p.z;
    assert((s * x) * (s * x) <= x * x && (s * y) * (s * y) <= y * y && (s * z) * (s * z) <= z * z);
    assert((t * x) * (t * x) <= x * x && (t * y) * (t * y) <= y * y && (t * z) * (t * z) <= z * z);
    same_both_ways(p, r);
    same_both_ways(q, r);
}

proof fn same_both_ways(p: Place, q: Place)
    ensures far2(p, q) == far2(q, p),
{
    assert((q.x - p.x) * (q.x - p.x) == (p.x - q.x) * (p.x - q.x)) by(nonlinear_arith);
    assert((q.y - p.y) * (q.y - p.y) == (p.y - q.y) * (p.y - q.y)) by(nonlinear_arith);
    assert((q.z - p.z) * (q.z - p.z) == (p.z - q.z) * (p.z - q.z)) by(nonlinear_arith);
}

/// What the checker finds out about two skins
pub open spec fn skins_apart(a: Seq<Facet>, b: Seq<Facet>, gap: real) -> bool {
    &&& gap > 0real
    &&& forall|p: Place, q: Place| #[trigger] on_skin(p, a) && #[trigger] on_skin(q, b) ==> far2(p, q) >= gap * gap
    &&& forall|p: Place| #[trigger] on_skin(p, a) ==> gets_out(p, b)
    &&& forall|p: Place| #[trigger] on_skin(p, b) ==> gets_out(p, a)
}

proof fn swapped(a: Seq<Facet>, b: Seq<Facet>, gap: real)
    requires skins_apart(a, b, gap),
    ensures skins_apart(b, a, gap),
{
    assert forall|p: Place, q: Place| #[trigger] on_skin(p, b) && #[trigger] on_skin(q, a) implies far2(p, q) >= gap * gap by {
        same_both_ways(p, q);
    }
}

/// The first of the two places is on a skin
proof fn far_from_skin(a: Seq<Facet>, b: Seq<Facet>, gap: real, p: Place, q: Place)
    requires skins_apart(a, b, gap), on_skin(p, a), in_body(q, b),
    ensures far2(p, q) >= gap * gap,
{
    let s = skin_between(q, p, b);
    let r = between(q, p, s);
    nearer(q, p, s);
    same_both_ways(p, q);
    assert(far2(p, r) >= gap * gap);
}

/// A corner that is higher than all others of a list, and one more
spec fn roof(skin: Seq<Facet>) -> real
    decreases skin.len(),
{
    if skin.len() == 0 {
        0real
    } else {
        let t = skin.last();
        let below = roof(skin.drop_last());
        let high = if t.a.z >= t.b.z && t.a.z >= t.c.z { t.a.z } else if t.b.z >= t.c.z { t.b.z } else { t.c.z };
        if high >= below { high } else { below }
    }
}

pub proof fn under_corner(p: Place, t: Facet, high: real)
    requires on_facet(p, t), t.a.z <= high, t.b.z <= high, t.c.z <= high,
    ensures p.z <= high,
{
    let (u, v) = choose|u: real, v: real| #[trigger] lies(p, t, u, v);
    assert(u * (t.b.z - t.a.z) <= u * (high - t.a.z)) by(nonlinear_arith) requires 0real <= u, t.b.z <= high;
    assert(v * (t.c.z - t.a.z) <= v * (high - t.a.z)) by(nonlinear_arith) requires 0real <= v, t.c.z <= high;
    assert(u * (high - t.a.z) + v * (high - t.a.z) <= high - t.a.z) by(nonlinear_arith)
        requires u + v <= 1real, t.a.z <= high, 0real <= u, 0real <= v;
}

proof fn under_roof(p: Place, skin: Seq<Facet>)
    requires on_skin(p, skin),
    ensures p.z <= roof(skin),
    decreases skin.len(),
{
    let i = choose|i: int| 0 <= i < skin.len() && on_facet(p, #[trigger] skin[i]);
    if i == skin.len() - 1 {
        under_corner(p, skin[i], roof(skin));
    } else {
        assert(skin.drop_last()[i] == skin[i]);
        under_roof(p, skin.drop_last());
    }
}

proof fn above_is_out(p: Place, skin: Seq<Facet>)
    requires is_above(p, skin),
    ensures gets_out(p, skin), !on_skin(p, skin),
{
    if on_skin(p, skin) {
        assert(p.z < p.z);
    }
    let way = seq![p];
    assert(is_way(way, skin));
    assert(way.last() == p);
}

pub open spec fn over(q: Place, h: real) -> Place {
    Place { x: q.x, y: q.y, z: q.z + h }
}

proof fn straight_up(q: Place, h: real, s: real)
    ensures between(q, over(q, h), s) == over(q, s * h),
{
    assert(q.z + h - q.z == h);
    assert(s * (q.z + h - q.z) == s * h);
    assert(s * (q.x - q.x) == 0real) by(nonlinear_arith);
    assert(s * (q.y - q.y) == 0real) by(nonlinear_arith);
}

/// Between a place of both bodies and a place of the first skin above it lies one of the second skin, below that one of the first,
/// and so on. Each time the way gets shorter by the gap, and at some time none is left
proof fn no_end_of_skins(a: Seq<Facet>, b: Seq<Facet>, gap: real, q: Place, h: real, n: nat)
    requires
        skins_apart(a, b, gap),
        in_body(q, a),
        in_body(q, b),
        on_skin(over(q, h), a),
        0real <= h <= n as real * gap,
    ensures false,
    decreases n,
{
    let top = over(q, h);
    let s = skin_between(q, top, b);
    let r = between(q, top, s);
    straight_up(q, h, s);
    assert(far2(top, r) >= gap * gap);
    let left = h - s * h;
    assert(0real <= s * h <= h) by(nonlinear_arith) requires 0real <= s <= 1real, 0real <= h;
    let down = r.z - top.z;
    assert(down == -left);
    assert(r.x - top.x == 0real && r.y - top.y == 0real);
    assert(far2(top, r) == down * down) by(nonlinear_arith)
        requires r.x - top.x == 0real, r.y - top.y == 0real, down == r.z - top.z;
    assert(down * down == left * left) by(nonlinear_arith) requires down == -left;
    assert(left >= gap) by(nonlinear_arith) requires left * left >= gap * gap, left >= 0real, gap > 0real;
    if n == 0 {
        assert(h <= 0real) by(nonlinear_arith) requires h <= n as real * gap, n == 0;
    } else {
        assert(n as real * gap == (n - 1) as real * gap + gap) by(nonlinear_arith);
        swapped(a, b, gap);
        no_end_of_skins(b, a, gap, q, s * h, (n - 1) as nat);
    }
}

proof fn steps_for(h: real, gap: real) -> (n: nat)
    requires gap > 0real, h >= 0real,
    ensures h <= n as real * gap,
{
    let n = (h / gap).floor() + 1;
    assert(h / gap >= 0real) by(nonlinear_arith) requires gap > 0real, h >= 0real;
    assert(h == (h / gap) * gap) by(nonlinear_arith) requires gap > 0real;
    assert(h / gap <= n as real);
    assert((h / gap) * gap <= n as real * gap) by(nonlinear_arith) requires h / gap <= n as real, gap > 0real;
    n as nat
}

proof fn no_place_in_both(a: Seq<Facet>, b: Seq<Facet>, gap: real, q: Place)
    requires skins_apart(a, b, gap),
    ensures !(in_body(q, a) && in_body(q, b)),
{
    if in_body(q, a) && in_body(q, b) {
        let high = roof(a);
        let h = if high >= q.z { high - q.z + 1real } else { 1real };
        let top = over(q, h);
        assert forall|p: Place| #[trigger] on_skin(p, a) implies p.z < top.z by {
            under_roof(p, a);
        }
        above_is_out(top, a);
        let s = skin_between(q, top, a);
        straight_up(q, h, s);
        assert(0real <= s * h) by(nonlinear_arith) requires 0real <= s, 0real <= h;
        let n = steps_for(s * h, gap);
        no_end_of_skins(a, b, gap, q, s * h, n);
    }
}

/// Skins that are apart belong to bodies that are apart
pub proof fn bodies_are_apart(a: Seq<Facet>, b: Seq<Facet>, gap: real)
    requires skins_apart(a, b, gap),
    ensures are_apart(a, b, gap),
{
    assert forall|p: Place, q: Place| #[trigger] in_body(p, a) && #[trigger] in_body(q, b) implies far2(p, q) >= gap * gap by {
        if gets_out(q, a) {
            let s = skin_between(p, q, a);
            nearer(p, q, s);
            far_from_skin(a, b, gap, between(p, q, s), q);
        } else {
            no_place_in_both(a, b, gap, q);
        }
    }
}

// ---- a body that is moved ----

pub open spec fn moved_facet(t: Facet, by: Place) -> Facet {
    Facet { a: plus(t.a, by), b: plus(t.b, by), c: plus(t.c, by) }
}

pub open spec fn moved(skin: Seq<Facet>, by: Place) -> Seq<Facet> {
    Seq::new(skin.len(), |i: int| moved_facet(skin[i], by))
}

proof fn skin_moves_along(p: Place, skin: Seq<Facet>, by: Place)
    ensures on_skin(plus(p, by), moved(skin, by)) == on_skin(p, skin),
{
    let there = moved(skin, by);
    let q = plus(p, by);
    if on_skin(p, skin) {
        let i = choose|i: int| 0 <= i < skin.len() && on_facet(p, #[trigger] skin[i]);
        let (u, v) = choose|u: real, v: real| #[trigger] lies(p, skin[i], u, v);
        assert(lies(q, there[i], u, v));
        assert(on_facet(q, there[i]));
    }
    if on_skin(q, there) {
        let i = choose|i: int| 0 <= i < there.len() && on_facet(q, #[trigger] there[i]);
        let (u, v) = choose|u: real, v: real| #[trigger] lies(q, there[i], u, v);
        assert(lies(p, skin[i], u, v));
        assert(on_facet(p, skin[i]));
    }
}

proof fn body_moves_along(p: Place, skin: Seq<Facet>, by: Place)
    requires in_body(p, skin),
    ensures in_body(plus(p, by), moved(skin, by)),
{
    let there = moved(skin, by);
    if gets_out(plus(p, by), there) {
        let way = choose|way: Seq<Place>| #[trigger] is_way(way, there) && way[0] == plus(p, by) && is_above(way.last(), there);
        let back = Place { x: -by.x, y: -by.y, z: -by.z };
        let here = Seq::new(way.len(), |i: int| plus(way[i], back));
        assert forall|i: int| 0 <= i < way.len() implies #[trigger] way[i] == plus(here[i], by) by {}
        assert(plus(plus(p, by), back) == p);
        skin_moves_along(here[0], skin, by);
        assert forall|i: int| 0 <= i < here.len() - 1 implies is_open(#[trigger] here[i], here[i + 1], skin) by {
            assert(is_open(way[i], way[i + 1], there));
            assert forall|s: real| 0real <= s <= 1real implies !on_skin(#[trigger] between(here[i], here[i + 1], s), skin) by {
                let r = between(here[i], here[i + 1], s);
                assert(here[i + 1].x - here[i].x == way[i + 1].x - way[i].x);
                assert(here[i + 1].y - here[i].y == way[i + 1].y - way[i].y);
                assert(here[i + 1].z - here[i].z == way[i + 1].z - way[i].z);
                assert(plus(r, by) == between(way[i], way[i + 1], s));
                skin_moves_along(r, skin, by);
            }
        }
        assert(is_way(here, skin));
        assert forall|q: Place| #[trigger] on_skin(q, skin) implies q.z < here.last().z by {
            skin_moves_along(q, skin, by);
            assert(on_skin(plus(q, by), there));
        }
        assert(gets_out(p, skin));
    }
}

/// Two bodies that come apart when one is moved a little have no room for a ball that is wider than the move
pub proof fn a_move_frees_no_ball(a: Seq<Facet>, b: Seq<Facet>, by: Place, gap: real, width: real)
    requires
        skins_apart(moved(a, by), b, gap),
        width >= 0real,
        by.x * by.x + by.y * by.y + by.z * by.z <= width * width,
    ensures
        only_touch(a, b, width),
{
    assert forall|center: Place, radius: real| 2real * radius >= width && radius >= 0real implies
        !(#[trigger] holds_ball(center, radius, a) && holds_ball(center, radius, b)) by {
        if holds_ball(center, radius, a) && holds_ball(center, radius, b) {
            let (x, y, z) = (by.x / 2real, by.y / 2real, by.z / 2real);
            let one = Place { x: center.x - x, y: center.y - y, z: center.z - z };
            let other = Place { x: center.x + x, y: center.y + y, z: center.z + z };
            assert(x * x == by.x * by.x / 4real) by(nonlinear_arith) requires x == by.x / 2real;
            assert(y * y == by.y * by.y / 4real) by(nonlinear_arith) requires y == by.y / 2real;
            assert(z * z == by.z * by.z / 4real) by(nonlinear_arith) requires z == by.z / 2real;
            assert(width * width <= 4real * (radius * radius)) by(nonlinear_arith) requires 2real * radius >= width, width >= 0real;
            assert((-x) * (-x) == x * x && (-y) * (-y) == y * y && (-z) * (-z) == z * z) by(nonlinear_arith);
            assert(one.x - center.x == -x && one.y - center.y == -y && one.z - center.z == -z);
            assert(other.x - center.x == x && other.y - center.y == y && other.z - center.z == z);
            assert(far2(center, one) <= radius * radius);
            assert(far2(center, other) <= radius * radius);
            assert(in_body(one, a) && in_body(other, b));
            body_moves_along(one, a, by);
            assert(plus(one, by) == other);
            no_place_in_both(moved(a, by), b, gap, other);
        }
    }
}

} // verus!
