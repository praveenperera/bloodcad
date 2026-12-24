use super::{FileError, FileMesh};
use crate::facet::are_folded;
use crate::ids::Side;
use crate::mesh::Mesh;
use crate::path::Loop;
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::extrude;
use crate::test_support::{Beside, both_of, cube, flat_box};
use crate::tolerance::{SPECK, Tolerance};
use crate::trig::sin_cos_degrees;
use crate::vector::{V2, v2, v3};

/// The sides of triangles that lie on their neighbor within what a file cannot tell apart
fn folded_sides(s: &Solid) -> Vec<Side> {
    s.pair()
        .numbered()
        .filter(|(h, other)| {
            let (own, beyond) = (s.triangle(h.triangle()), s.triangle(other.triangle()));
            are_folded(own, beyond, SPECK)
        })
        .map(|(h, _)| h)
        .collect()
}

#[test]
fn a_plate_too_thin_for_a_file_is_refused_when_no_neighbors_fold() {
    let straight = flat_box(10.0, 0.000015);
    assert_eq!(folded_sides(&straight), Vec::new());
    assert_eq!(
        FileMesh::new([&straight]).err(),
        Some(FileError::FoldedTriangles)
    );
}

#[test]
fn a_sliver_along_a_sharp_edge_that_is_open_is_no_fold() {
    // the sliver is 0.000037 mm high, so its far side is less than 0.00002 mm from the plane of the
    // bottom
    let (sin, cos) = sin_cos_degrees(31.0);
    let side = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 7.0),
        (0.000037 * cos, 0.000037 * sin),
    ];
    let points = [0.0, 5.0]
        .iter()
        .flat_map(|&y| side.map(|(x, z)| v3(x, y, z)))
        .collect();
    let mut triangles = vec![[0, 1, 2], [0, 2, 3], [6, 5, 4], [7, 6, 4]];
    for i in 0..4 {
        let j = (i + 1) % 4;
        triangles.extend([[j, i, i + 4], [j, i + 4, j + 4]]);
    }
    let wedge = Mesh::new(points, triangles).unwrap().to_solid().unwrap();
    assert!(!folded_sides(&wedge).is_empty());
    assert_eq!(FileMesh::new([&wedge]).err(), None);
}

#[test]
fn a_file_holds_no_solid_that_crosses_itself() {
    let crossed = both_of(
        &cube(2.0, 0.0, 0.0, 0.0),
        &cube(2.0, 1.0, 0.7, 0.3),
        Beside::AsItIs,
    );
    assert_eq!(
        FileMesh::new([&crossed]).err(),
        Some(FileError::FoldedTriangles)
    );
    // and nothing hides a damaged solid behind a sound one
    assert_eq!(
        FileMesh::new([&cube(1.0, 9.0, 0.0, 0.0), &crossed]).err(),
        Some(FileError::FoldedTriangles)
    );
}

#[test]
fn a_step_with_a_choice_asks_for_every_triangle() {
    // two corners of the outline are 0.00002 mm apart, around a number that a file has
    let small = 7.2e-6;
    let corners = [
        (160.0, 160.0),
        (200.0, 160.0),
        (200.0 + small, 200.0 - small),
    ];
    let corners = corners
        .into_iter()
        .chain([(200.0 - small, 200.0 + small), (160.0, 200.0)]);
    let outline: Vec<V2> = corners.map(|(x, y)| v2(x, y)).collect();
    let outline = Profile::new(Loop::polygon(&outline).unwrap()).unwrap();
    let part = extrude(&outline, 5.0, Tolerance::STANDARD).unwrap();
    assert_eq!(part.triangle_count(), 16);
    assert!(!part.keeps_every_triangle_in_file());
    assert_eq!(FileMesh::new([&part]).unwrap().triangles().len(), 12);
    // and without anything lost both say the same
    assert!(cube(2.0, 200.0, 200.0, 0.0).keeps_every_triangle_in_file());
    assert!(!flat_box(10.0, 0.000015).keeps_every_triangle_in_file());
}
