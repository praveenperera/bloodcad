//! Walls between bores, pockets, grooves and hollows at places that dice choose, against the distance between them that is
//! worked out from their corners

use crate::dice::{Dice, rounds};
use crate::shapes::{P, Shape, all, block, faces, inside_out};
use crate::thin::{Flat, all_thinnest, plate, rect, round, turned};

fn between(dice: &mut Dice, low: f64, high: f64) -> f64 {
    low + (high - low) * dice.roll(1 << 20) as f64 / f64::from(1 << 20)
}

fn dot(a: P, b: P) -> f64 {
    (0..3).map(|k| a[k] * b[k]).sum()
}

fn along(a: P, b: P, share: f64) -> P {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * share)
}

fn from_to(a: P, b: P) -> P {
    [0, 1, 2].map(|k| b[k] - a[k])
}

fn cross(a: P, b: P) -> P {
    [0, 1, 2].map(|k| {
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        a[i] * b[j] - a[j] * b[i]
    })
}

fn far(a: P, b: P) -> f64 {
    let d = from_to(a, b);
    dot(d, d).sqrt()
}

/// From a place to a piece of a line
fn to_line(p: P, [a, b]: [P; 2]) -> f64 {
    let way = from_to(a, b);
    let share = (dot(from_to(a, p), way) / dot(way, way)).clamp(0.0, 1.0);
    far(p, along(a, b, share))
}

/// Between two pieces of lines
fn between_lines(one: [P; 2], two: [P; 2]) -> f64 {
    let [a, b] = one;
    let [c, d] = two;
    let (u, v) = (from_to(a, b), from_to(c, d));
    let (uu, uv, vv) = (dot(u, u), dot(u, v), dot(v, v));
    let apart = from_to(a, c);
    let spread = uu * vv - uv * uv;
    let mut least = to_line(a, two)
        .min(to_line(b, two))
        .min(to_line(c, one))
        .min(to_line(d, one));
    if spread > 1e-9 {
        let (x, y) = (dot(apart, u), dot(apart, v));
        let (s, t) = ((x * vv - y * uv) / spread, (x * uv - y * uu) / spread);
        if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
            least = least.min(far(along(a, b, s), along(c, d, t)));
        }
    }
    least
}

/// From a place to a triangle, if it lies straight over it
fn over_face(p: P, [a, b, c]: [P; 3]) -> Option<f64> {
    let n = cross(from_to(a, b), from_to(a, c));
    let is_inside = [(a, b), (b, c), (c, a)]
        .iter()
        .all(|&(q, r)| dot(cross(from_to(q, r), from_to(q, p)), n) >= 0.0);
    is_inside.then(|| (dot(from_to(a, p), n) / dot(n, n).sqrt()).abs())
}

/// Between two bodies without dents that do not meet, from each edge, corner and face of both
fn between_bodies(one: &[[P; 3]], two: &[[P; 3]]) -> f64 {
    let mut least = f64::INFINITY;
    for s in one {
        for t in two {
            for i in 0..3 {
                for j in 0..3 {
                    let (e, f) = ([s[i], s[(i + 1) % 3]], [t[j], t[(j + 1) % 3]]);
                    least = least.min(between_lines(e, f));
                }
                let straight = [over_face(s[i], *t), over_face(t[i], *s)];
                least = straight.into_iter().flatten().fold(least, f64::min);
            }
        }
    }
    least
}

/// Whether one of the upright faces of two bores has all of the other one on its outer side
fn are_bores_apart(one: &[[P; 3]], two: &[[P; 3]]) -> bool {
    one.iter()
        .chain(two)
        .any(|t| is_apart_along(cross(from_to(t[0], t[1]), from_to(t[0], t[2])), one, two))
}

/// Whether one of the faces of two bodies without dents has all of the other one on its outer side, or a plane along an edge
/// of each has them on both sides
fn are_apart(one: &[[P; 3]], two: &[[P; 3]]) -> bool {
    let sides = |s: &[[P; 3]]| -> Vec<P> {
        s.iter()
            .flat_map(|t| [0, 1, 2].map(|k| from_to(t[k], t[(k + 1) % 3])))
            .collect()
    };
    are_bores_apart(one, two)
        || sides(one).into_iter().any(|u| {
            sides(two)
                .into_iter()
                .any(|v| is_apart_along(cross(u, v), one, two))
        })
}

/// Whether some room is left between two bodies along a way
fn is_apart_along(way: P, one: &[[P; 3]], two: &[[P; 3]]) -> bool {
    let size = dot(way, way).sqrt();
    if size < 1e-6 {
        return false;
    }
    let ends = |s: &[[P; 3]]| {
        s.iter()
            .flatten()
            .map(|&p| dot(p, way) / size)
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[l, h], x| {
                [l.min(x), h.max(x)]
            })
    };
    let ([a, b], [c, d]) = (ends(one), ends(two));
    b + 0.02 < c || d + 0.02 < a
}

/// Fails unless the thinnest wall is found with a limit above it and with one far above it, and none with one below it
#[track_caller]
fn expect(shape: &[[P; 3]], thick: f64, what: &str) {
    let found = all_thinnest(shape, &[thick - 0.002, thick + 0.002, 1.5 * thick]);
    assert_eq!(found[0], None, "{what}: {thick}");
    for f in &found[1..] {
        assert!(
            f.is_some_and(|t| (t - thick).abs() < 0.0011),
            "{what}: {f:?} in place of {thick}"
        );
    }
}

/// A turn that is none in one of three rounds
fn any_turn(dice: &mut Dice) -> P {
    if dice.roll(3) == 0 {
        [0.0; 3]
    } else {
        [0; 3].map(|_| between(dice, -180.0, 180.0))
    }
}

fn upright(o: &[Flat]) -> Shape {
    let lift = |[x, y]: Flat, z| [x, y, z];
    (0..o.len())
        .flat_map(|i| {
            let (a, b) = (o[i], o[(i + 1) % o.len()]);
            [
                [lift(a, 0.0), lift(b, 0.0), lift(b, 1.0)],
                [lift(a, 0.0), lift(b, 1.0), lift(a, 1.0)],
            ]
        })
        .collect()
}

#[test]
fn plates_with_bores_and_pockets() {
    let mut dice = Dice(71);
    let mut tried = 0;
    while tried < rounds() / 4 {
        let size = [
            between(&mut dice, 15.0, 40.0),
            between(&mut dice, 15.0, 30.0),
        ];
        let mut outlines = vec![rect([0.0; 2], size)];
        for _ in 0..2 + dice.roll(4) {
            let r = between(&mut dice, 1.0, 5.0);
            let at = size.map(|s| between(&mut dice, r + 0.05, s - r - 0.05));
            // a bore, or a pocket with three corners or more
            let sides = [3, 4, 4, 5, 6, 24, 40, 63][dice.roll(8)];
            outlines.push(round(r, at, sides, between(&mut dice, 0.0, 1.0)));
        }
        let walls: Vec<Shape> = outlines.iter().map(|o| upright(o)).collect();
        // bores that meet are left out, and all that is so near that it is no wall
        let apart = (1..walls.len()).all(|i| (1..i).all(|j| are_bores_apart(&walls[i], &walls[j])));
        if !apart {
            continue;
        }
        let high = 60.0;
        let mut thick = f64::INFINITY;
        for i in 0..walls.len() {
            for j in 0..i {
                thick = thick.min(between_bodies(&walls[i], &walls[j]));
            }
        }
        if thick < 0.02 {
            continue;
        }
        tried += 1;
        let shape = turned(&plate(&outlines, [0.0, high]), any_turn(&mut dice));
        expect(&shape, thick, &format!("{outlines:?}"));
    }
}

#[test]
fn plates_with_grooves_from_both_sides() {
    let mut dice = Dice(72);
    for _ in 0..rounds() / 4 {
        let (long, high) = (60.0, between(&mut dice, 2.0, 12.0));
        // the deepest place of a groove, and how far its sides go to both sides on the way up. One can lean over
        let mut groove = |deepest: f64| {
            let deep = between(&mut dice, 0.3, deepest);
            let x = between(&mut dice, 27.0, 33.0);
            let left = between(&mut dice, -0.4, 1.4) * deep;
            let right = between(&mut dice, 0.1, 1.4) * deep;
            [[x - left, 0.0], [x, deep], [x + right.max(0.2 - left), 0.0]]
        };
        let upper = groove(high - 0.05).map(|[x, y]| [x, high - y]);
        let lower = groove(high - 0.05);
        let (one, two) = (upright(&upper), upright(&lower));
        if !are_bores_apart(&one, &two) {
            continue;
        }
        let thick = between_bodies(&one, &two)
            .min(upper[1][1])
            .min(high - lower[1][1]);
        let [a, b, c] = upper;
        let [d, e, f] = lower;
        let outline = vec![
            [0.0, 0.0],
            d,
            e,
            f,
            [long, 0.0],
            [long, high],
            c,
            b,
            a,
            [0.0, high],
        ];
        let shape = turned(&plate(&[outline], [0.0, 40.0]), any_turn(&mut dice));
        if thick > 0.02 {
            expect(&shape, thick, &format!("{upper:?} {lower:?} {high}"));
        }
    }
}

/// Some body without dents, about 1 to 6 mm across
fn any_body(dice: &mut Dice) -> Shape {
    let size = [0; 3].map(|_| between(dice, 1.0, 6.0));
    let body = match dice.roll(4) {
        0 => block(size, size.map(|s| -s / 2.0)),
        1 => {
            let [x, y, z] = size.map(|s| s / 2.0);
            let points = [[x, y, z], [-x, -y, z], [-x, y, -z], [x, -y, -z]];
            faces(&points, &[[0, 1, 3], [0, 3, 2], [0, 2, 1], [1, 2, 3]])
        }
        2 => crate::thin::gem([0.0; 3], size.map(|s| s / 2.0)),
        _ => {
            let sides = 3 + dice.roll(9) as u32;
            plate(
                &[round(size[0] / 2.0, [0.0; 2], sides, 0.0)],
                [0.0, size[1]],
            )
        }
    };
    let angles = [0; 3].map(|_| between(dice, 0.0, 360.0));
    turned(&body, angles)
}

fn shifted(shape: &[[P; 3]], by: P) -> Shape {
    crate::shapes::moved(shape, |p| [0, 1, 2].map(|k| p[k] + by[k]))
}

#[test]
fn hollows_beside_each_other() {
    let mut dice = Dice(73);
    let mut tried = 0;
    while tried < rounds() / 4 {
        let outer = block([20.0; 3], [0.0; 3]);
        let mut hollows: Vec<Shape> = Vec::new();
        for _ in 0..2 + dice.roll(3) {
            let body = any_body(&mut dice);
            // from the middle of its box to somewhere in the block
            let mut by = [0.0; 3];
            for (k, b) in by.iter_mut().enumerate() {
                let ends = body.iter().flatten().map(|p| p[k]);
                let (l, h) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), x| {
                    (l.min(x), h.max(x))
                });
                *b = between(&mut dice, 0.05 - l, 19.95 - h);
            }
            hollows.push(shifted(&body, by));
        }
        let is_clear =
            (0..hollows.len()).all(|i| (0..i).all(|j| are_apart(&hollows[i], &hollows[j])));
        if !is_clear {
            continue;
        }
        tried += 1;
        let mut thick = f64::INFINITY;
        for (i, h) in hollows.iter().enumerate() {
            for p in h.iter().flatten() {
                thick = p.iter().fold(thick, |all, &x| all.min(x).min(20.0 - x));
            }
            for other in &hollows[..i] {
                thick = thick.min(between_bodies(h, other));
            }
        }
        let shape = all(&[outer, inside_out(&hollows.concat())]);
        let shape = turned(&shape, any_turn(&mut dice));
        expect(&shape, thick, &format!("{hollows:?}"));
    }
}
