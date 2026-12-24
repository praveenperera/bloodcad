//! How well a look finds a ball that fits into two bodies
//!
//! The truth comes from the planes of bodies without dents, by a linear program. Pairs are moved into each other until the
//! largest ball in both has a size that was asked for

use rayon::prelude::*;

use super::*;
use crate::overlap::{Owner, Solid};
use crate::test_support::dents::{Deep, wrong};
use crate::test_support::{Dice, mesh};

type Face = [Point; 3];

/// The radius of the largest ball behind all planes
fn largest(sides: &[Side]) -> f64 {
    let ball = largest_ball(sides, 1e3);
    ball.unwrap_or_else(|| {
        panic!(
            "no largest ball in {:?}",
            sides
                .iter()
                .map(|(n, l)| (n.x, n.y, n.z, *l))
                .collect::<Vec<_>>()
        )
    })
    .1
}

/// Two flat ends and flat walls between them, around the z axis
fn drum(
    around: &[(f64, f64)],
    low: impl Fn(f64, f64) -> f64,
    high: impl Fn(f64, f64) -> f64,
) -> Vec<Face> {
    let n = around.len();
    let low: Vec<Point> = around
        .iter()
        .map(|&(x, y)| Point::new(x, y, low(x, y)))
        .collect();
    let high: Vec<Point> = around
        .iter()
        .map(|&(x, y)| Point::new(x, y, high(x, y)))
        .collect();
    let mut out = Vec::new();
    for k in 0..n {
        let l = (k + 1) % n;
        out.extend([[low[k], low[l], high[l]], [low[k], high[l], high[k]]]);
        if k > 0 && l > 0 {
            out.extend([[low[0], low[l], low[k]], [high[0], high[k], high[l]]]);
        }
    }
    out
}

fn tetrahedron([a, b, c, d]: [Point; 4]) -> Vec<Face> {
    vec![[a, c, b], [a, b, d], [b, c, d], [c, a, d]]
}

/// A body of rings of flat faces, as a finished ball is
fn globe(rings: usize, around: usize, size: Point) -> Vec<Face> {
    let at = |i: usize, k: usize| {
        let (up, turn) = (
            PI * i as f64 / rings as f64,
            2.0 * PI * (k % around) as f64 / around as f64,
        );
        let wide = if i == 0 || i == rings { 0.0 } else { up.sin() };
        Point::new(
            size.x * wide * turn.cos(),
            size.y * wide * turn.sin(),
            -size.z * up.cos(),
        )
    };
    let mut out = Vec::new();
    for i in 0..rings {
        for k in 0..around {
            let [a, b, c, d] = [at(i, k), at(i, k + 1), at(i + 1, k + 1), at(i + 1, k)];
            if i > 0 {
                out.push([a, b, c]);
            }
            if i + 1 < rings {
                out.push([a, c, d]);
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Wedges,
    Drums,
    Globes,
    /// Two with the same outline on each other, so that all their walls lie in one another
    Flush,
}

fn roll(r: &mut Dice, low: usize, high: usize) -> usize {
    r.between(low as f64, high as f64 + 1.0) as usize
}

fn outline(r: &mut Dice) -> Vec<(f64, f64)> {
    let most = if r.between(0.0, 1.0) < 0.5 { 6 } else { 48 };
    let n = roll(r, 3, most);
    let (wide, long) = (
        10.0_f64.powf(r.between(-0.5, 1.3)),
        10.0_f64.powf(r.between(-0.5, 1.7)),
    );
    let is_even = r.between(0.0, 1.0) < 0.5;
    let first = r.between(0.0, 2.0 * PI);
    (0..n)
        .map(|k| {
            let off = if is_even { 0.0 } else { r.between(-0.4, 0.4) };
            let turn = first + 2.0 * PI * (k as f64 + off) / n as f64;
            (wide * turn.cos(), long * turn.sin())
        })
        .collect()
}

/// An end that leans by a little or by a lot
fn end(r: &mut Dice, up: f64, wide: f64) -> impl Fn(f64, f64) -> f64 + use<> {
    let lean = if r.between(0.0, 1.0) < 0.3 {
        0.0
    } else {
        10.0_f64.powf(r.between(-4.0, 0.0))
    } / wide;
    let turn = r.between(0.0, 2.0 * PI);
    move |x, y| up + lean * wide.min(1.0) * (x * turn.cos() + y * turn.sin())
}

fn turned(r: &mut Dice, faces: &[Face]) -> Vec<Face> {
    let way = Point::new(
        r.between(-1.0, 1.0),
        r.between(-1.0, 1.0),
        r.between(-1.0, 1.0),
    )
    .unit();
    let place = Place::turn(Point::ORIGIN, way, r.between(0.0, 360.0), Point::ORIGIN);
    faces.iter().map(|f| f.map(|p| place.point(p))).collect()
}

fn body(r: &mut Dice, kind: Kind) -> Vec<Face> {
    match kind {
        Kind::Wedges => {
            let long = 10.0_f64.powf(r.between(0.0, 2.0));
            let mut p: [Point; 4] = std::array::from_fn(|_| {
                Point::new(
                    r.between(-long, long),
                    r.between(-10.0, 10.0),
                    r.between(-10.0, 10.0),
                )
            });
            if (p[1] - p[0]).cross(p[2] - p[0]).dot(p[3] - p[0]) < 0.0 {
                p.swap(1, 2);
            }
            tetrahedron(p)
        }
        Kind::Drums | Kind::Flush => {
            let around = outline(r);
            let up = r.between(0.5, 20.0);
            let faces = drum(&around, |_, _| -up, |_, _| up);
            if r.between(0.0, 1.0) < 0.3 {
                faces
            } else {
                turned(r, &faces)
            }
        }
        Kind::Globes => {
            let mut size = || 10.0_f64.powf(r.between(0.0, 1.3));
            let size = Point::new(size(), size(), size());
            let faces = globe(roll(r, 3, 12), roll(r, 3, 24), size);
            if r.between(0.0, 1.0) < 0.3 {
                faces
            } else {
                turned(r, &faces)
            }
        }
    }
}

fn pair(r: &mut Dice, kind: Kind) -> [Vec<Face>; 2] {
    if kind != Kind::Flush {
        return [body(r, kind), body(r, kind)];
    }
    let around = outline(r);
    let wide = around.iter().fold(0.0_f64, |m, &(x, y)| m.max(x.hypot(y)));
    let (one, two) = (end(r, 0.0, wide), end(r, -4.0, wide));
    [
        drum(&around, |_, _| -90.0, one),
        drum(&around, two, |_, _| 90.0),
    ]
}

/// Two bodies, of which the second one is raised until the largest ball in both has the size that is asked for
struct Pair {
    sides: [Vec<Side>; 2],
    solids: [Solid; 2],
}

impl Pair {
    fn new(faces: [Vec<Face>; 2]) -> Self {
        let sides = faces.each_ref().map(|body| {
            body.iter()
                .map(|f| (f[1] - f[0]).cross(f[2] - f[0]).unit())
                .zip(body)
                .map(|(n, f)| (n, n.dot(f[0])))
                .collect()
        });
        let solids = faces.each_ref().map(|f| Solid::new(mesh(f), Owner::Nobody));
        Self { sides, solids }
    }

    fn ball(&self, up: f64) -> f64 {
        let raised = self.sides[1]
            .iter()
            .map(|&(n, level)| (n, level + n.z * up));
        largest(
            &self.sides[0]
                .iter()
                .copied()
                .chain(raised)
                .collect::<Vec<_>>(),
        )
    }

    fn height_for(&self, radius: f64) -> Option<f64> {
        let (mut low, mut high) = (0.0, 400.0);
        if self.ball(low) < radius {
            return None;
        }
        for _ in 0..45 {
            let middle = (low + high) / 2.0;
            if self.ball(middle) >= radius {
                low = middle
            } else {
                high = middle
            }
        }
        Some(low)
    }

    /// Whether a look finds that both share material when the second one is raised
    fn is_seen(&self, up: f64) -> bool {
        let [a, b] = &self.solids;
        let mut moved = Moved::new(&b.tree);
        moved.move_to(Place {
            at: Point::new(0.0, 0.0, up),
            ..Place::AS_IT_IS
        });
        let (ours, theirs) = (&b.mesh.triangles()[..1], &a.mesh.triangles()[..1]);
        matches!(moved.meets(&a.tree, ours, theirs, 1.0), Meeting::Overlap(_))
    }
}

/// The numbers of pairs in which a ball of a width is not seen, and how many pairs were looked at
fn unseen(kind: Kind, wide: f64, pairs: std::ops::Range<u64>) -> (Vec<u64>, usize) {
    let looks: Vec<(u64, bool)> = pairs
        .into_par_iter()
        .filter_map(|number| {
            let mut r = Dice(number.wrapping_mul(0x9e37_79b9_1234_5677));
            let p = Pair::new(pair(&mut r, kind));
            let is_thin = p.sides.iter().any(|s| largest(s) < 0.1);
            let up = if is_thin {
                None
            } else {
                p.height_for(wide / 2.0)
            };
            up.map(|up| (number, p.is_seen(up)))
        })
        .collect();
    let missed = looks.iter().filter(|x| !x.1).map(|x| x.0).collect();
    (missed, looks.len())
}

/// What a movement takes for granted, tried out. `PAIRS` and `SEED` ask for more pairs or other ones
#[test]
fn a_look_sees_every_ball_that_a_movement_takes_as_seen() {
    let asked =
        |name, usual| std::env::var(name).map_or(usual, |x| x.parse().expect("this is a number"));
    let (pairs, seed): (u64, u64) = (asked("PAIRS", 250), asked("SEED", 0));
    for kind in [Kind::Wedges, Kind::Drums, Kind::Globes, Kind::Flush] {
        for wide in [UNSEEN + 1e-6, 0.0115, 0.02, 0.05] {
            let first = seed * 1_000_000;
            let (missed, count) = unseen(kind, wide, first..first + pairs);
            assert!(count as u64 > pairs / 3, "{kind:?}: {count}");
            assert!(missed.is_empty(), "{kind:?} {wide} of {count}: {missed:?}");
        }
    }
}

/// With five places along each line instead of eleven, this ball of 0.011 mm lay between two of them
#[test]
fn a_look_sees_a_ball_between_the_middle_and_the_end_of_a_line() {
    let at = |p: [[f64; 3]; 4]| {
        let [a, b, c, d] = p.map(|[x, y, z]| Point::new(x, y, z));
        if (b - a).cross(c - a).dot(d - a) < 0.0 {
            tetrahedron([a, c, b, d])
        } else {
            tetrahedron([a, b, c, d])
        }
    };
    let pair = Pair::new([
        at([
            [-28.0, -10.0, 7.0],
            [-11.0, -46.0, -9.0],
            [4.0, 28.0, -7.0],
            [37.0, -2.0, 1.0],
        ]),
        at([
            [-21.0, 38.0, -36.0],
            [-5.0, -54.0, -38.0],
            [29.0, 36.0, -37.0],
            [-17.0, 9.0, 55.0],
        ]),
    ]);
    let ball = pair.ball(42.6044);
    assert!((ball - 0.0055).abs() < 0.0001, "{ball}");
    assert!(pair.is_seen(42.6044));
    assert!(!pair.is_seen(42.7));
}

/// A movement promises this only for parts without dents. Here is what was tried with them
#[test]
fn a_look_sees_balls_beside_dents_too() {
    let asked = [
        Deep::Touch,
        Deep::Ball(UNSEEN + 1e-6),
        Deep::Ball(0.02),
        Deep::Ball(0.05),
        Deep::Far,
    ];
    let wrong = wrong(&asked, |pair, far| {
        let [a, b] = pair.faces(0.0).map(|f| Solid::new(mesh(&f), Owner::Nobody));
        let mut moved = Moved::new(&b.tree);
        moved.move_to(Place {
            at: pair.step(far),
            ..Place::AS_IT_IS
        });
        let (ours, theirs) = (&b.mesh.triangles()[..1], &a.mesh.triangles()[..1]);
        matches!(moved.meets(&a.tree, ours, theirs, 1.0), Meeting::Overlap(_))
    });
    assert!(wrong.is_empty(), "{}: {wrong:?}", wrong.len());
}
