//! What a grid cannot build is reported or refused, and crumbs go away

use super::{
    assert_near, below_highest, below_top, by_grid, corner_off, crossing_rods, exact_layer, held,
    rod, section_at,
};
use crate::affine::Affine;
use crate::field::error::FieldErrorKind;
use crate::primitive::{RoundOptions, cylinder};
use crate::shells::left::{Faces, Place};
use crate::shells::level::Search;
use crate::shells::reach::{ReachSide, WallReach};
use crate::shells::{Kept, WallUse};
use crate::solid::Solid;
use crate::test_support::stood;
use crate::trig::tan;
use crate::vector::{ORIGIN, V3, v3};

#[test]
fn a_thin_post_that_is_gone_after_shrinking_is_reported() {
    // what is left of the post is 0.2 mm thick and goes up to 18.8
    let post = RoundOptions {
        at: v3(6.0, 6.0, 7.0),
        ..RoundOptions::default()
    };
    let s = stood(12.0, 12.0, 8.0, ORIGIN)
        .union(&cylinder(1.3, 13.0, post).unwrap())
        .unwrap();
    let less = s
        .layer_on_grid(&s.all_kept(), WallUse::Shrunk, 1.2, Some(0.5))
        .unwrap();
    let grid = by_grid(&less);
    let high = less.solid.bounds().high.z;
    assert!(high < 8.0 && grid.error < 0.5);
    assert_near(grid.left_out, 18.8 - high, 0.5);
}

#[test]
fn a_narrow_gap_that_closes_between_grown_walls_is_reported() {
    // walls of 1.2 mm leave 0.3 mm of the groove, down to 1.2 above its floor
    let s = stood(16.0, 6.0, 10.0, ORIGIN)
        .cut(&stood(2.7, 8.0, 8.0, v3(6.0, -1.0, 4.0)))
        .unwrap();
    let more = s
        .layer_on_grid(&s.all_kept(), WallUse::Grown, 1.2, Some(0.5))
        .unwrap();
    let left_out = by_grid(&more).left_out;
    assert!(left_out > 1.5 && left_out < 6.5, "{left_out}");
}

#[test]
fn a_wall_around_a_part_reports_the_sharp_tip_that_it_loses() {
    // the slope meets the open top at 25 degrees, so the wall over it ends in such a tip
    let run = 10.0 / tan(25.0_f64.to_radians());
    let s = Solid::hull_of_points(&[
        v3(0.0, 0.0, 0.0),
        v3(20.0, 0.0, 0.0),
        v3(20.0, 12.0, 0.0),
        v3(0.0, 12.0, 0.0),
        v3(0.0, 0.0, 10.0),
        v3(20.0 + run, 0.0, 10.0),
        v3(20.0 + run, 12.0, 10.0),
        v3(0.0, 12.0, 10.0),
    ])
    .unwrap();
    let kept = below_top(&s);
    let made = s
        .layer_on_grid(&kept, WallUse::Around, 1.2, Some(0.5))
        .unwrap();
    let gone = corner_off(&exact_layer(&s, &kept, WallUse::Around, 1.2), &made.solid);
    assert!(gone > 0.8, "{gone}");
    assert_near(by_grid(&made).left_out, gone, 0.15);
}

#[test]
fn nothing_is_missing_in_the_air_above_an_open_face() {
    let s = stood(20.0, 10.0, 8.0, ORIGIN);
    let reach = WallReach::new(&s, &below_top(&s), ReachSide::Inside, 1.2, 0.3);
    let old = s.facets();
    let hollow = |height| stood(17.6, 7.6, height, v3(1.2, 1.2, 1.2)).facets();
    let (far, short) = (hollow(8.0), hollow(2.0));
    let is_missing = |z, far| {
        let faces = Faces { old: &old, far };
        reach.is_missing(
            v3(10.0, 5.0, z),
            Place::Beyond,
            faces,
            &mut Search::default(),
        )
    };
    // beyond the layer, and in no hollow
    assert!(!is_missing(12.0, &far));
    assert!(is_missing(6.0, &short) && !is_missing(2.0, &short));
}

#[test]
fn the_narrow_end_of_a_hollow_is_filled_and_reported() {
    // the hollow of a wedge runs out into an edge of 11 degrees
    let s = Solid::hull_of_points(&[
        v3(0.0, 0.0, 0.0),
        v3(30.0, 0.0, 0.0),
        v3(0.0, 10.0, 0.0),
        v3(30.0, 10.0, 0.0),
        v3(0.0, 0.0, 6.0),
        v3(0.0, 10.0, 6.0),
    ])
    .unwrap();
    let kept = s.all_kept();
    let made = held(&s, &kept, WallUse::Wall, [1.2, 0.33], None);
    let grid = by_grid(&made);
    assert_eq!(made.solid.shell_count(), 2);
    assert!(grid.left_out > grid.cell && grid.left_out < 4.0);
    assert!(grid.error > 0.05 && grid.error < 1.1 * grid.cell);
    // the wall is thicker there, and nowhere thinner than the grid is off elsewhere
    let exact = exact_layer(&s, &kept, WallUse::Wall, 1.2);
    let gone = corner_off(&s.cut(&exact).unwrap(), &s.cut(&made.solid).unwrap());
    assert_near(grid.left_out, gone, 0.15);
    let more = made.solid.volume() / exact.volume();
    assert!(more > 1.0 && more < 1.02, "{more}");
    let plain = stood(6.0, 8.0, 10.0, ORIGIN);
    let clear = held(&plain, &plain.all_kept(), WallUse::Wall, [1.2, 0.3], None);
    assert_eq!(by_grid(&clear).left_out, 0.0);
}

/// Why no layer comes from a grid
#[track_caller]
fn refusal(s: &Solid, kept: &super::Covered, depth: f64, cell: f64) -> FieldErrorKind {
    match s.layer_on_grid(kept, WallUse::Wall, depth, Some(cell)) {
        Ok(made) => panic!("made with {} mm³", made.solid.volume()),
        Err(e) => e.kind,
    }
}

#[test]
fn an_opening_too_narrow_for_the_grid_is_refused() {
    // the open top of the ridge is 3.1 mm wide, so its walls of 1.2 mm leave 0.7 mm of it
    let s = stood(20.0, 12.0, 6.0, ORIGIN)
        .union(&stood(20.0, 3.1, 12.0, v3(0.0, 4.45, 0.0)))
        .unwrap();
    let kept = below_highest(&s);
    let why = refusal(&s, &kept, 1.2, 0.6);
    assert!(matches!(why, FieldErrorKind::TooThin(_)), "{why:?}");
    let made = held(&s, &kept, WallUse::Wall, [1.2, 0.1], Some(0.2));
    assert_eq!(made.solid.shell_count(), 1);
    let (area, _) = section_at(&made.solid, 11.9);
    assert_near(area, 20.0 * 3.1 - 17.6 * 0.7, 0.5);
}

#[test]
fn a_hollow_too_narrow_for_the_cells_is_refused_and_smaller_ones_build_it() {
    let s = crossing_rods();
    let why = refusal(&s, &s.all_kept(), 7.0, 3.5);
    assert!(matches!(why, FieldErrorKind::TooThin(_)), "{why:?}");
    // a quarter of the wall would be 1.75 mm
    let made = held(&s, &s.all_kept(), WallUse::Wall, [7.0, 0.5], None);
    let grid = by_grid(&made);
    assert!(grid.cell < 0.5 && grid.error <= grid.cell);
    assert_eq!(made.solid.shell_count(), 2);
}

#[test]
fn a_grid_without_room_for_two_cells_or_with_too_many_is_refused() {
    let b = stood(20.0, 10.0, 8.0, ORIGIN);
    assert_eq!(
        refusal(&b, &b.all_kept(), 1.2, 0.61),
        FieldErrorKind::BadSampling
    );
    let own_cell = |depth| {
        let made = b.layer_on_grid(&b.all_kept(), WallUse::Wall, depth, None);
        made.unwrap_err().kind
    };
    assert!(matches!(own_cell(0.02), FieldErrorKind::TooManySamples(_)));
    assert_eq!(own_cell(0.01), FieldErrorKind::BadSampling);
}

/// A solid without its crumbs, with so many shells, that much volume and that much gone
#[track_caller]
fn assert_kept(is: &Kept, shells: usize, volume: f64, gone: f64) {
    assert!(is.solid.to_mesh().to_solid().is_ok(), "not closed");
    assert_eq!(is.solid.shell_count(), shells);
    assert_near(is.solid.volume(), volume, 1e-9);
    assert_near(is.gone, gone, 1e-9);
}

#[test]
fn loose_crumbs_go_away_and_small_pieces_of_the_part_itself_stay() {
    let big = stood(9.0, 9.0, 9.0, ORIGIN);
    let part = big
        .union(&stood(0.5, 0.5, 0.5, v3(20.0, 0.0, 0.0)))
        .unwrap();
    assert_eq!(part.shell_count(), 2);
    assert_kept(
        &part.clone().without_crumbs(&big, 0.3).unwrap(),
        1,
        729.0,
        11.5,
    );
    assert_kept(
        &part.clone().without_crumbs(&part, 0.3).unwrap(),
        2,
        729.125,
        0.0,
    );
    assert_kept(
        &part.clone().without_crumbs(&big, 0.1).unwrap(),
        2,
        729.125,
        0.0,
    );
}

#[test]
fn a_small_hollow_is_no_crumb() {
    let big = stood(9.0, 9.0, 9.0, ORIGIN);
    let bubble = big.cut(&stood(0.5, 0.5, 0.5, v3(3.0, 3.0, 3.0))).unwrap();
    assert_kept(&bubble.without_crumbs(&big, 0.3).unwrap(), 2, 728.875, 0.0);
    let bar = rod(2.0, 4.0, v3(0.0, 0.0, -2.0));
    let rods = bar
        .union(&bar.moved(Affine::turn_x(90.0)).unwrap())
        .unwrap();
    let made = held(
        &rods,
        &rods.all_kept(),
        WallUse::Wall,
        [1.2, 0.6],
        Some(0.6),
    );
    assert_eq!(made.solid.shell_count(), 2);
    assert!(made.solid.volume() < rods.volume() - 1.0);
}

#[test]
fn nothing_is_missing_between_two_layers_that_end_in_one_plane() {
    // the wall of the post goes on inside of the plate, and meets the one below the top of the
    // plate there
    let s = stood(16.0, 14.0, 8.0, ORIGIN)
        .union(&stood(8.0, 7.0, 13.0, v3(4.0, 3.5, 0.0)))
        .unwrap();
    for side in [-1.0, 1.0] {
        let kept = super::beside(&s, |n: V3, c: V3| n.y * side > 0.9 && c.z > 8.0);
        let made = s.layer_on_grid(&kept, WallUse::Wall, 1.2, None).unwrap();
        assert_eq!(by_grid(&made).left_out, 0.0);
    }
}
