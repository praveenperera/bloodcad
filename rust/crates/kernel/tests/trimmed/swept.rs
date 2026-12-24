use std::f64::consts::PI;

use bloodcad_kernel::{
    Axis, Direction, EdgeCurve, EdgeSpline, ORIGIN,
    ShapeErrorKind::{self, Degenerate, Mismatch, TooFine},
    Surface, SurfaceSpline, SweptSpline, Tolerance, TrimmedBody, TrimmedErrorKind, TrimmedSurface,
    V3,
    trig::asin,
    v3,
};

use crate::make::{
    Z_LINE, alone, along, back, boxed, circle_at, edge, ellipse, face, flat, free, kind_of, near,
    plain, rough, round, six_sides, solid, trimmed,
};

const DOWN: V3 = v3(0.0, 0.0, -1.0);
const UP: V3 = v3(0.0, 0.0, 1.0);

fn turned(profile: &EdgeCurve, reach: &[V3], ends: Option<[V3; 2]>) -> SweptSpline {
    SurfaceSpline::turned(profile, Z_LINE, reach, ends).unwrap()
}

fn refused(profile: &EdgeCurve, reach: &[V3]) -> Option<ShapeErrorKind> {
    SurfaceSpline::turned(profile, Z_LINE, reach, None)
        .err()
        .map(|e| e.kind)
}

#[test]
fn a_curve_without_ends_or_a_wall_without_height_is_refused() {
    let up = [v3(0.0, 0.0, 1.0), v3(9.0, 0.0, 6.0)];
    let wave = EdgeCurve::Spline(
        EdgeSpline::new(1, vec![ORIGIN, v3(3.0, 0.0, 0.0)], &[0.0, 0.0, 1.0, 1.0]).unwrap(),
    );
    let kind = |profile: &EdgeCurve, reach: &[V3]| {
        SurfaceSpline::pulled(profile, Direction::Z, reach)
            .unwrap_err()
            .kind
    };
    assert_eq!(kind(&EdgeCurve::Line, &up), Mismatch);
    assert_eq!(kind(&wave, &[]), Mismatch);
    assert_eq!(kind(&wave, &up[..1]), Degenerate);
    assert_eq!(
        refused(&EdgeCurve::Line, &[v3(7.0, 0.0, 0.0)]),
        Some(Mismatch)
    );
}

#[test]
fn an_oval_that_is_turned_is_an_egg_or_a_ring() {
    // the oval goes down from its top at first, so here u cross v points inward
    let oval = ellipse(ORIGIN, v3(3.0, 0.0, 0.0), v3(0.0, 0.0, 5.0));
    let egg = solid(
        &alone(free(turned(&oval, &[], None).spline, false)),
        rough(),
    );
    near(egg.volume(), 60.0 * PI, 1.0);
    assert_eq!(egg.euler(), 2);
    let aside = ellipse(v3(0.0, 6.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 2.0));
    let ring = solid(
        &alone(free(turned(&aside, &[], None).spline, true)),
        rough(),
    );
    near(ring.volume(), 24.0 * PI * PI, 2.0);
    assert_eq!(ring.euler(), 0);
}

#[test]
fn a_circle_across_the_axis_gives_the_part_that_the_edges_are_on() {
    // a circle of radius 5 whose middle is 3 beside the axis: 8 wide on one side and 2 on the other,
    // and both go through z = 4 and -4
    let across = ellipse(v3(3.0, 0.0, 0.0), v3(5.0, 0.0, 0.0), v3(0.0, 0.0, 5.0));
    // rings of the width 3 + w or 3 - w at each height, where w is the half width of the circle
    // there
    let half = 2.0 * asin(0.8) * 12.5 + 12.0;
    let straight = 2.0 * (25.0 * 4.0 - 64.0 / 3.0) + 72.0;
    // the part above and below z = 4 is a ring around the axis
    let cap = 2.0 * PI * 3.0 * 2.0 * (12.5 * (PI / 2.0 - asin(0.8)) - 6.0);
    for (y, wide, volume) in [
        (8.0, 8.0, PI * (straight + 6.0 * half) + 2.0 * cap),
        (-2.0, 2.0, PI * (straight - 6.0 * half)),
    ] {
        let made = turned(&across, &[v3(0.0, y, 0.0)], None);
        let s = solid(&alone(free(made.spline, wide == 8.0)), rough());
        near(s.volume(), volume, 0.01 * volume + 0.2);
        near(s.bounds().high.x, wide, 0.02);
        assert_eq!(s.euler(), 2);
    }
}

#[test]
fn a_body_that_touches_itself_along_a_line_inside() {
    // two rooms in a block that have one upright edge in common
    let outer = [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)];
    let inner = [
        (1.0, 1.0),
        (2.0, 1.0),
        (2.0, 2.0),
        (1.0, 2.0),
        (3.0, 2.0),
        (3.0, 3.0),
        (2.0, 3.0),
    ];
    let mut corners: Vec<V3> = Vec::new();
    for z in [0.0, 3.0] {
        corners.extend(outer.map(|(x, y)| v3(x, y, z)));
    }
    for z in [1.0, 2.0] {
        corners.extend(inner.map(|(x, y)| v3(x, y, z)));
    }
    let (front, right, behind, left) = (
        v3(0.0, -1.0, 0.0),
        v3(1.0, 0.0, 0.0),
        v3(0.0, 1.0, 0.0),
        v3(-1.0, 0.0, 0.0),
    );
    let mut sides = six_sides();
    let mut surfaces = vec![
        flat(ORIGIN, DOWN),
        flat(v3(0.0, 0.0, 3.0), UP),
        flat(ORIGIN, front),
        flat(v3(4.0, 0.0, 0.0), right),
        flat(v3(0.0, 4.0, 0.0), behind),
        flat(ORIGIN, left),
    ];
    for [a, b, c, d] in [[8, 9, 10, 11], [10, 12, 13, 14]] {
        // seen from inside of the room
        let up = |i: usize| i + 7;
        sides.extend([
            vec![a, b, c, d],
            vec![up(d), up(c), up(b), up(a)],
            vec![up(a), up(b), b, a],
            vec![up(b), up(c), c, b],
            vec![up(c), up(d), d, c],
            vec![up(d), up(a), a, d],
        ]);
        let (p, q) = (corners[a], corners[up(c)]);
        surfaces.extend([
            flat(p, UP),
            flat(q, DOWN),
            flat(p, behind),
            flat(q, left),
            flat(q, front),
            flat(p, right),
        ]);
    }
    let s = solid(&boxed(&corners, &sides, &surfaces), Tolerance::STANDARD);
    near(s.volume(), 46.0, 1e-9);
    near(s.area(), 80.0 + 12.0, 1e-9);
    assert_eq!(s.face_count(), 18);
}

#[test]
fn a_bent_sheet_with_an_end_as_thin_as_a_hair_gets_finer_edges_there_only() {
    // two quarter circles, one 0.0005 beside the other, which nearly touch where the second one
    // starts
    let shift = 0.0005;
    let side = [(0.0, 0.0), (shift, 0.0), (0.2 + shift, 0.2), (0.2, 0.2)];
    let corners: Vec<V3> = [0.0, 4.0]
        .into_iter()
        .flat_map(|y| side.map(|(x, z)| v3(x, y, z)))
        .collect();
    let bend = |x: f64, hollow| Surface::Cylinder {
        axis: Axis {
            through: v3(x, 0.0, 0.2),
            direction: Direction::Y,
        },
        radius: 0.2,
        hollow,
    };
    let mut sheet = boxed(
        &corners,
        &[
            vec![0, 1, 2, 3],
            vec![7, 6, 5, 4],
            vec![0, 4, 5, 1],
            vec![1, 5, 6, 2],
            vec![2, 6, 7, 3],
            vec![3, 7, 4, 0],
        ],
        &[
            flat(ORIGIN, v3(0.0, -1.0, 0.0)),
            flat(v3(0.0, 4.0, 0.0), v3(0.0, 1.0, 0.0)),
            flat(ORIGIN, DOWN),
            bend(shift, false),
            flat(v3(0.0, 0.0, 0.2), UP),
            bend(0.0, true),
        ],
    );
    let places = sheet.corners.clone();
    for e in sheet.edges.iter_mut() {
        let (p, q) = (places[e.from], places[e.to]);
        if p.y != q.y || p.z == q.z {
            continue;
        }
        // the points along a spline lie elsewhere than those along a circle, so the lines between
        // them can cross
        e.curve = if p.x == shift {
            ellipse(v3(shift, p.y, 0.2), v3(0.0, 0.0, -0.2), v3(0.2, 0.0, 0.0))
        } else {
            let row = vec![v3(0.0, p.y, 0.0), v3(0.2, p.y, 0.0), v3(0.2, p.y, 0.2)];
            let knots = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            let weights = [1.0, 0.5f64.sqrt(), 1.0];
            EdgeCurve::Spline(EdgeSpline::weighted(2, row, &knots, &weights).unwrap())
        };
    }
    let s = solid(&sheet, Tolerance::STANDARD);
    near(s.volume(), 0.0004, 1e-6);
    assert_eq!(s.face_count(), 6);
    assert!(s.triangle_count() < 3_000);
}

#[test]
fn a_curve_that_crosses_the_axis_very_often_is_refused() {
    let zigzag = |count: u32| {
        let controls = (0..count)
            .map(|i| v3(if i % 2 == 0 { 1.0 } else { -1.0 }, 0.0, f64::from(i)))
            .collect();
        let mut knots = vec![0.0];
        knots.extend((0..count).map(f64::from));
        knots.push(f64::from(count - 1));
        EdgeCurve::Spline(EdgeSpline::new(1, controls, &knots).unwrap())
    };
    let reach = [v3(1.0, 0.0, 0.0), v3(0.5, 0.0, 0.25)];
    assert_eq!(refused(&zigzag(17), &reach), None);
    assert_eq!(refused(&zigzag(19), &reach), Some(TooFine));
}

/// What is known about the cap on a plate
#[derive(Clone, Copy)]
struct Cap {
    is_open_side: bool,
    /// How high its seam goes, if it has one
    seam: Option<f64>,
}

/// A round plate with its top at z = 0 and half an egg on it, 3 wide, or cut out of it
fn egg_plate(surface: &TrimmedSurface, cap: Cap) -> TrimmedBody {
    let mut around = vec![along(3)];
    let mut corners = vec![v3(10.0, 0.0, -10.0), v3(10.0, 0.0, 0.0), v3(3.0, 0.0, 0.0)];
    let mut edges = vec![
        edge(0, 0, circle_at(-10.0, 10.0)),
        edge(1, 1, circle_at(0.0, 10.0)),
        edge(0, 1, EdgeCurve::Line),
        edge(2, 2, circle_at(0.0, 3.0)),
    ];
    if let Some(z) = cap.seam {
        around.extend([along(4), back(4)]);
        corners.push(v3(0.0, 0.0, z));
        let meridian = ellipse(ORIGIN, v3(3.0, 0.0, 0.0), v3(0.0, 0.0, z));
        edges.push(edge(2, 3, meridian));
    }
    let side = Surface::Cylinder {
        axis: Z_LINE,
        radius: 10.0,
        hollow: false,
    };
    let mut lid = trimmed(surface.clone(), vec![around]);
    lid.is_open_side = cap.is_open_side;
    TrimmedBody {
        corners: corners.into(),
        edges: edges.into(),
        faces: vec![
            plain(flat(v3(0.0, 0.0, -10.0), DOWN), vec![vec![back(0)]]),
            plain(flat(ORIGIN, UP), vec![vec![along(1)], vec![back(3)]]),
            plain(side, vec![vec![along(0), along(2), back(1), back(2)]]),
            lid,
        ]
        .into(),
    }
}

const OPEN: Cap = Cap {
    is_open_side: true,
    seam: None,
};
const TOLD: Cap = Cap {
    is_open_side: false,
    seam: None,
};
const RIM: [V3; 2] = [v3(3.0, 0.0, 0.0), v3(0.0, 3.0, 0.0)];

#[test]
fn a_balloon_that_is_too_large_does_not_become_the_hollow_that_its_rim_also_allows() {
    // 2 m wide on a hole of 6 mm. The hollow is a dent of 0.005 mm
    let (wide, high) = (1000.0, 1010.0);
    let middle = v3(0.0, 0.0, high * (1.0f64 - 9.0 / (wide * wide)).sqrt());
    let balloon = ellipse(middle, v3(wide, 0.0, 0.0), v3(0.0, 0.0, high));
    let made = turned(&balloon, &RIM, None);
    assert!(made.is_open_side);
    for guess in [true, false] {
        let body = egg_plate(&free(made.spline.clone(), guess), OPEN);
        assert_eq!(kind_of(&body), TrimmedErrorKind::Shape(TooFine));
    }
}

fn volume(b: &TrimmedBody) -> f64 {
    solid(b, Tolerance::STANDARD).volume()
}

#[test]
fn half_an_egg_on_a_plate_is_a_dome_or_a_hollow_as_its_seam_says() {
    let ring = round();
    let controls = ring
        .controls
        .iter()
        .map(|p| v3(3.0 * p.x, 0.0, 5.0 * p.y))
        .collect();
    let closed = EdgeSpline::weighted(2, controls, &ring.knots, &ring.weights).unwrap();
    // whichever half of the oval was meant
    for profile in [
        ellipse(ORIGIN, v3(3.0, 0.0, 0.0), v3(0.0, 0.0, 5.0)),
        ellipse(ORIGIN, v3(-3.0, 0.0, 0.0), v3(0.0, 0.0, 5.0)),
        EdgeCurve::Spline(closed),
    ] {
        let made = turned(&profile, &RIM, None);
        assert!(made.is_open_side);
        for guess in [true, false] {
            let cap = free(made.spline.clone(), guess);
            for (z, more) in [(5.0, 30.0), (-5.0, -30.0)] {
                let seam = Cap {
                    seam: Some(z),
                    ..OPEN
                };
                near(volume(&egg_plate(&cap, seam)), (1000.0 + more) * PI, 6.0);
            }
            // without the seam it can be both, and nobody else notices when it is said wrong
            let either = TrimmedErrorKind::EitherSide { face: face(3) };
            assert_eq!(kind_of(&egg_plate(&cap, OPEN)), either);
        }
    }
}

#[test]
fn the_ends_of_half_an_oval_tell_which_half_is_meant() {
    let up = ellipse(ORIGIN, v3(3.0, 0.0, 0.0), v3(0.0, 0.0, 5.0));
    let (top, bottom) = (v3(0.0, 0.0, 5.0), v3(0.0, 0.0, -5.0));
    let told = turned(&up, &RIM, Some([bottom, top]));
    assert!(!told.is_open_side);
    let cap = |outward| free(told.spline.clone(), outward);
    near(volume(&egg_plate(&cap(true), TOLD)), 1030.0 * PI, 6.0);
    let seam = Cap {
        seam: Some(5.0),
        ..TOLD
    };
    let missed = TrimmedErrorKind::BadSeam { face: face(3) };
    assert_eq!(kind_of(&egg_plate(&cap(false), seam)), missed);
    // a pointed cap up to 5 and a hollow down to -5 or -7 that begin at the same rim, one behind the
    // other on one line
    for (last, is_told) in [(-7.0, false), (-5.0, true)] {
        let row = vec![
            top,
            v3(3.0, 0.0, 0.0),
            bottom,
            v3(-3.0, 0.0, 0.0),
            v3(0.0, 0.0, -last),
        ];
        let line = EdgeSpline::new(1, row, &[0.0, 0.0, 1.0, 2.0, 3.0, 4.0, 4.0]).unwrap();
        let line = EdgeCurve::Spline(line);
        // only two halves that are alike leave one surface behind
        if is_told {
            assert!(turned(&line, &RIM, None).is_open_side);
        } else {
            assert_eq!(refused(&line, &RIM), Some(Mismatch));
        }
        let half = turned(&line, &RIM, Some([top, bottom]));
        assert!(!half.is_open_side);
        let body = egg_plate(&free(half.spline, false), TOLD);
        near(volume(&body), 1015.0 * PI, 6.0);
    }
    // a whole egg can only have its material inside
    for guess in [true, false] {
        let mut body = alone(free(turned(&up, &[], None).spline, guess));
        body.faces[face(0)].is_open_side = true;
        near(volume(&body), 60.0 * PI, 1.0);
    }
    assert_eq!(refused(&up, &[v3(9.0, 0.0, 0.0)]), Some(Mismatch));
}

#[test]
fn holes_that_cross_each_other_are_told_as_such_however_large_they_are() {
    for radius in [5.0, 700.0] {
        let mut b = TrimmedBody::default();
        let (mut under, mut over, mut walls) = (Vec::new(), Vec::new(), Vec::new());
        for (x, r) in [
            (0.0, 4.0 * radius),
            (-0.5 * radius, radius),
            (0.5 * radius, radius),
        ] {
            let is_hole = r == radius;
            let k = b.edges.len();
            for z in [-10.0, 0.0] {
                let c = b.corners.len();
                b.corners.push(v3(x + r, 0.0, z));
                let rim = ellipse(v3(x, 0.0, z), v3(r, 0.0, 0.0), v3(0.0, r, 0.0));
                b.edges.push(edge(c, c, rim));
            }
            let (low, high) = if is_hole {
                (along(k), back(k + 1))
            } else {
                (back(k), along(k + 1))
            };
            under.push(vec![low]);
            over.push(vec![high]);
            let side = Surface::Cylinder {
                axis: Axis {
                    through: v3(x, 0.0, 0.0),
                    direction: Direction::Z,
                },
                radius: r,
                hollow: is_hole,
            };
            walls.push(plain(side, vec![vec![low.turned()], vec![high.turned()]]));
        }
        b.faces.push(plain(flat(v3(0.0, 0.0, -10.0), DOWN), under));
        b.faces.push(plain(flat(ORIGIN, UP), over));
        b.faces.extend(walls);
        assert_eq!(kind_of(&b), TrimmedErrorKind::BadOutlines { face: face(0) });
    }
}
