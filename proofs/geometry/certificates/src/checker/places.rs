//! From the whole steps that the checker counts in to the true places of all corners

use super::meaning::*;
use super::numbers::*;
use super::read::{Certificate, More};
use super::why::*;
use super::{Claim, Mesh, Placed};
use vstd::prelude::*;

verus! {

/// Where the corners truly are, those of the part with its move
spec fn true_corner(p: Placed, m: Mesh, by: [i64; 3], i: int) -> Place {
    if i < p.own_corners {
        plus(corner_of(m.corners[i]), move_of(by))
    } else {
        move_of(p.corners[i])
    }
}

/// All triangles, also those of the ways out
spec fn whole_skin(p: Placed, m: Mesh, by: [i64; 3]) -> Seq<Facet> {
    Seq::new(p.facets.len() as nat, |i: int| Facet {
        a: true_corner(p, m, by, p.facets[i][0] as int),
        b: true_corner(p, m, by, p.facets[i][1] as int),
        c: true_corner(p, m, by, p.facets[i][2] as int),
    })
}

/// The triangles of the part itself
spec fn own_skin(p: Placed, m: Mesh, by: [i64; 3]) -> Seq<Facet> {
    whole_skin(p, m, by).take(p.own_facets as int)
}

spec fn is_near(c: [i64; 3], p: Place) -> bool {
    is_step_below(c[0] as int, p.x) && is_step_below(c[1] as int, p.y) && is_step_below(c[2] as int, p.z)
}

proof fn moved_step(x: int, by: int, v: real)
    requires is_step_below(x - by, v),
    ensures is_step_below(x, v + mm(by)),
{
}

proof fn all_near(p: Placed, m: Mesh, more: More, by: [i64; 3], i: int)
    requires is_placed(p, m, more, by), 0 <= i < p.corners.len(),
    ensures is_near(p.corners[i], true_corner(p, m, by, i)),
{
    let c = p.corners[i];
    if i < p.own_corners {
        assert(is_corner_placed(c, m.corners[i], by));
        moved_step(c[0] as int, by[0] as int, value(m.corners[i][0]));
        moved_step(c[1] as int, by[1] as int, value(m.corners[i][1]));
        moved_step(c[2] as int, by[2] as int, value(m.corners[i][2]));
    }
}

/// How far a place lies along a way, times the length of the way
spec fn reach(way: [i64; 3], p: Place) -> real {
    way[0] as real * p.x + way[1] as real * p.y + way[2] as real * p.z
}

/// One axis: a corner is less than a step beyond its whole number, so its reach is less than that of a step farther
proof fn blur(n: int, x: int, v: real)
    requires is_step_below(x, v),
    ensures
        n >= 0 ==> mm(n * x) <= n as real * v <= mm(n * x) + mm(n),
        n < 0 ==> mm(n * x) + mm(n) <= n as real * v <= mm(n * x),
{
    let s = mm(1);
    let w = mm(x);
    let e = v - w;
    product_of_whole(n, x);
    let (a, b) = (n as real, x as real);
    assert(mm(n * x) == a * w) by (nonlinear_arith)
        requires mm(n * x) == (n * x) as real / 1099511627776real, (n * x) as real == a * b, w == b / 1099511627776real;
    assert(mm(n) == a * s) by (nonlinear_arith) requires mm(n) == a / 1099511627776real, s == 1real / 1099511627776real;
    assert(a * v == a * w + a * e) by (nonlinear_arith) requires e == v - w;
    assert(0real <= e <= s);
    if n >= 0 {
        assert(0real <= a * e <= a * s) by (nonlinear_arith) requires a >= 0real, 0real <= e <= s;
    } else {
        assert(a * s <= a * e <= 0real) by (nonlinear_arith) requires a <= 0real, 0real <= e <= s;
    }
}

/// What a direction shows of whole numbers holds for the true corners
proof fn corners_parted(way: [i64; 3], a: [i64; 3], p: Place, b: [i64; 3], q: Place, least: int)
    requires
        is_near(a, p),
        is_near(b, q),
        along(way, b) - along(way, a) >= least + size(way[0] as int) + size(way[1] as int) + size(way[2] as int),
    ensures
        reach(way, q) - reach(way, p) >= mm(least),
{
    let (x, y, z) = (way[0] as int, way[1] as int, way[2] as int);
    blur(x, a[0] as int, p.x);
    blur(y, a[1] as int, p.y);
    blur(z, a[2] as int, p.z);
    blur(x, b[0] as int, q.x);
    blur(y, b[1] as int, q.y);
    blur(z, b[2] as int, q.z);
}

/// No place of a triangle reaches farther along a way than all corners do
proof fn within_corners(way: [i64; 3], p: Place, t: Facet, most: real, sign: real)
    requires
        on_facet(p, t),
        sign == 1real || sign == -1real,
        sign * reach(way, t.a) <= most,
        sign * reach(way, t.b) <= most,
        sign * reach(way, t.c) <= most,
    ensures sign * reach(way, p) <= most,
{
    let (u, v) = choose|u: real, v: real| #[trigger] lies(p, t, u, v);
    let (x, y, z) = (way[0] as real, way[1] as real, way[2] as real);
    let (a, b, c) = (reach(way, t.a), reach(way, t.b), reach(way, t.c));
    let w = 1real - u - v;
    spread(x, t.a.x, t.b.x, t.c.x, u, v);
    spread(y, t.a.y, t.b.y, t.c.y, u, v);
    spread(z, t.a.z, t.b.z, t.c.z, u, v);
    three_parts(w, x * t.a.x, y * t.a.y, z * t.a.z);
    three_parts(u, x * t.b.x, y * t.b.y, z * t.b.z);
    three_parts(v, x * t.c.x, y * t.c.y, z * t.c.z);
    assert(reach(way, p) == w * a + u * b + v * c);
    let (g, h, i) = (sign * a, sign * b, sign * c);
    three_parts(sign, w * a, u * b, v * c);
    moved_factor(sign, w, a);
    moved_factor(sign, u, b);
    moved_factor(sign, v, c);
    assert(w * g <= w * most) by (nonlinear_arith) requires w >= 0real, g <= most;
    assert(u * h <= u * most) by (nonlinear_arith) requires u >= 0real, h <= most;
    assert(v * i <= v * most) by (nonlinear_arith) requires v >= 0real, i <= most;
    assert(w * most + u * most + v * most == most) by (nonlinear_arith) requires w == 1real - u - v;
}

proof fn spread(x: real, a: real, b: real, c: real, u: real, v: real)
    ensures x * (a + u * (b - a) + v * (c - a)) == (1real - u - v) * (x * a) + u * (x * b) + v * (x * c),
{
    let (p, q) = (b - a, c - a);
    let (k, l, m) = (x * a, x * b, x * c);
    three_parts(x, a, u * p, v * q);
    assert(x * (u * p) == u * (x * p)) by (nonlinear_arith);
    assert(x * (v * q) == v * (x * q)) by (nonlinear_arith);
    across_difference(x, b, a);
    across_difference(x, c, a);
    across_difference(u, l, k);
    across_difference(v, m, k);
    assert((1real - u - v) * k == k - u * k - v * k) by (nonlinear_arith);
}

/// The square of what is along a way and that of what is across make up the whole
proof fn along_and_across(x: real, y: real, z: real, a: real, b: real, c: real)
    ensures
        (a * a + b * b + c * c) * (x * x + y * y + z * z) == (x * a + y * b + z * c) * (x * a + y * b + z * c)
            + (x * b - y * a) * (x * b - y * a) + (y * c - z * b) * (y * c - z * b) + (z * a - x * c) * (z * a - x * c),
{
    let (aa, bb, cc) = (a * a, b * b, c * c);
    let (xx, yy, zz) = (x * x, y * y, z * z);
    three_parts(aa + bb + cc, xx, yy, zz);
    three_parts(xx, aa, bb, cc);
    three_parts(yy, aa, bb, cc);
    three_parts(zz, aa, bb, cc);
    turned_product(aa + bb + cc, xx);
    turned_product(aa + bb + cc, yy);
    turned_product(aa + bb + cc, zz);
    square_of_three(x * a, y * b, z * c);
    square_of_difference(x * b, y * a);
    square_of_difference(y * c, z * b);
    square_of_difference(z * a, x * c);
    four_factors(x, a, x, a);
    four_factors(y, b, y, b);
    four_factors(z, c, z, c);
    four_factors(x, b, x, b);
    four_factors(y, a, y, a);
    four_factors(y, c, y, c);
    four_factors(z, b, z, b);
    four_factors(z, a, z, a);
    four_factors(x, c, x, c);
    four_factors(x, a, y, b);
    four_factors(x, b, y, a);
    four_factors(y, b, z, c);
    four_factors(y, c, z, b);
    four_factors(x, a, z, c);
    four_factors(z, a, x, c);
    turned_product(a, b);
    turned_product(b, c);
    turned_product(a, c);
    turned_product(x, z);
}

proof fn turned_product(a: real, b: real)
    ensures a * b == b * a,
{
    assert(a * b == b * a) by (nonlinear_arith);
}

proof fn four_factors(a: real, b: real, c: real, d: real)
    ensures (a * b) * (c * d) == (a * c) * (b * d),
{
    assert((a * b) * (c * d) == (a * c) * (b * d)) by (nonlinear_arith);
}

proof fn square_of_difference(a: real, b: real)
    ensures (a - b) * (a - b) == a * a + b * b - 2real * (a * b),
{
    assert((a - b) * (a - b) == a * a + b * b - 2real * (a * b)) by (nonlinear_arith);
}

proof fn square_of_three(a: real, b: real, c: real)
    ensures (a + b + c) * (a + b + c) == a * a + b * b + c * c + 2real * (a * b) + 2real * (b * c) + 2real * (a * c),
{
    three_parts(a + b + c, a, b, c);
    three_parts(a, a, b, c);
    three_parts(b, a, b, c);
    three_parts(c, a, b, c);
    turned_product(a + b + c, a);
    turned_product(a + b + c, b);
    turned_product(a + b + c, c);
    turned_product(a, b);
    turned_product(b, c);
    turned_product(a, c);
}

proof fn moved_factor(a: real, b: real, c: real)
    ensures a * (b * c) == b * (a * c),
{
    assert(a * (b * c) == b * (a * c)) by (nonlinear_arith);
}

proof fn across_difference(x: real, q: real, p: real)
    ensures x * (q - p) == x * q - x * p,
{
    assert(x * (q - p) == x * q - x * p) by (nonlinear_arith);
}

proof fn three_parts(w: real, a: real, b: real, c: real)
    ensures w * (a + b + c) == w * a + w * b + w * c,
{
    assert(w * (a + b + c) == w * a + w * b + w * c) by (nonlinear_arith);
}

/// Two places are at least as far apart as they are along any way
proof fn far_by_reach(way: [i64; 3], long: int, gap: real, p: Place, q: Place)
    requires
        long > 0,
        gap >= 0real,
        long * long >= way[0] * way[0] + way[1] * way[1] + way[2] * way[2],
        reach(way, q) - reach(way, p) >= gap * long as real,
    ensures far2(p, q) >= gap * gap,
{
    let (x, y, z) = (way[0] as real, way[1] as real, way[2] as real);
    let (a, b, c) = (q.x - p.x, q.y - p.y, q.z - p.z);
    let l = long as real;
    product_of_whole(long, long);
    product_of_whole(way[0] as int, way[0] as int);
    product_of_whole(way[1] as int, way[1] as int);
    product_of_whole(way[2] as int, way[2] as int);
    let d = x * a + y * b + z * c;
    across_difference(x, q.x, p.x);
    across_difference(y, q.y, p.y);
    across_difference(z, q.z, p.z);
    assert(d == reach(way, q) - reach(way, p));
    let f = a * a + b * b + c * c;
    let n = x * x + y * y + z * z;
    let (i, j, k) = (x * b - y * a, y * c - z * b, z * a - x * c);
    along_and_across(x, y, z, a, b, c);
    assert(i * i >= 0real && j * j >= 0real && k * k >= 0real) by (nonlinear_arith);
    assert(f >= 0real) by (nonlinear_arith) requires f == a * a + b * b + c * c;
    assert(f * n <= f * (l * l)) by (nonlinear_arith) requires f >= 0real, n <= l * l;
    let g = gap * l;
    assert(g >= 0real) by (nonlinear_arith) requires g == gap * l, gap >= 0real, l > 0real;
    assert(d * d >= g * g) by (nonlinear_arith) requires d >= g, g >= 0real;
    assert(g * g == (gap * gap) * (l * l)) by (nonlinear_arith) requires g == gap * l;
    assert(l * l > 0real) by (nonlinear_arith) requires l > 0real;
    assert(f >= gap * gap) by (nonlinear_arith) requires f * (l * l) >= (gap * gap) * (l * l), l * l > 0real;
}

proof fn facets_parted(a: Placed, ma: Mesh, na: More, by: [i64; 3], s: int, b: Placed, mb: Mesh, nb: More, zero: [i64; 3], t: int, gap: int, p: Place, q: Place)
    requires
        is_placed(a, ma, na, by),
        is_placed(b, mb, nb, zero),
        0 <= s < a.facets.len(),
        0 <= t < b.facets.len(),
        are_parted(a, s, b, t, gap),
        gap > 0,
        on_facet(p, whole_skin(a, ma, by)[s]),
        on_facet(q, whole_skin(b, mb, zero)[t]),
    ensures far2(p, q) >= (mm(gap)) * (mm(gap)),
{
    let (way, long) = choose|way: [i64; 3], long: int| #[trigger] shows(a, s, b, t, gap, way, long);
    let (f, g) = (whole_skin(a, ma, by)[s], whole_skin(b, mb, zero)[t]);
    let least = mm(gap * long);
    assert forall|c: int, d: int| 0 <= c < 3 && 0 <= d < 3 implies
        #[trigger] reach(way, true_corner(b, mb, zero, b.facets[t][d] as int)) - #[trigger] reach(way, true_corner(a, ma, by, a.facets[s][c] as int)) >= least by {
        let (v, w) = (a.facets[s][c] as int, b.facets[t][d] as int);
        assert(a.facets[s][c] < a.corners.len() && b.facets[t][d] < b.corners.len());
        all_near(a, ma, na, by, v);
        all_near(b, mb, nb, zero, w);
        assert(along(way, b.corners[b.facets[t][d] as int]) - along(way, a.corners[a.facets[s][c] as int])
            >= gap * long + size(way[0] as int) + size(way[1] as int) + size(way[2] as int));
        corners_parted(way, a.corners[v], true_corner(a, ma, by, v), b.corners[w], true_corner(b, mb, zero, w), gap * long);
    }
    let (fa, fb, fc) = (reach(way, f.a), reach(way, f.b), reach(way, f.c));
    let (ga, gb, gc) = (reach(way, g.a), reach(way, g.b), reach(way, g.c));
    let most = if fa >= fb && fa >= fc { fa } else if fb >= fc { fb } else { fc };
    within_corners(way, p, f, most, 1real);
    within_corners(way, q, g, -(most + least), -1real);
    product_of_whole(gap, long);
    let (x, l, u) = (gap as real, long as real, mm(1));
    times_step(gap * long);
    times_step(gap);
    assert((x * l) * u == (x * u) * l) by (nonlinear_arith);
    assert(x * u >= 0real) by (nonlinear_arith) requires x >= 0real, u >= 0real;
    far_by_reach(way, long, x * u, p, q);
}

/// Places of the two skins with their ways out are as far apart as the gap
proof fn skins_parted(a: Placed, ma: Mesh, na: More, by: [i64; 3], b: Placed, mb: Mesh, nb: More, zero: [i64; 3], gap: int, p: Place, q: Place)
    requires
        is_placed(a, ma, na, by),
        is_placed(b, mb, nb, zero),
        forall|s: int, t: int| 0 <= s < a.facets.len() && 0 <= t < b.facets.len() ==> #[trigger] are_parted(a, s, b, t, gap),
        gap > 0,
        on_skin(p, whole_skin(a, ma, by)),
        on_skin(q, whole_skin(b, mb, zero)),
    ensures far2(p, q) >= (mm(gap)) * (mm(gap)),
{
    let (x, y) = (whole_skin(a, ma, by), whole_skin(b, mb, zero));
    let s = choose|i: int| 0 <= i < x.len() && on_facet(p, #[trigger] x[i]);
    let t = choose|i: int| 0 <= i < y.len() && on_facet(q, #[trigger] y[i]);
    assert(are_parted(a, s, b, t, gap));
    facets_parted(a, ma, na, by, s, b, mb, nb, zero, t, gap, p, q);
}

// ---- ways out, with true places ----

spec fn corner_in(t: Facet, k: int) -> Place {
    if k == 0 { t.a } else if k == 1 { t.b } else { t.c }
}

/// A triangle holds the straight way from any of its places to a corner
proof fn way_in_facet(p: Place, t: Facet, k: int, s: real)
    requires on_facet(p, t), 0 <= k < 3, 0real <= s <= 1real,
    ensures on_facet(between(p, corner_in(t, k), s), t),
{
    let (u, v) = choose|u: real, v: real| #[trigger] lies(p, t, u, v);
    let (g, h) = (if k == 1 { 1real } else { 0real }, if k == 2 { 1real } else { 0real });
    let (m, n) = (u + s * (g - u), v + s * (h - v));
    let r = between(p, corner_in(t, k), s);
    let w = 1real - s;
    assert(m == w * u + s * g && n == w * v + s * h) by (nonlinear_arith) requires m == u + s * (g - u), n == v + s * (h - v), w == 1real - s;
    assert(w * u >= 0real && w * v >= 0real && s * g >= 0real && s * h >= 0real) by (nonlinear_arith)
        requires w >= 0real, u >= 0real, v >= 0real, s >= 0real, g >= 0real, h >= 0real;
    assert(w * u + w * v <= w) by (nonlinear_arith) requires w >= 0real, u + v <= 1real;
    assert(s * g + s * h <= s) by (nonlinear_arith) requires s >= 0real, g + h <= 1real;
    on_line(t.a.x, t.b.x, t.c.x, u, v, g, h, s);
    on_line(t.a.y, t.b.y, t.c.y, u, v, g, h, s);
    on_line(t.a.z, t.b.z, t.c.z, u, v, g, h, s);
    assert(lies(r, t, m, n));
}

proof fn on_line(a: real, b: real, c: real, u: real, v: real, g: real, h: real, s: real)
    ensures ({
        let p = a + u * (b - a) + v * (c - a);
        let q = a + g * (b - a) + h * (c - a);
        p + s * (q - p) == a + (u + s * (g - u)) * (b - a) + (v + s * (h - v)) * (c - a)
    }),
{
    let (x, y) = (b - a, c - a);
    let p = a + u * x + v * y;
    let q = a + g * x + h * y;
    assert(q - p == (g - u) * x + (h - v) * y) by (nonlinear_arith) requires p == a + u * x + v * y, q == a + g * x + h * y;
    assert(s * (q - p) == (s * (g - u)) * x + (s * (h - v)) * y) by (nonlinear_arith) requires q - p == (g - u) * x + (h - v) * y;
    assert((u + s * (g - u)) * x == u * x + (s * (g - u)) * x) by (nonlinear_arith);
    assert((v + s * (h - v)) * y == v * y + (s * (h - v)) * y) by (nonlinear_arith);
}

proof fn corner_on_facet(t: Facet, k: int)
    requires 0 <= k < 3,
    ensures on_facet(corner_in(t, k), t),
{
    let (g, h) = (if k == 1 { 1real } else { 0real }, if k == 2 { 1real } else { 0real });
    assert(lies(corner_in(t, k), t, g, h));
}

/// No place of the one skin is on the other
spec fn never_meet(x: Seq<Facet>, y: Seq<Facet>) -> bool {
    forall|p: Place| #[trigger] on_skin(p, x) ==> !on_skin(p, y)
}

proof fn open_in_facet(x: Seq<Facet>, y: Seq<Facet>, t: int, k: int, p: Place)
    requires never_meet(x, y), 0 <= t < x.len(), 0 <= k < 3, on_facet(p, x[t]),
    ensures is_open(p, corner_in(x[t], k), y),
{
    assert forall|s: real| 0real <= s <= 1real implies !on_skin(#[trigger] between(p, corner_in(x[t], k), s), y) by {
        way_in_facet(p, x[t], k, s);
        assert(on_skin(between(p, corner_in(x[t], k), s), x));
    }
}

/// A corner with a chain to one above `top` has a way out of whatever lies below that
proof fn chain_gets_out(p: Placed, m: Mesh, more: More, by: [i64; 3], y: Seq<Facet>, chain: Seq<int>, top: int)
    requires
        is_placed(p, m, more, by),
        never_meet(whole_skin(p, m, by), y),
        is_chain(p, chain, top),
        forall|q: Place| #[trigger] on_skin(q, y) ==> q.z < mm(top + 1),
    ensures gets_out(true_corner(p, m, by, chain[0]), y),
    decreases chain.len(),
{
    let x = whole_skin(p, m, by);
    let here = true_corner(p, m, by, chain[0]);
    if chain.len() == 1 {
        all_near(p, m, more, by, chain[0]);
        let z = p.corners[chain[0]][2] as int;
        assert(mm(top + 1) <= mm(z));
        assert(is_above(here, y));
        let way = seq![here];
        if on_skin(here, y) {
            assert(here.z < here.z);
        }
        assert(is_way(way, y));
        assert(way.last() == here);
    } else {
        let rest = chain.subrange(1, chain.len() as int);
        assert forall|i: int| 0 <= i < rest.len() - 1 implies are_linked(p, #[trigger] rest[i], rest[i + 1]) by {
            assert(rest[i] == chain[i + 1] && rest[i + 1] == chain[i + 1 + 1]);
        }
        assert(rest.last() == chain.last());
        assert(is_chain(p, rest, top));
        chain_gets_out(p, m, more, by, y, rest, top);
        let zero = 0int;
        assert(are_linked(p, chain[zero], chain[zero + 1]));
        assert(are_linked(p, chain[0], chain[1]));
        let t = choose|t: int| #[trigger] share(p, t, chain[0], chain[1]);
        let j = choose|i: int| 0 <= i < 3 && #[trigger] p.facets[t][i] == chain[0];
        let k = choose|i: int| 0 <= i < 3 && #[trigger] p.facets[t][i] == chain[1];
        assert(corner_in(x[t], j) == here);
        corner_on_facet(x[t], j);
        open_in_facet(x, y, t, k, here);
        assert(corner_in(x[t], k) == true_corner(p, m, by, rest[0]));
        one_piece_more(here, corner_in(x[t], k), y);
    }
}

proof fn one_piece_more(p: Place, q: Place, skin: Seq<Facet>)
    requires is_open(p, q, skin), gets_out(q, skin),
    ensures gets_out(p, skin),
{
    out_by_neighbor(p, q, skin);
}

/// All of the part has a way out of the other
proof fn part_gets_out(p: Placed, m: Mesh, more: More, by: [i64; 3], y: Seq<Facet>, top: int, at: Place)
    requires
        is_placed(p, m, more, by),
        never_meet(whole_skin(p, m, by), y),
        forall|i: int| 0 <= i < p.own_facets ==> leads_up(p, (#[trigger] p.facets[i])[0] as int, top),
        forall|q: Place| #[trigger] on_skin(q, y) ==> q.z < mm(top + 1),
        on_skin(at, own_skin(p, m, by)),
    ensures gets_out(at, y),
{
    let (x, own) = (whole_skin(p, m, by), own_skin(p, m, by));
    let t = choose|i: int| 0 <= i < own.len() && on_facet(at, #[trigger] own[i]);
    assert(own[t] == x[t]);
    let v = p.facets[t][0] as int;
    assert(leads_up(p, v, top));
    let chain = choose|chain: Seq<int>| #[trigger] is_chain(p, chain, top) && chain[0] == v;
    chain_gets_out(p, m, more, by, y, chain, top);
    open_in_facet(x, y, t, 0, at);
    out_by_neighbor(at, corner_in(x[t], 0), y);
}

/// The part lies below the step after its highest one
proof fn part_below(p: Placed, m: Mesh, more: More, by: [i64; 3], top: int, q: Place)
    requires
        is_placed(p, m, more, by),
        forall|i: int| 0 <= i < p.own_corners ==> (#[trigger] p.corners[i])[2] <= top,
        on_skin(q, own_skin(p, m, by)),
    ensures q.z < mm(top + 1),
{
    let (x, own) = (whole_skin(p, m, by), own_skin(p, m, by));
    let t = choose|i: int| 0 <= i < own.len() && on_facet(q, #[trigger] own[i]);
    assert(own[t] == x[t]);
    let limit = mm(top + 1);
    assert forall|k: int| 0 <= k < 3 implies (#[trigger] corner_in(x[t], k)).z < limit by {
        let v = p.facets[t][k] as int;
        assert(p.facets[t][k] < p.own_corners);
        all_near(p, m, more, by, v);
        let z = p.corners[v][2] as int;
        assert(z <= top);
        assert(mm(z + 1) <= limit);
        assert(corner_in(x[t], k) == true_corner(p, m, by, v));
    }
    let (a, b, c) = (corner_in(x[t], 0).z, corner_in(x[t], 1).z, corner_in(x[t], 2).z);
    let high = if a >= b && a >= c { a } else if b >= c { b } else { c };
    under_corner(q, x[t], high);
}

proof fn own_is_whole(p: Placed, m: Mesh, by: [i64; 3], q: Place)
    requires is_sound(p), on_skin(q, own_skin(p, m, by)),
    ensures on_skin(q, whole_skin(p, m, by)),
{
    let own = own_skin(p, m, by);
    let t = choose|i: int| 0 <= i < own.len() && on_facet(q, #[trigger] own[i]);
    assert(own[t] == whole_skin(p, m, by)[t]);
}

/// The triangles of the part are those that the claim is about, moved
proof fn own_is_given(p: Placed, m: Mesh, more: More, by: [i64; 3])
    requires is_mesh(m), is_placed(p, m, more, by),
    ensures own_skin(p, m, by) == moved(skin_of(m), move_of(by)),
{
    let (own, given) = (own_skin(p, m, by), moved(skin_of(m), move_of(by)));
    assert forall|i: int| 0 <= i < own.len() implies own[i] == given[i] by {
        assert(p.facets[i] == m.facets[i]);
        assert(m.facets[i][0] < m.corners.len() && m.facets[i][1] < m.corners.len() && m.facets[i][2] < m.corners.len());
    }
    assert(own =~= given);
}

proof fn not_moved(m: Mesh, by: [i64; 3])
    requires by[0] == 0, by[1] == 0, by[2] == 0,
    ensures moved(skin_of(m), move_of(by)) == skin_of(m),
{
    assert(moved(skin_of(m), move_of(by)) =~= skin_of(m));
}

/// Every condition that the checker looked at, and the claim that follows from them
pub(crate) proof fn all_is_shown(ma: Mesh, mb: Mesh, claim: Claim, c: Certificate, a: Placed, b: Placed, gap: int)
    requires
        is_mesh(ma),
        is_mesh(mb),
        is_placed(a, ma, c.first, c.by),
        is_placed(b, mb, c.second, [0i64, 0, 0]),
        gap > 0,
        is_right_gap(claim, c.by, gap),
        exists|top: i64| goes_above(a, b, top),
        exists|top: i64| goes_above(b, a, top),
        is_full_row(c.first.row@, a.facets.len() as int),
        is_full_row(c.second.row@, b.facets.len() as int),
        forall|i: int, j: int| 0 <= i < c.first.row.len() && 0 <= j < c.second.row.len() ==>
            #[trigger] are_parted(a, c.first.row[i] as int, b, c.second.row[j] as int, gap),
    ensures holds(ma, mb, claim),
{
    let zero = [0i64, 0, 0];
    let by = c.by;
    let far = mm(gap);
    let (x, y) = (whole_skin(a, ma, by), whole_skin(b, mb, zero));
    let (p, q) = (own_skin(a, ma, by), own_skin(b, mb, zero));
    assert forall|s: int, t: int| 0 <= s < a.facets.len() && 0 <= t < b.facets.len() implies #[trigger] are_parted(a, s, b, t, gap) by {
        assert(c.first.row@.contains(s as u32));
        assert(c.second.row@.contains(t as u32));
        let i = choose|i: int| 0 <= i < c.first.row.len() && c.first.row[i] == s as u32;
        let j = choose|j: int| 0 <= j < c.second.row.len() && c.second.row[j] == t as u32;
        assert(are_parted(a, c.first.row[i] as int, b, c.second.row[j] as int, gap));
    }
    assert(far > 0real);
    let far4 = far * far;
    assert(far4 > 0real) by (nonlinear_arith) requires far4 == far * far, far > 0real;
    assert forall|r: Place, s: Place| #[trigger] on_skin(r, x) && #[trigger] on_skin(s, y) implies far2(r, s) >= far * far by {
        skins_parted(a, ma, c.first, by, b, mb, c.second, zero, gap, r, s);
    }
    assert forall|r: Place| #[trigger] on_skin(r, x) implies !on_skin(r, q) by {
        if on_skin(r, q) {
            own_is_whole(b, mb, zero, r);
            assert(far2(r, r) == 0real);
        }
    }
    assert forall|r: Place| #[trigger] on_skin(r, y) implies !on_skin(r, p) by {
        if on_skin(r, p) {
            own_is_whole(a, ma, by, r);
            assert(far2(r, r) == 0real);
        }
    }
    let top = choose|top: i64| goes_above(a, b, top);
    assert forall|r: Place| #[trigger] on_skin(r, q) implies r.z < mm(top + 1) by {
        part_below(b, mb, c.second, zero, top as int, r);
    }
    assert forall|r: Place| #[trigger] on_skin(r, p) implies gets_out(r, q) by {
        part_gets_out(a, ma, c.first, by, q, top as int, r);
    }
    let top = choose|top: i64| goes_above(b, a, top);
    assert forall|r: Place| #[trigger] on_skin(r, p) implies r.z < mm(top + 1) by {
        part_below(a, ma, c.first, by, top as int, r);
    }
    assert forall|r: Place| #[trigger] on_skin(r, q) implies gets_out(r, p) by {
        part_gets_out(b, mb, c.second, zero, p, top as int, r);
    }
    assert forall|r: Place, s: Place| #[trigger] on_skin(r, p) && #[trigger] on_skin(s, q) implies far2(r, s) >= far * far by {
        own_is_whole(a, ma, by, r);
        own_is_whole(b, mb, zero, s);
    }
    assert(skins_apart(p, q, far));
    own_is_given(a, ma, c.first, by);
    own_is_given(b, mb, c.second, zero);
    not_moved(mb, zero);
    match claim {
        Claim::Apart(wanted) => {
            not_moved(ma, by);
            bodies_are_apart(p, q, far);
            let v = value(wanted);
            assert(far * far >= v * v) by (nonlinear_arith) requires far >= v, v >= 0real;
        },
        Claim::Touch(width) => {
            a_move_frees_no_ball(skin_of(ma), skin_of(mb), move_of(by), far, value(width));
        },
    }
}

/// The triangles of one part all hang together with something above the other
pub(crate) open spec fn goes_above(a: Placed, b: Placed, top: i64) -> bool {
    &&& forall|i: int| 0 <= i < b.own_corners ==> (#[trigger] b.corners[i])[2] <= top
    &&& forall|i: int| 0 <= i < a.own_facets ==> leads_up(a, (#[trigger] a.facets[i])[0] as int, top as int)
}

} // verus!
