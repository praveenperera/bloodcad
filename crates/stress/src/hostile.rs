//! Judges solids with whole numbers of any length, so that no rounding decides
//!
//! The kernel adds floats that do not overlap to be exact. This has another way on purpose: every
//! float is a whole number times a power of two, and sums and products of those are whole numbers

pub mod judge;
pub mod recipes;
mod whole;

use std::cmp::Ordering;

use feruscad_kernel::{Bounds, Solid, V3};
use whole::Whole;

/// Six times the volume of a tetrahedron in floats, and more than what it can be off by
fn volume_near([a, b, c, d]: [V3; 4]) -> (f64, f64) {
    let (u, v, w) = (a - d, b - d, c - d);
    let size = |v: V3| v.x.abs() + v.y.abs() + v.z.abs();
    (u.dot(v.cross(w)), 1e-14 * size(u) * size(v) * size(w))
}

fn minus(a: V3, b: V3) -> [Whole; 3] {
    [(a.x, b.x), (a.y, b.y), (a.z, b.z)].map(|(x, y)| Whole::of(x).minus(&Whole::of(y)))
}

/// `a b - c d`
fn cross_of(a: &Whole, b: &Whole, c: &Whole, d: &Whole) -> Whole {
    a.times(b).minus(&c.times(d))
}

/// On which side of the triangle `a b c` the point `d` lies. `Greater` if that sees the corners run
/// clockwise, so it is behind a triangle that faces outward
pub fn side_of_triangle(a: V3, b: V3, c: V3, d: V3) -> Ordering {
    let (near, slack) = volume_near([a, b, c, d]);
    if near.abs() > slack {
        return if near > 0.0 {
            Ordering::Greater
        } else {
            Ordering::Less
        };
    }
    let (u, v, w) = (minus(a, d), minus(b, d), minus(c, d));
    let x = u[0].times(&cross_of(&v[1], &w[2], &v[2], &w[1]));
    let y = u[1].times(&cross_of(&v[2], &w[0], &v[0], &w[2]));
    let z = u[2].times(&cross_of(&v[0], &w[1], &v[1], &w[0]));
    x.plus(&y).plus(&z).sign()
}

/// How `p` lies to the line from `a` to `b` seen from above. `Greater` is left of it
fn turn_from_above(a: V3, b: V3, p: V3) -> Ordering {
    let (one, two) = ((b.x - a.x) * (p.y - a.y), (b.y - a.y) * (p.x - a.x));
    if (one - two).abs() > 1e-14 * (one.abs() + two.abs()) {
        return if one > two {
            Ordering::Greater
        } else {
            Ordering::Less
        };
    }
    let (d, e) = (minus(b, a), minus(p, a));
    cross_of(&d[0], &e[1], &d[1], &e[0]).sign()
}

/// How often a closed surface goes around a point, counted exactly along the line up from it
///
/// Nothing where that line meets an edge or a corner, or where the point lies on the surface. Then
/// another point has to do
pub fn winding(s: &Solid, p: V3) -> Option<i32> {
    winding_of(s.places(), p)
}

/// The same for loose triangles of a closed surface
pub fn winding_of(places: impl Iterator<Item = [V3; 3]>, p: V3) -> Option<i32> {
    let mut sum = 0;
    for [a, b, c] in places {
        let is_beside = p.x < a.x.min(b.x).min(c.x)
            || p.x > a.x.max(b.x).max(c.x)
            || p.y < a.y.min(b.y).min(c.y)
            || p.y > a.y.max(b.y).max(c.y)
            || p.z > a.z.max(b.z).max(c.z);
        if is_beside {
            continue;
        }
        let turns = [
            turn_from_above(a, b, p),
            turn_from_above(b, c, p),
            turn_from_above(c, a, p),
        ];
        let (left, right) = (
            turns.contains(&Ordering::Greater),
            turns.contains(&Ordering::Less),
        );
        if left && right {
            continue;
        }
        if turns.contains(&Ordering::Equal) {
            return None;
        }
        // seen from above, a triangle that looks up runs counterclockwise
        match (side_of_triangle(a, b, c, p), left) {
            (Ordering::Equal, _) => return None,
            (Ordering::Greater, true) => sum += 1,
            (Ordering::Less, false) => sum -= 1,
            _ => {}
        }
    }
    Some(sum)
}

/// A place where a side of one triangle goes through the inside of another one
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    /// About where
    pub at: V3,
    /// How deep: the least of how far both ends of the side are off the plane, and how far the place
    /// is from the border of the triangle
    pub deep: f64,
}

/// Where the side from `p` to `q` goes through the inside of a triangle, decided exactly
fn pierced(t: [V3; 3], p: V3, q: V3) -> Option<Crossing> {
    let [a, b, c] = t;
    let (one, two) = (side_of_triangle(a, b, c, p), side_of_triangle(a, b, c, q));
    if one == Ordering::Equal || two == Ordering::Equal || one == two {
        return None;
    }
    let turns = [
        side_of_triangle(a, b, q, p),
        side_of_triangle(b, c, q, p),
        side_of_triangle(c, a, q, p),
    ];
    if turns[0] == Ordering::Equal || turns != [turns[0]; 3] {
        return None;
    }
    // from here on only the size matters, and rounding may touch that
    let up = (b - a).cross(c - a).unit();
    let (low, high) = ((p - a).dot(up), (q - a).dot(up));
    let share = if low == high { 0.5 } else { low / (low - high) };
    let at = p + (q - p) * share.clamp(0.0, 1.0);
    let inside = (0..3).fold(f64::INFINITY, |least, k| {
        let side = t[(k + 1) % 3] - t[k];
        least.min(side.cross(at - t[k]).dot(up) / side.len())
    });
    Some(Crossing {
        at,
        deep: low.abs().min(high.abs()).min(inside.max(0.0)),
    })
}

/// The deepest place where a side of a triangle goes through the inside of another one
pub fn deepest_crossing(s: &Solid) -> Option<Crossing> {
    let mut rows: Vec<([V3; 3], Bounds)> = s
        .places()
        .map(|t| {
            let (low, high) = (t[0].low(t[1]).low(t[2]), t[0].high(t[1]).high(t[2]));
            (t, Bounds { low, high })
        })
        .collect();
    rows.sort_by(|a, b| a.1.low.x.total_cmp(&b.1.low.x));
    let mut deepest: Option<Crossing> = None;
    for (i, (t, room)) in rows.iter().enumerate() {
        for (u, other) in rows[i + 1..]
            .iter()
            .take_while(|(_, other)| other.low.x <= room.high.x)
        {
            if other.low.y > room.high.y
                || room.low.y > other.high.y
                || other.low.z > room.high.z
                || room.low.z > other.high.z
            {
                continue;
            }
            for (one, two) in [(t, u), (u, t)] {
                for k in 0..3 {
                    if let Some(c) = pierced(*one, two[k], two[(k + 1) % 3])
                        && deepest.is_none_or(|d| c.deep > d.deep)
                    {
                        deepest = Some(c);
                    }
                }
            }
        }
    }
    deepest
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use feruscad_kernel::{BoxPosition, ORIGIN, block, v3};

    use super::whole::Whole;
    use super::{deepest_crossing, side_of_triangle, winding};
    use crate::dice::Dice;

    #[test]
    fn sums_and_products_are_those_of_whole_numbers_that_are_known() {
        let mut d = Dice::new(7);
        for _ in 0..20_000 {
            let mut one = || {
                let bits = d.pick(53);
                (d.roll() >> 11 >> bits) as i64 * if d.one_in(2) { 1 } else { -1 }
            };
            let (a, b, c, e) = (one(), one(), one(), one());
            let of = |x: i64| Whole::of(x as f64 / 1024.0);
            let wide = |x: i64| i128::from(x);
            let found = of(a).times(&of(b)).minus(&of(c).times(&of(e))).sign();
            assert_eq!(found, (wide(a) * wide(b)).cmp(&(wide(c) * wide(e))));
            let found = of(a).plus(&of(b)).minus(&of(c)).sign();
            assert_eq!(found, (a + b).cmp(&c));
        }
    }

    #[test]
    fn a_number_that_a_float_would_lose_still_counts() {
        let (large, small) = (Whole::of(1e300), Whole::of(5e-324));
        let sum = large.plus(&small).minus(&large);
        assert_eq!(sum.sign(), Ordering::Greater);
        assert_eq!(sum.times(&sum).sign(), Ordering::Greater);
    }

    #[test]
    fn a_point_a_hair_off_a_slanted_plane_is_on_its_side() {
        let (a, b, c) = (v3(0.1, 0.2, 0.3), v3(1.1, 0.7, 0.1), v3(0.4, 1.9, 0.9));
        assert_eq!(side_of_triangle(a, b, c, a), Ordering::Equal);
        let up = (b - a).cross(c - a).unit();
        assert_eq!(side_of_triangle(a, b, c, b + up * 1e-15), Ordering::Less);
        assert_eq!(side_of_triangle(a, b, c, b - up * 1e-15), Ordering::Greater);
    }

    #[test]
    fn a_block_goes_once_around_its_inside_and_two_of_them_cross() {
        let one = block(v3(2.0, 2.0, 2.0), BoxPosition::Center(ORIGIN)).unwrap();
        assert_eq!(winding(&one, v3(0.11, 0.23, 0.31)), Some(1));
        assert_eq!(winding(&one, v3(0.11, 0.23, -1.31)), Some(0));
        assert_eq!(winding(&one, v3(1.0, 0.23, 0.31)), None);
        assert!(deepest_crossing(&one).is_none());
    }
}
