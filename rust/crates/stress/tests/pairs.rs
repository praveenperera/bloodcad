//! Pairs of shapes that once broke a Boolean, and some of every family

use bloodcad_kernel::{FileError, FileMesh};
use bloodcad_stress::cases::{Case, Family};
use bloodcad_stress::judge::{Verdict, judge};
use rayon::prelude::*;

/// Seeds that once gave a wrong volume, an open mesh, an endless loop, folded or crossing faces, a
/// wrong face number, or no result at all
const FIXED: [(Family, u64); 51] = [
    // ran out of memory
    (Family::Echo, 12295),
    (Family::Echo, 10929),
    (Family::TurnedGrid, 10610),
    (Family::TurnedGrid, 11103),
    (Family::NearlyFlush, 12353),
    (Family::TurnedGrid, 52),
    (Family::TurnedGrid, 68),
    (Family::TurnedGrid, 197),
    (Family::TurnedGrid, 524),
    (Family::NearlyFlush, 18),
    (Family::NearlyFlush, 69),
    (Family::NearlyFlush, 99),
    (Family::NearlyFlush, 229),
    (Family::Touching, 139),
    (Family::Touching, 176),
    (Family::Thin, 258),
    (Family::Curved, 45),
    (Family::Curved, 192),
    (Family::Curved, 215),
    (Family::Echo, 67),
    (Family::Echo, 209),
    (Family::Echo, 211),
    (Family::Scale, 203),
    // crossed by less than a speck
    (Family::NearlyFlush, 10125),
    (Family::NearlyFlush, 10469),
    (Family::Echo, 10722),
    (Family::Echo, 12790),
    (Family::Echo, 21418),
    // crossed only in the file
    (Family::Echo, 11303),
    (Family::Echo, 21405),
    // a contact patch at the rim of its face, filled the wrong way around
    (Family::TurnedGrid, 10331),
    (Family::TurnedGrid, 22119),
    (Family::NearlyFlush, 21050),
    (Family::TurnedGrid, 1032948),
    (Family::TurnedGrid, 1037023),
    (Family::TurnedGrid, 1087451),
    // refused although a result exists
    (Family::TurnedGrid, 11684),
    (Family::Echo, 10074),
    (Family::Echo, 12214),
    // the name of a face went to its opposite
    (Family::NearlyFlush, 22759),
    (Family::Echo, 1010158),
    // could not be read back, or had a triangle that is flat in the file
    (Family::Echo, 1085603),
    (Family::Echo, 1095590),
    (Family::NearlyFlush, 1088369),
    // a wedge next to a sharp edge was taken for a skin
    (Family::Echo, 100033),
    (Family::Echo, 105093),
    // slivers of 0.00005 mm between two copies, turned by cleaning
    (Family::Echo, 3092397),
    // a face against a corner in which blocks meet from all sides
    (Family::TurnedGrid, 4072454),
    // the tip of a wedge that is 0.026 mm wide was taken for a skin
    (Family::Echo, 500199),
    // films, one of them on triangles larger than itself, and one that goes on around a corner
    (Family::Corner, 7103275),
    (Family::Corner, 7105168),
];

/// Seeds that need another nudge than the first one, and then fit a file
const NUDGED: [(Family, u64); 14] = [
    // a border between two flush faces got lost when the plane that they share was filled again
    (Family::Corner, 8002190),
    // each way to move the first solid by a narrow hair left a film
    (Family::NearlyFlush, 3045861),
    (Family::Corner, 7000439),
    (Family::Corner, 9003124),
    // a wall and a gap of about 0.00001 mm that no file could hold
    (Family::NearlyFlush, 8014651),
    (Family::NearlyFlush, 8012733),
    // these folded only once their points were rounded for the file, or once the part had moved
    (Family::NearlyFlush, 8011373),
    (Family::Curved, 8001563),
    (Family::Curved, 8001922),
    // three points on one line, which no file holds as a triangle, and which every nudge left in
    // the second one
    (Family::NearlyFlush, 20003943),
    (Family::NearlyFlush, 30084661),
    (Family::Corner, 30095031),
    // each nudge either lost a border or left faces that pass through each other by 0.000001 mm,
    // which harms nothing
    (Family::Corner, 30077189),
    // faces that passed through each other by less than the kernel minds, but more than a file does
    (Family::Curved, 20001543),
];

fn case(family: Family, seed: u64) -> Case {
    Case::build(family, seed).unwrap()
}

fn judged(family: Family, seed: u64) -> Verdict {
    let v = judge(&case(family, seed), seed);
    assert!(v.is_right(), "{family:?} {seed}: {v:?}");
    v
}

#[test]
fn seeds_that_went_wrong_before_stay_right() {
    FIXED.par_iter().for_each(|&(family, seed)| {
        assert_eq!(judged(family, seed).misnamed, 0, "{family:?} {seed}");
    });
}

#[test]
fn another_nudge_gives_a_result_where_the_first_leaves_a_film_or_loses_a_border() {
    NUDGED.par_iter().for_each(|&(family, seed)| {
        let v = judged(family, seed);
        assert_eq!((v.too_thin, v.misnamed), (0, 0), "{family:?} {seed}");
    });
}

#[test]
fn a_wide_move_leaves_no_surfaces_that_cross_along_their_edges() {
    // the first result that a file held had such a crossing, which only the full search for them
    // sees
    for seed in [40009295, 40047524, 40091731] {
        let c = case(Family::Echo, seed);
        let s = c.p.cut(&c.q).unwrap();
        assert_eq!(s.self_crossing().unwrap(), None);
        assert!(s.to_mesh().to_solid().is_ok() && s.volume() > 0.01);
        assert_eq!(judged(Family::Echo, seed).too_thin, 0);
    }
}

#[test]
fn a_wedge_that_runs_out_to_nothing_is_too_thin_for_a_file_but_never_wrong() {
    // the two sides stand at 0.0015 degrees to each other, so no move can close it without taking
    // away what a file holds
    let c = case(Family::Echo, 40028640);
    let s = c.p.cut(&c.q).unwrap();
    assert_eq!(s.self_crossing().unwrap(), None);
    assert!((s.volume() - 0.02076).abs() < 0.0001, "{}", s.volume());
    assert_eq!(FileMesh::new([&s]).err(), Some(FileError::FoldedTriangles));
    assert_eq!(judged(Family::Echo, 40028640).too_thin, 1);
    // another one whose sides only touch in the end
    judged(Family::Echo, 40036956);
}

#[test]
fn a_flaw_that_a_file_holds_does_not_make_a_boolean_close_walls_and_gaps() {
    // only a wide hair would give one spot of the first its right face number, and keep the second
    // whole after a move
    for (seed, too_thin, misnamed) in [(1036551, 0, 1), (20009018, 1, 0)] {
        let v = judged(Family::NearlyFlush, seed);
        assert!(v.too_thin <= too_thin && v.misnamed <= misnamed, "{v:?}");
    }
}

#[test]
fn cleaning_moves_no_surface_over_a_crumb_or_needle_beside_it() {
    // these left a crumb of 0.0002 mm and a needle of 0.55 mm inside of the material
    let echo = case(Family::Echo, 12580);
    let corner = case(Family::Corner, 70030312);
    for (s, shells) in [
        (echo.p.cut(&echo.q).unwrap(), 32),
        (corner.p.union(&corner.q).unwrap(), 1),
    ] {
        assert_eq!(s.shell_count(), shells);
        let again = s.to_mesh().to_solid().unwrap();
        assert_eq!(again.triangle_count(), s.triangle_count());
    }
}

#[test]
fn flush_faces_stay_with_the_first_solid_even_if_only_a_move_of_the_second_one_leaves_no_flaw() {
    // two faces 0.000001 mm apart cross here, which a file takes
    let c = case(Family::Corner, 380);
    let s = c.p.cut(&c.q).unwrap();
    assert!((s.volume() - 3.0).abs() < 1e-4, "{}", s.volume());
    assert_eq!(s.triangle_count(), 52);
    let v = judged(Family::Corner, 380);
    assert_eq!((v.too_thin, v.misnamed), (0, 0));
}

#[test]
fn every_family_of_hostile_shapes_gives_sound_results() {
    let cases: Vec<(Family, u64)> = Family::ALL
        .into_iter()
        .flat_map(|f| (2000..2012).map(move |seed| (f, seed)))
        .collect();
    assert_eq!(cases.len(), 108);
    cases.par_iter().for_each(|&(family, seed)| {
        let v = judged(family, seed);
        assert_eq!(v.misnamed, 0, "{family:?} {seed}");
        assert!(v.named >= 24);
    });
}
