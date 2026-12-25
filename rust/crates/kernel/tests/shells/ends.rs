//! Where a chosen face ends

use std::f64::consts::PI;

use bloodcad_kernel::trig::{sin_cos, tan};
use bloodcad_kernel::{ChosenFaces, FaceReach, OffsetError, Solid, v2, v3};

use super::support::{STANDARD, assert_near, raised};

/// A block of 40 x 20 x 10 mm whose top bends down by an angle at half its length, with the level
/// half of the top
fn bent_block(degrees: f64) -> (Solid, ChosenFaces) {
    let drop = 20.0 * tan(degrees * PI / 180.0);
    let corners = [
        v2(0.0, 0.0),
        v2(40.0, 0.0),
        v2(40.0, 20.0 - drop),
        v2(20.0, 20.0),
        v2(0.0, 20.0),
    ];
    let s = raised(&corners, 10.0);
    let half = s
        .faces_at(&[v3(10.0, 20.0, 5.0)], FaceReach::Smooth)
        .unwrap();
    (s, half)
}

#[test]
fn a_moved_face_leaves_the_one_behind_a_bend_alone() {
    for degrees in [6.0, 12.0, 19.0, 21.0, 40.0] {
        let (s, half) = bent_block(degrees);
        assert_eq!(half.triangles_on(&s).unwrap().len(), 2, "{degrees}");
        let raised = s.move_faces(&half, 2.0, 0.0).unwrap();
        // the other half goes on in its plane until it meets the raised one
        let gone = 2.0 / tan(degrees * PI / 180.0);
        assert_near(raised.volume() - s.volume(), 10.0 * (40.0 - gone), 1e-6);
        assert_near(raised.bounds().high.y, 22.0, 1e-12);
    }
    // the raised half would be gone altogether
    let (s, half) = bent_block(5.0);
    assert!(matches!(
        s.move_faces(&half, 2.0, 0.0),
        Err(OffsetError::TooLarge)
    ));
}

#[test]
fn a_wall_opens_only_at_the_chosen_side_of_a_bend() {
    for degrees in [5.0, 12.0, 19.0, 21.0, 40.0] {
        let (s, half) = bent_block(degrees);
        let shell = s.shell(&half, 2.0, STANDARD).unwrap();
        // under the bent half there is a wall, 2 mm thick, and under the open one none
        let (sin, cos) = sin_cos(degrees * PI / 180.0);
        let on = v3(30.0, 20.0 - 10.0 * sin / cos, 5.0);
        let inward = |by: f64| on - v3(sin, cos, 0.0) * by;
        assert!(shell.contains(inward(0.01)) && shell.contains(inward(1.99)));
        assert!(!shell.contains(inward(2.01)) && !shell.contains(v3(10.0, 19.99, 5.0)));
        let around = s.shell_around(&half, 2.0, STANDARD).unwrap();
        assert!(around.contains(inward(-0.01)) && around.contains(inward(-1.99)));
        assert!(!around.contains(inward(-2.01)) && !around.contains(v3(10.0, 20.01, 5.0)));
        let plate = s.thicken(&half, 2.0, STANDARD).unwrap();
        assert!(plate.contains(v3(10.0, 21.99, 5.0)) && !plate.contains(inward(-0.5)));
    }
}
