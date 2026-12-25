//! Walls from a grid against the exact way, exact numbers and definitions of their own

mod agree;
mod branches;
mod ends;
mod missing;
mod parts;
mod sizes;

use crate::affine::Affine;
use crate::ids::{Table, Triangle};
use crate::offset::{LayerEffort, LayerPlace};
use crate::path::Loop;
use crate::plane::Direction;
use crate::primitive::{RoundOptions, cylinder};
use crate::profile::Profile;
use crate::shells::{GridMade, WallUse, WallWay, Walled};
use crate::solid::Solid;
use crate::sweep::{SweepChange, SweepOptions, SweepStop, sweep_between};
use crate::test_support::stood;
use crate::tolerance::Tolerance;
use crate::vector::{ORIGIN, V3, v3};
use crate::winding::Surrounding;
use crate::wire::Wire;

/// Whether each triangle keeps its wall
type Covered = Table<Triangle, bool>;

fn coarse() -> Tolerance {
    Tolerance::new(0.05, 15.0).unwrap()
}

/// An upright rod with coarse facets
fn rod(radius: f64, height: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        tolerance: coarse(),
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// Two rods through each other, like a pipe with a branch
fn crossing_rods() -> Solid {
    let lying = rod(8.0, 30.0, v3(0.0, 0.0, -15.0))
        .moved(Affine::turn_x(90.0))
        .unwrap();
    lying.union(&rod(6.0, 18.0, ORIGIN)).unwrap()
}

fn oval(x: f64, y: f64) -> Profile {
    Profile::new(Loop::ellipse(x, y).unwrap()).unwrap()
}

/// A straight pipe from a round end to an oval one that is `long` one way
fn round_to_oval(long: f64, tolerance: Tolerance) -> Solid {
    let stop = |x, y, at| SweepStop {
        profile: oval(x, y),
        at,
    };
    let options = SweepOptions {
        up: Direction::Y,
        tolerance,
        ..SweepOptions::default()
    };
    let path = Wire::line(ORIGIN, v3(0.0, 0.0, 40.0)).unwrap();
    let stops = [stop(12.0, 12.0, 0.0), stop(7.0, long, 1.0)];
    sweep_between(&stops, &path, SweepChange::Straight, &options).unwrap()
}

/// Two boxes that make a step
fn wall_step() -> Solid {
    stood(14.0, 8.0, 5.0, ORIGIN)
        .union(&stood(6.0, 8.0, 11.0, ORIGIN))
        .unwrap()
}

/// All faces but those whose triangles have such a direction and middle
fn beside(s: &Solid, is_open: impl Fn(V3, V3) -> bool) -> Covered {
    let open: Vec<_> = s
        .triangles()
        .filter(|&t| is_open(s.normal(t).unit(), middle(s.triangle(t))))
        .collect();
    assert!(!open.is_empty(), "nothing is open");
    s.all_but(&s.choose_faces(&open).unwrap()).unwrap()
}

/// All faces but those that look up
fn below_top(s: &Solid) -> Covered {
    beside(s, |n, _| n.z > 0.94)
}

/// All faces but the flat ones at the very top
fn below_highest(s: &Solid) -> Covered {
    let high = s.bounds().high.z;
    beside(s, |_, c| c.z > high - 1e-6)
}

fn middle([a, b, c]: [V3; 3]) -> V3 {
    (a + b + c) * (1.0 / 3.0)
}

/// Places all over a triangle, with `steps` of them along each side
fn spots([a, b, c]: [V3; 3], steps: u32) -> impl Iterator<Item = V3> {
    let part = move |i: u32| f64::from(i) / f64::from(steps);
    (0..=steps).flat_map(move |i| {
        (0..=steps - i).map(move |j| a * part(i) + b * part(j) + c * part(steps - i - j))
    })
}

/// What a grid says about a layer that it made
#[track_caller]
fn by_grid(made: &Walled) -> GridMade {
    match made.way {
        WallWay::Grid(grid) => grid,
        WallWay::Exact => panic!("made without a grid"),
    }
}

/// A layer from a grid, which has to be whole and as exact as asked
#[track_caller]
fn held(
    s: &Solid,
    kept: &Covered,
    what: WallUse,
    [depth, most]: [f64; 2],
    cell: Option<f64>,
) -> Walled {
    let made = s.layer_on_grid(kept, what, depth, cell).unwrap();
    assert!(made.solid.to_mesh().to_solid().is_ok(), "not closed");
    assert_eq!(made.solid.self_crossing(), Ok(None));
    let GridMade {
        error, left_out, ..
    } = by_grid(&made);
    assert!(error <= most, "{error} mm off");
    // checks ask the solid itself
    assert!(made.solid.most_grid_error() >= error.max(left_out));
    made
}

/// The same layer made the exact way
fn exact_layer(s: &Solid, kept: &Covered, what: WallUse, depth: f64) -> Solid {
    let place = LayerPlace {
        solid: s,
        kept,
        distance: what.side().sign() * depth,
        tolerance: Tolerance::STANDARD,
    };
    place.made_into(what.exact(), LayerEffort::Any).unwrap()
}

#[track_caller]
fn assert_near(is: f64, should: f64, slack: f64) {
    assert!((is - should).abs() <= slack, "{is} and not {should}");
}

/// The distance to a surface from any place
fn distance(to: &Surrounding, p: V3) -> f64 {
    to.nearest2(p, 1e9, &mut Vec::new()).sqrt()
}

/// How far the farthest corner of an exact wall is from a made one
fn corner_off(exact: &Solid, made: &Solid) -> f64 {
    let faces = made.facets();
    let off = |&p: &V3| distance(&faces, p);
    exact.points().iter().map(off).fold(0.0, f64::max)
}

/// The area of the section at a height, and how many loops it has
fn section_at(s: &Solid, z: f64) -> (f64, usize) {
    use crate::plane::{Plane, PlaneName};
    let sheet = s
        .section(Plane::named(PlaneName::Xy, z).unwrap())
        .unwrap()
        .unwrap();
    (sheet.drawing().area(), sheet.drawing().loops().count())
}
