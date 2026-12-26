//! Solids from random free surfaces, judged by the places that the surfaces were made from

use feruscad_kernel::{
    FreeSurface, FreeformError, FreeformErrorKind, Plane, PlaneName, Tolerance, V3, v3,
};
use feruscad_stress::dice::Dice;
use feruscad_stress::free::{FREE_CHORD, Free, Skin, free_judge};
use rayon::prelude::*;

/// Judges seeds and returns how many solids came out
fn sound(cases: impl IntoParallelIterator<Item = (Free, u64)>) -> usize {
    cases
        .into_par_iter()
        .map(|(family, seed)| {
            let v = free_judge(family, seed);
            assert!(
                v.faults.is_empty(),
                "{} {seed} {:?}",
                family.name(),
                v.faults
            );
            assert!(!v.is_unbuilt, "{} {seed}", family.name());
            v.solids
        })
        .sum()
}

#[test]
fn free_surfaces_keep_to_their_spots_as_walls_blocks_and_filled_solids() {
    let cases = [
        (Free::Sheet, 5),
        (Free::Sheet, 7),
        (Free::Dome, 7),
        (Free::Dome, 9),
        (Free::Torus, 9),
        (Free::Pulled, 1),
        (Free::Pulled, 5),
    ];
    assert!(sound(cases) >= 15);
}

#[test]
fn patches_go_through_their_points_and_carry_on_what_is_around_them() {
    let cases: Vec<_> = (1..9u64)
        .map(|seed| {
            let family = if seed % 2 == 0 {
                Free::Patch
            } else {
                Free::Meeting
            };
            (family, seed)
        })
        .collect();
    assert!(sound(cases) >= 14);
}

#[test]
fn lofts_keep_to_their_outlines_and_guides_and_leave_them_as_told() {
    // the guides of 65 come into a round tip from the side, 391 has a rib that overhangs as seen
    // from its tip, and guides and round corners give 524 very uneven columns around its tip
    assert!(sound([7, 65, 391, 524].map(|seed| (Free::Loft, seed))) >= 5);
}

#[test]
fn skins_of_sweeps_follow_their_paths_and_hold_as_much_as_the_outline_sweeps() {
    for (family, least) in [(Free::Swept, 4), (Free::Changing, 4), (Free::Guided, 10)] {
        let cases: Vec<_> = (1..9u64).map(|seed| (family, seed)).collect();
        let got = sound(cases);
        assert!(got >= least, "{}: {got} < {least}", family.name());
    }
}

fn sheet(seed: u64) -> FreeSurface {
    let skin = Free::Sheet
        .plan(&mut Dice::new(seed))
        .unwrap()
        .skin()
        .unwrap();
    match skin {
        Skin::Surface(s) => s,
        Skin::Patch(_) => panic!("a sheet is no patch"),
    }
}

#[test]
fn a_sheet_that_folds_back_is_refused_with_the_place_of_the_fold() {
    let s = sheet(28);
    let floor = Plane::named(PlaneName::Xy, -60.0).unwrap();
    let refusal = |chord: f64| -> FreeformError {
        let tolerance = Tolerance::new(chord, 20.0).unwrap();
        s.down_to(floor, tolerance).unwrap_err()
    };
    let is_at_the_fold = |e: FreeformError| {
        let at: V3 = e.place.unwrap();
        at.distance_to(v3(-0.749, 2.841, 1.966)) < 0.001
    };
    let coarse = refusal(FREE_CHORD);
    assert_eq!(coarse.kind, FreeformErrorKind::Overhang);
    assert!(is_at_the_fold(coarse), "{coarse}");
    // so fine that the fold alone asks for too many pieces
    let fine = refusal(0.001);
    assert_eq!(fine.kind, FreeformErrorKind::Pinched);
    assert!(is_at_the_fold(fine), "{fine}");
}

#[test]
fn a_flat_patch_on_a_flat_loop_leaves_nothing_to_fill() {
    // three straight sides
    let v = free_judge(Free::Patch, 1185);
    assert!(v.faults.is_empty(), "{:?}", v.faults);
    assert_eq!((v.solids, v.refused), (2, 1));
}
