//! Triangles from elsewhere: the bodies in them, folds, and the nearest place on one

use std::slice::from_ref;

use bloodcad_kernel::{
    Affine, BoxPosition, Excess, Id, Mesh, ORIGIN, ShapeErrorKind, Side, Solid, Table, V3, block,
    closest_on_triangle, find_fold, v3,
};

fn cube(size: f64, corner: V3) -> Solid {
    block(v3(size, size, size), BoxPosition::Corner(corner)).unwrap()
}

/// The triangles of several solids, one after the other, and those of `inward` turned around
fn all(outward: &[Solid], inward: &[Solid]) -> Mesh {
    let turned = inward
        .iter()
        .flat_map(|s| s.places().map(|[a, b, c]| [a, c, b]));
    let places = outward.iter().flat_map(Solid::places).chain(turned);
    Mesh::from_places(&places.collect::<Vec<_>>()).unwrap()
}

fn kind(mesh: Mesh) -> ShapeErrorKind {
    mesh.to_solids().unwrap_err().kind
}

#[test]
fn a_mesh_splits_into_bodies_that_may_overlap() {
    // two that share the cube from 5 to 10, and one far away
    let two = [cube(10.0, ORIGIN), cube(10.0, v3(5.0, 5.0, 5.0))];
    let far = cube(2.0, v3(50.0, 0.0, 0.0));
    let mesh = all(&[two[0].clone(), two[1].clone(), far], &[]);
    let bodies = mesh.to_solids().unwrap();
    let volumes: Vec<f64> = bodies.iter().map(Solid::volume).collect();
    assert_eq!(volumes, [1000.0, 1000.0, 8.0]);
    assert_eq!(bodies[1].bounds().low, v3(5.0, 5.0, 5.0));
    let shared = bodies[0].intersect(&bodies[1]).unwrap();
    assert!((shared.volume() - 125.0).abs() < 1e-9);
}

#[test]
fn a_cavity_goes_with_the_body_around_it() {
    // a hollow cube with another one in its hollow, which has a hollow too
    let shells = [(20.0, 0.0), (6.0, 7.0)].map(|(size, at)| cube(size, v3(at, at, at)));
    let hollows = [(10.0, 5.0), (2.0, 9.0)].map(|(size, at)| cube(size, v3(at, at, at)));
    let bodies = all(&shells, &hollows).to_solids().unwrap();
    let found: Vec<_> = bodies
        .iter()
        .map(|s| (s.volume(), s.shell_count()))
        .collect();
    assert_eq!(found, [(7000.0, 2), (208.0, 2)]);
}

#[test]
fn a_cavity_stays_in_the_innermost_body_whatever_comes_between_them() {
    let outward = |solids: &[Solid]| all(solids, &[]).places().collect::<Vec<_>>();
    let inward = |size: f64| {
        all(&[], &[middle_cube(size, 0.0, 0.0)])
            .places()
            .collect::<Vec<_>>()
    };
    // a hollow cube, a loose one in its hollow and one far away, and last the hollow of the loose one
    let loose = [middle_cube(4.0, 0.0, 0.0), middle_cube(3.0, 20.0, 0.0)];
    let outer = outward(&[middle_cube(10.0, 0.0, 0.0)]);
    let places = [outer, inward(6.0), outward(&loose), inward(2.0)].concat();
    let bodies = Mesh::from_places(&places).unwrap().to_solids().unwrap();
    let wanted = [(1000.0 - 216.0, 2, 4), (64.0 - 8.0, 2, 4), (27.0, 1, 2)];
    assert_eq!(bodies.len(), wanted.len());
    for (s, (volume, shells, euler)) in bodies.iter().zip(wanted) {
        assert!((s.volume() - volume).abs() < 1e-9, "{}", s.volume());
        assert_eq!((s.shell_count(), s.euler()), (shells, euler));
        assert_eq!(s.self_crossing().unwrap(), None);
    }
}

#[test]
fn a_mesh_with_too_many_surfaces_is_refused() {
    let tip = |t: usize, i: usize| {
        let at = v3((i % 300) as f64, (i / 300) as f64, 0.0);
        let p = [
            ORIGIN,
            v3(0.5, 0.0, 0.0),
            v3(0.0, 0.5, 0.0),
            v3(0.0, 0.0, 0.5),
        ];
        [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]][t].map(|c: usize| p[c] + at)
    };
    let many = |n: usize| {
        let places = (0..n).flat_map(|i| (0..4).map(move |t| tip(t, i)));
        let mesh = Mesh::from_places(&places.collect::<Vec<_>>()).unwrap();
        mesh.to_solids().map(|s| s.len()).map_err(|e| e.kind)
    };
    assert_eq!(many(50_000), Ok(50_000));
    let excess = Excess {
        count: 50_001,
        most: 50_000,
    };
    assert_eq!(many(50_001), Err(ShapeErrorKind::TooManySurfaces(excess)));
}

#[test]
fn what_bounds_no_body_is_refused() {
    let one = cube(10.0, ORIGIN);
    let mut open: Vec<[V3; 3]> = one.places().collect();
    open.pop();
    assert_eq!(
        kind(Mesh::from_places(&open).unwrap()),
        ShapeErrorKind::Open
    );
    assert_eq!(kind(all(&[], from_ref(&one))), ShapeErrorKind::InsideOut);
    // a hollow beside the body
    let aside = cube(2.0, v3(50.0, 0.0, 0.0));
    assert_eq!(
        kind(all(from_ref(&one), &[aside])),
        ShapeErrorKind::InsideOut
    );
    // also when the inward one comes first and the other is larger
    let large = cube(8.0, v3(20.0, 0.0, 0.0));
    let small = all(&[], &[cube(4.0, ORIGIN)]);
    let mixed: Vec<[V3; 3]> = small.places().chain(large.places()).collect();
    assert_eq!(refusal(&mixed), Some(ShapeErrorKind::InsideOut));
    // one corner pulled through the opposite side
    let pulled = one.places().map(|t| {
        t.map(|p| {
            if p == v3(10.0, 10.0, 10.0) {
                v3(-5.0, 5.0, 5.0)
            } else {
                p
            }
        })
    });
    let pulled = Mesh::from_places(&pulled.collect::<Vec<_>>()).unwrap();
    assert_eq!(kind(pulled), ShapeErrorKind::Tangled);
}

#[test]
fn a_fold_is_found_only_with_the_other_side_of_every_edge() {
    let thick = cube(10.0, ORIGIN);
    let at: Vec<[V3; 3]> = thick.places().collect();
    assert_eq!(find_fold(&at, thick.pair()).unwrap(), None);
    // the same cube pressed flat, as rounding would do it to a thin one
    let flat: Vec<[V3; 3]> = at.iter().map(|t| t.map(|p| v3(p.x, p.y, 0.0))).collect();
    let place = find_fold(&flat, thick.pair()).unwrap().unwrap();
    assert!(place.z == 0.0 && (0.0..=10.0).contains(&place.x));

    let itself: Table<Side, Side> = (0..36).map(Side::new).collect();
    let mut one_way = thick.pair().clone();
    let first = Side::new(0);
    one_way[first] = Side::new((one_way[first].row() + 1) % 36);
    for bad in [itself, one_way] {
        assert_eq!(find_fold(&at, &bad).unwrap_err().kind, ShapeErrorKind::Open);
    }
    for some in [&at[1..], &[]] {
        assert_eq!(
            find_fold(some, thick.pair()).unwrap_err().kind,
            ShapeErrorKind::Open
        );
    }
}

#[test]
fn the_nearest_place_on_a_triangle_is_on_its_face_an_edge_or_a_corner() {
    let t = [ORIGIN, v3(10.0, 0.0, 0.0), v3(0.0, 10.0, 0.0)];
    for (from, wanted) in [
        (v3(2.0, 3.0, 7.0), v3(2.0, 3.0, 0.0)),
        (v3(4.0, -3.0, 1.0), v3(4.0, 0.0, 0.0)),
        (v3(9.0, 9.0, -2.0), v3(5.0, 5.0, 0.0)),
        (v3(-1.0, -1.0, 0.0), ORIGIN),
        (v3(20.0, -5.0, 0.0), v3(10.0, 0.0, 0.0)),
        (v3(-4.0, 30.0, 0.0), v3(0.0, 10.0, 0.0)),
    ] {
        assert!(closest_on_triangle(from, t).distance_to(wanted) < 1e-12);
    }
}

#[test]
fn each_closed_surface_tells_what_it_goes_around() {
    let shell = cube(20.0, ORIGIN).cut(&cube(6.0, v3(7.0, 7.0, 7.0)));
    let surfaces = shell.unwrap().closed_surfaces();
    let found: Vec<_> = surfaces
        .iter()
        .map(|s| (s.volume.round(), s.bounds.size().x))
        .collect();
    assert_eq!(found, [(8000.0, 20.0), (-216.0, 6.0)]);
}

/// The kinds that a file may be refused with, or none
fn refusal(places: &[[V3; 3]]) -> Option<ShapeErrorKind> {
    let solids = Mesh::from_places(places).and_then(Mesh::to_solids);
    solids.err().map(|e| e.kind)
}

fn middle_cube(size: f64, x: f64, z: f64) -> Solid {
    let half = size / 2.0;
    cube(size, v3(x - half, -half, z - half))
}

fn moved(places: &[[V3; 3]], by: V3) -> Vec<[V3; 3]> {
    places.iter().map(|t| t.map(|p| p + by)).collect()
}

/// A cube of 4 mm whose upper edge along x has one more point, with a triangle that fills the rest
fn with_point_at_edge(m: V3) -> Vec<[V3; 3]> {
    let (a, b) = (v3(-2.0, -2.0, 2.0), v3(2.0, -2.0, 2.0));
    let mut out = vec![[a, m, b]];
    for t in middle_cube(4.0, 0.0, 0.0).places() {
        let others: Vec<V3> = t.iter().copied().filter(|&p| p != a && p != b).collect();
        match others[..] {
            [c] if c.z < 0.0 => out.extend([[a, c, m], [c, b, m]]),
            _ => out.push(t),
        }
    }
    out
}

#[test]
fn a_flat_needle_that_rounding_folded_over_is_no_fault_and_a_wider_fold_is() {
    for (deep, wanted) in [
        (1.5e-5, None),
        (0.0, None),
        (-1.5e-5, None),
        (0.01, Some(ShapeErrorKind::Tangled)),
    ] {
        let places = with_point_at_edge(v3(0.1, -2.0 + deep, 2.0));
        assert_eq!(refusal(&places), wanted, "{deep}");
    }
}

#[test]
fn rounding_along_a_fold_does_not_hide_it() {
    let folded = with_point_at_edge(v3(0.125, -1.984375, 2.0));
    // far along x, 32-bit numbers have steps of 0.03 to 0.06 mm there, which is more than the fold
    // is deep along y
    for (by, wanted) in [
        (ORIGIN, Some(ShapeErrorKind::Tangled)),
        (v3(524_288.0, 0.0, 0.0), Some(ShapeErrorKind::Tangled)),
        (v3(0.0, 524_288.0, 0.0), None),
    ] {
        assert_eq!(refusal(&moved(&folded, by)), wanted, "{by:?}");
    }
}

#[test]
fn a_wall_without_thickness_is_refused_and_a_thin_one_is_not() {
    let hollow = |z: f64| {
        let mesh = all(&[middle_cube(10.0, 0.0, 0.0)], &[middle_cube(6.0, 0.0, z)]);
        mesh.places().collect::<Vec<_>>()
    };
    // a cavity that reaches the top of its cube leaves a lid that is not there
    assert_eq!(refusal(&hollow(2.0)), Some(ShapeErrorKind::Tangled));
    let thin = hollow(1.99);
    // 524 m out along x the steps there are 0.06 mm, which says nothing about the lid
    for (by, limit) in [(ORIGIN, 1e-9), (v3(524_288.0, 0.0, 0.0), 1e-3)] {
        let mesh = Mesh::from_places(&moved(&thin, by)).unwrap();
        let volume = mesh.to_solids().unwrap()[0].volume();
        assert!((volume - 784.0).abs() < limit, "{volume}");
    }
}

#[test]
fn a_far_end_or_a_far_body_does_not_change_the_verdict_near_the_origin() {
    // the steps at 524 m are 0.06 mm
    let far = v3(524_288.0, 0.0, 0.0);
    let stranger = middle_cube(1.0, far.x, 0.0);
    // two cavities that go 0.03 mm into each other, and a wall of 0.03 mm at x = -5
    let crossed = [middle_cube(4.0, -2.0, 0.0), middle_cube(2.0, 0.97, 0.0)];
    let thin = [middle_cube(4.0, -2.97, 0.0)];
    let block = |cavities: &[Solid], end: f64| -> Vec<[V3; 3]> {
        let outer = middle_cube(10.0, 0.0, 0.0);
        let stretched = outer
            .places()
            .map(|t| t.map(|p| if p.x > 0.0 { v3(end, p.y, p.z) } else { p }));
        stretched.chain(all(&[], cavities).places()).collect()
    };
    for end in [5.0, far.x] {
        let (mut bad, mut good) = (block(&crossed, end), block(&thin, end));
        for count in [1, 2] {
            assert_eq!(refusal(&bad), Some(ShapeErrorKind::Tangled));
            let bodies = Mesh::from_places(&good).unwrap().to_solids().unwrap();
            assert_eq!(bodies.len(), count);
            bad.extend(stranger.places());
            good.extend(stranger.places());
        }
    }
    // out there a wall of 0.03 mm is thinner than one step, so it may be gone
    let there = moved(&block(&thin, 5.0), far);
    assert_eq!(refusal(&there), Some(ShapeErrorKind::Tangled));
}

#[test]
fn coarse_steps_along_one_axis_do_not_hide_a_crossing_across_another() {
    let between = |size: V3, corner: V3| block(size, BoxPosition::Corner(corner)).unwrap();
    let outer = between(v3(40.0, 40.0, 30.0), v3(-20.0, -20.0, -10.0));
    let low = between(v3(10.0, 10.0, 5.0), v3(-5.0, -5.0, 0.0));
    // where a file puts a point that is 524 m out along x, with steps of 0.06 mm
    let in_file = |p: V3| {
        let [x, y, z] = [p.x + 524_288.0, p.y, p.z].map(|x| f64::from(x as f32));
        v3(x, y, z)
    };
    // the cavities go 0.03 mm into each other along z, one turned against the other
    for (depth, wanted) in [(4.97, Some(ShapeErrorKind::Tangled)), (5.03, None)] {
        let high = between(v3(4.0, 4.0, 8.0 - depth), v3(-2.0, -2.0, depth));
        let high = high.moved(Affine::turn_z(45.0)).unwrap();
        let mesh = all(from_ref(&outer), &[low.clone(), high]);
        let there: Vec<[V3; 3]> = mesh.places().map(|t| t.map(in_file)).collect();
        assert_eq!(refusal(&there), wanted, "{depth}");
    }
}

#[test]
fn a_cavity_may_touch_the_outside_of_its_body_at_a_point() {
    // the six tips of an octahedron lie on the middles of the sides of its cube
    let tips = [
        v3(5.0, 0.0, 0.0),
        v3(-5.0, 0.0, 0.0),
        v3(0.0, 5.0, 0.0),
        v3(0.0, -5.0, 0.0),
        v3(0.0, 0.0, 5.0),
        v3(0.0, 0.0, -5.0),
    ];
    let hole: Vec<[V3; 3]> = (0..8)
        .map(|n| {
            let (i, j, k) = (n / 4, 2 + n / 2 % 2, 4 + n % 2);
            // an even number of steps to the far tips keeps the way around
            let is_even = (i + j + k) % 2 == 0;
            let (j, k) = if is_even { (j, k) } else { (k, j) };
            [tips[i], tips[j], tips[k]]
        })
        .collect();
    let wanted = 1000.0 - 500.0 / 3.0;
    let outer = middle_cube(10.0, 0.0, 0.0);
    // rounding puts a tip on either side of the face, so each of them comes first once, at two
    // angles
    for angle in [0.0, 17.0] {
        let turn = Affine::turn_x(angle).then(Affine::turn_z(2.0 * angle));
        for start in 0..8 {
            let inward = (0..8)
                .map(|i| hole[(start + i) % 8])
                .map(|[a, b, c]| [a, c, b]);
            let places: Vec<[V3; 3]> = outer
                .places()
                .chain(inward)
                .map(|t| t.map(|p| turn.point(p)))
                .collect();
            let bodies = Mesh::from_places(&places).unwrap().to_solids().unwrap();
            let [body] = &bodies[..] else {
                panic!("{} bodies", bodies.len());
            };
            assert_eq!(body.shell_count(), 2);
            assert!((body.volume() - wanted).abs() < 1e-9);
        }
    }
    // the same shape from a Boolean, which puts points of the cube on the tips
    let hole = Mesh::from_places(&hole).unwrap().to_solids().unwrap();
    let part = outer.cut(&hole[0]).unwrap();
    let back = part.to_mesh().to_solids().unwrap();
    assert_eq!(back.len(), 1);
    assert!((back[0].volume() - wanted).abs() < 1e-9);
}

#[test]
fn a_mesh_has_at_most_50000_surfaces() {
    let corners = [
        ORIGIN,
        v3(1.0, 0.0, 0.0),
        v3(0.0, 1.0, 0.0),
        v3(0.0, 0.0, 1.0),
    ];
    let sides = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
    let many = |count: usize| {
        let places: Vec<[V3; 3]> = (0..count)
            .flat_map(|i| {
                let at = v3((i % 300) as f64 * 2.0, (i / 300) as f64 * 2.0, 0.0);
                sides.map(|t| t.map(|c| corners[c] + at))
            })
            .collect();
        Mesh::from_places(&places).unwrap()
    };
    assert_eq!(many(1000).to_solids().unwrap().len(), 1000);
    let excess = Excess {
        count: 50_001,
        most: 50_000,
    };
    assert_eq!(kind(many(50_001)), ShapeErrorKind::TooManySurfaces(excess));
}
