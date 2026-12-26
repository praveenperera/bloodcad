//! Surfaces that control points pull, with weights and knots

use std::f64::consts::PI;

use feruscad_kernel::{
    ControlOptions, FreeSurface,
    FreeformErrorKind::{BadDegree, BadKnots, BadWeight, Creased, Doubled, NotClosed, Uneven},
    ORIGIN, Plane, PlaneName, Tolerance, V3, WallSide,
    trig::{hypot, sin_cos_degrees},
    v3,
};

use super::{RINGS, assert_near, assert_sound, coarse, kind_of, refusal, shell_count};

fn level(z: f64) -> Plane {
    Plane::named(PlaneName::Xy, z).unwrap()
}

/// Four rows of four points, 1 mm apart, with a height for each
fn square(height: impl Fn(u8, u8) -> f64) -> Vec<Vec<V3>> {
    (0..4u8)
        .map(|y| {
            (0..4u8)
                .map(|x| v3(f64::from(x), f64::from(y), height(x, y)))
                .collect()
        })
        .collect()
}

fn degrees(along: usize, up: usize) -> ControlOptions {
    ControlOptions {
        degree_along: along,
        degree_up: up,
        ..ControlOptions::default()
    }
}

#[test]
fn control_points_with_weights_make_an_exact_ball() {
    // a quarter circle has a middle point with a weight of half the root of 2. The product of two
    // of them is an eighth of a ball
    let half = 0.5f64.sqrt();
    let arc = [(1.0, 0.0, 1.0), (1.0, 1.0, half), (0.0, 1.0, 1.0)];
    let points: Vec<Vec<V3>> = arc
        .iter()
        .map(|&(w, h, _)| {
            arc.iter()
                .map(|&(c, s, _)| v3(20.0 * w * c, 20.0 * w * s, 20.0 * h))
                .collect()
        })
        .collect();
    let weights = arc
        .iter()
        .map(|&(_, _, k)| arc.iter().map(|&(_, _, j)| k * j).collect())
        .collect();
    let options = ControlOptions {
        weights: Some(weights),
        ..degrees(2, 2)
    };
    let eighth = FreeSurface::from_controls(&points, &options).unwrap();
    for (i, j) in (0..=20).flat_map(|i| (0..=20).map(move |j| (i, j))) {
        let spot = eighth.spot(f64::from(i) / 20.0, f64::from(j) / 20.0);
        assert_near(spot.unwrap().at.len(), 20.0, 1e-12);
    }
    let wall = eighth
        .with_thickness(2.0, WallSide::Back, coarse())
        .unwrap();
    let volume = PI / 6.0 * (8000.0 - 5832.0);
    assert_near(wall.volume(), volume, 0.01 * volume);
    assert_sound(&wall);
}

#[test]
fn control_points_pull_the_surface_as_their_knots_and_weights_say() {
    let is_peak = |x, y| x == 1 && y == 1;
    // the middle of the uniform cubic over four rows and columns is the mean with weights 1, 3, 3,
    // 1 squared over 64
    let flat = square(|x, y| if is_peak(x, y) { 64.0 } else { 0.0 });
    let height = |options: &ControlOptions| {
        let s = FreeSurface::from_controls(&flat, options).unwrap();
        s.spot(0.5, 0.5).unwrap().at.z
    };
    assert_near(height(&ControlOptions::default()), 9.0, 1e-12);
    // a stronger one: 64 w 9/64 over the sum of all weights
    let weights = (0..4)
        .map(|y| {
            (0..4)
                .map(|x| if is_peak(x, y) { 3.0 } else { 1.0 })
                .collect()
        })
        .collect();
    let strong = ControlOptions {
        weights: Some(weights),
        ..ControlOptions::default()
    };
    assert_near(height(&strong), 27.0 / (1.0 + 2.0 * 9.0 / 64.0), 1e-12);

    // rings of 8 points on a circle of 10: a cubic ring passes through the mean (1, 4, 1) / 6 at
    // each knot
    let tube: Vec<Vec<V3>> = [0.0, 20.0]
        .iter()
        .map(|&z| {
            (0..8)
                .map(|c| {
                    let (s, c) = sin_cos_degrees(45.0 * f64::from(c));
                    v3(10.0 * c, 10.0 * s, z)
                })
                .collect()
        })
        .collect();
    let options = ControlOptions {
        ends: RINGS,
        ..degrees(3, 1)
    };
    let ring = FreeSurface::from_controls(&tube, &options).unwrap();
    let radius = 10.0 * (4.0 + 2.0 * 0.5f64.sqrt()) / 6.0;
    for k in 0..8 {
        let p = ring.spot(f64::from(k) / 8.0, 0.4).unwrap().at;
        assert_near(hypot(p.x, p.y), radius, 1e-12);
    }
    let pipe = ring
        .with_thickness(1.0, WallSide::Middle, coarse())
        .unwrap();
    assert_eq!((pipe.euler(), shell_count(&pipe)), (0, 1));

    // a knot of two pieces with a step of its own: the hat of degree 1 stands at 0.25
    let hat: Vec<Vec<V3>> = [0.0, 1.0]
        .iter()
        .map(|&y| vec![v3(0.0, y, 0.0), v3(1.0, y, 4.0), v3(2.0, y, 0.0)])
        .collect();
    let options = ControlOptions {
        knots_along: Some(vec![0.0, 0.0, 1.0, 4.0, 4.0]),
        ..degrees(1, 1)
    };
    let bent = FreeSurface::from_controls(&hat, &options).unwrap();
    assert_near(bent.spot(0.25, 0.5).unwrap().at.z, 4.0, 1e-12);
    assert_near(bent.spot(0.625, 0.5).unwrap().at.z, 2.0, 1e-12);
    // its ridge has no direction for a wall, but a block can have one
    let t = Tolerance::default();
    let e = refusal(bent.with_thickness(0.5, WallSide::Middle, t));
    assert_eq!(e.kind, Creased);
    assert_near(e.place.unwrap().x, 1.0, 0.0);
    let block = bent.down_to(level(-1.0), t).unwrap();
    assert_near(block.volume(), 2.0 + 4.0, 1e-9);
}

#[test]
fn control_points_that_make_no_surface_are_refused() {
    let p = square(|_, _| 0.0);
    let refused = |options: &ControlOptions| refusal(FreeSurface::from_controls(&p, options));
    assert_eq!(refused(&degrees(3, 4)).kind, BadDegree);
    assert_eq!(refused(&degrees(0, 3)).kind, BadDegree);
    let zero = ControlOptions {
        weights: Some(vec![vec![1.0, 1.0, 0.0, 1.0]; 4]),
        ..ControlOptions::default()
    };
    let e = refused(&zero);
    assert_eq!((e.kind, e.place), (BadWeight, Some(v3(2.0, 0.0, 0.0))));
    let short = ControlOptions {
        weights: Some(vec![vec![1.0; 4]; 3]),
        ..ControlOptions::default()
    };
    assert_eq!(refused(&short).kind, Uneven);
    for knots in [
        vec![0.0, 1.0],
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.5],
        vec![0.0; 8],
    ] {
        let options = ControlOptions {
            knots_along: Some(knots),
            ..ControlOptions::default()
        };
        assert_eq!(refused(&options).kind, BadKnots);
    }
}

#[test]
fn knots_that_tear_a_surface_or_drop_a_control_point_are_refused() {
    // a ring of four points in two rows. Its first and last knot are one place on the ring
    let ring: Vec<Vec<V3>> = [0.0, 10.0]
        .iter()
        .map(|&z| {
            let around = [(10.0, 0.0), (0.0, 10.0), (-10.0, 0.0), (0.0, -10.0)];
            around.iter().map(|&(x, y)| v3(x, y, z)).collect()
        })
        .collect();
    let around = |knots: &[f64]| {
        let options = ControlOptions {
            ends: RINGS,
            knots_along: Some(knots.to_vec()),
            ..degrees(2, 1)
        };
        FreeSurface::from_controls(&ring, &options)
    };
    for torn in [
        [0.0, 0.0, 0.0, 0.5, 1.0],
        [0.0, 0.0, 0.5, 1.0, 1.0],
        [0.0, 0.5, 1.0, 1.0, 1.0],
        [0.0, 0.5, 0.5, 0.5, 1.0],
        // the length of this round is not a round number
        [0.1, 0.1, 0.3, 0.9, 0.9],
    ] {
        assert_eq!(kind_of(around(&torn)), BadKnots, "{torn:?}");
    }
    // as often as the degree gives a corner, and the ring stays closed
    for whole in [
        [0.0, 0.0, 0.5, 0.75, 1.0],
        [0.0, 0.25, 0.5, 1.0, 1.0],
        [0.0, 0.5, 0.5, 0.75, 1.0],
        [0.1, 0.3, 0.7, 0.9, 0.9],
    ] {
        let s = around(&whole).unwrap();
        let ends = [0.0, 1.0].map(|u| s.spot(u, 0.5).unwrap().at);
        assert_near(ends[0].distance_to(ends[1]), 0.0, 1e-9);
        let filled = s.filled(coarse()).unwrap();
        assert_sound(&filled);
        assert!(filled.volume() > 1000.0 && filled.volume() < 2000.0);
    }

    // rows of five points at x = 0 to 20
    let sheet: Vec<Vec<V3>> = [0.0, 10.0]
        .iter()
        .map(|&y| (0..5u8).map(|i| v3(5.0 * f64::from(i), y, 0.0)).collect())
        .collect();
    let open = |knots: [f64; 8]| {
        let options = ControlOptions {
            knots_along: Some(knots.to_vec()),
            ..degrees(2, 1)
        };
        FreeSurface::from_controls(&sheet, &options)
    };
    for lost in [
        [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0],
        [-1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0],
        [0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0, 2.0],
        [0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0],
    ] {
        assert_eq!(kind_of(open(lost)), BadKnots, "{lost:?}");
    }
    let full = open([0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0]).unwrap();
    let ends = [0.0, 1.0].map(|u| full.spot(u, 0.5).unwrap().at.x);
    assert_eq!(ends, [0.0, 20.0]);
    // knots that go on beyond the ends make a surface that ends before its outer points
    let short = open([0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]).unwrap();
    let ends = [0.0, 1.0].map(|u| short.spot(u, 0.5).unwrap().at.x);
    assert_eq!(ends, [2.5, 17.5]);
}

#[test]
fn a_surface_may_close_to_one_point_on_two_borders() {
    // the first row and the last column are one point, so two borders are left
    let rows = vec![
        vec![ORIGIN; 3],
        vec![v3(4.0, 0.0, 0.0), v3(4.0, 2.0, 0.0), ORIGIN],
        vec![v3(8.0, 0.0, 0.0), v3(6.0, 6.0, 0.0), ORIGIN],
    ];
    for turned in [false, true] {
        // the same surface with the point on the last row and the first column
        let rows: Vec<Vec<V3>> = if turned {
            rows.iter()
                .rev()
                .map(|r| r.iter().rev().copied().collect())
                .collect()
        } else {
            rows.clone()
        };
        let s = FreeSurface::from_controls(&rows, &degrees(2, 2)).unwrap();
        let t = Tolerance::default();
        let wall = s.with_thickness(0.4, WallSide::Middle, t).unwrap();
        assert_sound(&wall);
        assert_eq!((wall.euler(), shell_count(&wall)), (2, 1));
        // one border is a parabola from corner to corner, with two thirds of its triangle inside
        assert_near(wall.volume(), 16.0 * 0.4, 0.02);
        let block = s.down_to(level(-2.0), t).unwrap();
        assert_sound(&block);
        assert_near(block.volume(), 16.0 * 2.0, 0.1);
    }
}

#[test]
fn a_surface_may_close_to_one_point_on_three_borders() {
    let flat = [v3(2.0, 0.0, 0.0), v3(2.0, 2.0, 0.0)];
    let bulging = [v3(3.0, 0.5, 2.0), v3(3.0, 3.5, 2.0)];
    let t = Tolerance::default();
    // the open border is the first row, the last one, the first column or the last one
    let turns = [(false, false), (true, false), (false, true), (true, true)];
    for (is_reversed, is_swapped) in turns {
        let surface = |[a, b]: [V3; 2]| {
            let mut rows = vec![
                vec![ORIGIN, v3(4.0, 0.0, 0.0), v3(4.0, 4.0, 0.0), ORIGIN],
                vec![ORIGIN, a, b, ORIGIN],
                vec![ORIGIN; 4],
            ];
            // a weight on one side only, so that both sides are not one seam
            let mut weights = vec![vec![1.0; 4], vec![1.0, 1.0, 1.0, 2.0], vec![1.0; 4]];
            if is_reversed {
                rows.reverse();
                weights.reverse();
            }
            let options = if is_swapped {
                rows = (0..4)
                    .map(|c| rows.iter().map(|r| r[c]).collect())
                    .collect();
                weights = (0..4)
                    .map(|c| weights.iter().map(|r| r[c]).collect())
                    .collect();
                degrees(2, 3)
            } else {
                degrees(3, 2)
            };
            let options = ControlOptions {
                weights: Some(weights),
                ..options
            };
            FreeSurface::from_controls(&rows, &options).unwrap()
        };
        let leaf = surface(flat);
        let wall = leaf.with_thickness(0.4, WallSide::Middle, t).unwrap();
        assert_sound(&wall);
        assert!(wall.triangles().all(|i| wall.normal(i).len() > 1e-12));
        // a loop with one control point 4 mm along x and another 4 mm along both has 3 / 20 of
        // their cross product inside
        assert_near(wall.volume(), 2.4 * 0.4, 0.01);
        let block = leaf.down_to(level(-2.0), t).unwrap();
        assert_near(block.volume(), 2.4 * 2.0, 0.02);
        let dome = surface(bulging).filled(t).unwrap();
        assert_sound(&dome);
        assert_eq!((dome.euler(), shell_count(&dome)), (2, 1));
        assert_near(dome.volume(), 1.0, 0.01);
    }
}

#[test]
fn a_flat_surface_keeps_the_curves_of_its_border() {
    // a quarter of a ring with radii of 10 and 20 mm
    let points: Vec<Vec<V3>> = [20.0, 10.0]
        .iter()
        .map(|&r| vec![v3(r, 0.0, 0.0), v3(r, r, 0.0), v3(0.0, r, 0.0)])
        .collect();
    let options = ControlOptions {
        weights: Some(vec![vec![1.0, 0.5f64.sqrt(), 1.0]; 2]),
        ..degrees(2, 1)
    };
    let ring = FreeSurface::from_controls(&points, &options).unwrap();
    for chord in [0.05, 0.002] {
        let t = Tolerance::new(chord, 30.0).unwrap();
        let plate = ring.with_thickness(2.0, WallSide::Middle, t).unwrap();
        // each arc may lose a sliver as thick as the tolerance
        assert_near(plate.volume(), 2.0 * 75.0 * PI, 2.0 * chord * 15.0 * PI);
        assert_sound(&plate);
    }
}

#[test]
fn borders_that_only_seem_to_meet_stay_open() {
    let round = [
        (1.0, 1.0),
        (-1.0, 1.0),
        (-1.0, -1.0),
        (1.0, -1.0),
        (1.0, 1.0),
    ];
    let points: Vec<Vec<V3>> = [(10.0, 0.0), (20.0, 10.0), (10.0, 20.0)]
        .iter()
        .map(|&(r, z)| round.iter().map(|&(x, y)| v3(r * x, r * y, z)).collect())
        .collect();
    let filled = |last: f64| {
        let mut weights = vec![vec![1.0; 5]; 3];
        weights[1][4] = last;
        let options = ControlOptions {
            weights: Some(weights),
            ..degrees(1, 2)
        };
        FreeSurface::from_controls(&points, &options)
            .unwrap()
            .filled(coarse())
    };
    let closed = filled(1.0).unwrap();
    assert_eq!((shell_count(&closed), closed.euler()), (1, 2));
    // the last column runs on the same points, but its middle one pulls more
    assert_eq!(kind_of(filled(4.0)), NotClosed);
}

#[test]
fn a_grid_without_any_area_is_refused() {
    let dot = vec![vec![ORIGIN; 2]; 2];
    let line = vec![vec![ORIGIN, v3(1.0, 0.0, 0.0)]; 2];
    let t = Tolerance::default();
    for points in [dot, line] {
        let s = FreeSurface::from_controls(&points, &degrees(1, 1)).unwrap();
        assert_eq!(kind_of(s.filled(t)), Doubled);
        assert_eq!(kind_of(s.down_to(level(-1.0), t)), Doubled);
        assert!(s.with_thickness(1.0, WallSide::Middle, t).is_err());
    }
}
