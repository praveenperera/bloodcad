//! Plates that grow from faces

use std::f64::consts::PI;

use bloodcad_kernel::{
    BoxPosition, ChosenFaces, FaceName, ORIGIN, OffsetError, RingOptions, RoundOptions, Solid,
    Tolerance, block, cone, sphere, torus, v3,
};

use super::support::{
    STANDARD, UP, assert_near, centered, cornered, faces_at, faces_where, fine, refused, rod,
    shaped, sides_facing, sound, step,
};

fn all_faces(s: &Solid) -> ChosenFaces {
    faces_where(s, |_| true)
}

/// A plate over every face
fn plate_of_all(s: &Solid, by: f64, tolerance: Tolerance) -> Solid {
    s.thicken(&all_faces(s), by, tolerance).unwrap()
}

/// The faces that are neither level nor nearly so
fn upright(s: &Solid) -> ChosenFaces {
    faces_where(s, |n| n.z.abs() < 0.9)
}

#[test]
fn faces_turn_into_plates() {
    let b = centered(10.0, 8.0, 6.0);
    let top = sides_facing(&b, UP);
    for by in [0.5, -0.5] {
        assert_near(b.thicken(&top, by, STANDARD).unwrap().volume(), 40.0, 1e-9);
    }
    let post = rod(10.0, 20.0, ORIGIN, fine());
    let tube = shaped(post.thicken(&upright(&post), 2.0, fine()), 1, 0);
    assert_near(tube.volume(), PI * 44.0 * 20.0, 0.5);
}

#[test]
fn a_plate_in_a_coarse_ball_stays_in_it() {
    // facets that turn by 20 degrees are still one round face
    let coarse = Tolerance::new(0.05, 20.0).unwrap();
    let options = RingOptions {
        tolerance: coarse,
        ..RingOptions::default()
    };
    let ball = sphere(2.0, options).unwrap();
    let full = ball.volume();
    for tolerance in [coarse, STANDARD] {
        // the room left inside is the same ball at a smaller size
        let volume = |by| plate_of_all(&ball, by, tolerance).volume();
        assert_near(volume(-0.5), full * (1.0 - 0.421_875), 1e-6);
        assert_near(volume(-1.5), full * (1.0 - 0.015_625), 1e-6);
        assert_near(volume(-2.1), full, 1e-6);
        assert_near(volume(-3.0), full, 1e-6);
        assert_near(volume(1.0), full * (3.375 - 1.0), 1e-6);
    }
}

#[test]
fn a_plate_thicker_than_a_ring_is_the_whole_ring() {
    let ring = torus(6.0, 1.0, RingOptions::default()).unwrap();
    let all = all_faces(&ring);
    for by in [-1.0, -1.2, -1.4] {
        let made = shaped(ring.thicken(&all, by, STANDARD), 1, 0);
        assert_near(made.volume(), ring.volume(), 1e-6);
    }
    // the room in it is a thinner ring
    let half = plate_of_all(&ring, -0.5, STANDARD);
    assert_near(half.volume(), 0.75 * ring.volume(), 0.02);
    assert_eq!(refused(ring.hollow(1.2, STANDARD)), OffsetError::TooLarge);
}

#[test]
fn a_plate_that_leaves_its_place_is_refused() {
    // it would come out of the bottom
    let b = centered(10.0, 8.0, 6.0);
    let top = sides_facing(&b, UP);
    for by in [-6.03, -7.0] {
        assert_eq!(
            refused(b.thicken(&top, by, STANDARD)),
            OffsetError::TooLarge
        );
    }
    for (by, volume) in [(-6.0, b.volume()), (-5.0, 400.0)] {
        assert_near(
            b.thicken(&top, by, STANDARD).unwrap().volume(),
            volume,
            1e-6,
        );
    }
    // there are 4 mm over a hollow inside of this one
    let part = centered(20.0, 20.0, 10.0)
        .cut(&cornered(2.0, 2.0, 2.0, v3(-1.0, -1.0, -1.0)))
        .unwrap();
    let top = faces_at(&part, &[v3(6.0, 7.0, 5.0)]);
    let made = part.thicken(&top, -3.9, STANDARD).unwrap();
    assert_near(made.volume(), 1560.0, 1e-6);
    for by in [-4.5, -6.0] {
        assert_eq!(
            refused(part.thicken(&top, by, STANDARD)),
            OffsetError::TooLarge
        );
    }
}

#[test]
fn a_plate_behind_the_inside_of_a_cut_ball_is_refused() {
    // the inside leans over the cut, so the plate behind it would come out there
    let ball = |r| sphere(r, RingOptions::default()).unwrap();
    let ring = ball(12.0)
        .cut(&ball(9.8))
        .unwrap()
        .intersect(&block(v3(40.0, 40.0, 14.4), BoxPosition::Center(ORIGIN)).unwrap())
        .unwrap();
    let inside: Vec<_> = ring
        .triangles()
        .filter(|&t| {
            let corners = ring.triangle(t);
            corners
                .iter()
                .all(|p| (p.distance_to(ORIGIN) - 9.8).abs() < 1e-6)
        })
        .collect();
    let inside = ring.choose_faces(&inside).unwrap();
    assert_eq!(
        refused(ring.thicken(&inside, -1.0, STANDARD)),
        OffsetError::TooLarge
    );
}

#[test]
fn plates_end_in_line_with_the_faces_beside_them() {
    // the side of a cone leans, so its layer ends slanted: a larger cone less the same cone
    let options = RoundOptions {
        tolerance: fine(),
        ..RoundOptions::default()
    };
    let c = cone(10.0, 4.0, 12.0, options).unwrap();
    let wide = 1.5 * 1.25_f64.sqrt();
    let (low, high) = (10.0 + wide, 4.0 + wide);
    let more = PI * 12.0 / 3.0 * (low * low + low * high + high * high - 156.0);
    let made = sound(c.thicken(&upright(&c), 1.5, fine()));
    assert_near(made.volume(), more, 0.5);
    // around an inner corner, over an L with a step
    let part = step();
    let made = sound(part.thicken(&upright(&part), 1.5, fine()));
    // both sides, the end, the back, the wall over the step, and quarter rounds of 1.5 mm at the
    // upright edges
    let round = PI / 4.0 * 2.25;
    let flat = 1.5 * (2.0 * 184.0 + 60.0 + 140.0 + 80.0);
    assert_near(
        made.volume(),
        flat + round * (2.0 * 6.0 + 2.0 * 14.0 + 2.0 * 8.0),
        0.05,
    );
}

#[test]
fn a_plate_goes_past_the_end_of_another_one_beside_it() {
    // rounds at two edges keep the bottom and the back apart, and the end of each lies over the
    // other
    let part = block(v3(16.0, 14.0, 10.0), BoxPosition::Center(v3(0.0, 0.0, 5.0))).unwrap();
    let edges = part
        .edges_at(&[v3(8.0, 7.0, 5.0), v3(8.0, 0.0, 10.0)])
        .unwrap();
    let soft = part.fillet(&edges, 2.0, STANDARD).unwrap();
    let flat = faces_where(&soft, |n| n.z < -0.9999 || n.y > 0.9999);
    let made = soft.thicken(&flat, -0.5, STANDARD).unwrap();
    // both faces at half a millimeter, less the strip that they share
    let bottom = 224.0 - (4.0 - PI);
    assert_near(made.volume(), 0.5 * (bottom + 140.0) - 14.0 * 0.25, 0.02);
}

#[test]
fn a_plate_is_a_part_of_its_own_without_the_names_of_the_faces() {
    let part = centered(10.0, 8.0, 6.0).named("block").unwrap();
    let name = FaceName::feature("block");
    assert!(part.choose_named(&name).is_ok());
    let made = part
        .thicken(&sides_facing(&part, UP), 1.0, STANDARD)
        .unwrap();
    assert!(made.choose_named(&name).is_err());
}
