//! Parts that grow or shrink all around, and faces that move

use std::f64::consts::PI;

use bloodcad_kernel::trig::{cos, sin, tan};
use bloodcad_kernel::{
    Affine, BoxPosition, ChosenFaces, Direction, FaceName, FaceNumber, ORIGIN, OffsetError, Plane,
    PlaneName, RingOptions, ShapeErrorKind, Solid, Surface, Tolerance, V3, block, sphere, v2, v3,
};

use super::support::{
    STANDARD, UP, assert_near, bar, centered, cornered, faces_where, fine, raised, refused, rod,
    round_block, shaped, sides_facing, sound, step, stood,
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

/// The farthest corner of a grown part from the part, in shares of how far it grew
fn farthest(part: &Solid, grown: &Solid, by: f64) -> f64 {
    let near = part.nearby();
    let gaps = grown
        .points()
        .iter()
        .map(|&p| near.nearest(p).distance_to(p));
    gaps.fold(0.0, f64::max) / by
}

#[test]
fn a_shallow_valley_between_two_balls_grows_evenly() {
    let ball = |radius, at| {
        sphere(
            radius,
            RingOptions {
                at,
                ..RingOptions::default()
            },
        )
        .unwrap()
    };
    let part = ball(6.8, ORIGIN)
        .union(&ball(7.8, v3(-2.5, 1.0, 0.4)))
        .unwrap();
    let by = 1.4;
    let made = shaped(part.offset(by, STANDARD), 1, 2);
    let most = farthest(&part, &made, by);
    assert!(most < 1.02, "{most}");
}

#[test]
fn flat_faces_beside_a_shallow_valley_stay_flat() {
    // a valley along y, whose floor rises by 0.02 along it. At the origin three planes meet, and the
    // place at 1 mm over all of them is 1 mm off to the side
    let up = Affine::turn_x(90.0);
    let valley = [
        v2(-10.0, -10.0),
        v2(10.0, -10.0),
        v2(10.0, 2.0),
        v2(0.0, 0.0),
        v2(-10.0, 2.0),
    ];
    let valley = raised(&valley, 20.0)
        .moved(up.then(Affine::shift(v3(0.0, 10.0, 0.0))))
        .unwrap();
    let floor = [
        v2(-10.0, -10.0),
        v2(10.0, -10.0),
        v2(10.0, 0.2),
        v2(-10.0, -0.2),
    ];
    let along = up
        .then(Affine::turn_z(90.0))
        .then(Affine::shift(v3(-10.0, 0.0, 0.0)));
    let floor = raised(&floor, 20.0).moved(along).unwrap();
    let part = valley.union(&floor).unwrap();
    let made = shaped(part.offset(1.0, STANDARD), 1, 2);
    for way in [v3(0.2, 0.0, 1.0), v3(-0.2, 0.0, 1.0), v3(0.0, -0.02, 1.0)].map(V3::unit) {
        let heights: Vec<f64> = made
            .triangles()
            .filter(|&t| made.normal(t).unit().dot(way) > 1.0 - 1e-4)
            .flat_map(|t| made.triangle(t).map(|p| p.dot(way)))
            .collect();
        assert!(!heights.is_empty());
        for h in heights {
            assert_near(h, 1.0, 1e-9);
        }
    }
}

#[test]
fn small_parts_and_hollows_that_were_there_before_stay() {
    let cube = |size, at| block(v3(size, size, size), BoxPosition::Center(at)).unwrap();
    let hole = |size: f64| size * size * size;
    let whole = cube(10.0, ORIGIN);
    let two = whole.union(&cube(0.1, v3(20.0, 0.0, 0.0))).unwrap();
    let less = two.offset(-0.001, STANDARD).unwrap();
    assert_eq!(less.shell_count(), 2);
    assert_near(less.volume(), hole(9.998) + hole(0.098), 1e-5);
    let holed = whole.cut(&cube(0.1, ORIGIN)).unwrap();
    let more = holed.offset(0.001, STANDARD).unwrap();
    assert_eq!(more.shell_count(), 2);
    let full = whole.offset(0.001, STANDARD).unwrap();
    assert_near(full.volume() - more.volume(), hole(0.098), 1e-5);
}

#[test]
fn thin_parts_that_are_left_of_thicker_ones_stay() {
    let coarse = Tolerance::new(0.1, 8.0).unwrap();
    let beside = |height| cornered(10.0, 10.0, height, v3(20.0, 0.0, 0.0));
    let plates = stood(10.0, 10.0, 10.0).union(&beside(2.4)).unwrap();
    let made = plates.offset(-1.0, coarse).unwrap();
    assert_eq!(made.shell_count(), 2);
    assert_near(made.volume(), 512.0 + 64.0 * 0.4, 1e-6);
    // the coarse rod beside it says nothing about the plate
    let turned = rod(10.0, 20.0, ORIGIN, Tolerance::new(0.1, 20.0).unwrap());
    let mixed = turned.union(&beside(2.2)).unwrap();
    assert_eq!(mixed.offset(-1.0, STANDARD).unwrap().shell_count(), 2);
}

/// The ground, where the parts stand that come out of a mold
fn ground() -> Plane {
    Plane::named(PlaneName::Xy, 0.0).unwrap()
}

/// The sides of an upright part
fn upright(s: &Solid) -> ChosenFaces {
    faces_where(s, |n| n.z.abs() < 0.1)
}

#[test]
fn sides_tilt_around_the_neutral_plane() {
    let b = stood(10.0, 8.0, 6.0);
    let mold = sound(b.draft(&upright(&b), ground(), 5.0));
    let k = tan(5.0 * PI / 180.0);
    // the integral of (10 - 2kz)(8 - 2kz) from 0 to 6
    let left = 480.0 - 36.0 * k * 18.0 + 4.0 * k * k * 72.0;
    assert_near(mold.volume(), left, 1e-9);
    assert_near(mold.bounds().high.x, 10.0, 1e-12);
    // halfway up, the part gets wider below and narrower above
    let half = Plane::named(PlaneName::Xy, 3.0).unwrap();
    let both = sound(b.draft(&upright(&b), half, 5.0));
    assert_near(both.bounds().high.x, 10.0 + 3.0 * k, 1e-12);
    // the integral of (10 - 2kz)(8 - 2kz) from -3 to 3
    assert_near(both.volume(), 480.0 + 4.0 * k * k * 18.0, 1e-9);
}

#[test]
fn a_rod_tilts_to_a_cone() {
    let rod = rod(5.0, 10.0, ORIGIN, STANDARD);
    let cone = sound(rod.draft(&upright(&rod), ground(), -5.0));
    // the flat sides of the rod tilt, and they lie a little inside its radius
    let sides = u32::try_from(rod.triangle_count() / 4 + 1).unwrap();
    let a = 5.0 * cos(PI / f64::from(sides));
    let r = a + 10.0 * tan(5.0 * PI / 180.0);
    let more = (a * a + a * r + r * r) / (3.0 * a * a);
    assert_near(cone.volume() / rod.volume(), more, 1e-9);
}

#[test]
fn drafts_that_no_mold_has_are_refused() {
    let b = stood(10.0, 8.0, 6.0);
    let draft = |faces: &_, degrees| refused(b.draft(faces, ground(), degrees));
    assert_eq!(draft(&sides_facing(&b, UP), 5.0), OffsetError::BadEdge);
    assert_eq!(draft(&upright(&b), 60.0), OffsetError::TooLarge);
    for degrees in [0.0, 90.0, -90.0, 89.99, f64::NAN, f64::INFINITY] {
        let OffsetError::Shape(e) = draft(&upright(&b), degrees) else {
            panic!("{degrees}");
        };
        assert_eq!(e.kind, ShapeErrorKind::BadAngle);
    }
}

#[test]
fn a_face_that_tilts_keeps_its_number_and_name() {
    let b = stood(20.0, 16.0, 12.0).named("block").unwrap();
    let side = FaceNumber::wall(1);
    let wall: Vec<_> = b
        .triangles()
        .filter(|&t| b.face_numbers()[t] == side)
        .collect();
    let leaning = b
        .draft(&b.choose_faces(&wall).unwrap(), ground(), 10.0)
        .unwrap();
    let Some(Surface::Flat { through, outward }) = leaning.surface(side) else {
        panic!("{:?}", leaning.surface(side));
    };
    assert_near(outward.vector().z, sin(10.0 * PI / 180.0), 1e-9);
    let on: Vec<V3> = leaning
        .triangles()
        .filter(|&t| leaning.face_numbers()[t] == side)
        .flat_map(|t| leaning.triangle(t))
        .collect();
    assert_eq!(on.len(), 6);
    for p in on {
        assert_near((p - through).dot(outward.vector()), 0.0, 1e-9);
    }
    let name = FaceName::feature("block").side(0, 4);
    let named = b.choose_named(&name).unwrap();
    let leaning = b.draft(&named, ground(), 5.0).unwrap();
    let Surface::Flat { outward, .. } = leaning.named_surface(&name).unwrap() else {
        panic!("not flat");
    };
    assert_near(outward.vector().z, sin(5.0 * PI / 180.0), 1e-9);
}
