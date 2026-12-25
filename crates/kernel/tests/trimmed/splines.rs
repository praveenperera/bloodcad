use std::f64::consts::PI;

use feruscad_kernel::{
    EdgeCurve, EdgeSpline, ORIGIN,
    ShapeErrorKind::{Degenerate, Mismatch, OutOfReach},
    Surface, SurfaceSpline, Tolerance, TrimmedBody, TrimmedEdge,
    TrimmedErrorKind::BadOutlines,
    TrimmedSurface, V3,
    trig::{cos, sin, sin_cos_degrees},
    v2, v3,
};

use crate::make::{
    Arc, Z_LINE, alone, along, back, block, boxed, edge, egg, ellipse, face, fine, flat, free,
    kind_of, near, plain, rough, round, six_sides, solid, trimmed, turned,
};

const EVEN: [f64; 4] = [0.0, 0.0, 1.0, 1.0];
const DOWN: V3 = v3(0.0, 0.0, -1.0);
const UP: V3 = v3(0.0, 0.0, 1.0);

/// A surface with straight sides between four corners, which go around with the outside in front
fn ruled([a, b, c, d]: [V3; 4]) -> TrimmedSurface {
    let s = SurfaceSpline::new([1, 1], &[vec![a, d], vec![b, c]], &EVEN, &EVEN).unwrap();
    free(s, true)
}

/// The knots of a single piece
fn ends(degree: usize) -> Vec<f64> {
    [vec![0.0; degree + 1], vec![1.0; degree + 1]].concat()
}

/// The block with another surface on top
fn topped(top: SurfaceSpline) -> TrimmedBody {
    let mut b = block();
    b.faces[face(1)].surface = free(top, true);
    b
}

#[test]
fn an_egg_and_an_oval_ring_are_single_faces_without_an_edge() {
    let s = solid(&alone(free(egg(3.0, 4.0, 5.0), true)), rough());
    near(s.volume(), 80.0 * PI, 1.0);
    assert!(s.volume() < 80.0 * PI);
    assert_eq!((s.shell_count(), s.euler()), (1, 2));
    assert_eq!(s.surface(face(0)), Some(Surface::Free));
    let mut tube = round();
    for p in &mut tube.controls {
        *p = v2(6.0 + p.x, 2.0 * p.y);
    }
    let ring = free(turned(2, &tube, [1.0, 1.0]).unwrap(), true);
    let s = solid(&alone(ring), rough());
    near(s.volume(), 24.0 * PI * PI, 2.0);
    assert_eq!((s.euler(), s.face_count()), (0, 1));
}

fn oval_rim(corner: usize, z: f64) -> TrimmedEdge {
    let curve = ellipse(v3(0.0, 0.0, z), v3(3.0, 0.0, 0.0), v3(0.0, 4.0, 0.0));
    edge(corner, corner, curve)
}

#[test]
fn half_an_egg_on_its_rim_and_an_oval_tube_with_a_seam() {
    for up in [true, false] {
        let (own, other) = if up {
            (back(0), along(0))
        } else {
            (along(0), back(0))
        };
        let way = if up { DOWN } else { UP };
        let b = TrimmedBody {
            corners: vec![v3(3.0, 0.0, 0.0)].into(),
            edges: vec![oval_rim(0, 0.0)].into(),
            faces: vec![
                plain(flat(ORIGIN, way), vec![vec![own]]),
                trimmed(free(egg(3.0, 4.0, 5.0), true), vec![vec![other]]),
            ]
            .into(),
        };
        let s = solid(&b, rough());
        near(s.volume(), 40.0 * PI, 0.5);
        assert_eq!((s.face_count(), s.euler()), (2, 2));
        let far = if up {
            s.bounds().high.z
        } else {
            -s.bounds().low.z
        };
        assert!(far > 4.97);
    }
    let line = Arc {
        controls: vec![v2(1.0, 0.0), v2(1.0, 7.0)],
        weights: vec![1.0, 1.0],
        knots: EVEN.to_vec(),
    };
    let side = free(turned(1, &line, [3.0, 4.0]).unwrap(), true);
    let tube = TrimmedBody {
        corners: vec![v3(3.0, 0.0, 0.0), v3(3.0, 0.0, 7.0)].into(),
        edges: vec![
            oval_rim(0, 0.0),
            oval_rim(1, 7.0),
            edge(0, 1, EdgeCurve::Line),
        ]
        .into(),
        faces: vec![
            plain(flat(ORIGIN, DOWN), vec![vec![back(0)]]),
            plain(flat(v3(0.0, 0.0, 7.0), UP), vec![vec![along(1)]]),
            trimmed(side, vec![vec![along(0), along(2), back(1), back(2)]]),
        ]
        .into(),
    };
    let s = solid(&tube, rough());
    near(s.volume(), 84.0 * PI, 0.5);
    assert_eq!((s.face_count(), s.euler()), (3, 2));
    assert!(tube.off(Tolerance::STANDARD).unwrap() < 1e-9);
}

#[test]
fn an_eighth_of_a_leaning_egg_has_a_corner_on_its_pole() {
    let quarter = [v2(1.0, 0.0), v2(1.0, 1.0), v2(0.0, 1.0)];
    let share = [1.0, 0.5f64.sqrt(), 1.0];
    let knots = ends(2);
    for lean in [0.0, 0.1, 0.2, 0.3, 0.4, 0.5] {
        // the pole is one place only up to rounding, so u seems to lead somewhere there. As its
        // corner is wider than a right angle, no way leads from one side of it to the other
        let o = v3(7.1, -3.3, 1.7) * lean;
        let rows: Vec<Vec<V3>> = quarter
            .iter()
            .map(|c| {
                quarter
                    .iter()
                    .map(|p| {
                        let x = 3.0 * c.x * p.x + lean * (5.0 * p.y - 4.0 * c.y * p.x);
                        o + v3(x, 4.0 * c.y * p.x, 5.0 * p.y)
                    })
                    .collect()
            })
            .collect();
        let weights: Vec<f64> = share.iter().flat_map(|w| share.map(|x| w * x)).collect();
        let (a, b, c) = (
            v3(3.0, 0.0, 0.0),
            v3(-lean * 4.0, 4.0, 0.0),
            v3(lean * 5.0, 0.0, 5.0),
        );
        let rim = |controls: Vec<V3>| {
            EdgeCurve::Spline(EdgeSpline::weighted(2, controls, &knots, &share).unwrap())
        };
        let bottom = rows.iter().map(|r| r[0]).collect();
        let edges = vec![
            edge(0, 1, EdgeCurve::Line),
            edge(0, 2, EdgeCurve::Line),
            edge(0, 3, EdgeCurve::Line),
            edge(1, 2, rim(bottom)),
            edge(2, 3, rim(rows[2].clone())),
            edge(1, 3, rim(rows[0].clone())),
        ];
        let shell = SurfaceSpline::weighted([2, 2], &rows, &knots, &knots, &weights).unwrap();
        let body = TrimmedBody {
            corners: vec![o, o + a, o + b, o + c].into(),
            edges: edges.into(),
            faces: vec![
                plain(flat(o, DOWN), vec![vec![along(1), back(3), back(0)]]),
                plain(
                    flat(o, v3(0.0, -1.0, 0.0)),
                    vec![vec![along(0), along(5), back(2)]],
                ),
                plain(flat(o, c.cross(b)), vec![vec![along(2), back(4), back(1)]]),
                trimmed(free(shell, true), vec![vec![along(3), along(4), back(5)]]),
            ]
            .into(),
        };
        assert!(body.off(Tolerance::STANDARD).unwrap() < 1e-6);
        let s = solid(&body, rough());
        near(s.volume(), 10.0 * PI, 0.2);
        assert_eq!((s.face_count(), s.euler()), (4, 2));
    }
}

#[test]
fn a_short_edge_may_end_where_its_curve_closes() {
    let ring = round();
    let all = [0.5, 2.0, 5.0, 20.0].map(|short| [(short, true), (short, false)]);
    for (short, ends_there) in all.into_iter().flatten() {
        // the round side has a short part next to the seam and a long one, and leaves out 40
        // degrees
        let turns = if ends_there {
            [-short, 0.0, 320.0 - short]
        } else {
            [short - 320.0, 0.0, short]
        };
        let corners: Vec<V3> = [0.0, 5.0]
            .into_iter()
            .flat_map(|z| {
                turns.map(|t| {
                    let (sin, cos) = sin_cos_degrees(t);
                    v3(3.0 * cos, 3.0 * sin, z)
                })
            })
            .collect();
        let circle = |z: f64| {
            let controls = ring
                .controls
                .iter()
                .map(|c| v3(3.0 * c.x, 3.0 * c.y, z))
                .collect();
            EdgeCurve::Spline(
                EdgeSpline::weighted(2, controls, &ring.knots, &ring.weights).unwrap(),
            )
        };
        let edges = vec![
            edge(2, 0, EdgeCurve::Line),
            edge(5, 3, EdgeCurve::Line),
            edge(0, 3, EdgeCurve::Line),
            edge(2, 5, EdgeCurve::Line),
            edge(0, 1, circle(0.0)),
            edge(1, 2, circle(0.0)),
            edge(3, 4, circle(5.0)),
            edge(4, 5, circle(5.0)),
        ];
        let side = Surface::Cylinder {
            axis: Z_LINE,
            radius: 3.0,
            hollow: false,
        };
        let cut = flat(corners[0], corners[0] + corners[2]);
        let round = vec![along(4), along(5), along(3), back(7), back(6), back(2)];
        let body = TrimmedBody {
            corners: corners.into(),
            edges: edges.into(),
            faces: vec![
                plain(flat(ORIGIN, DOWN), vec![vec![back(5), back(4), back(0)]]),
                plain(
                    flat(v3(0.0, 0.0, 5.0), UP),
                    vec![vec![along(6), along(7), along(1)]],
                ),
                plain(cut, vec![vec![along(0), along(2), back(1), back(3)]]),
                plain(side, vec![round]),
            ]
            .into(),
        };
        let s = solid(&body, rough());
        // a circle without the piece between 40 degrees of it and its chord
        let area = 4.5 * (320.0 * PI / 180.0 + sin_cos_degrees(40.0).0);
        near(s.volume(), 5.0 * area, 0.3);
        assert_eq!(s.face_count(), 4);
    }
}

#[test]
fn twisted_sides_follow_their_surface_along_straight_edges() {
    // a square of 10 below, and the same square turned by a quarter of a right angle and more above
    let (c, s) = (10.0 * cos(0.7), 10.0 * sin(0.7));
    let low = [
        v3(10.0, 0.0, 0.0),
        v3(0.0, 10.0, 0.0),
        v3(-10.0, 0.0, 0.0),
        v3(0.0, -10.0, 0.0),
    ];
    let high = [
        v3(c, s, 9.0),
        v3(-s, c, 9.0),
        v3(-c, -s, 9.0),
        v3(s, -c, 9.0),
    ];
    let sides = [Surface::Free; 4];
    let mut surfaces = vec![flat(ORIGIN, DOWN), flat(v3(0.0, 0.0, 9.0), UP)];
    surfaces.extend(sides);
    let mut body = boxed(&[low, high].concat(), &six_sides(), &surfaces);
    // each surface goes on beyond its face by a part of its size, or ends with it
    for more in [0.0, 0.3] {
        for i in 0..4 {
            let j = (i + 1) % 4;
            let (p, q) = ((low[j] - low[i]) * more, (high[j] - high[i]) * more);
            let (a, b, c, d) = (low[i] - p, low[j] + p, high[j] + q, high[i] - q);
            let (left, right) = ((d - a) * more, (c - b) * more);
            body.faces[face(i + 2)].surface = ruled([a - left, b - right, c + right, d + left]);
        }
        let s = solid(&body, fine());
        // the middle section is a square whose corners lie halfway, and Simpson's rule is exact for
        // it
        let half = ((low[0] + high[0]) * 0.5 - v3(0.0, 0.0, 4.5)).len();
        near(
            s.volume(),
            9.0 * (200.0 + 4.0 * 2.0 * half * half + 200.0) / 6.0,
            0.2,
        );
        assert_eq!((s.face_count(), s.euler()), (6, 2));
    }
}

#[test]
fn a_face_with_waves_and_one_with_a_fold() {
    // the waves go up as much as down, so the volume is that of the block
    let high = |i: u32, j: u32| match (i, j) {
        (1, 1) | (2, 2) => 3.5,
        (1, 2) | (2, 1) => 0.5,
        _ => 2.0,
    };
    let rows: Vec<Vec<V3>> = (0..4)
        .map(|i| {
            (0..4)
                .map(|j| v3(4.0 * f64::from(i) / 3.0, f64::from(j), high(i, j)))
                .collect()
        })
        .collect();
    let waves = SurfaceSpline::new([3, 3], &rows, &ends(3), &ends(3)).unwrap();
    let s = solid(&topped(waves), fine());
    near(s.volume(), 24.0, 0.01);
    assert_eq!(s.face_count(), 6);
    assert!(s.bounds().high.z > 2.1);
    // a roof that folds in the middle, seen from both sides
    let roof = [0.0, 4.0].map(|x| vec![v3(x, 0.0, 2.0), v3(x, 1.5, 3.0), v3(x, 3.0, 2.0)]);
    let low = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)];
    let mut corners: Vec<V3> = [0.0, 2.0]
        .into_iter()
        .flat_map(|z| low.map(|(x, y)| v3(x, y, z)))
        .collect();
    corners.extend([v3(4.0, 1.5, 3.0), v3(0.0, 1.5, 3.0)]);
    let mut house = boxed(
        &corners,
        &[
            vec![3, 2, 1, 0],
            vec![4, 5, 8, 6, 7, 9],
            vec![0, 1, 5, 4],
            vec![1, 2, 6, 8, 5],
            vec![2, 3, 7, 6],
            vec![3, 0, 4, 9, 7],
        ],
        &[
            flat(ORIGIN, DOWN),
            Surface::Free,
            flat(ORIGIN, v3(0.0, -1.0, 0.0)),
            flat(v3(4.0, 0.0, 0.0), v3(1.0, 0.0, 0.0)),
            flat(v3(0.0, 3.0, 0.0), v3(0.0, 1.0, 0.0)),
            flat(ORIGIN, v3(-1.0, 0.0, 0.0)),
        ],
    );
    let folds = [0.0, 0.0, 1.0, 2.0, 2.0];
    house.faces[face(1)].surface = free(
        SurfaceSpline::new([1, 1], &roof, &EVEN, &folds).unwrap(),
        true,
    );
    let folded = solid(&house, Tolerance::STANDARD);
    near(folded.volume(), 30.0, 0.05);
    assert!(folded.triangle_count() < 20_000);
}

/// A block whose front is a surface that runs along these places below, and 2 higher above them
fn fronted(low: &[V3]) -> TrimmedBody {
    let rows: Vec<Vec<V3>> = low
        .iter()
        .map(|&p| vec![p, p + v3(0.0, 0.0, 2.0)])
        .collect();
    let degree = low.len() - 1;
    let mut b = block();
    b.faces[face(2)].surface = free(
        SurfaceSpline::new([degree, 1], &rows, &ends(degree), &EVEN).unwrap(),
        true,
    );
    b
}

#[test]
fn a_face_between_edges_that_swing_both_ways_keeps_what_lies_between_them() {
    // as much is added on one side as goes away on the other
    let way = [
        ORIGIN,
        v3(4.0 / 3.0, -2.0, 0.0),
        v3(8.0 / 3.0, 2.0, 0.0),
        v3(4.0, 0.0, 0.0),
    ];
    let mut b = fronted(&way);
    let corners = b.corners.clone();
    for e in b.edges.iter_mut() {
        let (p, q) = (corners[e.from], corners[e.to]);
        if p.y == 0.0 && q.y == 0.0 && p.z == q.z {
            assert!(p.x < q.x);
            let own = way.iter().map(|&w| w + v3(0.0, 0.0, p.z)).collect();
            e.curve = EdgeCurve::Spline(EdgeSpline::new(3, own, &ends(3)).unwrap());
        }
    }
    for t in [Tolerance::STANDARD, rough(), fine()] {
        let s = solid(&b, t);
        let chord = if t == Tolerance::STANDARD {
            0.01
        } else if t == rough() {
            0.005
        } else {
            0.001
        };
        near(s.volume(), 24.0, 10.0 * chord);
        assert_eq!(s.face_count(), 6);
        assert!(s.triangle_count() < 5_000);
    }
}

/// Where the controls of a flat spline lie along it
fn control_places(degree: usize, knots: &[f64]) -> Vec<f64> {
    (0..knots.len() - degree - 1)
        .map(|i| knots[i + 1..=i + degree].iter().sum::<f64>() / degree as f64)
        .collect()
}

#[test]
fn a_bump_of_a_flat_face_is_found_wherever_it_is() {
    /// A top with every knot as often as the degree, and `lift` over 2 mm for each control
    fn bumpy(
        degree: usize,
        stops: &[f64],
        vs: &[f64],
        lift: fn(usize, usize) -> f64,
    ) -> SurfaceSpline {
        let mut us = vec![0.0];
        us.extend(stops.iter().flat_map(|&s| vec![s; degree]));
        us.push(1.0);
        let vs = if vs.is_empty() { &us } else { vs };
        let (x, y) = (control_places(degree, &us), control_places(degree, vs));
        assert_eq!(x.len(), degree * (stops.len() - 1) + 1);
        let place = |i, j| v3(4.0 * x[i], 3.0 * y[j], 2.0 + lift(i, j));
        let rows: Vec<Vec<V3>> = (0..x.len())
            .map(|i| (0..y.len()).map(|j| place(i, j)).collect())
            .collect();
        SurfaceSpline::new([degree, degree], &rows, &us, vs).unwrap()
    }
    // each share of a bump has a mean of 1 / (degree + 1), and the highest place has 1/2 or 3/8 of
    // it each way
    // one between the places that a first look takes
    let one = bumpy(2, &[0.0, 0.1, 0.2, 1.0], &[], |i, j| {
        if i == 3 && j == 3 { 4.0 } else { 0.0 }
    });
    // and a row of them that start and end without a slope at every knot
    let stops: Vec<f64> = (0..=25).map(|i| f64::from(i) / 25.0).collect();
    let row = bumpy(4, &stops, &ends(4), |i, j| {
        if i % 4 == 2 && j == 2 { 0.8 } else { 0.0 }
    });
    for (top, volume, high) in [
        (one, 24.0 + 12.0 * 4.0 * 0.01 / 9.0, 3.0),
        (row, 24.0 + 12.0 * 0.8 / 25.0, 2.1125),
    ] {
        let s = solid(&topped(top), Tolerance::STANDARD);
        near(s.volume(), volume, 0.02);
        assert!(s.volume() > 24.03);
        near(s.bounds().high.z, high, 0.01);
        assert_eq!(s.surface(face(1)), Some(Surface::Free));
    }
}

#[test]
fn a_bump_that_is_just_higher_than_the_tolerance_is_not_left_out() {
    for (high, is_wanted) in [(0.012, true), (0.004, false)] {
        // the middle control has 3/8 of the place in the middle each way
        let own = high * 64.0 / 9.0;
        let place = |i: u32, j: u32| {
            let lift = if i == 2 && j == 2 { own } else { 0.0 };
            v3(f64::from(i), 0.75 * f64::from(j), 2.0 + lift)
        };
        let rows: Vec<Vec<V3>> = (0..5)
            .map(|i| (0..5).map(|j| place(i, j)).collect())
            .collect();
        let top = SurfaceSpline::new([4, 4], &rows, &ends(4), &ends(4)).unwrap();
        let s = solid(&topped(top), Tolerance::STANDARD);
        assert_eq!(s.bounds().high.z > 2.002, is_wanted);
        near(s.bounds().high.z, 2.0 + high, 0.01);
    }
}

#[test]
fn a_spline_surface_with_numbers_that_do_not_fit_is_refused() {
    let rows = [
        vec![ORIGIN, v3(0.0, 1.0, 0.0)],
        vec![v3(1.0, 0.0, 0.0), v3(1.0, 1.0, 1.0)],
    ];
    let k = EVEN;
    let new = |degrees, rows: &[Vec<V3>], u: &[f64], v: &[f64]| {
        SurfaceSpline::new(degrees, rows, u, v).unwrap_err().kind
    };
    let weighted = |weights: &[f64]| {
        SurfaceSpline::weighted([1, 1], &rows, &k, &k, weights)
            .unwrap_err()
            .kind
    };
    let x = v3(1.0, 0.0, 0.0);
    let short = [rows[0].clone(), vec![x]];
    assert_eq!(new([1, 1], &short, &k, &k), Mismatch);
    assert_eq!(new([1, 1], &[], &k, &k), Mismatch);
    assert_eq!(new([2, 1], &rows, &k, &k), Mismatch);
    assert_eq!(new([1, 1], &rows, &k, &[0.0, 0.0, 1.0]), Mismatch);
    assert_eq!(weighted(&[1.0]), Mismatch);
    assert_eq!(weighted(&[1.0, 1.0, 0.0, 1.0]), Degenerate);
    assert_eq!(weighted(&[1.0, 1.0, 1e-7, 1.0]), Degenerate);
    let three = [rows[0].clone(), rows[0].clone(), rows[1].clone()];
    let u = [0.0, 0.0, 1e-10, 1.0, 1.0];
    assert_eq!(new([1, 1], &three, &u, &k), Degenerate);
    assert_eq!(new([1, 1], &rows, &[1.0, 1.0, 0.0, 0.0], &k), Degenerate);
    let stray = [rows[0].clone(), vec![x, v3(f64::NAN, 1.0, 0.0)]];
    assert_eq!(new([1, 1], &stray, &k, &k), OutOfReach);
    // a point, a line that u alone goes along, and one that both do
    let p = v3(1.0, 1.0, 1.0);
    assert_eq!(new([1, 1], &[vec![p, p], vec![p, p]], &k, &k), Degenerate);
    let line = [vec![ORIGIN, ORIGIN], vec![p, p]];
    assert_eq!(new([1, 1], &line, &k, &k), Degenerate);
    let both = [
        vec![v3(0.0, 0.0, 2.0), v3(2.0, 0.0, 2.0)],
        vec![v3(1.0, 0.0, 2.0), v3(4.0, 0.0, 2.0)],
    ];
    let thin = SurfaceSpline::new([1, 1], &both, &k, &k).unwrap();
    assert!(topped(thin).to_solid(Tolerance::STANDARD).is_err());
    // a sheet with an end does not close by itself
    let sheet = SurfaceSpline::new([1, 1], &rows, &k, &k).unwrap();
    let body = alone(free(sheet, true));
    assert_eq!(kind_of(&body), BadOutlines { face: face(0) });
}
