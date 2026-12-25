//! Ties between `pocket.rs` and `proofs/lean/Proofs/Pocket.lean`
//!
//! Lean works the examples out without rounding. Comparing `f64` and `Double` with them, and checking the bounds and pivots on
//! random planes, is evidence that the formulas are those of the proofs

use super::*;
use crate::test_support::Dice;

const POCKET: &str = include_str!("../../../../proofs/lean/examples/pocket.txt");

fn numbers(words: &str) -> Vec<f64> {
    words
        .split_whitespace()
        .map(|w| {
            let (a, b) = w.split_once('/').unwrap_or((w, "1"));
            let read = |s: &str| s.parse::<f64>().expect("a number");
            read(a) / read(b)
        })
        .collect()
}

fn examples(name: &str, least: usize) -> Vec<(Vec<f64>, Vec<f64>)> {
    let all: Vec<_> = POCKET
        .lines()
        .filter_map(|l| l.strip_prefix(name)?.split_once(" = "))
        .map(|(a, b)| (numbers(a), numbers(b)))
        .collect();
    assert!(all.len() >= least, "only {} of {name}", all.len());
    all
}

#[test]
fn touching_and_shares_are_those_of_the_proofs() {
    for (g, wish) in examples("touching ", 200) {
        let side = |k: usize| (Point::new(g[k], g[k + 1], g[k + 2]), g[k + 3]);
        let sides = [side(0), side(4), side(8), side(12)];
        let (p64, r64) = touching(sides.map(Plane::<f64>::of)).expect("non-degenerate");
        let (pdd, rdd) = touching(sides.map(Plane::<Double>::of)).expect("non-degenerate");
        for k in 0..3 {
            assert!(
                (p64[k] - wish[k]).abs() < 1e-11,
                "touching f64 p[{k}]: {} vs {}",
                p64[k],
                wish[k]
            );
            assert!(
                (pdd[k].near() - wish[k]).abs() < 1e-13,
                "touching Double p[{k}]: {} vs {}",
                pdd[k].near(),
                wish[k]
            );
        }
        assert!(
            (r64 - wish[3]).abs() < 1e-11,
            "touching f64 r: {r64} vs {}",
            wish[3]
        );
        assert!(
            (rdd.near() - wish[3]).abs() < 1e-13,
            "touching Double r: {} vs {}",
            rdd.near(),
            wish[3]
        );
    }
    for (g, wish) in examples("taken ", 400) {
        let ways = [
            [g[0], g[1], g[2]],
            [g[3], g[4], g[5]],
            [g[6], g[7], g[8]],
            [g[9], g[10], g[11]],
        ];
        let target = [g[12], g[13], g[14]];
        let got64 = Shares::<f64>::of(ways).taken(target);
        let gotdd =
            Shares::<Double>::of(ways.map(|w| w.map(Double::from))).taken(target.map(Double::from));
        for k in 0..4 {
            assert!(
                (got64[k] - wish[k]).abs() < 1e-11,
                "taken f64[{k}]: {} vs {}",
                got64[k],
                wish[k]
            );
            assert!(
                (gotdd[k].near() - wish[k]).abs() < 1e-13,
                "taken Double[{k}]: {} vs {}",
                gotdd[k].near(),
                wish[k]
            );
        }
    }
}

fn point(r: &mut Dice, wide: f64) -> Point {
    Point::new(
        r.between(-wide, wide),
        r.between(-wide, wide),
        r.between(-wide, wide),
    )
}

#[test]
fn ends_most_behind_and_pivots_hold_as_in_the_proofs() {
    let mut r = Dice(41);
    // `ends(far)`: unit normals, corners at 3 * far, and never cuts off a ball inside the box
    let four = ends(10.0);
    for (n, level) in four {
        assert!((n.len() - 1.0).abs() < 1e-15);
        assert_eq!(level, 10.0);
    }
    for _ in 0..2_000 {
        let low = point(&mut r, 20.0);
        let span = Point::new(
            r.between(0.2, 20.0),
            r.between(0.2, 20.0),
            r.between(0.2, 20.0),
        );
        let high = low + span;
        let p = Point::new(
            r.between(low.x, high.x),
            r.between(low.y, high.y),
            r.between(low.z, high.z),
        );
        let radius = r.between(0.0, 0.5 * span.x.min(span.y).min(span.z));
        let q = Point::new(
            r.between(low.x + radius, high.x - radius),
            r.between(low.y + radius, high.y - radius),
            r.between(low.z + radius, high.z - radius),
        );
        let far = span.len().max(radius);
        for (n, level) in ends(far) {
            assert!(
                n.dot(q - p) + radius <= level + 1e-11,
                "ends cut off a ball in the box: {} > {level}",
                n.dot(q - p) + radius
            );
        }
    }
    // `most_behind` and `leaving` (dual simplex pivot)
    let mut pivots = 0;
    let mut residual_cases = 0;
    while pivots < 2_000 {
        let far = r.between(5.0, 30.0);
        let four_sides: [Side; 4] = std::array::from_fn(|_| {
            let n = loop {
                let v = point(&mut r, 1.0);
                if v.len() > 0.1 {
                    break v.unit();
                }
            };
            (n, r.between(0.1, 3.0))
        });
        let planes = four_sides.map(Plane::<f64>::of);
        let ways = planes.map(|s| s.way);
        let shares = Shares::<f64>::of(ways);
        if shares.size.abs() < 0.05 {
            continue;
        }
        let Some((p, radius)) = touching(planes) else {
            continue;
        };
        let push = shares.taken([0.0; 3]);
        let most = most_behind(planes, far);
        if push.iter().all(|&w| w > 1e-4) {
            // dual-feasible basis: `most_behind` is tight
            assert!(
                (most - radius).abs() < 1e-9,
                "tight bound off: {most} vs {radius}"
            );
            // test a pivot with a cutting plane
            let next_n = loop {
                let v = point(&mut r, 1.0);
                if v.len() > 0.1 {
                    break v.unit();
                }
            };
            let by = r.between(0.05, 1.0);
            let next_level = next_n.dot(Point::new(p[0], p[1], p[2])) + radius - by;
            let next = Plane::<f64>::of((next_n, next_level));
            let goes = leaving(ways, next.way, None).expect("a pivot candidate exists");
            let taken = shares.taken(next.way);
            assert!(taken[goes] > 0.0, "leaving chose non-positive share");
            let step = push[goes] / taken[goes];
            let mut new_planes = planes;
            new_planes[goes] = next;
            let (_, new_r) = touching(new_planes).expect("pivot keeps basis non-singular");
            let want_r = radius - step * by;
            assert!(
                (new_r - want_r).abs() < 1e-8 && new_r <= radius + 1e-8,
                "pivot radius {new_r} vs {want_r} (old {radius})"
            );
            let new_push = Shares::<f64>::of(new_planes.map(|s| s.way)).taken([0.0; 3]);
            assert!(
                new_push.iter().all(|&w| w >= -1e-8),
                "pivot lost dual feasibility: {new_push:?}"
            );
            pivots += 1;
        } else if radius >= 0.0
            && ends(far)
                .iter()
                .all(|&(n, l)| n.dot(Point::new(p[0], p[1], p[2])) + radius <= l)
        {
            // not dual-feasible: `most_behind` still bounds `radius` via the residual term `3 * far`
            assert!(
                radius <= most + 1e-9,
                "most_behind {most} fell below feasible radius {radius}"
            );
            residual_cases += 1;
        }
    }
    assert!(
        residual_cases > 100,
        "too few residual cases: {residual_cases}"
    );
    // Near a corner of `ends(far)` (distance ~ 3 * far), the factor of 3 in `most_behind` is needed
    let far = 10.0;
    let n = Point::new(1.0, 1.0, 1.0).unit();
    let middle = n * (-3.0 * far + 1.5);
    let radius = 0.5;
    for (e, level) in ends(far) {
        assert!(
            e.dot(middle) + radius <= level + 1e-12,
            "corner test ball escaped ends(far)"
        );
    }
    let corner_normals = [
        (n + Point::new(0.1, 0.0, 0.0)).unit(),
        (n + Point::new(0.0, 0.1, 0.0)).unit(),
        (n + Point::new(0.0, 0.0, 0.1)).unit(),
        n,
    ];
    let corner_planes = corner_normals.map(|way| Plane::<f64>::of((way, way.dot(middle) + radius)));
    let most = most_behind(corner_planes, far);
    assert!(
        radius <= most + 1e-9,
        "most_behind {most} fell below feasible radius {radius}"
    );
}
