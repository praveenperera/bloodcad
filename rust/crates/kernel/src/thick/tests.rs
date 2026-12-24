//! Whether a ball fits, in sheets, rings and corners

use super::BallRoom;
use crate::{
    Affine, BoxPosition, ORIGIN, RingOptions, RoundOptions, Solid, V3, block, cylinder, sphere, v3,
};

fn brick(size: V3, low: V3) -> Solid {
    block(size, BoxPosition::Corner(low)).unwrap()
}

fn round(radius: f64, height: f64, z: f64) -> Solid {
    let options = RoundOptions {
        at: v3(0.0, 0.0, z),
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// Whether a ball fits. It has to be inside, as far from the surface as it says
fn fits(s: &Solid, radius: f64) -> bool {
    match s.room_for_ball(radius).unwrap() {
        BallRoom::Found(ball) => {
            assert!(ball.radius >= 0.989 * radius, "{ball:?}");
            assert!(s.contains(ball.center), "{ball:?}");
            assert!(s.distance_to(ball.center) > ball.radius - 1e-9, "{ball:?}");
            true
        }
        BallRoom::Nowhere => false,
        BallRoom::Unknown => panic!("gave up"),
    }
}

#[test]
fn whether_a_ball_fits_is_right_in_shapes_that_bend_inward_too() {
    let cube = |x, y, z| brick(v3(x, y, z), ORIGIN);
    let ring = round(5.0, 1.0, 0.0).cut(&round(4.2, 3.0, -1.0)).unwrap();
    // an L of 4 mm, 1 mm thick, whose corner has room for a ball of 1.17 mm between its two
    // outer faces and the inner edge
    let angle = cube(4.0, 1.0, 9.0).union(&cube(1.0, 4.0, 9.0)).unwrap();
    let corner = 2.0 * 2f64.sqrt() / (1.0 + 2f64.sqrt());
    // a block without one of its eight corners. The largest ball touches the three outer faces and
    // the tip that points inside
    let notch = brick(v3(2.0, 2.0, 2.0), v3(1.0, 1.0, 1.0));
    let tip = cube(2.0, 2.0, 2.0).cut(&notch).unwrap();
    let at_tip = 2.0 * 3f64.sqrt() / (1.0 + 3f64.sqrt());
    let ball = sphere(2.0, RingOptions::default()).unwrap();
    let shapes: [(&str, Solid, f64); 5] = [
        ("a ring", ring, 0.8),
        ("an angle", angle, corner),
        ("a tip", tip, at_tip),
        ("a ball", ball, 4.0),
        ("a block", cube(3.0, 5.0, 2.0), 2.0),
    ];
    for (name, s, wide) in shapes {
        for turn in [0.0, 27.0] {
            let place = Affine::turn_x(turn).then(Affine::turn_z(turn));
            let turned = s.moved(place).unwrap();
            assert!(fits(&turned, 0.47 * wide), "{name}, less");
            assert!(!fits(&turned, 0.51 * wide), "{name}, more");
        }
    }
}

#[test]
fn a_wide_and_thin_ring_is_searched_as_a_whole() {
    // 0.0005 mm thick on 25,000 mm2, with bends that a search through all of it has to follow
    for turn in [0.0, 27.0] {
        let place = Affine::turn_x(turn).then(Affine::turn_z(turn));
        let ring = round(40.0005, 100.0, 0.0)
            .cut(&round(40.0, 102.0, -1.0))
            .unwrap();
        let turned = ring.moved(place).unwrap();
        assert!(!fits(&turned, 0.00045));
        assert!(fits(&turned, 0.00022));
        for size in [0.002, 0.01, 0.2, 2.0] {
            let tooth = brick(v3(1.0 + size, size, size), v3(39.5, 0.3, 50.0));
            let tooth = tooth.cut(&round(40.0, 102.0, -1.0)).unwrap();
            let with = ring.union(&tooth).unwrap().moved(place).unwrap();
            assert!(fits(&with, 0.00045), "{size}");
        }
    }
}
