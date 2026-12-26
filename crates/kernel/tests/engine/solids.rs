use feruscad_kernel::{
    Affine, BoxPosition, ORIGIN, RingOptions, ShapeErrorKind, Tolerance, block, extrude, sphere,
    v2, v3,
};

use crate::support::{
    assert_near, assert_refused, assert_sound, cornered, cube, mesh_of_two, polygon, profile, shift,
};

#[test]
fn a_block_has_exact_volume_area_centroid_and_topology() {
    let b = block(v3(2.0, 3.0, 4.0), BoxPosition::Center(ORIGIN))
        .unwrap()
        .moved(shift(10.0, 20.0, 30.0))
        .unwrap();
    assert_near(b.volume(), 24.0, 1e-12);
    assert_near(b.area(), 52.0, 1e-12);
    let c = b.centroid();
    assert_near(c.x, 10.0, 1e-12);
    assert_near(c.y, 20.0, 1e-12);
    assert_near(c.z, 30.0, 1e-12);
    assert_eq!((b.triangle_count(), b.points().len()), (12, 8));
    assert_eq!((b.euler(), b.shell_count()), (2, 1));
    assert_eq!((b.bounds().low.x, b.bounds().high.z), (9.0, 32.0));
}

#[test]
fn a_mirror_keeps_the_outside_out() {
    let side = profile(polygon(&[v2(0.0, 0.0), v2(4.0, 0.0), v2(0.0, 3.0)]));
    let s = extrude(&side, 2.0, Tolerance::STANDARD).unwrap();
    let m = s.moved(Affine::scale(-1.0, 1.0, 1.0, ORIGIN)).unwrap();
    assert_near(m.volume(), 12.0, 1e-12);
    assert_eq!(m.bounds().low.x, -4.0);
    assert_sound(&m);
}

#[test]
fn a_boolean_does_not_refuse_a_skin_that_one_of_its_solids_brought_along() {
    // two blocks that share a face, as one solid
    let pair = mesh_of_two(&cube(4.0, 0.0, 0.0, 0.0), &cube(4.0, 4.0, 0.0, 0.0), false)
        .to_solid()
        .unwrap();
    // a notch far from the skin
    let notch = cornered(1.0, 1.0, 1.0).moved(shift(-2.0, -2.0, 0.0));
    let less = pair.cut(&notch.unwrap()).unwrap();
    assert_near(pair.volume() - less.volume(), 1.0, 1e-9);
    // both sides of the skin are still there
    assert_eq!(less.shell_count(), 2);
}

#[test]
fn a_solid_that_a_boolean_made_forgets_that_it_is_clean_once_it_becomes_another_one() {
    let clean = cube(4.0, 0.0, 0.0, 0.0)
        .cut(&cube(1.0, 2.0, 2.0, 2.0))
        .unwrap();
    assert!(clean.is_at_rest() && clean.clone().is_at_rest());
    for m in [shift(0.0, 0.0, 1e-9), Affine::scale(-1.0, 1.0, 1.0, ORIGIN)] {
        assert!(!clean.moved(m).unwrap().is_at_rest());
    }
    assert_refused(
        clean.with_faces_by_angle(f64::NAN),
        ShapeErrorKind::BadAngle,
    );
    assert!(!sphere(10.0, RingOptions::default()).unwrap().is_at_rest());
}
