//! Pictures of random pairs of solids, held against rays through all of their triangles

use bloodcad_stress::pictures::{PictureVerdict, Pictured, picture_judge};
use rayon::prelude::*;

/// Judges the first pictures of a family and returns what was compared
fn sound(family: Pictured, count: u64) -> Vec<PictureVerdict> {
    let seeds = (1..=count).into_par_iter();
    seeds
        .map(|seed| {
            let v = picture_judge(family, seed);
            assert!(v.faults.is_empty(), "{family:?} {seed} {:?}", v.faults);
            v
        })
        .collect()
}

fn sum(verdicts: &[PictureVerdict], of: fn(&PictureVerdict) -> usize) -> usize {
    verdicts.iter().map(of).sum()
}

#[test]
fn views_from_all_sides_show_the_solids_and_what_they_share() {
    let whole = sound(Pictured::Whole, 6);
    assert!(sum(&whole, |v| v.pixels) > 5000);
    assert!(sum(&whole, |v| v.empty) > 500);
    assert!(sum(&whole, |v| v.cut) > 500);
    assert!(sum(&sound(Pictured::Sides, 6), |v| v.pixels) > 2000);
}

#[test]
fn cuts_show_material_where_the_plane_goes_through_it() {
    let cuts = sound(Pictured::Cut, 12);
    assert!(sum(&cuts, |v| v.cut) > 1000);
}

#[test]
fn close_views_and_broken_solids_are_drawn() {
    assert!(sum(&sound(Pictured::Close, 6), |v| v.pixels) > 2000);
    let broken = sound(Pictured::Broken, 6);
    assert!(broken.iter().all(|v| !v.is_unbuilt && !v.is_refused));
}
