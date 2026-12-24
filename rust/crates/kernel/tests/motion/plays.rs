use std::f64::consts::PI;

use bloodcad_kernel::trig::{asin, atan2};
use bloodcad_kernel::{Affine, Axis, Direction, MotionError, PartMove, Play, play_of};

use super::super::*;

const fn slide(along: Direction, ratio: f64) -> PartMove {
    PartMove::Slide { along, ratio }
}

fn turn(ratio: f64) -> PartMove {
    PartMove::Turn {
        around: Z_AXIS,
        ratio,
    }
}

#[track_caller]
fn stopped(play: &Play) -> (&str, V3) {
    let stop = play.stop.as_ref().unwrap_or_else(|| panic!("{play:?}"));
    (&stop.part, stop.place)
}

#[test]
fn a_lid_goes_up_freely_and_stops_at_its_box_to_all_sides() {
    // a cup with walls 2 mm thick, and a lid whose plug goes 3 mm into it with 0.3 mm to all sides.
    // It lies on the rim
    let cup = span((0.0, 40.0), (0.0, 30.0), (0.0, 20.0))
        .cut(&span((2.0, 38.0), (2.0, 28.0), (2.0, 30.0)))
        .unwrap();
    let lid = span((0.0, 40.0), (0.0, 30.0), (20.0, 22.0))
        .union(&span((2.3, 37.7), (2.3, 27.7), (17.0, 21.0)))
        .unwrap();
    let go = |lid: &Solid, going| play_of(lid, &[("cup", &cup)], going).unwrap();
    let up = go(&lid, slide(Direction::Z, 1.0));
    assert_eq!(up.stop, None);
    assert_near(up.travel, 3.0, 1e-9);
    // it lies on the cup, so it cannot go down
    let down = go(&lid, slide(Direction::Z, -2.0));
    assert_eq!((stopped(&down).0, down.travel), ("cup", 0.0));
    // to the side it slides on the rim, until the plug meets the wall
    let side = go(&lid, slide(Direction::X, 1.0));
    let (_, wall) = stopped(&side);
    assert_near(side.travel, 0.3, 0.002);
    assert!(wall.x > 37.9 && wall.z < 20.0, "{wall:?}");
    // lifted by 0.5 mm, it touches nothing and the way is exact
    let lifted = shifted(&lid, v3(0.0, 0.0, 0.5));
    let loose = go(&lifted, slide(Direction::X, 1.0));
    stopped(&loose);
    assert_near(loose.travel, 0.3, 1e-3);
    assert_near(go(&lifted, slide(Direction::Z, -1.0)).travel, 0.5, 1e-3);
}

#[test]
fn a_turn_stops_at_the_nearest_part_or_goes_all_around() {
    let arm = span((2.0, 20.0), (-1.0, 1.0), (0.0, 2.0));
    // two posts at 90 and at 200 degrees
    let far = span((-20.0, -10.0), (-7.0, -4.0), (0.0, 5.0));
    let near = span((-1.0, 1.0), (10.0, 14.0), (0.0, 5.0));
    let posts = [("far", &far), ("near", &near)];
    let ahead = play_of(&arm, &posts, turn(5.0)).unwrap();
    // the side of the arm meets the near corner of the post. Both are 1 mm off the middle, and the
    // corner is sqrt(101) away
    let (name, place) = stopped(&ahead);
    assert_eq!(name, "near");
    assert_near(ahead.travel, 78.579, 0.01);
    assert_near(place.y, 10.0, 0.05);
    let back = play_of(&arm, &posts, turn(-1.0)).unwrap();
    assert_eq!(stopped(&back).0, "far");
    assert!(back.travel > 130.0 && back.travel < 160.0, "{back:?}");
    let above = span((-20.0, 20.0), (-20.0, 20.0), (3.0, 5.0));
    let free = play_of(&arm, &[("above", &above)], turn(1.0)).unwrap();
    assert_eq!((free.stop, free.travel), (None, 360.0));
    // nobody else is there
    let alone = play_of(&arm, &[], slide(Direction::X, 1.0)).unwrap();
    assert_eq!((alone.stop, alone.travel), (None, 0.0));
    for ratio in [0.0, f64::NAN, 1e9] {
        assert_eq!(
            play_of(&arm, &posts, turn(ratio)),
            Err(MotionError::BadRatio)
        );
    }
}

#[test]
fn a_part_that_pushes_from_the_start_goes_nowhere() {
    let bar = span((0.0, 10.0), (0.0, 1.0), (0.0, 1.0));
    let wall = span((0.0, 10.0), (1.0, 2.0), (0.0, 1.0));
    let go = |going| play_of(&bar, &[("wall", &wall)], going).unwrap();
    assert_eq!(go(turn(1.0)).travel, 0.0);
    assert_eq!(go(slide(Direction::Y, 1.0)).travel, 0.0);
    assert_eq!(go(slide(Direction::Y, -1.0)).stop, None);
    // a bar on a table meets a post after some degrees. Its near side is 1 mm off the axis there,
    // and the post 3 mm
    let table = span((-20.0, 20.0), (-20.0, 20.0), (-1.0, 0.0))
        .union(&span((8.0, 9.0), (3.0, 5.0), (-0.5, 3.0)))
        .unwrap();
    let turned = play_of(&bar, &[("table", &table)], turn(1.0)).unwrap();
    let wanted = (atan2(3.0, 9.0) - asin(1.0 / 90.0f64.sqrt())) * 180.0 / PI;
    stopped(&turned);
    assert_near(turned.travel, wanted, 0.02);
}

#[test]
fn a_post_stops_a_slider_however_little_that_shares_with_its_floor() {
    let slider = span((0.0, 60.0), (0.0, 60.0), (0.0, 5.0));
    for deep in [0.0, 0.00002, 0.0005, 0.01, 0.018] {
        let floor = span((0.0, 200.0), (0.0, 60.0), (-5.0, deep))
            .union(&span((70.0, 72.0), (29.0, 31.0), (-1.0, 3.0)))
            .unwrap();
        let run = play_of(&slider, &[("floor", &floor)], slide(Direction::X, 1.0)).unwrap();
        let (_, place) = stopped(&run);
        assert_near(run.travel, 10.0, 0.02);
        assert_near(place.x, 70.0, 0.05);
        assert_near(place.y, 30.0, 1.1);
    }
}

#[test]
fn a_neighbor_in_line_with_the_first_one_is_no_stop_and_a_step_up_to_it_is() {
    let slider = span((0.0, 20.0), (0.0, 20.0), (0.0, 5.0));
    let first = span((0.0, 50.0), (0.0, 20.0), (-5.0, 0.0));
    for (high, wanted) in [(0.0, 100.0), (0.5, 30.0)] {
        let second = span((50.0, 100.0), (0.0, 20.0), (-5.0, high));
        let rails = [("rail-a", &first), ("rail-b", &second)];
        let run = play_of(&slider, &rails, slide(Direction::X, 1.0)).unwrap();
        assert_eq!(run.stop.is_none(), high == 0.0);
        assert_near(run.travel, wanted, 0.001);
    }
}

#[test]
fn a_knob_that_fills_its_hole_turns_up_to_a_post() {
    let knob = pin(10.0, 10.0, ORIGIN)
        .union(&span((8.0, 20.0), (-1.5, 1.5), (8.0, 10.0)))
        .unwrap();
    let plate = span((-25.0, 25.0), (-25.0, 25.0), (0.0, 7.0))
        .cut(&pin(10.0, 20.0, v3(0.0, 0.0, -5.0)))
        .unwrap();
    // the post begins 11 mm out and 1.5 mm to the side, so its corner is as far off the axis line
    // as the side of the arm
    let post = span((-1.5, 1.5), (11.0, 14.0), (5.0, 12.0))
        .moved(Affine::turn(-60.0, Z_AXIS))
        .unwrap();
    let plate = plate.union(&post).unwrap();
    let run = play_of(&knob, &[("plate", &plate)], turn(1.0)).unwrap();
    let out = (1.5f64 * 1.5 + 121.0).sqrt();
    let wanted = 30.0 - 2.0 * asin(1.5 / out) * 180.0 / PI;
    let (_, place) = stopped(&run);
    assert_near(run.travel, wanted, 0.01);
    assert_near(place.len(), (out * out + 90.25).sqrt(), 0.2);
}

#[test]
fn the_nearest_of_two_stops_counts_whichever_is_named_first() {
    let slider = span((0.0, 20.0), (0.0, 20.0), (0.0, 5.0));
    let near = span((29.99, 32.0), (0.0, 5.0), (0.0, 5.0));
    let far = span((30.0, 32.0), (10.0, 15.0), (0.0, 5.0));
    for others in [
        [("near", &near), ("far", &far)],
        [("far", &far), ("near", &near)],
    ] {
        let run = play_of(&slider, &others, slide(Direction::X, 1.0)).unwrap();
        assert_eq!(stopped(&run).0, "near");
        assert_near(run.travel, 9.99, 0.001);
    }
}

#[test]
fn a_turn_around_an_axis_elsewhere_is_measured_in_degrees_too() {
    let around = Axis {
        through: v3(5.0, 0.0, 0.0),
        direction: Direction::Y,
    };
    // a flap of 10 mm on a hinge at x = 5 falls onto a floor 5 mm below, 30 degrees down
    let flap = span((5.0, 15.0), (0.0, 4.0), (0.0, 1.0));
    let floor = span((-20.0, 30.0), (-10.0, 10.0), (-8.0, -5.0));
    let down = PartMove::Turn { around, ratio: 1.0 };
    let fall = play_of(&flap, &[("floor", &floor)], down).unwrap();
    assert_near(fall.travel, 30.0, 0.001);
}
