//! Pipes that meet: walls in them and offsets around their feet

use std::f64::consts::PI;

use bloodcad_kernel::{Direction, FileMesh, OffsetError, Solid, Tolerance, v3};

use super::foot::round_at_crossing;
use super::support::{STANDARD, assert_near, bar, faces_at, refused, rod, shaped, sound};

/// A bar around x with a stem that hangs down from it, whose lower end is at `low`
fn tee_to(radius: f64, length: f64, stem: f64, low: f64) -> Solid {
    bar(radius, length, Direction::X)
        .union(&rod(stem, -low, v3(0.0, 0.0, low), STANDARD))
        .unwrap()
}

/// A bar of 60 mm with a stem down to 40 mm below its middle
fn tee(radius: f64, stem: f64) -> Solid {
    tee_to(radius, 60.0, stem, -40.0)
}

/// How far the surface of a moved tee is off where it should be, on average
fn off_after_a_move(radius: f64, stem: f64, d: f64) -> f64 {
    let made = shaped(tee(radius, stem).offset(d, STANDARD), 1, 2);
    let sharp = tee_to(radius + d, 60.0 + 2.0 * d, stem + d, -40.0 - d).volume();
    let want = if d < 0.0 {
        // two thinner rods, and around the foot a round at one distance from the edge
        sharp + round_at_crossing(radius + d, stem + d, -d)
    } else {
        // the corner outside of a quarter circle, on its way around each of the three ends
        let corner = (1.0 - PI / 4.0) * d * d;
        let past = (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI) * d;
        sharp - 2.0 * PI * corner * (2.0 * (radius + d - past) + stem + d - past)
    };
    (made.volume() - want) / made.area()
}

#[test]
fn a_tee_shrinks() {
    for (radius, stem, d) in [
        (10.0, 3.0, -0.4),
        (10.0, 6.0, -1.5),
        (10.0, 9.0, -2.0),
        (20.0, 5.0, -1.2),
    ] {
        assert_near(off_after_a_move(radius, stem, d), 0.0, 0.004);
    }
}

#[test]
fn a_tee_grows() {
    for (radius, stem, d) in [
        (10.0, 3.0, 0.8),
        (10.0, 6.0, 2.0),
        (10.0, 9.0, 0.4),
        (20.0, 12.0, 0.4),
    ] {
        assert_near(off_after_a_move(radius, stem, d), 0.0, 0.004);
    }
}

#[test]
fn a_tee_of_two_equal_rods_moves_both_ways() {
    let s = tee(10.0, 10.0);
    for d in [-2.0, -0.4, 0.4, 2.0] {
        let made = shaped(s.offset(d, STANDARD), 1, 2);
        // the area times the distance, bent by the curve
        let about = 0.5 * d * (s.area() + made.area());
        assert_near((made.volume() - s.volume()) / about, 1.0, 0.01);
    }
}

/// The three ends of a tee, left open, with the rest hollowed out
fn piped(s: &Solid, wall: f64) -> Solid {
    let ends = [v3(-30.0, 0.0, 0.0), v3(30.0, 0.0, 0.0), v3(0.0, 0.0, -40.0)];
    // three openings make a surface with two handles
    let made = shaped(s.shell(&faces_at(s, &ends), wall, STANDARD), 1, -2);
    let grown = made.bounds().size() - s.bounds().size();
    assert!(grown.len() < 1e-9, "{grown:?}");
    assert_eq!(FileMesh::new([&made]).err(), None);
    made
}

#[test]
fn a_pipe_tee_is_open_at_its_three_ends() {
    let s = tee(10.0, 6.0);
    let pipe = piped(&s, 1.2);
    let room = tee_to(8.8, 60.0, 4.8, -40.0).volume() + round_at_crossing(8.8, 4.8, 1.2);
    assert_near(pipe.volume(), s.volume() - room, 0.004 * pipe.area());
    // no room is left in the bar
    assert_eq!(refused(s.hollow(10.5, STANDARD)), OffsetError::TooLarge);
}

/// How much farther than the wall is thick the middle of a facet lies from the outside of a solid
fn too_deep(outside: &Solid, made: &Solid, wall: f64) -> f64 {
    let near = outside.nearby();
    made.triangles()
        .map(|t| {
            let [a, b, c] = made.triangle(t);
            let p = (a + b + c) * (1.0 / 3.0);
            p.distance_to(near.nearest(p)) - wall
        })
        .fold(0.0, f64::max)
}

#[test]
fn a_pipe_tee_with_a_rounded_foot_keeps_an_even_wall() {
    for (radius, stem, r, wall) in [
        (10.0, 6.0, 2.0, 1.2),
        (20.0, 5.0, 1.0, 0.8),
        (12.0, 4.0, 1.0, 2.0),
    ] {
        let s = tee(radius, stem);
        let foot = s.edges_at(&[v3(stem, 0.0, -radius)]).unwrap();
        let soft = s.fillet(&foot, r, STANDARD).unwrap();
        let made = piped(&soft, wall);
        // the inside is a thinner tee with a wider round at its foot
        let room = tee_to(radius - wall, 60.0, stem - wall, -40.0).volume()
            + round_at_crossing(radius - wall, stem - wall, r + wall);
        let off = (soft.volume() - made.volume() - room) / made.area();
        assert_near(off, 0.0, 0.004);
        // the facets of the round grow with its radius, and those of the outside count too
        let flat = 0.01 * (1.0 + (r + wall) / r);
        let deepest = too_deep(&soft, &made, wall);
        assert!(deepest < flat, "{radius} {stem} {r} {wall}: {deepest}");
    }
}

#[test]
fn the_foot_of_a_stem_as_it_shrinks_is_round_at_every_fineness() {
    let coarse = Tolerance::new(0.05, 15.0).unwrap();
    let s = tee(10.0, 6.0);
    let [rough, even] = [coarse, STANDARD].map(|t| sound(s.offset(-1.5, t)).volume());
    assert_near(rough, even, 0.05 * s.area());
}
