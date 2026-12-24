//! Ties between this crate and what `rust/proofs/lean` proves
//!
//! Lean works the examples out without rounding, or with the rounding of a processor in `exact.txt`.
//! These tests are evidence that the formulas of the proofs are those of the code. They need no Lean

use crate::affine::Affine;
use crate::ids::{Id, PointId, Side, Table};
use crate::mesh::volume_inside;
use crate::plane::{Axis, Direction, Plane};
use crate::solid::Solid;
use crate::test_support::cube;
use crate::vector::{ORIGIN, V3, v3};

const MAPS: &str = include_str!("../../../proofs/lean/examples/maps.txt");
const SOLIDS: &str = include_str!("../../../proofs/lean/examples/solids.txt");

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
        let turn = Affine::turn(g[0].atan2(g[1]).to_degrees(), axis);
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
        let slack = 64.0 * f64::EPSILON * 200.0f64.powi(3);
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
            let slack = 16.0 * f64::EPSILON * t.triangle_count() as f64 * 300.0f64.powi(3);
            assert!((t.volume() - det.abs() * s.volume()).abs() <= slack);
            let far = volume_inside(t.places(), place(100.0));
            assert!((far - t.volume()).abs() <= slack);
        }
    }
    assert!(mirrored > 20, "only {mirrored} mirror");
}
