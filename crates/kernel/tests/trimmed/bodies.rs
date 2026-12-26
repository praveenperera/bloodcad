use std::f64::consts::PI;

use feruscad_kernel::{
    Affine, Axis, CornerNumber, Direction, EdgeCurve, EdgeNumber, EdgeSpline, Id, ORIGIN,
    ShapeErrorKind::{Degenerate, Mismatch, OutOfReach},
    Solid, Surface, Table, Tolerance, TrimmedBody, TrimmedEdge, TrimmedError,
    TrimmedErrorKind::{
        BadEdge, BadOutlines, BrokenOutline, NoCorner, NoPlainSurface, OpenEdge, Shape,
    },
    TrimmedSurface, V3, v3,
};

use crate::make::{
    Z_LINE, along, back, block, boxed, circle_at, edge, face, fine, flat, kind_of, near, plain,
    solid,
};

const DOWN: V3 = v3(0.0, 0.0, -1.0);
const UP: V3 = v3(0.0, 0.0, 1.0);

/// A round bar along z whose side is cut open along a seam, as CAD programs write it. With `inner`
/// it is a tube
fn bar(radius: f64, inner: Option<f64>, height: f64) -> TrimmedBody {
    let top = v3(0.0, 0.0, height);
    let side = |radius, hollow| Surface::Cylinder {
        axis: Z_LINE,
        radius,
        hollow,
    };
    let mut b = TrimmedBody {
        corners: vec![v3(radius, 0.0, 0.0), v3(radius, 0.0, height)].into(),
        edges: vec![
            edge(0, 0, circle_at(0.0, radius)),
            edge(1, 1, circle_at(height, radius)),
            edge(0, 1, EdgeCurve::Line),
        ]
        .into(),
        faces: vec![
            plain(flat(ORIGIN, DOWN), vec![vec![back(0)]]),
            plain(flat(top, UP), vec![vec![along(1)]]),
            plain(
                side(radius, false),
                vec![vec![along(0), along(2), back(1), back(2)]],
            ),
        ]
        .into(),
    };
    if let Some(inner) = inner {
        b.corners
            .extend([v3(inner, 0.0, 0.0), v3(inner, 0.0, height)]);
        b.edges.extend([
            edge(2, 2, circle_at(0.0, inner)),
            edge(3, 3, circle_at(height, inner)),
        ]);
        b.faces[face(0)].outlines.push(vec![along(3)]);
        b.faces[face(1)].outlines.push(vec![back(4)]);
        // without a seam, as some programs do
        b.faces.push(plain(
            side(inner, true),
            vec![vec![back(3)], vec![along(4)]],
        ));
    }
    b
}

/// The radius of a face, and whether it is a bore
fn cylinder_of(s: &Solid, row: usize) -> Option<(f64, bool)> {
    match s.surface(face(row)) {
        Some(Surface::Cylinder { radius, hollow, .. }) => Some((radius, hollow)),
        _ => None,
    }
}

#[test]
fn exact_faces_with_straight_edges_make_a_block() {
    let s = solid(&block(), Tolerance::STANDARD);
    near(s.volume(), 24.0, 1e-12);
    assert_eq!((s.face_count(), s.triangle_count()), (6, 12));
    assert_eq!(block().off(Tolerance::STANDARD), Ok(0.0));
    let span = block().span().unwrap();
    assert_eq!((span.low, span.high), (ORIGIN, v3(4.0, 3.0, 2.0)));
    assert_eq!(TrimmedBody::default().span(), None);
}

#[test]
fn a_tube_keeps_its_two_exact_cylinders_with_a_seam_and_without() {
    let s = solid(&bar(11.0, Some(4.0), 7.0), fine());
    let exact = 7.0 * PI * (121.0 - 16.0);
    near(s.volume(), exact, 0.5);
    assert!(s.volume() < exact);
    assert_eq!((s.face_count(), s.shell_count(), s.euler()), (4, 1, 0));
    assert_eq!(cylinder_of(&s, 2), Some((11.0, false)));
    assert_eq!(cylinder_of(&s, 3), Some((4.0, true)));
}

#[test]
fn a_cone_with_a_tip_a_half_ball_a_whole_ball_and_a_whole_ring() {
    let axis = Axis {
        through: v3(0.0, 0.0, 5.0),
        direction: Direction::Z.reversed(),
    };
    let on_floor = |cap| TrimmedBody {
        corners: vec![v3(5.0, 0.0, 0.0)].into(),
        edges: vec![edge(0, 0, circle_at(0.0, 5.0))].into(),
        faces: vec![
            plain(flat(ORIGIN, DOWN), vec![vec![back(0)]]),
            plain(cap, vec![vec![along(0)]]),
        ]
        .into(),
    };
    let ball = Surface::Sphere {
        center: ORIGIN,
        radius: 5.0,
        hollow: false,
    };
    let cone = Surface::Cone {
        axis,
        degrees: 45.0,
        hollow: false,
    };
    let volume = |b: &TrimmedBody| solid(b, fine()).volume();
    near(volume(&on_floor(cone)), 125.0 * PI / 3.0, 0.1);
    near(volume(&on_floor(ball)), 250.0 * PI / 3.0, 0.2);
    let whole = |s| crate::make::alone(TrimmedSurface::Plain(s));
    near(volume(&whole(ball)), 500.0 * PI / 3.0, 0.4);
    let ring = whole(Surface::Torus {
        axis,
        ring_radius: 6.0,
        tube_radius: 1.0,
        hollow: false,
    });
    let s = solid(&ring, fine());
    near(s.volume(), 12.0 * PI * PI, 0.2);
    near(s.area(), 24.0 * PI * PI, 0.3);
}

#[test]
fn an_edge_that_misses_a_face_a_little_still_closes_the_body() {
    let mut b = bar(11.0, None, 7.0);
    b.faces[face(2)].surface = TrimmedSurface::Plain(Surface::Cylinder {
        axis: Z_LINE,
        radius: 11.004,
        hollow: false,
    });
    near(b.off(Tolerance::STANDARD).unwrap(), 0.004, 1e-9);
    near(solid(&b, fine()).volume(), 7.0 * PI * 121.0, 2.0);
    // a gap that cannot be told is no gap of nothing
    b.faces[face(2)].surface = TrimmedSurface::Plain(Surface::Cylinder {
        axis: Z_LINE,
        radius: f64::NAN,
        hollow: false,
    });
    assert_eq!(b.off(Tolerance::STANDARD), Ok(f64::INFINITY));
}

#[test]
fn a_corner_that_is_nearly_at_the_tip_of_a_cone_is_the_tip() {
    let slope = Surface::Cone {
        axis: Axis {
            through: v3(0.0, 0.0, 5.0),
            direction: Direction::Z.reversed(),
        },
        degrees: 45.0,
        hollow: false,
    };
    // so far as a file with six digits rounds it
    for off in [0.0, 2e-6, 6e-6] {
        for way in [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), UP, DOWN] {
            let tip = v3(0.0, 0.0, 5.0) + way * off;
            let b = TrimmedBody {
                corners: vec![v3(5.0, 0.0, 0.0), v3(-5.0, 0.0, 0.0), tip].into(),
                edges: vec![
                    edge(0, 1, circle_at(0.0, 5.0)),
                    edge(1, 0, circle_at(0.0, 5.0)),
                    edge(0, 2, EdgeCurve::Line),
                    edge(1, 2, EdgeCurve::Line),
                ]
                .into(),
                faces: vec![
                    plain(flat(ORIGIN, DOWN), vec![vec![back(1), back(0)]]),
                    plain(slope, vec![vec![along(0), along(3), back(2)]]),
                    plain(slope, vec![vec![along(1), along(2), back(3)]]),
                ]
                .into(),
            };
            let s = solid(&b, fine());
            near(s.volume(), 125.0 * PI / 3.0, 0.1);
            for t in s.places() {
                let middle = (t[0] + t[1] + t[2]) * (1.0 / 3.0);
                let away = v3(middle.x, middle.y, 0.0).len();
                let beside = (away + middle.z - 5.0).abs() / 2f64.sqrt();
                let most = 0.0016;
                assert!(
                    beside.min(middle.z) < most,
                    "{way:?} {off} {middle:?} {beside}"
                );
            }
        }
    }
}

#[test]
fn faces_with_corners_and_edges_of_their_own_are_sewn_together() {
    let mut b = bar(11.0, None, 7.0);
    // the lid gets its own corner and its own rim, which runs the other way
    b.corners.push(v3(11.0, 0.0, 7.0));
    b.edges.push(TrimmedEdge {
        reversed: true,
        ..edge(2, 2, circle_at(7.0, 11.0))
    });
    b.faces[face(1)].outlines = vec![vec![back(3)]];
    assert_eq!(
        b.to_solid(Tolerance::STANDARD).unwrap_err(),
        TrimmedError {
            kind: OpenEdge,
            place: Some(v3(11.0, 0.0, 7.0))
        }
    );
    let sewn = solid(&b.sewn(1e-5), fine());
    near(sewn.volume(), 7.0 * PI * 121.0, 1.0);
    assert_eq!(sewn.face_count(), 3);
}

/// The block without its last face
fn open_block() -> TrimmedBody {
    let mut b = block();
    let mut faces = b.faces.into_vec();
    faces.pop();
    b.faces = faces.into();
    b
}

#[test]
fn every_way_in_which_a_trimmed_body_can_be_wrong_is_told_apart() {
    assert_eq!(kind_of(&open_block()), OpenEdge);
    let mut jump = block();
    jump.faces[face(1)].outlines = vec![vec![along(0), along(9)]];
    assert_eq!(kind_of(&jump), BrokenOutline { face: face(1) });
    let mut stray = block();
    stray.faces[face(4)].outlines = vec![vec![along(99)]];
    let broken = stray.off(Tolerance::STANDARD).unwrap_err().kind;
    assert_eq!(broken, BrokenOutline { face: face(4) });
    let mut odd = block();
    odd.faces[face(2)].surface = TrimmedSurface::Plain(Surface::Free);
    let none = NoPlainSurface { face: face(2) };
    assert_eq!(kind_of(&odd), none);
    let off = odd.off(Tolerance::STANDARD).unwrap_err();
    assert_eq!(off.kind, none);
    assert!(off.place.is_some());
    let mut out = block();
    out.faces[face(0)].surface = TrimmedSurface::Plain(flat(ORIGIN, UP));
    let e = out.to_solid(Tolerance::STANDARD).unwrap_err();
    assert_eq!(e.kind, BadOutlines { face: face(0) });
    // the place is a corner of the bottom
    assert_eq!(e.place.unwrap().z, 0.0);
    let mut bent = block();
    bent.edges[EdgeNumber::new(0)].curve = EdgeCurve::Parabola {
        tip: ORIGIN,
        x: UP,
        y: UP,
    };
    assert_eq!(kind_of(&bent), BadEdge);
    let mut far = block();
    far.corners[CornerNumber::new(6)] = v3(1e12, 0.0, 0.0);
    assert_eq!(kind_of(&far), BadOutlines { face: face(3) });
}

fn places(e: &TrimmedEdge, corners: &[V3], t: Tolerance) -> Vec<V3> {
    let corners: Table<CornerNumber, V3> = corners.to_vec().into();
    let all = e.places(&corners, t).unwrap();
    all[1..all.len() - 1].to_vec()
}

#[test]
fn splines_and_conics_as_edges_follow_their_curves() {
    // a quarter of a circle as a rational spline
    let controls = vec![v3(5.0, 0.0, 0.0), v3(5.0, 5.0, 0.0), v3(0.0, 5.0, 0.0)];
    let ends = [controls[0], controls[2]];
    let weights = [1.0, 0.5f64.sqrt(), 1.0];
    let knots = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let p = EdgeSpline::weighted(2, controls, &knots, &weights).unwrap();
    let arc = places(&edge(0, 1, EdgeCurve::Spline(p.clone())), &ends, fine());
    assert!(arc.len() > 5);
    arc.iter().for_each(|q| near(q.len(), 5.0, 1e-9));
    let turned = TrimmedEdge {
        reversed: true,
        ..edge(1, 0, EdgeCurve::Spline(p))
    };
    let back = places(&turned, &ends, fine());
    assert_eq!(back.len(), arc.len());
    assert!(back[0].x < back[back.len() - 1].x);
    let (x, y) = (v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0));
    let bow = places(
        &edge(0, 1, EdgeCurve::Parabola { tip: ORIGIN, x, y }),
        &[v3(1.0, -1.0, 0.0), v3(4.0, 2.0, 0.0)],
        fine(),
    );
    assert!(bow.len() > 5);
    bow.iter().for_each(|q| near(q.x, q.y * q.y, 1e-9));
    let center = ORIGIN;
    let swing = places(
        &edge(0, 1, EdgeCurve::Hyperbola { center, x, y }),
        &[v3(2.0f64.sqrt(), -1.0, 0.0), v3(5.0f64.sqrt(), 2.0, 0.0)],
        fine(),
    );
    assert!(swing.len() > 5);
    swing
        .iter()
        .for_each(|q| near(q.x * q.x - q.y * q.y, 1.0, 1e-9));
}

#[test]
fn a_spline_with_numbers_that_do_not_fit_is_refused() {
    let row = vec![ORIGIN, v3(1.0, 0.0, 0.0)];
    let even = [0.0, 0.0, 1.0, 1.0];
    let kind = |knots: &[f64], weights: &[f64]| {
        EdgeSpline::weighted(1, row.clone(), knots, weights)
            .unwrap_err()
            .kind
    };
    assert_eq!(kind(&[0.0, 0.0, 1.0], &[1.0, 1.0]), Mismatch);
    assert_eq!(kind(&even, &[1.0]), Mismatch);
    assert_eq!(kind(&even, &[1.0, 0.0]), Degenerate);
    assert_eq!(kind(&[0.0, 1.0, 0.0, 1.0], &[1.0, 1.0]), Degenerate);
    assert_eq!(kind(&even, &[1.0, 1e7]), Degenerate);
    let far = [-1.7e308, -1.7e308, 1.7e308, 1.7e308];
    assert_eq!(kind(&far, &[1.0, 1.0]), Degenerate);
    let stray = vec![ORIGIN, v3(f64::NAN, 0.0, 0.0)];
    let e = EdgeSpline::new(1, stray, &even).unwrap_err();
    assert_eq!(e.kind, OutOfReach);
}

/// The corners below, and the same 2 mm higher
fn two_layers(low: &[(f64, f64)]) -> Vec<V3> {
    [0.0, 2.0]
        .into_iter()
        .flat_map(|z| low.iter().map(move |&(x, y)| v3(x, y, z)))
        .collect()
}

/// A plate of 10 by 10 by 2 mm with a square hole whose corner lies on the edge of the plate.
/// `apart` gives the hole its own corner there, although both are at one place
fn touching_plate(apart: bool) -> TrimmedBody {
    let corners = two_layers(&[
        (0.0, 0.0),
        (5.0, 0.0),
        (10.0, 0.0),
        (10.0, 10.0),
        (0.0, 10.0),
        (7.0, 2.0),
        (5.0, 4.0),
        (3.0, 2.0),
        (5.0, 0.0),
    ]);
    let own = if apart { 8 } else { 1 };
    let front = v3(0.0, -1.0, 0.0);
    let at = |x, y| v3(x, y, 0.0);
    boxed(
        &corners,
        &[
            vec![4, 3, 2, 1, 0],
            vec![9, 10, 11, 12, 13],
            vec![0, 1, 10, 9],
            vec![1, 2, 11, 10],
            vec![2, 3, 12, 11],
            vec![3, 4, 13, 12],
            vec![4, 0, 9, 13],
            vec![5, own, own + 9, 14],
            vec![6, 5, 14, 15],
            vec![7, 6, 15, 16],
            vec![own, 7, 16, own + 9],
            vec![own, 5, 6, 7],
            vec![16, 15, 14, own + 9],
        ],
        &[
            flat(ORIGIN, DOWN),
            flat(v3(0.0, 0.0, 2.0), UP),
            flat(ORIGIN, front),
            flat(ORIGIN, front),
            flat(at(10.0, 0.0), v3(1.0, 0.0, 0.0)),
            flat(at(0.0, 10.0), v3(0.0, 1.0, 0.0)),
            flat(ORIGIN, v3(-1.0, 0.0, 0.0)),
            flat(at(7.0, 2.0), v3(-1.0, 1.0, 0.0)),
            flat(at(7.0, 2.0), v3(-1.0, -1.0, 0.0)),
            flat(at(3.0, 2.0), v3(1.0, -1.0, 0.0)),
            flat(at(3.0, 2.0), v3(1.0, 1.0, 0.0)),
        ],
    )
}

#[test]
fn a_body_that_touches_itself_along_an_edge_is_a_solid_also_after_a_move() {
    for apart in [false, true] {
        let s = solid(&touching_plate(apart), Tolerance::STANDARD)
            .moved(Affine::shift(v3(1.0, 2.0, 3.0)))
            .unwrap();
        near(s.volume(), 184.0, 1e-9);
        near(
            s.area(),
            2.0 * 92.0 + 80.0 + 2.0 * 4.0 * 8.0f64.sqrt(),
            1e-9,
        );
        assert_eq!(s.shell_count(), 1);
    }
}

#[test]
fn holes_that_share_a_corner_leave_a_body_that_touches_itself_there() {
    let corners = two_layers(&[
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 10.0),
        (0.0, 10.0),
        (5.0, 5.0),
        (8.0, 5.0),
        (8.0, 8.0),
        (2.0, 5.0),
        (2.0, 2.0),
    ]);
    let at = |x, y| v3(x, y, 0.0);
    let middle = at(5.0, 5.0);
    let b = boxed(
        &corners,
        &[
            vec![3, 2, 1, 0],
            vec![9, 10, 11, 12],
            vec![0, 1, 10, 9],
            vec![1, 2, 11, 10],
            vec![2, 3, 12, 11],
            vec![3, 0, 9, 12],
            vec![5, 4, 13, 14],
            vec![6, 5, 14, 15],
            vec![4, 6, 15, 13],
            vec![7, 4, 13, 16],
            vec![8, 7, 16, 17],
            vec![4, 8, 17, 13],
            vec![4, 5, 6],
            vec![15, 14, 13],
            vec![4, 7, 8],
            vec![17, 16, 13],
        ],
        &[
            flat(ORIGIN, DOWN),
            flat(v3(0.0, 0.0, 2.0), UP),
            flat(ORIGIN, v3(0.0, -1.0, 0.0)),
            flat(at(10.0, 0.0), v3(1.0, 0.0, 0.0)),
            flat(at(0.0, 10.0), v3(0.0, 1.0, 0.0)),
            flat(ORIGIN, v3(-1.0, 0.0, 0.0)),
            flat(middle, v3(0.0, 1.0, 0.0)),
            flat(at(8.0, 5.0), v3(-1.0, 0.0, 0.0)),
            flat(middle, v3(1.0, -1.0, 0.0)),
            flat(middle, v3(0.0, -1.0, 0.0)),
            flat(at(2.0, 5.0), v3(1.0, 0.0, 0.0)),
            flat(middle, v3(-1.0, 1.0, 0.0)),
        ],
    );
    let s = solid(&b, Tolerance::STANDARD);
    // the line in the middle belongs to four walls, two on each side
    near(s.volume(), 182.0, 1e-9);
    assert_eq!((s.shell_count(), s.face_count()), (1, 12));
}

/// A bar of 10 mm in width and 4 mm in height with a round foot of 1 mm, whose ring runs against its
/// neighbors. With `is_round_above` it is 2 mm high and round there too
fn ring_foot(is_round_above: bool) -> TrimmedBody {
    let axis = Axis {
        through: v3(0.0, 0.0, 1.0),
        direction: Direction::Z,
    };
    let ring = Surface::Torus {
        axis,
        ring_radius: 4.0,
        tube_radius: 1.0,
        hollow: false,
    };
    let bar = Surface::Cylinder {
        axis,
        radius: 5.0,
        hollow: false,
    };
    let (wide, high) = if is_round_above {
        (4.0, 2.0)
    } else {
        (5.0, 4.0)
    };
    let side = if is_round_above {
        plain(ring, vec![vec![back(1)], vec![along(2)]])
    } else {
        plain(bar, vec![vec![along(1)], vec![back(2)]])
    };
    TrimmedBody {
        corners: vec![v3(4.0, 0.0, 0.0), v3(5.0, 0.0, 1.0), v3(wide, 0.0, high)].into(),
        edges: vec![
            edge(0, 0, circle_at(0.0, 4.0)),
            edge(1, 1, circle_at(1.0, 5.0)),
            edge(2, 2, circle_at(high, wide)),
        ]
        .into(),
        faces: vec![
            plain(flat(ORIGIN, DOWN), vec![vec![back(0)]]),
            plain(flat(v3(0.0, 0.0, high), UP), vec![vec![along(2)]]),
            plain(ring, vec![vec![back(0)], vec![along(1)]]),
            side,
        ]
        .into(),
    }
}

#[test]
fn a_ring_that_runs_against_all_its_neighbors_is_turned_around() {
    let t = Tolerance::new(0.002, 2.0).unwrap();
    // a square corner of 1 mm without its round part, on its way around the axis
    let gone = 2.0 * PI * (5.0 - (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI)) * (1.0 - PI / 4.0);
    assert_eq!(kind_of(&ring_foot(false)), OpenEdge);
    let s = solid(&ring_foot(false).with_outlines_agreeing(), t);
    near(s.volume(), 100.0 * PI - gone, 0.2);
    assert_eq!(s.bounds().high.z - s.bounds().low.z, 4.0);
    // two rings in a row agree with each other, but not with the rest
    let both = solid(&ring_foot(true).with_outlines_agreeing(), t);
    near(both.volume(), 50.0 * PI - 2.0 * gone, 0.2);
    // what fits stays as it is, and what no turn can mend too
    assert_eq!(block().with_outlines_agreeing(), block());
    assert_eq!(kind_of(&open_block().with_outlines_agreeing()), OpenEdge);
}

#[test]
fn an_edge_that_no_face_uses_is_checked_too() {
    let mut b = block();
    let stray = b.edges.push(edge(99, 99, EdgeCurve::Line));
    let wrong = NoCorner { edge: stray };
    assert_eq!(kind_of(&b), wrong);
    assert_eq!(b.off(Tolerance::STANDARD).unwrap_err().kind, wrong);
    assert_eq!(kind_of(&b.sewn(1e-5)), wrong);
}

#[test]
fn an_edge_without_its_corners_has_no_places() {
    let line = edge(0, 1, EdgeCurve::Line);
    let one: Table<CornerNumber, V3> = vec![ORIGIN].into();
    let e = line.places(&one, Tolerance::STANDARD).unwrap_err();
    assert_eq!(e.kind, Shape(Mismatch));
    let two: Table<CornerNumber, V3> = vec![ORIGIN, v3(1.0, 0.0, 0.0)].into();
    let row = line.places(&two, Tolerance::STANDARD).unwrap();
    assert_eq!(row, [ORIGIN, v3(1.0, 0.0, 0.0)]);
}
