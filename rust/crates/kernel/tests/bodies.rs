//! Triangles from elsewhere: the bodies in them, folds, and the nearest place on one

use std::slice::from_ref;

use bloodcad_kernel::{
    BoxPosition, Id, Mesh, ORIGIN, ShapeErrorKind, Side, Solid, Table, V3, block,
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
