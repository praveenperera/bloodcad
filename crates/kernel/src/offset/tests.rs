//! How close the corners of a wall lie to the true surfaces of its round faces

pub(super) mod handles;

use crate::ORIGIN;
use crate::path::Path;
use crate::pick::FaceReach;
use crate::plane::{Axis, Direction};
use crate::primitive::{RoundOptions, cylinder};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::revolve;
use crate::test_support::stood;
use crate::tolerance::Tolerance;
use crate::vector::{V3, v2, v3};

const STANDARD: Tolerance = Tolerance::STANDARD;

fn rod(radius: f64, height: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// The solid with a round at the edge that goes through a place
fn round(s: &Solid, place: V3, radius: f64) -> Solid {
    let edge = s.edges_at(&[place]).unwrap();
    s.fillet(&edge, radius, STANDARD).unwrap()
}

/// How far each corner of a round face with a known surface lies over it
fn heights(s: &Solid) -> impl Iterator<Item = (V3, f64)> {
    s.corners().ids().filter_map(|h| {
        let surface = s.surface_at(h);
        let p = s.corner(h);
        let over = surface.height_over(p).filter(|_| surface.is_round());
        over.map(|over| (p, over))
    })
}

fn worst(s: &Solid) -> f64 {
    let mut count = 0;
    let most = heights(s).fold(0.0, |most: f64, (_, over)| {
        count += 1;
        most.max(over.abs())
    });
    assert!(count > 100, "{count}");
    most
}

fn triangles_on(s: &Solid, wanted: Surface) -> usize {
    s.triangles()
        .filter(|t| s.surface_at(t.side(0)).is_flush_with(wanted))
        .count()
}

fn upright(through: V3) -> Axis {
    Axis {
        through,
        direction: Direction::Z,
    }
}

#[test]
fn behind_a_round_on_a_rod() {
    let cup = round(&rod(15.0, 30.0, ORIGIN), v3(15.0, 0.0, 0.0), 5.0);
    let inside = cup.offset(-2.0, STANDARD).unwrap();
    let axis = upright(v3(0.0, 0.0, 5.0));
    let ring = |hollow| Surface::Torus {
        axis,
        ring_radius: 10.0,
        tube_radius: 3.0,
        hollow,
    };
    let side = Surface::Cylinder {
        axis,
        radius: 13.0,
        hollow: false,
    };
    assert!(triangles_on(&inside, ring(false)) > 1000);
    assert!(triangles_on(&inside, side) > 100);
    assert!(worst(&inside) < 1e-9);
    let finer = cup.offset(-2.0, Tolerance::new(0.001, 3.0).unwrap());
    assert!((inside.volume() - finer.unwrap().volume()).abs() < 0.01);
    let top = cup.faces_at(&[v3(0.0, 0.0, 30.0)], FaceReach::Smooth);
    let bowl = cup.shell(&top.unwrap(), 2.0, STANDARD).unwrap();
    assert!(worst(&bowl) < 1e-9);
    assert!(triangles_on(&bowl, ring(true)) > 1000);
}

#[test]
fn over_the_foot_of_a_boss() {
    // the corners of this round lie up to a chord off it
    let plate = stood(40.0, 40.0, 5.0, ORIGIN);
    let boss = plate.union(&rod(8.0, 20.0, v3(20.0, 20.0, 0.0))).unwrap();
    let foot = round(&boss, v3(28.0, 20.0, 5.0), 3.0);
    let more = foot.offset(1.0, STANDARD).unwrap();
    assert!(worst(&foot) < 0.011 && worst(&more) < 0.011);
    let ring = Surface::Torus {
        axis: upright(v3(20.0, 20.0, 8.0)),
        ring_radius: 11.0,
        tube_radius: 2.0,
        hollow: true,
    };
    assert!(triangles_on(&more, ring) > 1000);
}

#[test]
fn a_rod_that_ends_in_half_a_ball_knows_it_also_inside_of_a_wall() {
    let made = round(&rod(5.0, 20.0, ORIGIN), v3(5.0, 0.0, 20.0), 5.0);
    let ball = |radius| Surface::Sphere {
        center: v3(0.0, 0.0, 15.0),
        radius,
        hollow: false,
    };
    assert!(triangles_on(&made, ball(5.0)) > 500);
    let inside = made.offset(-1.0, STANDARD).unwrap();
    assert!(triangles_on(&inside, ball(4.0)) > 500);
    assert!(worst(&inside) < 1e-9);
}

/// A vase with a curved side, full
fn vase(tolerance: Tolerance) -> Solid {
    let mut side = Path::start(v2(0.0, 0.0)).unwrap();
    side.line_to(v2(12.0, 0.0)).unwrap();
    side.cubic_to(v2(20.0, 8.0), v2(20.0, 22.0), v2(12.0, 30.0))
        .unwrap();
    side.line_to(v2(0.0, 30.0)).unwrap();
    let half = Profile::new(side.close().unwrap()).unwrap();
    revolve(&half, 360.0, tolerance).unwrap()
}

#[test]
fn inside_a_vase() {
    let vase = vase(STANDARD);
    let is_turned = |s: &Surface| matches!(s, Surface::Turned { .. });
    let turned: Vec<Surface> = vase
        .faces()
        .surfaces
        .iter()
        .copied()
        .filter(is_turned)
        .collect();
    let [side] = turned[..] else {
        panic!("{turned:?}");
    };
    for (p, height) in [
        (v3(18.0, 0.0, 15.0), 0.0),
        (v3(0.0, 21.0, 15.0), 3.0),
        (v3(-15.5, 0.0, 15.0), -2.5),
    ] {
        assert!((side.height_over(p).unwrap() - height).abs() < 1e-9);
    }
    let inside = vase.offset(-2.0, STANDARD).unwrap();
    // the corners on the rims stand where flat faces would meet, up to a chord off
    assert!(worst(&inside) < 0.011);
    for (p, over) in heights(&inside) {
        assert!(
            (p.z - 15.0).abs() >= 12.0 || over.abs() < 1e-6,
            "{p:?} {over}"
        );
    }
    let on_side = inside
        .triangles()
        .filter(|t| is_turned(&inside.surface_at(t.side(0))));
    assert!(on_side.count() > 100);
}

#[test]
fn the_inside_of_a_vase_holds_as_much_as_that_of_a_finer_one() {
    let inside = vase(STANDARD).offset(-2.0, STANDARD).unwrap();
    let fine = Tolerance::new(0.004, 6.0).unwrap();
    let finer = vase(fine).offset(-2.0, STANDARD).unwrap();
    // facets lie up to 0.01 mm inside of a round face
    let less = finer.volume() - inside.volume();
    assert!(less > 0.0 && less < 0.01 * inside.area(), "{less}");
}

#[test]
fn a_layer_carries_only_the_round_faces_that_it_stands_on() {
    let mut plate = stood(24.0, 24.0, 3.0, ORIGIN);
    for i in 0..9 {
        let at = |k: i32| 4.0 + 8.0 * f64::from(k);
        let drill = rod(2.0, 5.0, v3(at(i % 3), at(i / 3), -1.0));
        plate = plate.cut(&drill).unwrap();
    }
    let made = plate.offset(-0.2, STANDARD).unwrap();
    // copies of all faces for each part of the layer would make it many hundreds
    let faces = |s: &Solid| s.faces().surfaces.len();
    assert!(faces(&made) < 6 * faces(&plate));
    assert!(faces(&made) >= faces(&plate));
}
