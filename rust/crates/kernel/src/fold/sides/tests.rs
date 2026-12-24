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
    let count = facets.len();
    let (mut own, mut row) = (Vec::new(), Vec::new());
    let mut check = |range: std::ops::Range<usize>| {
        let triangles = range.clone().map(Spotted::new);
        let mut single = Vec::new();
        for t in triangles.clone() {
            sides.collect_opposite(&facets[t], &mut own);
            single.extend(own.iter().map(|&u| (t, u)));
        }
        sides.collect_across(&facets, triangles, &mut row);
        assert!(row == single, "{range:?}");
        row.len()
    };
    // these have too many triangles around them, and the last one is all of them
    let found: usize = [0..16, 40..56, 300..316, 0..count]
        .map(&mut check)
        .iter()
        .sum();
    assert!(found > 100, "{found}");
    // most rows are short enough to look together, and some of those find something
    let rows = (0..count).step_by(16).map(|i| check(i..count.min(i + 16)));
    let busy = rows.filter(|&n| n > 0).count();
    assert!(busy > 100, "{busy}");
}
