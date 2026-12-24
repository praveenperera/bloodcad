use super::super::file_facets;
use super::*;
use crate::ids::Id;
use crate::test_support::ringed_plate;

#[test]
fn a_row_of_triangles_finds_the_same_ones_that_face_it_as_each_of_them_does() {
    let s = ringed_plate();
    let places: Vec<[V3; 3]> = s.places().collect();
    let facets = file_facets(&places);
    let mut sides = Sides::of(&facets);
    let (mut own, mut row) = (Vec::new(), Vec::new());
    let mut found = 0;
    // the last row is long enough to have too many triangles around it
    for range in [0..16, 40..56, 300..316, 0..facets.len()] {
        let triangles = range.map(Spotted::new);
        let mut single = Vec::new();
        for t in triangles.clone() {
            sides.collect_opposite(&facets[t], &mut own);
            single.extend(own.iter().map(|&u| (t, u)));
        }
        sides.collect_across(&facets, triangles, &mut row);
        assert!(row == single, "{} and {}", row.len(), single.len());
        found += row.len();
    }
    assert!(found > 100, "{found}");
}
