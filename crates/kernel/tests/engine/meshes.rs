use feruscad_kernel::{Mesh, Place, ShapeErrorKind, Solid, V3, v3};

use crate::support::{
    assert_near, assert_refused, cornered, cube, mesh_of_two, numbers_of, places_of,
};

fn flipped(triangles: &[[u32; 3]]) -> Vec<[u32; 3]> {
    triangles.iter().map(|&[a, b, c]| [a, c, b]).collect()
}

fn refusal(points: &[V3], triangles: &[[u32; 3]]) -> Option<ShapeErrorKind> {
    Mesh::new(points.to_vec(), triangles.to_vec())
        .and_then(Mesh::to_solid)
        .err()
        .map(|e| e.kind)
}

fn refusal_of_two(a: &Solid, b: &Solid, inward: bool) -> Option<ShapeErrorKind> {
    mesh_of_two(a, b, inward).to_solid().err().map(|e| e.kind)
}

#[test]
fn open_inward_and_broken_meshes_are_refused() {
    let good = cube(1.0, 0.0, 0.0, 0.0);
    let points = places_of(good.points());
    let triangles = numbers_of(&good);
    assert_eq!(
        refusal(&points, &triangles[..11]),
        Some(ShapeErrorKind::Open)
    );
    assert_eq!(
        refusal(&points, &flipped(&triangles)),
        Some(ShapeErrorKind::InsideOut)
    );
    let mut broken = points.clone();
    broken[0] = v3(f64::NAN, 0.0, 0.0);
    assert_eq!(
        refusal(&broken, &triangles),
        Some(ShapeErrorKind::OutOfReach)
    );
    let mut repeated = triangles.clone();
    repeated[0][1] = repeated[0][0];
    assert_eq!(
        refusal(&points, &repeated),
        Some(ShapeErrorKind::Degenerate)
    );
    let mut stray = triangles.clone();
    stray[0][0] = 8;
    assert_eq!(refusal(&points, &stray), Some(ShapeErrorKind::StrayCorner));
    assert_eq!(refusal(&[], &[]), Some(ShapeErrorKind::Degenerate));
    assert_eq!(refusal(&points, &triangles), None);
}

#[test]
fn loose_triangles_join_at_equal_places_and_give_the_same_solid() {
    let b = cornered(2.0, 3.0, 4.0);
    let loose: Vec<[V3; 3]> = b.places().collect();
    let m = Mesh::from_places(&loose).unwrap();
    assert_eq!((m.points().len(), m.triangles().len()), (8, 12));
    assert_near(m.to_solid().unwrap().volume(), 24.0, 1e-12);
    // one triangle short is still a mesh, and no solid
    let open = Mesh::from_places(&loose[..11]).unwrap();
    assert_eq!(open.triangles().len(), 11);
    assert_refused(open.to_solid(), ShapeErrorKind::Open);
    assert_eq!(b.to_mesh().triangles().len(), 12);
}

#[test]
fn every_surface_has_to_face_the_right_way_not_only_the_largest() {
    let a = cube(4.0, 0.0, 0.0, 0.0);
    let inside = cube(1.0, 0.0, 0.0, 0.0);
    let apart = cube(1.0, 10.0, 0.0, 0.0);
    // stands on a face of the large cube, so some spots touch both
    let beside = cube(1.0, 2.5, 0.0, 0.0);
    let inside_out = Some(ShapeErrorKind::InsideOut);
    assert_eq!(refusal_of_two(&a, &apart, false), None);
    assert_eq!(refusal_of_two(&a, &apart, true), inside_out);
    assert_eq!(refusal_of_two(&a, &inside, true), None);
    // a wall of half a millionth of a millimeter is still a wall
    let around = cube(1.000001, 0.0, 0.0, 0.0);
    assert_eq!(refusal_of_two(&around, &inside, true), None);
    let within = cube(0.999999, 0.0, 0.0, 0.0);
    assert_eq!(refusal_of_two(&within, &inside, true), inside_out);
    assert_eq!(refusal_of_two(&a, &inside, false), inside_out);
    assert_eq!(refusal_of_two(&a, &beside, false), None);
    assert_eq!(refusal_of_two(&a, &a, false), inside_out);
}

#[test]
fn a_point_that_no_triangle_uses_does_not_change_the_volume_of_a_mesh() {
    let b = cornered(2.0, 3.0, 4.0);
    // far away, where measuring from it would lose all digits
    let mut points = vec![v3(123_456.789, 234_567.891, 345_678.912)];
    points.extend(b.points().iter());
    let triangles = numbers_of(&b).into_iter().map(|t| t.map(|c| c + 1));
    let m = Mesh::new(points, triangles.collect()).unwrap();
    assert_near(m.volume(), 24.0, 1e-12);
}

#[test]
fn surfaces_that_pass_through_each_other_are_no_solid_and_touching_ones_are() {
    let a = cube(4.0, 0.0, 0.0, 0.0);
    assert_eq!(
        refusal_of_two(&a, &cube(2.0, 2.0, 0.3, 0.4), false),
        Some(ShapeErrorKind::Tangled)
    );
    assert_eq!(refusal_of_two(&a, &cube(2.0, 3.0, 0.3, 0.4), false), None);
}

#[test]
fn a_tangle_says_where_it_is() {
    // the place that shows a crossing lies on both cubes
    let (a, b) = (cube(4.0, 0.0, 0.0, 0.0), cube(2.0, 2.0, 0.3, 0.4));
    let Some(Place::Space(p)) = mesh_of_two(&a, &b, false).to_solid().unwrap_err().place else {
        panic!("a crossing has a place");
    };
    assert_near(a.distance_to(p), 0.0, 1e-9);
    assert_near(b.distance_to(p), 0.0, 1e-9);
}
