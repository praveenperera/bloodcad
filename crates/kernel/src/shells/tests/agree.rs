//! Both ways against each other

use super::{below_top, beside, by_grid, exact_layer, wall_step};
use crate::chosen::ChosenEdges;
use crate::ids::Side;
use crate::primitive::{BoxPosition, block};
use crate::shells::WallUse;
use crate::solid::Solid;
use crate::tolerance::Tolerance;
use crate::vector::{ORIGIN, v3};

/// Compares the volume of a wall from the grid with the exact one, as a part of it
#[track_caller]
fn assert_same(s: &Solid, kept: &super::Covered, what: WallUse, most: f64) {
    let exact = exact_layer(s, kept, what, 1.2);
    let made = s.layer_on_grid(kept, what, 1.2, None).unwrap();
    let grid = by_grid(&made);
    let solid = &made.solid;
    assert!(solid.to_mesh().to_solid().is_ok(), "not closed");
    assert_eq!(solid.self_crossing(), Ok(None));
    assert!(grid.error <= grid.cell, "{} mm off", grid.error);
    assert_eq!(solid.shell_count(), exact.shell_count());
    let off = (solid.volume() / exact.volume() - 1.0).abs();
    assert!(off < most, "{off} of the volume");
}

#[test]
fn at_open_faces_that_meet_the_walls_at_any_angle() {
    // the sides lean out to one side and in on the others
    let s = Solid::hull_of_points(&[
        v3(0.0, 0.0, 0.0),
        v3(20.0, 0.0, 0.0),
        v3(20.0, 16.0, 0.0),
        v3(0.0, 16.0, 0.0),
        v3(-5.0, 3.0, 10.0),
        v3(14.0, 3.0, 10.0),
        v3(14.0, 19.0, 10.0),
        v3(-5.0, 19.0, 10.0),
    ])
    .unwrap();
    let kept = below_top(&s);
    assert_same(&s, &kept, WallUse::Wall, 0.005);
    assert_same(&s, &kept, WallUse::Around, 0.01);
}

#[test]
fn at_an_open_face_with_a_single_side_that_leans_out() {
    // beside that side the layer gets as many new triangles as the open face had
    let s = Solid::hull_of_points(&[
        v3(0.0, 0.0, 0.0),
        v3(20.0, 0.0, 0.0),
        v3(20.0, 16.0, 0.0),
        v3(0.0, 16.0, 0.0),
        v3(0.0, 0.0, 10.0),
        v3(25.0, 0.0, 10.0),
        v3(25.0, 16.0, 10.0),
        v3(0.0, 16.0, 10.0),
    ])
    .unwrap();
    assert_same(&s, &below_top(&s), WallUse::Around, 0.01);
}

/// All sharp edges of a solid
fn every_edge(s: &Solid) -> ChosenEdges {
    let is_sharp = |h: &Side| {
        let [own, other] = [*h, s.pair()[*h]].map(|h| s.normal(h.triangle()).unit());
        own.dot(other) < 0.9
    };
    let sides: Vec<Side> = s
        .triangles()
        .flat_map(|t| t.sides())
        .filter(is_sharp)
        .collect();
    s.choose_edges(&sides).unwrap()
}

#[test]
fn at_open_faces_that_go_on_smoothly_into_the_walls() {
    let b = block(v3(16.0, 14.0, 10.0), BoxPosition::Center(ORIGIN)).unwrap();
    let s = b.fillet(&every_edge(&b), 2.0, Tolerance::STANDARD).unwrap();
    // the exact way measures from the true rounds, and the grid from their facets
    assert_same(&s, &below_top(&s), WallUse::Wall, 0.006);
}

/// All faces of the step but its tread, which lies in the inner corner
fn beside_tread(s: &Solid) -> super::Covered {
    beside(s, |n, c| n.z > 0.9 && c.z < 6.0)
}

#[test]
fn on_a_hollow_that_opens_in_an_inner_corner() {
    let s = wall_step();
    assert_same(&s, &beside_tread(&s), WallUse::Wall, 0.005);
}

#[test]
fn on_a_wall_around_an_open_face_in_an_inner_corner() {
    let s = wall_step();
    assert_same(&s, &beside_tread(&s), WallUse::Around, 0.01);
}

#[test]
fn on_offsets() {
    let s = wall_step();
    for what in [WallUse::Grown, WallUse::Shrunk, WallUse::Wall] {
        assert_same(&s, &s.all_kept(), what, 0.005);
    }
}
