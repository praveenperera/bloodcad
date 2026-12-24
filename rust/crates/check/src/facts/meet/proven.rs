//! Ties between the distances here and `proofs/lean/Proofs/Judge.lean`
//!
//! Lean works the examples out without rounding. They are evidence that its formulas are those of the code

use super::*;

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
