//! Ties between the distances here and `proofs/lean/Proofs/Judge.lean`
//!
//! Lean works the examples out without rounding. They are evidence that its formulas are those of the code

use super::*;
use crate::shared::{Line, SPOTS};
use crate::test_support::Dice;

const GAPS: &str = include_str!("../../../../../proofs/lean/examples/gaps.txt");

/// Numbers in threes. A fraction is told as `1/3`
fn points(words: &str) -> Vec<Point> {
    let numbers: Vec<f64> = words
        .split_whitespace()
        .map(|w| {
            let (a, b) = w.split_once('/').unwrap_or((w, "1"));
            let read = |s: &str| s.parse::<f64>().expect("a number");
            read(a) / read(b)
        })
        .collect();
    assert!(numbers.len().is_multiple_of(3));
    let places = numbers.as_chunks::<3>().0.iter();
    places.map(|&[x, y, z]| Point::new(x, y, z)).collect()
}

fn examples(name: &str, least: usize) -> Vec<(&str, &str)> {
    let all: Vec<_> = GAPS
        .lines()
        .filter_map(|l| l.strip_prefix(name)?.split_once(" = "))
        .collect();
    assert!(all.len() >= least, "only {} of {name}", all.len());
    all
}

fn number(word: &str) -> f64 {
    // two zeros make it a place
    points(&format!("{word} 0 0"))[0].x
}

#[test]
fn distances_are_those_of_the_proofs() {
    let turned = Place::turn(
        Point::new(3.0, -8.0, 21.0),
        Point::new(0.6, 0.0, 0.8),
        77.7,
        Point::new(1.0, 2.0, -40.3),
    );
    for (place, size) in [(Place::AS_IT_IS, 1.0), (turned, 1.0), (turned, 13.7)] {
        let given = |words: &str| -> Vec<Point> {
            let places = points(words).into_iter();
            places.map(|p| place.point(p) * size).collect()
        };
        let face = |p: &[Point]| Triangle::new([p[0], p[1], p[2]], [0, 1, 2]);
        for (g, found) in examples("nearest ", 500) {
            let p = given(g);
            let (near, wish) = (face(&p).nearest(p[3]), given(found)[0]);
            assert!((near - wish).len() < 1e-11, "{near:?} is not {wish:?}");
            let far = face(&p).distance2(p[3]).sqrt();
            assert!((far - (p[3] - wish).len()).abs() < 1e-11);
        }
        for (g, found) in examples("edges ", 600) {
            let p = given(g);
            if p[0] == p[1] || p[2] == p[3] {
                continue;
            }
            let (a, b) = edges_apart([p[0], p[1]], [p[2], p[3]]);
            let wish = number(found).sqrt() * size;
            assert!(((a - b).len() - wish).abs() < 1e-11, "{p:?}");
        }
        let mut cleared = 0;
        for (g, found) in examples("gap ", 500) {
            let p = given(g);
            let (a, b) = (face(&p), face(&p[3..]));
            let wish = number(found).sqrt() * size;
            for (a, b) in [(&a, &b), (&b, &a)] {
                let far = a.apart(b, f64::INFINITY).expect("nothing is farther").far;
                assert!((far - wish).abs() < 1e-11, "{far} is not {wish}: {p:?}");
                // what the planes clear is really that far away
                let near = a.apart(b, 0.7 * size).map(|x| x.far);
                assert_eq!(near.is_some(), wish < 0.7 * size, "{near:?} and {wish}");
                cleared += u32::from(near.is_none());
            }
        }
        assert!(cleared > 200, "{cleared}");
    }
}

/// How far a place is from the plane of a triangle, above it
fn above(t: &Triangle, p: Point) -> f64 {
    t.normal().dot(p - t.at[0])
}

#[test]
fn a_look_tries_the_places_of_the_proofs() {
    let mut r = Dice(26);
    let mut lines = 0;
    while lines < 2000 {
        let mut point = || {
            Point::new(
                r.between(-9.0, 9.0),
                r.between(-9.0, 9.0),
                r.between(-9.0, 9.0),
            )
        };
        let [t, u] = [(); 2].map(|()| Triangle::new([point(), point(), point()], [0, 1, 2]));
        let line = Line::of(&t, &u);
        let [mut on, mut deep] = [0.0, 0.3].map(|radius| {
            let stops = line.iter().flat_map(|line| line.stops(radius));
            stops.collect::<Vec<_>>()
        });
        // where planes nearly lie in each other, rounding moves their line
        let slant = t.normal().dot(u.normal());
        if on.is_empty() || slant.abs() > 0.99 {
            continue;
        }
        let way = on[1] - on[2];
        for places in [&mut on, &mut deep] {
            places.sort_by(|a, b| a.dot(way).total_cmp(&b.dot(way)));
        }
        // the first and the last stop leave a fiftieth of the line
        let (first, last) = (on[0], on[on.len() - 1]);
        let line = (last - first) * (1.0 / 0.96);
        if line.len() < 0.01 {
            continue;
        }
        lines += 1;
        let share = |s: f64| first.along(line, s - 0.02);
        let is_shared = |p: Point| t.distance2(p) < 1e-18 && u.distance2(p) < 1e-18;
        assert!(is_shared(share(0.0)) && is_shared(share(1.0)));
        assert!(!is_shared(share(-0.001)) && !is_shared(share(1.001)));
        // the proofs hold for any distance between two of them
        let stops: Vec<f64> = on
            .iter()
            .map(|&p| (p - share(0.0)).dot(line) / line.dot(line))
            .collect();
        for (a, b) in [0.0].iter().chain(&stops).zip(stops.iter().chain(&[1.0])) {
            assert!(b - a <= APART + 1e-9, "stops too far apart: {stops:?}");
        }
        assert_eq!(APART, 0.1, "APART is no longer 0.1");
        for (&p, &q) in on.iter().zip(&deep) {
            let off = [
                above(&t, q) + 0.3,
                above(&u, q) + 0.3,
                (q - p).dot(line) / line.len(),
            ];
            assert!(
                off.iter().all(|x| x.abs() < 1e-11),
                "a ball does not touch both: {off:?}"
            );
        }
    }
    // the spots below a face
    let mut least = f64::INFINITY;
    for i in 0..=350 {
        for j in 0..=350 - i {
            let place = [i, j, 350 - i - j].map(|x| f64::from(x) / 350.0);
            let room = SPOTS.map(|w| {
                let parts = (0..3).filter(|&k| place[k] > 0.0);
                parts.map(|k| w[k] / place[k]).fold(1.0, f64::min)
            });
            least = least.min(room.into_iter().fold(0.0, f64::max));
        }
    }
    assert!(
        (least - 0.35).abs() < 1e-12,
        "the spots leave room for {least}"
    );
}
