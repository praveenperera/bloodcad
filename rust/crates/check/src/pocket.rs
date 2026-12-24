//! The largest ball behind a few planes

use crate::point::Point;

/// A plane: its normal, which points away from the material, and how far along that it lies
pub(crate) type Side = (Point, f64);

/// The middle and the radius of the largest ball behind all planes around the origin, or nothing when that cannot be told
///
/// A radius below zero says that no place is behind all of them. A ball that has room for more than `far` is cut there, so
/// it always has an end. It begins with four planes at `far`. Then the plane that the ball is most beyond takes the place
/// of one of the four that hold it, and the ball gets smaller, until it is behind all of them
pub(crate) fn largest_ball(sides: &[Side], far: f64) -> Option<(Point, f64)> {
    let all: Vec<Side> = sides.iter().copied().chain(ends(far)).collect();
    let beyond = |(p, radius): (Point, f64), k: usize| {
        let (n, level) = all[k];
        n.dot(p) + radius - level
    };
    let mut held = [0, 1, 2, 3].map(|k| sides.len() + k);
    let mut ball = touching(held.map(|k| all[k]))?;
    let mut rounds_alike = 0;
    for _ in 0..200 + 10 * all.len() {
        let cut = |&k: &usize| beyond(ball, k) > 1e-13 * far;
        // between two planes that face each other the ball can lie in many places, and the same planes could take turns for
        // ever while it gets no smaller. That cannot happen when the first ones go first
        let is_stuck = rounds_alike > 5;
        let next = if is_stuck {
            (0..all.len()).find(cut)
        } else {
            (0..all.len())
                .max_by(|&i, &j| beyond(ball, i).total_cmp(&beyond(ball, j)))
                .filter(cut)
        };
        // the ball is only as exact as four planes that hardly differ let it be, and then one of them is the worst
        let Some(next) = next.filter(|k| !held.contains(k)) else {
            return Some(ball);
        };
        let ties = leaving(held.map(|k| all[k]), all[next].0);
        let goes = if is_stuck {
            ties.min_by_key(|x| held[x.0])
        } else {
            // the one that is replaced the most leaves the others farthest from lying in each other
            ties.max_by(|a, b| a.1.total_cmp(&b.1))
        };
        held[goes?.0] = next;
        let smaller = touching(held.map(|k| all[k]))?;
        rounds_alike = if ball.1 - smaller.1 > 1e-12 * far {
            0
        } else {
            rounds_alike + 1
        };
        ball = smaller;
    }
    None
}

/// Which of four planes that hold a ball can make way for one that cuts it, so that the others hold it with the new one, and
/// how much of each is replaced
///
/// The pushes of the four on the ball add up to nothing. The new plane takes over a part of each, and one whose push is used
/// up first goes
fn leaving(held: [Side; 4], next: Point) -> impl Iterator<Item = (usize, f64)> {
    let [(a, _), (b, _), (c, _), (last, _)] = held;
    let (u, v, w) = (a - last, b - last, c - last);
    let (vw, wu, uv) = (v.cross(w), w.cross(u), u.cross(v));
    let size = u.dot(vw);
    let shares = |sum: Point| {
        let sum = sum - last;
        let [i, j, k] = [vw, wu, uv].map(|x| sum.dot(x) / size);
        [i, j, k, 1.0 - i - j - k]
    };
    let (push, taken) = (shares(Point::ORIGIN), shares(next));
    let used = move |k: usize| push[k].max(0.0) / taken[k];
    let can_go = move || (0..4).filter(move |&k| taken[k] > 1e-9);
    let first = can_go().map(used).fold(f64::INFINITY, f64::min);
    can_go()
        .filter(move |&k| used(k) <= first + 1e-9)
        .map(move |k| (k, taken[k]))
}

/// Four planes that close around the origin at a distance
fn ends(far: f64) -> [Side; 4] {
    let part = 3.0_f64.sqrt().recip();
    [
        [1.0, 1.0, 1.0],
        [1.0, -1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
    ]
    .map(|[x, y, z]| (Point::new(x, y, z) * part, far))
}

/// The middle and the radius of the ball that touches four planes
fn touching(sides: [Side; 4]) -> Option<(Point, f64)> {
    // without the radius, by taking the last plane from the others
    let [rest @ .., (last, base)] = sides;
    let [(a, i), (b, j), (c, k)] = rest.map(|(n, level)| (n - last, level - base));
    let (bc, ca, ab) = (b.cross(c), c.cross(a), a.cross(b));
    let size = a.dot(bc);
    // planes that hardly differ hold no ball in a place that numbers can tell
    if size.abs() < 1e-14 {
        return None;
    }
    let p = (bc * i + ca * j + ab * k) * (1.0 / size);
    Some((p, base - last.dot(p)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Dice;

    /// The largest ball that touches four of the planes and is behind all of them, by trying all fours
    fn by_trying(sides: &[Side]) -> f64 {
        let n = sides.len();
        let mut best = f64::NEG_INFINITY;
        for code in 0..n.pow(4) {
            let four = [code % n, code / n % n, code / n / n % n, code / n / n / n];
            if !four.is_sorted_by(|a, b| a < b) {
                continue;
            }
            if let Some((p, radius)) = touching(four.map(|k| sides[k]))
                && radius > best
                && sides
                    .iter()
                    .all(|(n, level)| n.dot(p) + radius <= level + 1e-9)
            {
                best = radius;
            }
        }
        best
    }

    #[test]
    fn the_largest_ball_is_the_one_that_trying_all_planes_finds() {
        let side = |x, y, z, level| (Point::new(x, y, z), level);
        let brick = [
            side(1.0, 0.0, 0.0, 5.0),
            side(-1.0, 0.0, 0.0, 1.0),
            side(0.0, 1.0, 0.0, 2.0),
            side(0.0, -1.0, 0.0, 2.0),
            side(0.0, 0.0, 1.0, 1.5),
            side(0.0, 0.0, -1.0, -0.5),
        ];
        let (p, radius) = largest_ball(&brick, 100.0).unwrap();
        assert!(
            (radius - 0.5).abs() < 1e-10 && (p.z - 1.0).abs() < 1e-10,
            "{p:?} {radius}"
        );
        let empty = [side(1.0, 0.0, 0.0, -1.0), side(-1.0, 0.0, 0.0, -1.0)];
        let radius = largest_ball(&empty, 100.0).unwrap().1;
        assert!((radius + 1.0).abs() < 1e-10, "{radius}");
        let mut r = Dice(31);
        for _ in 0..3000 {
            let count = r.between(4.0, 10.0) as usize;
            let mut sides: Vec<Side> = (0..count)
                .map(|_| {
                    let mut part = || r.between(-1.0, 1.0);
                    let n = Point::new(part(), part(), part()).unit();
                    (n, r.between(-0.2, 1.0))
                })
                .collect();
            // some lie nearly in each other, as those of a round body do
            if count > 6 {
                let (n, level) = sides[0];
                sides[1] = ((n + sides[1].0 * 1e-4).unit(), level * (1.0 + 1e-5));
            }
            let (p, radius) = largest_ball(&sides, 10.0).unwrap();
            let most = by_trying(&[&sides[..], &ends(10.0)].concat());
            assert!((radius - most).abs() < 1e-6, "{radius} {most} {sides:?}");
            assert!(
                sides
                    .iter()
                    .all(|(n, level)| n.dot(p) + radius <= level + 1e-8)
            );
        }
    }
}
