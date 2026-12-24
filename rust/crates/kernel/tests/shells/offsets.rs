//! Parts that grow or shrink all around, and faces that move

use std::f64::consts::PI;

use bloodcad_kernel::{Direction, ORIGIN, OffsetError, Solid, Tolerance, v3};

use super::support::{
    STANDARD, UP, assert_near, bar, centered, faces_where, fine, refused, rod, round_block, shaped,
    sides_facing, sound, step, stood,
};

#[test]
fn offsets_grow_with_rounds_and_shrink_with_corners() {
    let b = centered(10.0, 8.0, 6.0);
    let grown = shaped(b.offset(1.0, fine()), 1, 2);
    assert_near(grown.volume(), round_block([12.0, 10.0, 8.0], 1.0), 0.05);
    let less = shaped(b.offset(-1.0, STANDARD), 1, 2);
    assert_near(less.volume(), 8.0 * 6.0 * 4.0, 1e-6);
}

#[test]
fn a_step_grows_and_shrinks() {
    let part = step();
    let more = sound(part.offset(1.0, STANDARD));
    assert!(more.volume() > part.volume() + part.area());
    assert_near(more.bounds().high.z, 15.0, 1e-9);
    let less = sound(part.offset(-1.0, fine()));
    let left = (18.0 * 4.0 + 6.0 * 8.0 + (1.0 - PI / 4.0)) * 8.0;
    assert_near(less.volume(), left, 0.02);
}

#[test]
fn a_hole_closes_and_a_part_vanishes() {
    let ring = rod(10.0, 4.0, ORIGIN, STANDARD)
        .cut(&rod(2.0, 4.0, ORIGIN, STANDARD))
        .unwrap();
    let shut = shaped(ring.offset(2.5, STANDARD), 1, 2);
    assert_near(shut.bounds().high.x, 12.5, 0.011);
    let b = centered(10.0, 8.0, 6.0);
    assert_eq!(refused(b.offset(-3.5, STANDARD)), OffsetError::TooLarge);
    assert_eq!(refused(b.offset(1e-6, STANDARD)), OffsetError::BadSize);
    assert_eq!(refused(b.offset(f64::NAN, STANDARD)), OffsetError::BadSize);
    // no distance at all changes nothing
    assert_near(b.offset(0.0, STANDARD).unwrap().volume(), 480.0, 1e-9);
}

#[test]
fn faces_move() {
    let b = stood(10.0, 8.0, 6.0);
    let top = sides_facing(&b, UP);
    let taller = sound(b.move_faces(&top, 2.0, 0.0));
    assert_near(taller.volume(), 640.0, 1e-9);
    assert_eq!(taller.bounds().high.z.to_bits(), 8.0_f64.to_bits());
    // the top goes up by 2, and the other five faces out by 1
    let more = sound(b.move_faces(&top, 2.0, 1.0));
    assert_near(more.volume(), 12.0 * 10.0 * 9.0, 1e-9);
    assert_eq!(
        refused(b.move_faces(&top, -7.0, 0.0)),
        OffsetError::TooLarge
    );
    assert_eq!(refused(b.move_faces(&top, 0.0, 0.0)), OffsetError::BadSize);
}

#[test]
fn a_hole_gets_wider_when_its_wall_moves() {
    let plate = centered(20.0, 20.0, 4.0)
        .cut(&bar(5.0, 20.0, Direction::Z))
        .unwrap();
    let inside: Vec<_> = plate
        .triangles()
        .filter(|&t| {
            let is_in = plate
                .triangle(t)
                .iter()
                .all(|p| p.x.abs() < 6.0 && p.y.abs() < 6.0);
            is_in && plate.normal(t).unit().z.abs() < 0.1
        })
        .collect();
    let wall = plate.choose_faces(&inside).unwrap();
    let wider = sound(plate.move_faces(&wall, -0.2, 0.0));
    let gone = PI * (5.2 * 5.2 - 25.0) * 4.0;
    assert_near(plate.volume() - wider.volume(), gone, 0.05);
}

/// A rod of 12 mm with a round of 3 mm around its top
fn soft_rod(tolerance: Tolerance) -> Solid {
    let post = rod(12.0, 20.0, ORIGIN, tolerance);
    let rim = post.edges_at(&[v3(12.0, 0.0, 20.0)]).unwrap();
    post.fillet(&rim, 3.0, tolerance).unwrap()
}

#[test]
fn a_round_as_large_as_the_wall_leaves_a_sharp_edge() {
    let coarse = Tolerance::new(0.02, 12.0).unwrap();
    let made = sound(soft_rod(coarse).offset(-3.0, coarse));
    assert_near(made.volume(), PI * 81.0 * 14.0, 0.01 * made.area());
}

#[test]
fn a_wall_may_be_thicker_than_the_round_on_the_rim_of_a_hole() {
    let coarse = Tolerance::new(0.01, 8.0).unwrap();
    let drill = rod(6.0, 14.0, v3(20.0, 15.0, -1.0), coarse);
    let drilled = stood(40.0, 30.0, 12.0).cut(&drill).unwrap();
    let rim = drilled.edges_at(&[v3(26.0, 15.0, 12.0)]).unwrap();
    let part = drilled.fillet(&rim, 1.5, coarse).unwrap();
    let made = shaped(part.offset(-2.0, coarse), 1, 0);
    // the round is gone, and a sharp hole of 8 mm is left. Its facets are within 0.01 mm over
    // 402 mm²
    let left = 36.0 * 26.0 * 8.0 - PI * 64.0 * 8.0;
    assert_near(made.volume(), left, 4.0);
}

#[test]
fn faces_that_nobody_chose_do_not_move() {
    let b = stood(10.0, 8.0, 6.0);
    let sides = faces_where(&b, |n| n.x.abs() > 0.9);
    let wider = sound(b.move_faces(&sides, 1.5, 0.0));
    assert_near(wider.bounds().low.x, -1.5, 1e-12);
    assert_near(wider.volume(), 13.0 * 8.0 * 6.0, 1e-9);
}
