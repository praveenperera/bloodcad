use super::LapError;
use super::layer::layer_below;
use crate::ids::Triangle;
use crate::plane::Direction;
use crate::primitive::{BoxPosition, RingOptions, RoundOptions, block, cone, sphere};
use crate::solid::Solid;
use crate::tolerance::Tolerance;
use crate::vector::{ORIGIN, v3};

fn all(s: &Solid) -> Vec<Triangle> {
    s.triangles().collect()
}

#[test]
fn a_layer_deeper_than_a_ball_is_all_of_the_ball() {
    let options = RingOptions {
        tolerance: Tolerance::new(0.03, 15.0).unwrap(),
        ..RingOptions::default()
    };
    let ball = sphere(2.0, options).unwrap();
    let layer = layer_below(&ball, &all(&ball), 3.0, Tolerance::STANDARD).unwrap();
    assert!((layer.volume() - ball.volume()).abs() < 1e-6);
}

#[test]
fn a_wall_that_no_layer_can_follow_is_refused_with_a_place_on_it() {
    // a leaning cone stands in a plate of 1 mm, and its foot comes out below. The trouble is where
    // it leaves the top
    let leaning = RoundOptions {
        axis: Direction::new(v3(0.5, 0.0, 1.0)).unwrap(),
        ..RoundOptions::default()
    };
    let plate = block(v3(8.0, 8.0, 1.0), BoxPosition::Center(ORIGIN))
        .unwrap()
        .union(&cone(2.0, 0.3, 3.0, leaning).unwrap())
        .unwrap();
    let refused = layer_below(&plate, &all(&plate), 1.4, Tolerance::STANDARD).unwrap_err();
    let LapError::CannotFollow { at } = refused else {
        panic!("{refused:?}");
    };
    // its axis is at x = 0.25 there, and it is less than 2 mm wide around it. The corners are
    // 5.4 mm away and more
    assert!((at.z - 0.5).abs() < 1e-9, "{at:?}");
    assert!((at - v3(0.25, 0.0, 0.5)).len() < 4.0, "{at:?}");
}
