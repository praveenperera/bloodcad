//! The largest ball behind a few planes

use crate::double::{Double, Number};
use crate::point::Point;

/// A plane: its normal, which points away from the material, and how far along that it lies
pub(crate) type Side = (Point, f64);

/// How far a ball may reach beyond a plane by rounding, in mm
const BEYOND: f64 = 1e-9;

/// How much larger another ball may be, as far as the planes tell, in mm. Nobody asks for one so closely: the smallest balls
/// that are looked for may be 0.000002 mm smaller
const LARGER: f64 = 1e-7;

/// The middle and the radius of the largest ball behind all planes around the origin, or nothing when that cannot be told
///
/// A radius below zero says that no place is behind all of them. A ball that has room for more than `far` is cut there, so
/// it always has an end
///
/// Where planes hardly differ, the place at which they hold the ball is lost in rounding. So an answer counts only when it
/// is behind all planes and its four show that no other ball is larger, and otherwise the same is done with twice the digits
pub(crate) fn largest_ball(sides: &[Side], far: f64) -> Option<(Point, f64)> {
    let all: Vec<Side> = sides.iter().copied().chain(ends(far)).collect();
    let sure = |ball: &Ball| ball.is_sure(&all);
    held::<f64>(&all, far)
        .filter(sure)
        .or_else(|| held::<Double>(&all, far).filter(sure))
        .map(|ball| (ball.middle, ball.radius))
}

/// A ball that four planes hold
struct Ball {
    middle: Point,
    radius: f64,
    /// No ball behind the four has a larger radius
    most: f64,
}

impl Ball {
    fn is_sure(&self, all: &[Side]) -> bool {
        self.most - self.radius <= LARGER
            && all
                .iter()
                .all(|(n, level)| n.dot(self.middle) + self.radius <= level + BEYOND)
    }
}

/// The same with numbers of one kind. The last four planes close around the origin
///
/// It begins with these. Then the plane that the ball is most beyond takes the place of one of the four that hold it, and the
/// ball gets smaller, until it is behind all of them
fn held<N: Number>(all: &[Side], far: f64) -> Option<Ball> {
    let planes: Vec<Plane<N>> = all.iter().map(|&side| Plane::of(side)).collect();
    // more digits help the place and not this, or planes that hardly differ would take turns over what rounding leaves
    let little = N::from(BEYOND / 10.0);
    let mut held = [4, 3, 2, 1].map(|k| all.len() - k);
    let mut ball = touching(held.map(|k| planes[k]))?;
    // between two planes that face each other the ball can lie in many places and gets no smaller for a while. Then the same
    // planes can take turns for ever when each time the one that is worst comes in. The first one that is any too far in and
    // the first one that can go never do, which is known as Bland's rule. It takes more steps, so it comes second
    let usual = 40 + 2 * all.len();
    for step in 0..10 * usual {
        let is_in_order = step >= usual;
        let mut next = None;
        let mut most = little;
        for (k, plane) in planes.iter().enumerate() {
            let by = dot(plane.way, ball.0) + ball.1 - plane.level;
            if by > most {
                next = Some(k);
                most = by;
                if is_in_order && !held.contains(&k) {
                    break;
                }
            }
        }
        // the ball is only as exact as four planes that hardly differ let it be, and then one of them is the worst
        let Some(next) = next.filter(|k| !held.contains(k)) else {
            let [x, y, z] = ball.0.map(N::near);
            return Some(Ball {
                middle: Point::new(x, y, z),
                radius: ball.1.near(),
                most: most_behind(held.map(|k| planes[k]), far),
            });
        };
        let first = is_in_order.then_some(held);
        let goes = leaving(held.map(|k| planes[k].way), planes[next].way, first)?;
        held[goes] = next;
        ball = touching(held.map(|k| planes[k]))?;
    }
    None
}

/// The radius that no ball behind four planes exceeds which has its middle no further out than the ends
///
/// Each plane says that the way of the middle along its normal and the radius together are at most its level. With weights
/// that are not below zero and make one together, the sum says the same of the radius alone, but for what the weighted
/// normals do not cancel
fn most_behind<N: Number>(sides: [Plane<N>; 4], far: f64) -> f64 {
    let zero = N::from(0.0);
    let ways = sides.map(|side| side.way);
    let weights = Shares::of(ways)
        .taken([zero; 3])
        .map(|w| if w > zero { w } else { zero });
    let all = weights.into_iter().fold(zero, |a, b| a + b);
    let mut level = zero;
    let mut rest = [zero; 3];
    for (side, w) in sides.iter().zip(weights) {
        level = level + w * side.level;
        rest = [0, 1, 2].map(|x| rest[x] + w * side.way[x]);
    }
    // the corners between the ends lie three times as far out as the ends do
    let rest = (dot(rest, rest).near().sqrt() / all.near()) * 3.0 * far;
    (level / all).near() + rest
}

/// A way in space
type Way<N> = [N; 3];

#[derive(Clone, Copy)]
struct Plane<N> {
    way: Way<N>,
    level: N,
}

impl<N: Number> Plane<N> {
    fn of((n, level): Side) -> Self {
        Self {
            way: [n.x, n.y, n.z].map(N::from),
            level: level.into(),
        }
    }
}

fn dot<N: Number>(a: Way<N>, b: Way<N>) -> N {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross<N: Number>(a: Way<N>, b: Way<N>) -> Way<N> {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn less<N: Number>(a: Way<N>, b: Way<N>) -> Way<N> {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Tells how four normals share in a sum of all
struct Shares<N> {
    last: Way<N>,
    turns: [Way<N>; 3],
    /// How far the four are from lying in one plane, as six times the volume between their ends
    size: N,
}

impl<N: Number> Shares<N> {
    fn of([a, b, c, last]: [Way<N>; 4]) -> Self {
        let (u, v, w) = (less(a, last), less(b, last), less(c, last));
        let turns = [cross(v, w), cross(w, u), cross(u, v)];
        Self {
            last,
            turns,
            size: dot(u, turns[0]),
        }
    }

    /// The parts of the four, one in all, that make a way together
    fn taken(&self, way: Way<N>) -> [N; 4] {
        let way = less(way, self.last);
        let [i, j, k] = self.turns.map(|x| dot(way, x) / self.size);
        [i, j, k, N::from(1.0) - i - j - k]
    }

    /// What rounding can do to a part
    fn little(&self) -> N {
        N::from(1e2 * N::ROUNDING / self.size.near().abs())
    }
}

/// Which of four planes that hold a ball makes way for one that cuts it, so that the others hold it with the new one
///
/// The pushes of the four on the ball add up to nothing. The new plane takes over a part of each, and one whose push is used
/// up first goes. Where a few are used up at once, that is the one with the lowest number, if there are numbers
fn leaving<N: Number>(
    ways: [Way<N>; 4],
    next: Way<N>,
    numbers: Option<[usize; 4]>,
) -> Option<usize> {
    let zero = N::from(0.0);
    let shares = Shares::of(ways);
    let (push, taken) = (shares.taken([zero; 3]), shares.taken(next));
    let little = shares.little();
    let push = push.map(|p| if p > zero { p } else { zero });
    let can_go = || (0..4).filter(|&k| taken[k] > little);
    let first = can_go()
        .map(|k| push[k] / taken[k])
        .reduce(|a, b| if b < a { b } else { a })?;
    // told by what is left of a push. Between normals that nearly lie in one plane all parts get so large that the ratios of
    // different pushes hardly differ
    let ties = can_go().filter(|&k| push[k] - first * taken[k] <= little);
    if let Some(numbers) = numbers {
        return ties.min_by_key(|&k| numbers[k]);
    }
    // the one that is replaced the most leaves the others farthest from lying in each other
    ties.max_by(|&i, &j| taken[i].near().total_cmp(&taken[j].near()))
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
fn touching<N: Number>(sides: [Plane<N>; 4]) -> Option<(Way<N>, N)> {
    // without the radius, by taking the last plane from the others
    let [rest @ .., last] = sides;
    let [(a, i), (b, j), (c, k)] = rest.map(|s| (less(s.way, last.way), s.level - last.level));
    let (bc, ca, ab) = (cross(b, c), cross(c, a), cross(a, b));
    let size = dot(a, bc);
    // planes that hardly differ hold no ball in a place that numbers can tell
    if size.near().abs() < 1e2 * N::ROUNDING {
        return None;
    }
    let p = [0, 1, 2].map(|x| (bc[x] * i + ca[x] * j + ab[x] * k) / size);
    Some((p, last.level - dot(last.way, p)))
}

#[cfg(test)]
#[expect(clippy::disallowed_methods, reason = "a test needs no last bit")]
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
            if let Some(([x, y, z], radius)) = touching(four.map(|k| Plane::<f64>::of(sides[k])))
                && radius > best
                && sides
                    .iter()
                    .all(|(n, level)| n.dot(Point::new(x, y, z)) + radius <= level + 1e-9)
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

    /// Two boxes that hardly differ, so that each plane lies nearly in another one, and faces another one
    fn hardly_two(r: &mut Dice) -> Vec<Side> {
        let mut way = |size: f64| {
            let mut part = || size * r.between(-1.0, 1.0);
            Point::new(part(), part(), part())
        };
        let (x, y) = (way(1.0).unit(), way(1.0));
        let y = x.cross(y).unit();
        let axes = [x, y, x.cross(y)];
        let size = 10.0_f64.powf(r.between(-0.5, 1.5));
        let at = r.between(-1.0, 1.0) * 30.0;
        let half: Vec<f64> = (0..3).map(|_| size * r.between(0.2, 2.0)).collect();
        let little = 10.0_f64.powf(r.between(-9.0, -1.0));
        let around = Point::new(
            r.between(-1.0, 1.0),
            r.between(-1.0, 1.0),
            r.between(-1.0, 1.0),
        );
        let up = [0.0, 1e-7, 1e-3, half[2]][r.between(0.0, 4.0) as usize % 4];
        let box_of = |turn: f64, up: f64| {
            let axes = axes.map(|n| (n + around.cross(n) * turn).unit());
            let half = &half;
            (0..3)
                .flat_map(move |k| {
                    let to = at + if k == 2 { up } else { 0.0 };
                    [(axes[k], to + half[k]), (axes[k] * -1.0, half[k] - to)]
                })
                .collect::<Vec<_>>()
        };
        [box_of(0.0, 0.0), box_of(little, up)].concat()
    }

    /// The sides of two drums on one axis, each as its triangles have it, so that most come a few times and differ by rounding
    /// only. All around the drums lie in one plane but for that
    fn drums(r: &mut Dice) -> Vec<Side> {
        let mut way = |size: f64| {
            let mut part = || size * r.between(-1.0, 1.0);
            Point::new(part(), part(), part())
        };
        let up = way(1.0).unit();
        let x = up.cross(way(1.0)).unit();
        let y = up.cross(x);
        let around = r.between(3.0, 50.0) as usize;
        let wide = r.between(0.3, 10.0);
        let round = (0..around).map(|k| {
            let (sin, cos) = (k as f64 / around as f64 * std::f64::consts::TAU).sin_cos();
            ((x * cos + y * sin).unit(), wide * (1.0 + 0.3 * sin))
        });
        let ends = [(up, r.between(0.1, 9.0)), (up * -1.0, r.between(0.1, 9.0))];
        let all: Vec<Side> = round.chain(ends).collect();
        let noise = 10.0_f64.powf(r.between(-16.0, -13.0));
        let mut out = Vec::new();
        for _ in 0..r.between(2.0, 5.0) as usize {
            for &(n, level) in &all {
                let mut part = || noise * r.between(-1.0, 1.0);
                let off = Point::new(part(), part(), part());
                out.push(((n + off).unit(), level * (1.0 + part())));
            }
        }
        out
    }

    /// What there is around a place in a thin gap: walls of a few flat pieces that hardly differ, and across the gap their exact
    /// opposites
    fn gap(r: &mut Dice) -> Vec<Side> {
        let mut way = |size: f64| {
            let mut part = || size * r.between(-1.0, 1.0);
            Point::new(part(), part(), part())
        };
        let (n, x) = (way(1.0).unit(), way(1.0).unit());
        let y = x.cross(way(1.0)).unit();
        let is_straight = r.between(0.0, 1.0) < 0.5;
        let axes = if is_straight {
            [0, 1, 2].map(crate::point::axis)
        } else {
            [x, y, x.cross(y)]
        };
        let around = axes.into_iter().flat_map(|n| [n, n * -1.0]);
        let mut out: Vec<Side> = around.map(|n| (n, r.between(0.0, 20.0))).collect();
        let mut power = |low, high| 10.0_f64.powf(r.between(low, high));
        let (little, noise) = (power(-6.5, -0.5), power(-9.0, -5.0));
        let walls = [power(-4.0, -1.0), power(-4.0, -1.0)];
        let ways: Vec<Point> = (0..r.between(2.0, 7.0) as usize)
            .map(|_| {
                let mut part = || little * r.between(-1.0, 1.0);
                (n + Point::new(part(), part(), part())).unit()
            })
            .collect();
        for (side, far) in [1.0, -1.0].into_iter().zip(walls) {
            for &n in &ways {
                if r.between(0.0, 1.0) < 0.9 {
                    out.push((n * side, far + noise * r.between(-1.0, 1.0)));
                }
            }
        }
        out
    }

    #[test]
    fn planes_across_a_thin_gap_do_not_take_turns_for_ever() {
        let mut r = Dice(8);
        for k in 0..30_000 {
            let (sides, far) = (gap(&mut r), r.between(5.0, 100.0));
            // it counts only when four planes show that no other ball is larger
            assert!(largest_ball(&sides, far).is_some(), "{k} {far}: {sides:?}");
        }
    }

    #[test]
    fn planes_that_hardly_differ_hold_a_ball_too() {
        let mut r = Dice(5);
        let mut unsure = 0;
        for k in 0..30_000 {
            let sides = if k % 3 == 0 {
                drums(&mut r)
            } else {
                hardly_two(&mut r)
            };
            let all: Vec<Side> = sides.iter().copied().chain(ends(1e3)).collect();
            let exact = held::<Double>(&all, 1e3).filter(|ball| ball.is_sure(&all));
            let exact = exact.unwrap_or_else(|| panic!("{k}: {sides:?}"));
            let (_, radius) = largest_ball(&sides, 1e3).unwrap();
            assert!((radius - exact.radius).abs() < LARGER, "{k}: {sides:?}");
            unsure += u32::from(held::<f64>(&all, 1e3).is_none_or(|ball| !ball.is_sure(&all)));
        }
        // without the second try these would have no answer, and with ties told by ratios alone there are 1,800 of them
        assert!((1000..1300).contains(&unsure), "{unsure}");
    }
}

#[cfg(test)]
mod proven;
