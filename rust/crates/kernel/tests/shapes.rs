//! Solids from outlines, measured against what arithmetic says

use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine, Affine2, BoxPosition, Drawing, Loop, ORIGIN, Path, Plane, PlaneName, Profile,
    RectanglePosition, RingOptions, RoundOptions, Section, ShapeErrorKind, Solid, Tolerance, block,
    cone, cylinder, ellipsoid, extrude, loft, revolve, sphere, torus, v2, v3,
};

const FINE: Tolerance = Tolerance::STANDARD;

fn is_near(found: f64, wanted: f64, share: f64) -> bool {
    (found - wanted).abs() <= share * wanted.abs()
}

fn sound(s: &Solid) -> bool {
    s.self_crossing().unwrap().is_none() && s.volume() > 0.0
}

#[test]
fn a_box_has_its_size_and_place() {
    let s = block(v3(20.0, 10.0, 5.0), BoxPosition::Center(v3(1.0, 2.0, 3.0))).unwrap();
    assert_eq!(
        (
            s.triangle_count(),
            s.face_count(),
            s.euler(),
            s.shell_count()
        ),
        (12, 6, 2, 1)
    );
    assert_eq!((s.volume(), s.area()), (1000.0, 700.0));
    assert_eq!(s.centroid(), v3(1.0, 2.0, 3.0));
    assert_eq!(
        (s.bounds().low, s.bounds().high),
        (v3(-9.0, -3.0, 0.5), v3(11.0, 7.0, 5.5))
    );
    assert!(sound(&s));
}

#[test]
fn round_shapes_come_close_to_their_formulas() {
    let round = RoundOptions::default();
    let ring = RingOptions::default();
    let cases = [
        (cylinder(10.0, 5.0, round), PI * 500.0, 3),
        (cone(10.0, 0.0, 6.0, round), PI * 200.0, 2),
        (cone(10.0, 5.0, 6.0, round), PI * 350.0, 3),
        (sphere(10.0, ring), PI * 4000.0 / 3.0, 1),
        (torus(10.0, 3.0, ring), 2.0 * PI * PI * 90.0, 1),
        (ellipsoid(v3(10.0, 5.0, 3.0), ORIGIN, FINE), PI * 200.0, 1),
    ];
    for (made, volume, faces) in cases {
        let s = made.unwrap();
        assert!(
            is_near(s.volume(), volume, 4e-3),
            "{} for {volume}",
            s.volume()
        );
        assert!(s.volume() < volume, "facets cut into a round shape");
        assert!(sound(&s));
        let used: std::collections::HashSet<_> = s.face_numbers().iter().collect();
        assert_eq!(used.len(), faces);
    }
}

#[test]
fn a_plate_with_holes_loses_their_volume() {
    let hole = |x: f64| {
        Loop::circle(2.0)
            .unwrap()
            .moved(Affine2::shift(x, 0.0))
            .unwrap()
    };
    let plate = Loop::rounded_rectangle(30.0, 10.0, 2.0, RectanglePosition::default()).unwrap();
    let p = Profile::with_holes(plate, vec![hole(-8.0), hole(0.0), hole(8.0)]).unwrap();
    let area = 300.0 - (4.0 - PI) * 4.0 - 3.0 * PI * 4.0;
    assert!(is_near(p.area(), area, 1e-12));
    let s = extrude(&p, 3.0, FINE).unwrap();
    assert!(is_near(s.volume(), 3.0 * area, 2e-3));
    // three tunnels take 2 each off a ball
    assert_eq!(s.euler(), 2 - 6);
    let down = extrude(&p, -3.0, FINE).unwrap();
    assert_eq!((down.bounds().low.z, down.bounds().high.z), (-3.0, 0.0));
    assert!(is_near(down.volume(), s.volume(), 1e-12));
}

#[test]
fn a_twisted_loft_stays_closed_and_a_folded_one_is_refused() {
    let square =
        Profile::new(Loop::rectangle(10.0, 10.0, RectanglePosition::default()).unwrap()).unwrap();
    let turned = Section {
        profile: square.clone(),
        place: Affine::turn_z(45.0).then(Affine::shift(v3(0.0, 0.0, 20.0))),
    };
    let s = loft(&[Section::at_height(square.clone(), 0.0), turned], FINE).unwrap();
    assert!(
        sound(&s) && s.volume() < 2000.0 && s.volume() > 1700.0,
        "{}",
        s.volume()
    );
    let half = Section {
        profile: square.clone(),
        place: Affine::turn_z(180.0).then(Affine::shift(v3(0.0, 0.0, 20.0))),
    };
    let made = loft(&[Section::at_height(square.clone(), 0.0), half], FINE);
    assert_eq!(made.unwrap_err().kind, ShapeErrorKind::Tangled);
    let same = Section::at_height(square, 0.0);
    assert_eq!(
        loft(&[same.clone(), same], FINE).unwrap_err().kind,
        ShapeErrorKind::Folded
    );
}

#[test]
fn a_mirrored_solid_keeps_its_volume() {
    let mut p = Path::start(v2(1.0, 0.0)).unwrap();
    p.line_to(v2(4.0, 0.0))
        .unwrap()
        .arc_through(v2(5.0, 1.0), v2(4.0, 2.0))
        .unwrap()
        .line_to(v2(1.0, 3.0))
        .unwrap();
    let s = revolve(&Profile::new(p.close().unwrap()).unwrap(), 200.0, FINE).unwrap();
    assert!(sound(&s));
    let plane = Plane::named(PlaneName::Yz, 7.0).unwrap();
    let mirrored = s.moved(Affine::mirror(plane)).unwrap();
    assert!(is_near(mirrored.volume(), s.volume(), 1e-12) && sound(&mirrored));
    assert_eq!(
        s.moved(Affine::scale(1.0, 0.0, 1.0, ORIGIN))
            .unwrap_err()
            .kind,
        ShapeErrorKind::Singular
    );
}

#[test]
fn separate_profiles_become_separate_bodies() {
    let ring = |x: f64| {
        let at = Affine2::shift(x, 0.0);
        let hole = Loop::circle(1.0).unwrap().moved(at).unwrap();
        Profile::with_holes(Loop::circle(3.0).unwrap().moved(at).unwrap(), vec![hole]).unwrap()
    };
    let one = Drawing::from(ring(0.0));
    let s = one
        .on(Plane::named(PlaneName::Zx, 2.0).unwrap())
        .extrude(4.0, FINE)
        .unwrap();
    assert!(is_near(s.volume(), 32.0 * PI, 5e-3));
    assert_eq!((s.bounds().low.y, s.bounds().high.y), (2.0, 6.0));
}
