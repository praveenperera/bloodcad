//! Drawings cut into faces and raised from them

use feruscad_kernel::{
    Affine, ChosenFaces, Drawing, FeatureErrorKind, Loop, Profile, RectanglePosition,
    ShapeErrorKind, Solid, Tolerance, Triangle, V3, v2, v3,
};

use crate::support::{assert_at, assert_near, stood};

fn plate(x: f64, y: f64) -> Drawing {
    let outline = Loop::rectangle(x, y, RectanglePosition::Center(v2(0.0, 0.0))).unwrap();
    Profile::new(outline).unwrap().into()
}

fn facing(s: &Solid, ways: &[V3]) -> ChosenFaces {
    let looks = |t: &Triangle| ways.iter().any(|&w| s.normal(*t).unit().dot(w) > 0.9);
    let found: Vec<Triangle> = s.triangles().filter(looks).collect();
    s.choose_faces(&found).unwrap()
}

const STANDARD: Tolerance = Tolerance::STANDARD;

#[test]
fn pockets_and_bosses_sit_on_the_middle_of_a_face() {
    let block = stood(20.0, 10.0, 5.0);
    let square = plate(4.0, 2.0);
    let sunk = block.pocket(&square, 2.0, None, STANDARD).unwrap();
    assert_near(sunk.volume(), 1000.0 - 16.0, 1e-5);
    assert_eq!(sunk.euler(), 2);
    let raised = block.boss(&square, 3.0, None, STANDARD).unwrap();
    assert_near(raised.volume(), 1000.0 + 24.0, 1e-9);
    assert_eq!((raised.bounds().high.z, raised.shell_count()), (8.0, 1));
    // on the wall that faces +x, sketch y points up
    let wall = facing(&block, &[v3(1.0, 0.0, 0.0)]);
    let plane = block.sketch_plane(Some(&wall)).unwrap();
    assert_at(plane.origin(), v3(20.0, 5.0, 2.5), 1e-9);
    assert_eq!(plane.y().vector(), v3(0.0, 0.0, 1.0));
    assert_eq!(plane.x().vector(), v3(0.0, 1.0, 0.0));
    let side = block.boss(&square, 3.0, Some(&wall), STANDARD).unwrap();
    assert_near(side.bounds().high.x, 23.0, 1e-9);
    assert_near(side.volume(), 1024.0, 1e-9);
}

#[test]
fn they_fit_at_an_angle_where_no_coordinate_is_exact() {
    let tilt = Affine::turn_x(33.0).then(Affine::turn_z(17.0));
    let block = stood(20.0, 10.0, 5.0).moved(tilt).unwrap();
    let leaning = block
        .boss(&plate(4.0, 2.0), 3.0, None, STANDARD)
        .and_then(|s| s.pocket(&plate(1.0, 1.0), 2.0, None, STANDARD))
        .unwrap();
    assert_near(leaning.volume(), 1024.0 - 2.0, 1e-4);
    assert_eq!(leaning.shell_count(), 1);
}

#[test]
fn faces_and_sizes_that_do_not_work_are_refused() {
    let block = stood(20.0, 10.0, 5.0);
    let square = plate(4.0, 2.0);
    let why = |s: &Solid, depth: f64, face: Option<&ChosenFaces>| {
        let sunk = s.pocket(&square, depth, face, STANDARD).unwrap_err().kind;
        assert_eq!(
            s.boss(&square, depth, face, STANDARD).unwrap_err().kind,
            sunk
        );
        sunk
    };
    let walls = facing(&block, &[v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)]);
    assert_eq!(why(&block, 2.0, Some(&walls)), FeatureErrorKind::NotFlat);
    for size in [-2.0, 0.0, f64::NAN, 2e6] {
        assert_eq!(why(&block, size, None), FeatureErrorKind::BadSize);
    }
    let raised = block.boss(&square, 3.0, None, STANDARD).unwrap();
    let foreign = FeatureErrorKind::Shape(ShapeErrorKind::WrongSolid);
    assert_eq!(why(&raised, 2.0, Some(&walls)), foreign);
}

#[test]
fn every_part_of_a_drawing_goes_into_the_face_at_its_place() {
    let block = stood(20.0, 10.0, 5.0);
    let square = |x: f64| {
        let at = RectanglePosition::Center(v2(x, 0.0));
        Loop::rectangle(4.0, 2.0, at).unwrap()
    };
    let two = Drawing::filled(&[square(-5.0), square(5.0)]).unwrap();
    let sunk = block.pocket(&two, 2.0, None, STANDARD).unwrap();
    assert_near(sunk.volume(), 1000.0 - 2.0 * 16.0, 1e-5);
    let raised = block.boss(&two, 3.0, None, STANDARD).unwrap();
    assert_near(raised.volume(), 1000.0 + 2.0 * 24.0, 1e-9);
    assert_eq!(raised.shell_count(), 1);
}
