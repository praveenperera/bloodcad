//! Prisms that go on up to the next surface of another solid

use std::f64::consts::PI;

use feruscad_kernel::{
    BoxPosition, Direction, Drawing, FaceName, FaceNameErrorKind, FaceReach, FileMesh, ORIGIN,
    Plane, PlaneName, RingOptions, Sheet, Solid, Surface, SweepError, V3, block, sphere, v2, v3,
};

use super::support::{
    STANDARD, assert_near, cornered, disc, filled, plate, polygon, refused, shifted, together,
};

/// How far an end goes into the surface that stops it, if nothing else is said
const INTO: f64 = 0.2;

fn upward(d: Drawing, at: V3) -> Sheet {
    d.on(Plane::new(at, Direction::X, Direction::Z).unwrap())
}

fn post(solid: &Solid, radius: f64, at: V3, into: f64) -> Result<Solid, SweepError> {
    upward(disc(radius), at).extrude_to(solid, into, STANDARD)
}

/// A plate of 20 x 20 mm and 2 mm above the origin
fn roof() -> Solid {
    cornered(v3(20.0, 20.0, 2.0), v3(-10.0, -10.0, 10.0))
}

#[test]
fn a_post_ends_in_the_next_surface_and_becomes_one_piece_with_it() {
    let roof = roof();
    for (into, high) in [(0.2, 10.2), (0.0, 10.0), (-0.5, 9.5), (1.9, 11.9)] {
        let s = post(&roof, 3.0, ORIGIN, into).unwrap();
        let b = s.bounds();
        assert_near(b.low.z, 0.0, 1e-9);
        assert_near(b.high.z, high, 1e-9);
        assert_near(s.volume(), PI * 9.0 * high, 0.15 * high);
        assert!(s.to_mesh().to_solid().is_ok());
        assert_eq!(FileMesh::new([&s]).err(), None);
        // the end is flat, and its face knows where it went
        let is_end = |f: &_| match s.surface(*f) {
            Some(Surface::Flat { through, outward }) => {
                (outward.vector().z - 1.0).abs() < 1e-12 && (through.z - high).abs() < 1e-9
            }
            _ => false,
        };
        assert!(s.face_numbers().iter().any(is_end));
        let shells = if into < 0.0 { 2 } else { 1 };
        assert_eq!(s.union(&roof).unwrap().shell_count(), shells);
    }
    // it stops at the first of two roofs, and also goes down
    let higher = cornered(v3(20.0, 20.0, 2.0), v3(-10.0, -10.0, 20.0));
    let two = roof.union(&higher).unwrap();
    let s = post(&two, 3.0, ORIGIN, INTO).unwrap();
    assert_near(s.bounds().high.z, 10.2, 1e-9);
    let down = Plane::facing(v3(0.0, 0.0, 18.0), Direction::Z.reversed()).unwrap();
    let down = disc(3.0).on(down).extrude_to(&two, INTO, STANDARD).unwrap();
    assert_near(down.bounds().low.z, 11.8, 1e-9);
    assert_near(down.bounds().high.z, 18.0, 1e-9);
}

#[test]
fn the_end_of_a_post_has_not_the_name_of_the_surface_that_stopped_it() {
    let roof = roof();
    let below = roof
        .faces_at(&[v3(9.0, 9.0, 10.0)], FaceReach::Smooth)
        .unwrap();
    let known = roof.with_faces_named("underside", &below).unwrap();
    let underside = FaceName::feature("underside");
    assert!(known.named_surface(&underside).is_ok());
    let s = post(&known, 3.0, ORIGIN, 0.0).unwrap();
    let e = s.named_surface(&underside).unwrap_err();
    assert!(matches!(e.kind, FaceNameErrorKind::Unknown { .. }));
}

#[test]
fn the_end_of_a_prism_takes_the_shape_of_the_surface() {
    // a round room of 20 mm in a block: 2 pi / 3 x (20³ - (20² - 2²)^1.5) = 250.69 mm³ under it, and
    // 0.2 mm more
    let ball = sphere(20.0, RingOptions::default()).unwrap();
    let room = block(v3(60.0, 60.0, 60.0), BoxPosition::Center(ORIGIN)).unwrap();
    let room = room.cut(&ball).unwrap();
    let s = post(&room, 2.0, ORIGIN, INTO).unwrap();
    assert_near(s.volume(), 250.69 + 0.8 * PI, 1.0);
    assert_near(s.bounds().high.z, 20.2, 0.01);
    assert!(!s.contains(v3(1.95, 0.0, 20.15)) && s.contains(v3(0.0, 0.0, 20.15)));
    // a gap follows the round as well: at the rim, the room is 19.9 mm high
    let loose = post(&room, 2.0, ORIGIN, -0.5).unwrap();
    assert!(loose.closest_points(&room).unwrap().distance > 0.48);
    assert!(loose.contains(v3(0.0, 0.0, 19.45)) && !loose.contains(v3(1.95, 0.0, 19.45)));
    // the drawing may have holes, and several outlines
    let ring = disc(4.0).cut(&disc(2.0)).unwrap();
    let pair = together(&[shifted(&ring, -6.0, 0.0), shifted(&ring, 6.0, 0.0)]);
    let pair = upward(pair, ORIGIN).extrude_to(&room, INTO, STANDARD);
    let pair = pair.unwrap();
    assert_eq!(pair.bodies().unwrap().len(), 2);
    assert!(!pair.contains(v3(6.0, 0.0, 5.0)));
    assert!(pair.contains(v3(9.0, 0.0, 17.9)) && !pair.contains(v3(9.0, 0.0, 18.2)));
}

/// The roof with a step 5 mm lower beside x = -2
fn ledge() -> Solid {
    roof()
        .union(&cornered(v3(12.0, 20.0, 7.0), v3(-2.0, -10.0, 5.0)))
        .unwrap()
}

#[test]
fn a_prism_without_a_single_next_surface_is_refused() {
    let (roof, ledge) = (roof(), ledge());
    let groove = cornered(v3(10.0, 18.0, 2.0), v3(-1.0, -9.0, 8.0));
    let shelf = ledge.cut(&groove).unwrap();
    let below_ledge = v3(-2.0, 0.0, 0.0);
    for (solid, at, into, wanted) in [
        // above everything, beside it, and half beside it
        (&roof, v3(0.0, 0.0, 20.0), INTO, Some(SweepError::Missed)),
        (&roof, v3(30.0, 0.0, 0.0), INTO, Some(SweepError::Missed)),
        (&roof, v3(10.0, 0.0, 0.0), INTO, Some(SweepError::Missed)),
        // in the material, and half in it
        (&roof, v3(0.0, 0.0, 11.0), INTO, Some(SweepError::Buried)),
        (&ledge, v3(-2.0, 0.0, 7.0), INTO, Some(SweepError::Buried)),
        // out at the top of a roof of 2 mm, and a gap as large as the way
        (&roof, ORIGIN, 2.1, Some(SweepError::TooLarge)),
        (&roof, ORIGIN, -10.0, Some(SweepError::TooLarge)),
        (&roof, ORIGIN, f64::NAN, Some(SweepError::BadSize)),
        // a step is fine, and a groove above it is not seen
        (&ledge, below_ledge, INTO, None),
        (&shelf, below_ledge, INTO, None),
    ] {
        assert_eq!(post(solid, 3.0, at, into).err(), wanted);
    }
    // out by 0.1 mm, after a long way
    let high = cornered(v3(20.0, 20.0, 1.0), v3(-10.0, -10.0, 1000.0));
    assert!(post(&high, 1.0, ORIGIN, 0.9).is_ok());
    let e = refused(post(&high, 1.0, ORIGIN, 1.1));
    assert_eq!(e, SweepError::TooLarge);
}

#[test]
fn a_gap_that_closes_beside_a_wall_is_refused() {
    // no gap beside the step of the ledge
    let e = refused(post(&ledge(), 3.0, v3(-2.0, 0.0, 0.0), -0.5));
    assert_eq!(e, SweepError::TooLarge);
    // a wall right beside the drawing closes it as well, and a gap that goes below the step stays
    // open
    let wall = cornered(v3(5.0, 20.0, 9.0), v3(5.0, -10.0, 3.0));
    let beside = roof().union(&wall).unwrap();
    let flat = upward(plate(10.0, 4.0), ORIGIN);
    let e = refused(flat.extrude_to(&beside, -0.5, STANDARD));
    assert_eq!(e, SweepError::TooLarge);
    let high = cornered(v3(20.0, 20.0, 2.0), v3(-10.0, -10.0, 20.0))
        .union(&cornered(v3(12.0, 20.0, 7.0), v3(-2.0, -10.0, 15.0)))
        .unwrap();
    let below = upward(shifted(&plate(6.0, 4.0), -2.0, 0.0), ORIGIN)
        .extrude_to(&high, -6.0, STANDARD)
        .unwrap();
    // 3 x 4 mm that end at z = 14 and as much that ends at 9, 1 mm below the ledge
    assert_near(below.volume(), 276.0, 1e-3);
    assert_near(below.closest_points(&high).unwrap().distance, 1.0, 1e-6);
    // standing on the floor of a room touches it only there
    let room = cornered(v3(20.0, 20.0, 12.0), v3(-10.0, -10.0, -1.0))
        .cut(&cornered(v3(18.0, 18.0, 10.0), v3(-9.0, -9.0, 0.0)))
        .unwrap();
    let s = post(&room, 3.0, ORIGIN, -0.5).unwrap();
    assert_near(s.bounds().high.z, 9.5, 1e-9);
}

#[test]
fn a_surface_that_comes_down_to_the_drawing_or_covers_a_part_of_it_is_refused() {
    let corners = [v2(-5.0, 0.0), v2(5.0, 10.0), v2(5.0, 15.0), v2(-5.0, 15.0)];
    let side = Plane::new(v3(0.0, 5.0, 0.0), Direction::X, Direction::Y.reversed()).unwrap();
    let slanted = Drawing::from(filled(polygon(&corners)))
        .on(side)
        .extrude(10.0, STANDARD)
        .unwrap();
    let flat = Plane::named(PlaneName::Xy, 0.0).unwrap();
    let flat = plate(10.0, 4.0).on(flat);
    let e = refused(flat.extrude_to(&slanted, 0.0, STANDARD));
    assert_eq!(e, SweepError::Buried);
    // a shelf from the side covers a part of the way
    let arm = cornered(v3(3.0, 20.0, 9.0), v3(7.0, -10.0, 2.0))
        .union(&cornered(v3(9.0, 20.0, 2.0), v3(0.0, -10.0, 4.0)))
        .unwrap();
    let hook = roof().union(&arm).unwrap();
    let e = refused(post(&hook, 3.0, ORIGIN, INTO));
    assert_eq!(e, SweepError::Hidden);
}
