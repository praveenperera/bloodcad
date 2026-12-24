use crate::affine::Affine2;
use crate::drawing::Drawing;
use crate::error::ShapeErrorKind;
use crate::faces::END_FACE;
use crate::path::{Loop, RectanglePosition};
use crate::plane::{Axis, Direction, Plane, PlaneName};
use crate::profile::Profile;
use crate::tolerance::Tolerance;
use crate::vector::{ORIGIN, v2, v3};

/// A rectangle with its middle in a place
fn plate(w: f64, h: f64, x: f64) -> Profile {
    let l = Loop::rectangle(w, h, RectanglePosition::default()).unwrap();
    Profile::new(l.moved(Affine2::shift(x, 0.0)).unwrap()).unwrap()
}

fn on(d: Drawing, name: PlaneName, offset: f64) -> super::Sheet {
    d.on(Plane::named(name, offset).unwrap())
}

#[test]
fn a_drawing_of_two_profiles_becomes_two_bodies() {
    let two = Drawing::checked(vec![plate(4.0, 2.0, 0.0), plate(2.0, 2.0, 6.0)]).unwrap();
    let up = on(two.clone(), PlaneName::Xy, 0.0)
        .extrude(3.0, Tolerance::STANDARD)
        .unwrap();
    assert!((up.volume() - 36.0).abs() < 1e-9);
    assert_eq!((up.shell_count(), up.self_crossing().unwrap()), (2, None));
    let front = on(two, PlaneName::Xz, 5.0)
        .extrude(3.0, Tolerance::STANDARD)
        .unwrap();
    assert!((front.volume() - 36.0).abs() < 1e-9);
    assert!((front.bounds().low.y + 8.0).abs() < 1e-12);
    assert!((front.bounds().high.z - 1.0).abs() < 1e-12);
}

#[test]
fn bodies_that_are_made_or_taken_apart_together_keep_their_face_numbers() {
    let d = Drawing::checked(vec![plate(4.0, 2.0, 0.0), plate(4.0, 2.0, 9.0)]).unwrap();
    let s = on(d, PlaneName::Xy, 0.0)
        .extrude(3.0, Tolerance::STANDARD)
        .unwrap();
    // each prism has a bottom, a top and four walls
    assert_eq!((s.face_count(), s.shell_count()), (12, 2));
    let mut tops = 0.0;
    for t in s.triangles() {
        if s.face_numbers()[t].index() % 6 == END_FACE.index() {
            assert!((s.triangle(t)[0].z - 3.0).abs() < 1e-12);
            tops += s.normal(t).len() / 2.0;
        }
    }
    assert!((tops - 16.0).abs() < 1e-12, "{tops}");
    let bodies = s.bodies().unwrap();
    let prism_of = |b: &crate::Solid| {
        let mut prisms: Vec<usize> = b.face_numbers().iter().map(|f| f.index() / 6).collect();
        prisms.dedup();
        prisms
    };
    assert_eq!(
        bodies.iter().map(prism_of).collect::<Vec<_>>(),
        [vec![0], vec![1]]
    );
    assert!(bodies.iter().all(|b| b.triangle_count() == 12));
}

#[test]
fn a_drawing_needs_a_profile_and_its_profiles_stay_apart() {
    let refusal = |profiles| Drawing::checked(profiles).err().map(|e| e.kind);
    assert_eq!(refusal(vec![]), Some(ShapeErrorKind::Nothing));
    let crossing = vec![plate(4.0, 2.0, 0.0), plate(4.0, 2.0, 3.0)];
    assert_eq!(refusal(crossing), Some(ShapeErrorKind::SelfCrossing));
}

#[test]
fn profiles_closer_than_the_tolerance_become_bodies_that_stay_apart() {
    // a disk in a ring, with a gap that is thinner than a facet of either is deep
    let circle = |radius| Loop::circle(radius).unwrap();
    let ring = Profile::with_holes(circle(12.0), vec![circle(10.003)]).unwrap();
    let disk = Profile::new(circle(10.0)).unwrap();
    let both = Drawing::checked(vec![ring, disk]).unwrap();
    let sheet = on(both.clone(), PlaneName::Xy, 0.0);
    let up = sheet.extrude(3.0, Tolerance::STANDARD).unwrap();
    assert_eq!((up.shell_count(), up.self_crossing().unwrap()), (2, None));
    let slanted = sheet
        .extrude_by(v3(2.0, 1.0, 5.0), Tolerance::STANDARD)
        .unwrap();
    assert_eq!(
        (slanted.shell_count(), slanted.self_crossing().unwrap()),
        (2, None)
    );

    // two tubes in each other, whose radii ask for different steps of the turn
    let wall = |from: f64, to: f64| {
        let l = Loop::rectangle(to - from, 4.0, RectanglePosition::default()).unwrap();
        let at = Affine2::shift((from + to) / 2.0, 0.0);
        Profile::new(l.moved(at).unwrap()).unwrap()
    };
    let tubes = Drawing::checked(vec![wall(9.0, 10.0), wall(10.003, 14.0)]).unwrap();
    let axis = Axis {
        through: ORIGIN,
        direction: Direction::Y,
    };
    // the drawing lies on the other side of the axis when it is turned over, and its outlines run
    // the other way
    let over = tubes
        .moved(Affine2 {
            x: v2(-1.0, 0.0),
            y: v2(0.0, 1.0),
            origin: v2(0.0, 0.0),
        })
        .unwrap();
    for d in [tubes, over] {
        for degrees in [360.0, 100.0] {
            let turned = on(d.clone(), PlaneName::Xy, 0.0)
                .revolve(axis, degrees, Tolerance::STANDARD)
                .unwrap();
            assert_eq!(
                (turned.shell_count(), turned.self_crossing().unwrap()),
                (2, None)
            );
        }
    }
    let whole = both.moved(Affine2::shift(20.0, 0.0)).unwrap();
    let torus = on(whole, PlaneName::Xy, 0.0)
        .revolve(axis, 360.0, Tolerance::STANDARD)
        .unwrap();
    assert_eq!(
        (torus.shell_count(), torus.self_crossing().unwrap()),
        (3, None)
    );
}
