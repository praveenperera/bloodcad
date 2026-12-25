//! Where a chosen edge ends, and corners that a ball leaves behind them

use std::collections::HashSet;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use feruscad_kernel::trig::{acos, sin_cos, tan};
use feruscad_kernel::{
    ChamferSize, ChosenEdges, Direction, Loop, ORIGIN, Plane, RectanglePosition, Side, Solid,
    Tolerance, V2, v2, v3,
};

use super::support::{
    around, assert_near, cornered, fineness, one_ball, raised, rod, sound, stood,
};

const STANDARD: Tolerance = Tolerance::STANDARD;

/// How far the middle of what a round of 1 mm takes from a right angle is from both faces
const MIDDLE_TAKEN: f64 = (5.0 / 6.0 - FRAC_PI_4) / (1.0 - FRAC_PI_4);

fn prism(outline: &[V2]) -> Solid {
    raised(Loop::polygon(outline).unwrap(), 10.0)
}

/// A block of 40 x 20 x 10 mm whose top bends down by an angle at half its length
fn bent_block(degrees: f64) -> Solid {
    let drop = 20.0 * tan(degrees * PI / 180.0);
    prism(&[
        v2(0.0, 0.0),
        v2(40.0, 0.0),
        v2(40.0, 20.0 - drop),
        v2(20.0, 20.0),
        v2(0.0, 20.0),
    ])
}

/// A cube of 20 mm with one corner cut off, 10 mm from it along each edge
fn cut_cube() -> Solid {
    let cube = stood(20.0, 20.0, 20.0);
    let way = Direction::new(v3(1.0, 1.0, 1.0)).unwrap();
    let at = v3(10.0, 20.0, 20.0);
    cube.halved(Plane::facing(at, way).unwrap())
        .unwrap()
        .back
        .unwrap()
}

/// All edges of a solid whose faces are flat
fn all_edges(s: &Solid) -> ChosenEdges {
    let sides: Vec<_> = s
        .topology()
        .unwrap()
        .edges()
        .iter()
        .flat_map(|e| e.chosen().sides_on(s).unwrap().to_vec())
        .collect();
    s.choose_edges(&sides).unwrap()
}

#[test]
fn an_edge_ends_where_one_of_its_faces_ends() {
    for degrees in [5.0, 12.0, 19.0, 21.0, 40.0] {
        let s = bent_block(degrees);
        let edge = s.edges_at(&[v3(10.0, 20.0, 0.0)]).unwrap();
        let sides = edge.sides_on(&s).unwrap();
        assert_eq!(sides.len(), 1, "{degrees}");
        // the round runs out over the face behind the bend, which sinks away from it, and gets
        // smaller on the way
        let round = sound(s.fillet(&edge, 1.0, fineness(0.0001, 5.0)));
        let taken = (s.volume() - round.volume()) / (1.0 - FRAC_PI_4);
        let bend = tan(degrees * PI / 180.0);
        // facets inside of the round take 0.05% more
        assert_near(taken, 20.0 + MIDDLE_TAKEN / bend, 0.015);
        let ends = round.points().iter().map(|p| p.x).filter(|&x| x < 39.0);
        assert_near(ends.fold(0.0, f64::max), 20.0 + 1.0 / bend, 1e-6);
    }
}

/// The rim of a prism as a polygon with so many corners, on a circle of 20 mm
#[test]
fn a_rim_of_any_number_of_flat_walls_is_exact() {
    for n in [12, 17, 18, 19, 20, 36, 60] {
        let step = TAU / f64::from(n);
        let corners: Vec<V2> = (0..n)
            .map(|i| {
                let (sin, cos) = sin_cos(step * f64::from(i));
                v2(20.0 * cos, 20.0 * sin)
            })
            .collect();
        let s = prism(&corners);
        let rim: Vec<_> = s
            .topology()
            .unwrap()
            .edges()
            .iter()
            .filter(|e| e.points().iter().all(|p| p.z > 9.99))
            .flat_map(|e| e.chosen().sides_on(&s).unwrap().to_vec())
            .collect();
        let rim = s.choose_edges(&rim).unwrap();
        // both cuts run in planes, and what a wall loses gets shorter towards the middle
        let taken = |section: f64, inward: f64| {
            let (sin, cos) = sin_cos(step / 2.0);
            f64::from(n) * 2.0 * section * (20.0 * cos - inward) * sin / cos
        };
        let flat = sound(s.chamfer(&rim, ChamferSize::Even(1.0), None));
        assert_near(s.volume() - flat.volume(), taken(0.5, 1.0 / 3.0), 1e-6);
        let round = sound(s.fillet(&rim, 1.0, STANDARD));
        let exact = taken(1.0 - FRAC_PI_4, MIDDLE_TAKEN);
        assert_near((s.volume() - round.volume()) / exact, 1.0, 0.02);
    }
}

/// A body whose edges are all rounded is a smaller one, grown by the ball on all sides
#[test]
fn a_cube_without_one_corner_is_rounded_over_all_edges() {
    let s = cut_cube();
    let (r, fine) = (2.0, fineness(0.001, 5.0));
    let cut = 4.0 + 2.0 * 3.0_f64.sqrt();
    let volume = 16.0 * 16.0 * 16.0 - cut * cut * cut / 6.0;
    let area = 6.0 * 256.0 - 1.5 * cut * cut + 0.5 * 3.0_f64.sqrt() * cut * cut;
    let lean = acos(1.0 / 3.0_f64.sqrt());
    let turns = (9.0 * 16.0 + 3.0 * (16.0 - cut)) * FRAC_PI_2 + 3.0 * cut * 2.0_f64.sqrt() * lean;
    let ball = 4.0 / 3.0 * PI * r * r * r;
    let grown = volume + area * r + turns * r * r / 2.0 + ball;
    let made = one_ball(s.fillet(&all_edges(&s), r, fine));
    assert_near(made.volume(), grown, 0.5);
    // 7 flat faces, 15 rounds and 10 balls
    assert_eq!(made.topology().unwrap().faces().len(), 32);
    let flat = one_ball(s.chamfer(&all_edges(&s), ChamferSize::Even(r), None));
    assert_eq!(flat.topology().unwrap().faces().len(), 32);
    assert!(flat.volume() < made.volume());
    // the same as a cavity
    let mold = around(60.0, 60.0, 60.0, ORIGIN).cut(&s).unwrap();
    let inner: Vec<_> = mold
        .topology()
        .unwrap()
        .edges()
        .iter()
        .filter(|e| e.points().iter().all(|p| p.x.abs() < 25.0))
        .flat_map(|e| e.chosen().sides_on(&mold).unwrap().to_vec())
        .collect();
    let inner = mold.choose_edges(&inner).unwrap();
    let filled = sound(mold.fillet(&inner, r, fine));
    assert_near(60.0 * 60.0 * 60.0 - filled.volume(), grown, 0.5);
}

/// The edges of `topology` never go on where those of a round end, and the other way round only over
/// faces that touch without an edge
#[test]
fn edges_of_rounds_are_whole_edges_of_the_topology() {
    let post = cornered(12.0, 12.0, 20.0, v3(9.0, 9.0, 0.0));
    let on_slab = stood(30.0, 30.0, 8.0).union(&post).unwrap();
    let soft = Loop::rounded_rectangle(20.0, 12.0, 3.0, RectanglePosition::default()).unwrap();
    // each with the number of edges that a round sees
    let cases = [
        (bent_block(5.0), 15),
        (bent_block(-5.0), 15),
        (cut_cube(), 15),
        (on_slab, 24),
        (raised(soft, 10.0), 2),
        (rod(8.0, 10.0, ORIGIN), 2),
    ];
    for (i, (s, wanted)) in cases.into_iter().enumerate() {
        let t = s.topology().unwrap();
        let edge_of = |h: Side| h.min(s.pair()[h]);
        let owns: Vec<HashSet<Side>> = t
            .edges()
            .iter()
            .map(|e| {
                e.chosen()
                    .sides_on(&s)
                    .unwrap()
                    .iter()
                    .map(|&h| edge_of(h))
                    .collect()
            })
            .collect();
        let mut seen: Vec<HashSet<Side>> = Vec::new();
        for e in t.edges() {
            // where faces touch without an edge there is nothing to round
            let Ok(whole) = s.edges_at(&[e.point_at(0.5).unwrap()]) else {
                continue;
            };
            let whole: HashSet<Side> = whole
                .sides_on(&s)
                .unwrap()
                .iter()
                .map(|&h| edge_of(h))
                .collect();
            for own in &owns {
                assert!(own.is_subset(&whole) || own.is_disjoint(&whole), "{i}");
            }
            if !seen.contains(&whole) {
                seen.push(whole);
            }
        }
        assert_eq!(seen.len(), wanted, "{i}");
        assert_eq!(
            seen.iter().map(HashSet::len).sum::<usize>(),
            seen.iter().flatten().collect::<HashSet<_>>().len()
        );
    }
}
