//! Whether a ball fits

use bloodcad_kernel::{
    Affine, BoxPosition, ORIGIN, RingOptions, RoundOptions, Solid, block, cylinder, sphere, v3,
};

use super::super::room::has_room;

#[test]
fn whether_a_ball_fits_is_right_in_shapes_that_bend_inward_too() {
    let cube = |x, y, z| block(v3(x, y, z), BoxPosition::Corner(ORIGIN)).unwrap();
    let round = |radius, height, z| {
        let options = RoundOptions {
            at: v3(0.0, 0.0, z),
            ..RoundOptions::default()
        };
        cylinder(radius, height, options).unwrap()
    };
    let ring = round(5.0, 1.0, 0.0).cut(&round(4.2, 3.0, -1.0)).unwrap();
    // an L of 4 mm, 1 mm thick, whose corner has room for a ball of 1.17 mm between its two
    // outer faces and the inner edge
    let angle = cube(4.0, 1.0, 9.0).union(&cube(1.0, 4.0, 9.0)).unwrap();
    let corner = 2.0 * 2f64.sqrt() / (1.0 + 2f64.sqrt());
    let ball = sphere(2.0, RingOptions::default()).unwrap();
    let shapes: [(&str, Solid, f64); 4] = [
        ("a ring", ring, 0.8),
        ("an angle", angle, corner),
        ("a ball", ball, 4.0),
        ("a block", cube(3.0, 5.0, 2.0), 2.0),
    ];
    for (name, s, wide) in shapes {
        for turn in [0.0, 27.0] {
            let place = Affine::turn_x(turn).then(Affine::turn_z(turn));
            let turned = s.moved(place).unwrap();
            assert!(has_room(&turned, 0.45 * wide), "{name}, less");
            assert!(!has_room(&turned, 0.55 * wide), "{name}, more");
        }
    }
}
