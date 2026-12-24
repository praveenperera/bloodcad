//! Ties between this crate and what `rust/proofs/lean` proves
//!
//! Lean works the examples out without rounding, or with the rounding of a processor in `exact.txt`.
//! These tests are evidence that the formulas of the proofs are those of the code. They need no Lean

use crate::affine::Affine;
use crate::gap::{closest_on_triangles, point_triangle_gap2, segment_gap2, triangle_gap2};
use crate::ids::{Id, PointId, Side, Table};
use crate::in_file::{grain, point_in_file};
use crate::mesh::volume_inside;
use crate::nearest::closest_on_triangle;
use crate::plane::{Axis, Direction, Plane};
use crate::primitive::{RingOptions, RoundOptions, cone, cylinder, sphere, torus};
use crate::solid::Solid;
use crate::test_support::cube;
use crate::tolerance::Tolerance;
use crate::trig::{atan2, hypot, pow};
use crate::vector::{ORIGIN, V3, v3};

const MAPS: &str = include_str!("../../../proofs/lean/examples/maps.txt");
const SOLIDS: &str = include_str!("../../../proofs/lean/examples/solids.txt");
const GAPS: &str = include_str!("../../../proofs/lean/examples/gaps.txt");
/// The examples of `exact.rs`, with numbers as the bits of floats
pub(crate) const EXACT: &str = include_str!("../../../proofs/lean/examples/exact.txt");

/// What a line of an example gives, and what Lean found
pub(crate) type Example<'a> = (Vec<&'a str>, Vec<&'a str>);

/// The examples with this name, and at least `least` of them, so that an empty file is no proof
pub(crate) fn examples<'a>(file: &'a str, name: &str, least: usize) -> Vec<Example<'a>> {
    let all: Vec<Example> = file
        .lines()
        .filter_map(|line| {
            let (given, found) = line.split_once('=').expect("a line with an answer");
            let mut given = given.split_whitespace();
            (given.next() == Some(name))
                .then(|| (given.collect(), found.split_whitespace().collect()))
        })
        .collect();
    assert!(all.len() >= least, "only {} examples of {name}", all.len());
    all
}

/// Whole numbers
pub(crate) fn whole<T: std::str::FromStr>(words: &[&str]) -> Vec<T> {
    let read = |w: &&str| w.parse().ok().expect("a whole number");
    words.iter().map(read).collect()
}

/// Fractions such as `-3/5`, as the closest floats
fn fractions(words: &[&str]) -> Vec<f64> {
    let read = |w: &&str| {
        let (a, b) = w.split_once('/').unwrap_or((w, "1"));
        a.parse::<f64>().unwrap() / b.parse::<f64>().unwrap()
    };
    words.iter().map(read).collect()
}

fn place(n: &[f64]) -> V3 {
    v3(n[0], n[1], n[2])
}

fn map(n: &[f64]) -> Affine {
    Affine {
        x: place(n),
        y: place(&n[3..]),
        z: place(&n[6..]),
        origin: place(&n[9..]),
    }
}

/// Whether a map and its determinant are those from Lean, but for a few steps of rounding
fn assert_same(m: Affine, found: &[&str], reach: f64) {
    let slack = 64.0 * f64::EPSILON * (1.0 + reach);
    let found = fractions(found);
    let there = map(&found);
    for (a, b) in m.columns().into_iter().zip(there.columns()) {
        assert!((a - b).len() <= slack, "{m:?} is not {there:?}");
    }
    let det = m.x.cross(m.y).dot(m.z);
    assert!(
        (det - found[12]).abs() <= slack,
        "{det} is not {}",
        found[12]
    );
    assert_eq!(m.mirrors(), found[12] < 0.0);
}

#[test]
fn maps_are_those_of_the_proofs() {
    for (given, found) in examples(MAPS, "turn", 200) {
        let g = fractions(&given);
        let axis = Axis {
            through: place(&g[5..]),
            direction: Direction::new(place(&g[2..])).unwrap(),
        };
        let turn = Affine::turn(atan2(g[0], g[1]).to_degrees(), axis);
        assert_same(turn, &found, axis.through.len());
    }
    for (given, found) in examples(MAPS, "mirror", 20) {
        let g = fractions(&given);
        let (normal, origin) = (Direction::new(place(&g)).unwrap(), place(&g[3..]));
        let mirror = Affine::mirror(Plane::facing(origin, normal).unwrap());
        assert_same(mirror, &found, origin.len());
    }
    for (given, found) in examples(MAPS, "then", 20) {
        let g = fractions(&given);
        let first = map(&g);
        // the second map stretches by up to 3 and moves by less than 20
        let reach = 4.0 * first.origin.len() + 20.0;
        assert_same(first.then(map(&g[12..])), &found, reach);
    }
}

fn rows(s: &Solid) -> (Vec<usize>, Vec<usize>) {
    (
        s.corners().iter().map(|c| c.row()).collect(),
        s.pair().iter().map(|h| h.row()).collect(),
    )
}

/// What `Closed` in `Proofs/Mesh.lean` says
fn assert_closed(s: &Solid) {
    let corner = |h: Side| s.corners()[h];
    for (h, &g) in s.pair().numbered() {
        assert_eq!(s.pair()[g], h);
        assert_eq!(corner(g), corner(h.after()));
        assert_eq!(corner(g.after()), corner(h));
    }
}

#[test]
fn sides_mirrored_sides_and_volumes_are_those_of_the_proofs() {
    let (given, found) = examples(SOLIDS, "pairs", 1).remove(0);
    let corners: Vec<usize> = whole(&given);
    let points: Table<PointId, V3> = [
        ORIGIN,
        v3(4.0, 3.0, 0.0),
        v3(4.0, 0.0, 0.0),
        v3(0.0, 3.0, 0.0),
        v3(1.0, 1.0, 5.0),
    ]
    .into_iter()
    .collect();
    let triangles = corners.as_chunks::<3>().0.iter();
    let triangles = triangles.map(|t| t.map(PointId::new)).collect();
    let s = Solid::from_triangles(points, triangles, None).unwrap();
    // points get their numbers in the order in which triangles use them, as they have them here
    assert_eq!(rows(&s), (corners, whole(&found)));
    let flip = Affine::scale(-1.0, 1.0, 1.0, ORIGIN);
    let (corners, pair) = rows(&s.moved(flip).unwrap());
    let (_, found) = examples(SOLIDS, "mirrored", 1).remove(0);
    assert_eq!([corners, pair].concat(), whole(&found));
    for (given, found) in examples(SOLIDS, "volume", 60) {
        let (g, found) = (fractions(&given), fractions(&found)[0]);
        let moved = s.moved(map(&g)).unwrap();
        // six products of three lengths below 200 mm
        let slack = 64.0 * f64::EPSILON * pow(200.0, 3.0);
        let far = volume_inside(moved.places(), place(&g[12..]));
        assert!((far - found).abs() <= slack, "{far} is not {found}");
        for own in [moved.volume(), moved.volume_props().volume] {
            assert!((own - found).abs() <= 1e-11 * found, "{own} is not {found}");
        }
    }
}

#[test]
fn moves_keep_a_solid_closed_and_scale_its_volume_from_wherever_it_is_measured() {
    let mut state = 11u64;
    let mut between = |reach: f64| {
        state = (state * 1_103_515_245 + 12_345) % 2_147_483_648;
        reach * ((state / 64 % 1_048_576) as f64 / 524_288.0 - 1.0)
    };
    let mut place = |reach: f64| v3(between(reach), between(reach), between(reach));
    let hollow = cube(20.0, 0.0, 0.0, 0.0)
        .cut(&cube(10.0, 0.0, 0.0, 0.0))
        .unwrap();
    let holed = hollow.cut(&cube(18.0, 12.0, 12.0, 0.0)).unwrap();
    let mut mirrored = 0;
    for s in [hollow, holed] {
        for _ in 0..100 {
            let m = Affine {
                x: place(2.0),
                y: place(2.0),
                z: place(2.0),
                origin: place(50.0),
            };
            let det = m.x.cross(m.y).dot(m.z);
            if det.abs() < 0.1 {
                continue;
            }
            let t = s.moved(m).unwrap();
            assert_closed(&t);
            mirrored += usize::from(det < 0.0);
            // each triangle adds a rounded product of three lengths below 300 mm
            let slack = 16.0 * f64::EPSILON * t.triangle_count() as f64 * pow(300.0, 3.0);
            assert!((t.volume() - det.abs() * s.volume()).abs() <= slack);
            let far = volume_inside(t.places(), place(100.0));
            assert!((far - t.volume()).abs() <= slack);
        }
    }
    assert!(mirrored > 20, "only {mirrored} mirror");
}

/// Also turned and enlarged, so that the numbers are not whole any more
#[test]
fn least_distances_are_those_of_the_proofs() {
    let axis = Axis {
        through: v3(3.0, -8.0, 21.0),
        direction: Direction::new(v3(0.3, -0.7, 0.2)).unwrap(),
    };
    let turned = Affine::turn(77.7, axis);
    let size = 13.7;
    let larger = turned.then(Affine::scale(size, size, size, v3(1.1, 0.0, -40.0)));
    for (m, size) in [(Affine::IDENTITY, 1.0), (turned, 1.0), (larger, size)] {
        let given = |words: &[&str]| -> Vec<V3> {
            let numbers = fractions(words);
            let places = numbers.as_chunks::<3>().0.iter();
            places.map(|p| m.point(place(p))).collect()
        };
        // a corner is rounded by less than 1e-13 where it lies, which is less than 1000 mm from the origin
        let assert_far = |far2: f64, found: &[&str], what: &str| {
            let wish = fractions(found)[0].sqrt() * size;
            assert!(
                (far2.sqrt() - wish).abs() < 1e-11,
                "{what}: {} is not {wish}",
                far2.sqrt()
            );
        };
        for (g, found) in examples(GAPS, "edges", 600) {
            let p = given(&g);
            assert_far(segment_gap2([p[0], p[1]], [p[2], p[3]]), &found, "edges");
        }
        for (g, found) in examples(GAPS, "spot", 600) {
            let p = given(&g);
            assert_far(
                point_triangle_gap2(p[3], [p[0], p[1], p[2]]),
                &found,
                "spot",
            );
        }
        for (g, found) in examples(GAPS, "nearest", 500) {
            let p = given(&g);
            let near = closest_on_triangle(p[3], [p[0], p[1], p[2]]);
            let wish = given(&found)[0];
            assert!((near - wish).len() < 1e-11, "{near:?} is not {wish:?}");
        }
        for (g, found) in examples(GAPS, "gap", 500) {
            let p = given(&g);
            let (one, other) = ([p[0], p[1], p[2]], [p[3], p[4], p[5]]);
            assert_far(triangle_gap2(one, other), &found, "gap");
            assert_far(
                triangle_gap2(other, one),
                &found,
                "gap the other way around",
            );
            let [a, b] = closest_on_triangles(one, other);
            assert_far((a - b).dot(a - b), &found, "closest");
        }
    }
}

/// Numbers that look random and are the same each time
fn dice(mut state: u64) -> impl FnMut(f64, f64) -> f64 {
    move |low, high| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        low + (high - low) * (state >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// `facets` takes a cosine and allows for rounding, which the proofs do not reach. They take it from
/// here that the middle of a step is at most the chord away from the circle
#[test]
fn facets_leave_the_round_surface_by_what_the_proofs_say() {
    let mut between = dice(5);
    let (mut once, mut twice) = (0f64, 0f64);
    for _ in 0..300 {
        let chord = pow(10.0, between(-3.0, -0.5));
        let tolerance = Tolerance::new(chord, between(1.0, 40.0)).unwrap();
        let radius = chord * pow(10.0, between(0.5, 3.0));
        let (tall, ring) = (radius * between(0.2, 4.0), radius * between(1.1, 6.0));
        let round = RoundOptions {
            tolerance,
            ..RoundOptions::default()
        };
        let whole = RingOptions {
            tolerance,
            ..RingOptions::default()
        };
        // rounding, and the billionth of a step that `facets` lets go
        let slack = 1e-8 * chord + 1e-14 * (ring + radius + tall);
        let mut look = |s: &Solid, off: &dyn Fn(V3) -> Option<f64>| {
            let mut most = 0f64;
            for t in s.places() {
                let (u, v) = (between(0.0, 1.0), between(0.0, 1.0));
                let (u, v) = if u + v > 1.0 {
                    (1.0 - u, 1.0 - v)
                } else {
                    (u, v)
                };
                let any = t[0] * (1.0 - u - v) + t[1] * u + t[2] * v;
                let halves = [
                    (t[0] + t[1]) * 0.5,
                    (t[1] + t[2]) * 0.5,
                    (t[2] + t[0]) * 0.5,
                ];
                for p in halves
                    .into_iter()
                    .chain([any, (t[0] + t[1] + t[2]) * (1.0 / 3.0)])
                {
                    most = most.max(off(p).unwrap_or(0.0));
                }
            }
            most
        };
        let far = |p: V3| hypot(p.x, p.y);
        let is_inside = |deep: f64| {
            assert!(deep >= -slack, "a facet lies {deep} outside");
            deep
        };
        let ball = look(&sphere(radius, whole).unwrap(), &|p| {
            Some(is_inside(radius - p.len()))
        });
        assert!(ball <= 2.0 * chord + slack, "{ball} with {chord}");
        // the ends have places far from the round side
        let is_on_side = |p: V3| p.z > 1e-9 * tall && p.z < tall * (1.0 - 1e-9);
        let rod = look(&cylinder(radius, tall, round).unwrap(), &|p| {
            is_on_side(p).then(|| is_inside(radius - far(p)))
        });
        assert!(rod <= chord + slack, "{rod} with {chord}");
        let tip = look(&cone(radius, 0.3 * radius, tall, round).unwrap(), &|p| {
            is_on_side(p).then(|| is_inside(radius * (1.0 - 0.7 * p.z / tall) - far(p)))
        });
        assert!(tip <= chord + slack, "{tip} with {chord}");
        // the inner half of a ring is hollow along its way around, so facets stand out there
        let ring = look(&torus(ring, radius, whole).unwrap(), &|p| {
            Some((hypot(far(p) - ring, p.z) - radius).abs())
        });
        assert!(ring <= 2.0 * chord + slack, "{ring} with {chord}");
        once = once.max(rod / chord);
        twice = twice.max(ball / chord);
    }
    assert!(once > 0.95 && twice > 1.9, "only {once} and {twice}");
}

#[test]
fn files_move_a_point_by_what_the_proofs_say() {
    let mut between = dice(6);
    let mut most = 0f64;
    for _ in 0..200_000 {
        let p = v3(
            between(-256.0, 256.0),
            between(-256.0, 256.0),
            between(-256.0, 256.0),
        );
        let q = point_in_file(p);
        let steps = grain([&p]);
        for (a, b) in [(p.x, q.x), (p.y, q.y), (p.z, q.z)] {
            // no multiple of the step is closer
            let step = pow(2.0, -16.0);
            assert!((b - a).abs() <= ((a / step).round() * step - a).abs());
            assert!((b - a).abs() <= steps / 2.0);
        }
        most = most.max((q - p).len());
    }
    assert!(most > 1.2e-5 && most <= 1.33e-5, "{most}");
}
