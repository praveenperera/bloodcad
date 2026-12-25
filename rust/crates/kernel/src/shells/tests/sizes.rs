//! When the grid takes over from the exact way, and what a refusal of that says

use std::f64::consts::PI;

use super::round_to_oval;
use crate::chosen::ChosenFaces;
use crate::error::ShapeErrorKind;
use crate::mesh::Mesh;
use crate::offset::{
    GridWall, LayerEffort, LayerPlace, LayerUse, NoExactWall, OffsetError, WallTrouble,
};
use crate::pick::FaceReach;
use crate::shells::{WallWay, Walled};
use crate::solid::Solid;
use crate::test_support::stood;
use crate::tolerance::Tolerance;
use crate::trig::sin_cos;
use crate::vector::{ORIGIN, V3, v3};

const STANDARD: Tolerance = Tolerance::STANDARD;

/// A pipe from round to oval as other programs write it, with one long facet pair for each step
/// around. Neighbors meet at up to 30 degrees for 12 steps, as each pair is twisted
fn jagged_pipe(steps: u32) -> Solid {
    let top = v3(0.0, 0.0, 40.0);
    let mut places = vec![ORIGIN, top];
    for i in 0..steps {
        let (s, c) = sin_cos(2.0 * PI * f64::from(i) / f64::from(steps));
        places.push(v3(12.0 * c, 12.0 * s, 0.0));
        places.push(v3(7.0 * c, 22.0 * s, 40.0));
    }
    let mut triangles = Vec::new();
    for i in 0..steps {
        let (a, b) = (2 + 2 * i, 2 + 2 * ((i + 1) % steps));
        triangles.extend([
            [0, b, a],
            [1, a + 1, b + 1],
            [a, b, b + 1],
            [a, b + 1, a + 1],
        ]);
    }
    Mesh::new(places, triangles).unwrap().to_solid().unwrap()
}

fn ends_of(s: &Solid) -> ChosenFaces {
    let ends = [ORIGIN, v3(0.0, 0.0, 40.0)];
    s.faces_at(&ends, FaceReach::Smooth).unwrap()
}

/// The place where a refused wall is the farthest off, by how much, and what builds it
#[track_caller]
fn uneven(made: Result<Solid, OffsetError>) -> (V3, f64, GridWall) {
    match made {
        Err(OffsetError::NoExactWall(NoExactWall {
            why: WallTrouble::Uneven { place, by },
            instead,
        })) => (place, by, instead),
        Err(e) => panic!("{e}"),
        Ok(s) => panic!("made with {} mm³", s.volume()),
    }
}

/// How far off a wall from a grid is, which has to be closed and in one piece
#[track_caller]
fn error_of(made: &Walled) -> f64 {
    assert!(made.solid.to_mesh().to_solid().is_ok(), "not closed");
    assert_eq!(made.solid.shell_count(), 1);
    match made.way {
        WallWay::Grid(grid) => grid.error,
        WallWay::Exact => panic!("made without a grid"),
    }
}

#[test]
fn a_grid_is_only_for_what_the_exact_way_cannot_build() {
    let b = stood(2.0, 3.0, 4.0, ORIGIN);
    let same = b.if_built(Ok(b.clone())).unwrap().unwrap();
    assert_eq!(same.volume().to_bits(), b.volume().to_bits());
    let apart = NoExactWall {
        why: WallTrouble::Apart,
        instead: GridWall::Offset(1.0),
    };
    for e in [
        OffsetError::TooLarge,
        OffsetError::NoExactWall(apart),
        OffsetError::Shape(ShapeErrorKind::Tangled.into()),
        OffsetError::Shape(ShapeErrorKind::InsideOut.into()),
    ] {
        assert!(b.if_built(Err(e)).unwrap().is_none(), "{e}");
    }
    for e in [
        OffsetError::BadSize,
        OffsetError::NoFaces,
        OffsetError::BadEdge,
        OffsetError::Shape(ShapeErrorKind::Nothing.into()),
    ] {
        assert_eq!(b.if_built(Err(e)).unwrap_err(), e);
    }
}

#[test]
fn an_exact_result_that_no_file_can_hold_gives_way_to_the_grid() {
    // two blocks that touch along an edge
    let b = stood(2.0, 3.0, 4.0, ORIGIN);
    let pair = b.union(&stood(2.0, 3.0, 4.0, v3(2.0, 3.0, 0.0))).unwrap();
    assert!(b.keeps_every_triangle_in_file() && !pair.keeps_every_triangle_in_file());
    assert!(b.if_built(Ok(pair.clone())).unwrap().is_none());
    // the grid has the same trouble with such a part
    assert!(pair.if_built(Ok(pair.clone())).unwrap().is_some());
}

#[test]
fn pieces_that_take_minutes_to_join_are_refused_where_there_is_another_way() {
    let s = jagged_pipe(360);
    let grown = |solid: &Solid, distance| {
        LayerPlace {
            solid,
            kept: &solid.all_kept(),
            distance,
            tolerance: STANDARD,
        }
        .made_into(LayerUse::Grown, LayerEffort::Limited)
    };
    let refused = NoExactWall {
        why: WallTrouble::Apart,
        instead: GridWall::Offset(2.4),
    };
    assert_eq!(
        grown(&s, 2.4).unwrap_err(),
        OffsetError::NoExactWall(refused)
    );
    let to_oval = round_to_oval(22.0, Tolerance::new(0.05, 10.0).unwrap());
    let e = grown(&to_oval, 2.4).unwrap_err();
    let OffsetError::NoExactWall(refused) = &e else {
        panic!("{e:?}");
    };
    assert_eq!(refused.instead, GridWall::Offset(2.4));
    // the limit changes nothing for others
    let b = stood(10.0, 10.0, 10.0, ORIGIN);
    let want = b.offset(1.0, STANDARD).unwrap().volume();
    assert_eq!(grown(&b, 1.0).unwrap().volume().to_bits(), want.to_bits());
}

#[test]
fn a_refused_wall_names_the_place_how_far_off_it_is_and_what_builds_it() {
    let s = jagged_pipe(12);
    let ends = ends_of(&s);
    // it bends by up to 30 degrees at a sharp rim
    let (place, by, instead) = uneven(s.shell_around(&ends, 2.4, STANDARD));
    assert!(place.z.abs() < 2.4, "{place:?}");
    assert!(by > -0.1 && by < -0.01, "{by}");
    assert_eq!(instead, GridWall::ShellAround(2.4));
    let (_, _, instead) = uneven(s.offset(2.4, STANDARD));
    assert_eq!(instead, GridWall::Offset(2.4));
    let made = s.any_shell_around(&ends, 2.4, STANDARD, None).unwrap();
    assert!(error_of(&made) < 0.6);
}

#[test]
fn a_wall_with_facets_that_sag_between_right_corners_comes_from_the_grid() {
    let s = jagged_pipe(12);
    let ends = ends_of(&s);
    let (_, by, instead) = uneven(s.shell(&ends, 4.0, STANDARD));
    assert!(by < -0.05, "{by}");
    assert_eq!(instead, GridWall::Shell(4.0));
    let made = s.any_shell(&ends, 4.0, STANDARD, None).unwrap();
    assert!(error_of(&made) < 1.0);
}
