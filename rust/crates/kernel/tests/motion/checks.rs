use std::f64::consts::PI;

use bloodcad_kernel::trig::{acos, asin, cos, hypot, sin_cos};
use bloodcad_kernel::{
    Axis, Direction, Motion, MotionReport, PartMove, RoundOptions, Tolerance, cylinder,
    placement_at, screw_moves, v3,
};

use super::super::*;

#[test]
fn a_thin_post_between_two_sampled_positions_is_hit() {
    // an arm 100 mm long and 0.4 mm wide turns by a full circle past a post of 0.4 mm
    let arm = span((0.0, 100.0), (-0.2, 0.2), (0.0, 5.0));
    let post = around(v3(0.0, -90.0, 0.0), 0.4, 0.4, 20.0);
    // at every whole 15 degrees but 270, the arm is far from the post
    let sweep = against(1.0, 361.0, ("arm", &arm, &[SPIN]), ("post", &post));
    let first = hit(&sweep);
    // the edge of the arm meets the near corner of the post, at 90.2 - 0.4 mm from the axis
    let half = asin(0.2 / hypot(0.2, 90.2));
    let wanted = 270.0 - 2.0 * half * 180.0 / PI;
    assert_near(first.value, wanted, 2e-3);
    assert_eq!(
        (&*first.first, &*first.second, first.gap),
        ("arm", "post", 0.0)
    );
    assert_near(first.place.x, -0.2, 1e-3);
    assert_near(first.place.y, -90.0, 0.3);
    // a slower drive in the other direction meets the other side first
    let twice = PartMove::Turn {
        around: Z_AXIS,
        ratio: 2.0,
    };
    let back = against(180.5, -179.5, ("arm", &arm, &[twice]), ("post", &post));
    assert_near(hit(&back).value * 2.0, 270.0 + (270.0 - wanted), 2e-3);
    // a post beyond the end of the arm is not hit, and the gap is found at the one angle where it
    // is smallest
    let far = around(v3(0.0, -100.4, 0.0), 0.4, 0.4, 20.0);
    let near = closest(
        &against(1.0, 361.0, ("arm", &arm, &[SPIN]), ("post", &far)),
        0.0005,
    );
    // the corner of the arm passes the middle of the flat side
    assert_near(near.gap, 100.2 - hypot(100.0, 0.2), 5e-4);
    assert_near(near.value, 270.0, 0.2);
    assert_near(near.place.y, -100.1, 1e-3);
}

#[test]
fn a_turning_square_finds_the_walls_of_a_round_hole() {
    // the corners are 10 roots of 2 from the axis, wherever it turns, and the wall has the flats of
    // 90 facets
    let key = centered(20.0, 20.0, 4.0);
    let round = RoundOptions {
        centered: true,
        tolerance: Tolerance::new(1.0, 4.0).unwrap(),
        ..RoundOptions::default()
    };
    let hole = cylinder(15.0, 10.0, round).unwrap();
    let wall = centered(60.0, 60.0, 4.0).cut(&hole).unwrap();
    let turning = against(0.0, 90.0, ("key", &key, &[SPIN]), ("wall", &wall));
    let wanted = 15.0 * cos(PI / 90.0) - 200.0f64.sqrt();
    assert_near(closest(&turning, 0.001).gap, wanted, 1e-3);
    // in a square hole the same key turns until its corner meets a flat side at x = 12
    let square = centered(60.0, 60.0, 4.0)
        .cut(&centered(24.0, 24.0, 10.0))
        .unwrap();
    let stuck = against(0.0, 90.0, ("key", &key, &[SPIN]), ("wall", &square));
    // 10 cos a + 10 sin a = 12
    let wanted = 45.0 - acos(1.2 / 2.0f64.sqrt()) * 180.0 / PI;
    assert_near(hit(&stuck).value, wanted, 1e-3);
}

#[test]
fn sliders_and_screws_follow_their_drive() {
    let rail = span((0.0, 20.0), (0.0, 100.0), (0.0, 10.0))
        .cut(&span((4.8, 15.2), (-10.0, 110.0), (5.0, 11.0)))
        .unwrap();
    let shoe = span((5.0, 15.0), (0.0, 20.0), (5.3, 10.3));
    let along = PartMove::Slide {
        along: Direction::Y,
        ratio: 1.0,
    };
    let slide = against(0.0, 80.0, ("shoe", &shoe, &[along]), ("rail", &rail));
    assert_near(closest(&slide, FINE).gap, 0.2, 1e-9);
    slide.check_clearance(0.2 - 1e-9, FINE).unwrap();
    assert_eq!(told(&slide, 0.25), "shoe and rail 0.200");

    // a small block flies through a thin wall along each axis, and the first contact follows from
    // its speed
    for along in [Direction::X, Direction::Y, Direction::Z] {
        let way = along.vector();
        let wall = centered(3.0 - 2.6 * way.x, 3.0 - 2.6 * way.y, 3.0 - 2.6 * way.z);
        for sign in [1.0, -1.0] {
            let fly = PartMove::Slide { along, ratio: sign };
            let wall = shifted(&wall, way * (70.0 * sign));
            let block = centered(1.0, 1.0, 1.0);
            let met = hit(&against(
                0.0,
                100.0,
                ("block", &block, &[fly]),
                ("wall", &wall),
            ));
            assert_near(met.value, 70.0 - 0.5 - 0.2, 2e-4);
            assert_near(met.place.dot(way) * sign, 69.8, 1e-3);
        }
    }

    // a pin at 10 mm from the axis rises by 2 mm for each turn, and meets a shelf 5 mm over it at
    // x = 10 after 2.5 turns
    let rider = around(v3(10.0, 0.0, 0.5), 1.0, 1.0, 1.0);
    let shelf = around(v3(-10.0, 0.0, 6.5), 3.0, 3.0, 1.0);
    let screw = screw_moves(Z_AXIS, 2.0);
    let rising = against(0.0, 1080.0, ("pin", &rider, &screw), ("shelf", &shelf));
    let met = hit(&rising);
    // its corner reaches the shelf from the side: the top is at 1 + 2 turns, and the shelf begins
    // at 6 mm
    assert!(met.value > 885.0 && met.value < 900.0 + 1e-6, "{met:?}");
    assert_near(met.place.z, 6.0, 0.01);
    assert_eq!(told(&rising, 0.0), "pin meets shelf");
}

/// The next number of a fixed series
struct Series(u64);

impl Series {
    fn next(&mut self, low: f64, high: f64) -> f64 {
        self.0 = (self.0 * 48_271) % 2_147_483_647;
        low + (high - low) * self.0 as f64 / 2_147_483_647.0
    }
}

#[test]
fn sampled_positions_never_come_closer_than_the_check_says() {
    let mut dice = Series(7);
    let (mut met, mut passed) = (0, 0);
    for _ in 0..40 {
        let size = v3(
            dice.next(2.0, 9.0),
            dice.next(1.0, 4.0),
            dice.next(1.0, 6.0),
        );
        let a = around(v3(dice.next(4.0, 9.0), 0.0, 0.0), size.x, size.y, size.z);
        let (radius, height) = (dice.next(1.0, 3.0), dice.next(2.0, 6.0));
        let at = v3(dice.next(6.0, 13.0), dice.next(-6.0, 6.0), 0.0);
        let b = rough_pin(radius, height, at, Tolerance::new(0.2, 40.0).unwrap());
        // both parts turn and slide at once, around axes that lean
        let direction =
            Direction::new(v3(dice.next(-1.0, 1.0), dice.next(-1.0, 1.0), 1.5)).unwrap();
        let turn = |through, direction, ratio| PartMove::Turn {
            around: Axis { through, direction },
            ratio,
        };
        let one = [
            turn(
                v3(dice.next(-2.0, 2.0), 0.0, 0.0),
                direction,
                dice.next(-1.0, 1.0),
            ),
            turn(ORIGIN, Direction::Z, dice.next(-4.0, 4.0)),
        ];
        let two = [
            PartMove::Slide {
                along: direction,
                ratio: dice.next(-0.05, 0.05),
            },
            turn(v3(3.0, 3.0, 0.0), Direction::Z, dice.next(-0.5, 0.5)),
        ];
        if gap(&a, &b).is_none_or(|g| g == 0.0) {
            continue;
        }
        let m = Motion::new(0.0, 200.0)
            .and_then(|m| m.with_part("a", a.clone(), &one))
            .and_then(|m| m.with_part("b", b.clone(), &two))
            .unwrap();
        let there = |value: f64| {
            let place = |s: &Solid, moves| s.moved(placement_at(moves, value).unwrap().map());
            gap(&place(&a, &one).unwrap(), &place(&b, &two).unwrap())
        };
        let (last, least) = match m.check(FINE).unwrap() {
            MotionReport::Collides(a) => {
                met += 1;
                // it may only graze the other one
                assert!(there(a.value).is_none_or(|g| g < 1.1e-4), "{a:?}");
                (a.value, 0.0)
            }
            MotionReport::Clear { closest } => {
                let c = closest.unwrap();
                passed += 1;
                let gap = there(c.value).unwrap();
                assert!(gap <= c.gap + 1e-9 && gap >= c.gap - FINE, "{c:?} is {gap}");
                (200.0, c.gap - FINE)
            }
        };
        for k in 0..100 {
            let gap = there(last * f64::from(k) / 100.0).unwrap();
            assert!(gap >= least, "{gap} is less than {least}");
        }
    }
    assert!(met >= 5 && passed >= 5, "{met} met, and {passed} passed");
}

#[test]
fn the_first_gap_is_that_of_parts_that_move_against_each_other_where_the_drive_starts() {
    let bar = centered(10.0, 10.0, 4.0);
    let m = Motion::new(2.0, 8.0)
        .and_then(|m| m.with_part("bar", bar.clone(), &[ALONG_X]))
        .and_then(|m| m.with_part("rider", shifted(&bar, v3(0.0, 11.0, 0.0)), &[ALONG_X]))
        .and_then(|m| m.with_part("wall", shifted(&bar, v3(30.0, 0.0, 0.0)), &[]))
        .unwrap();
    assert_near(m.first_gap("bar", "wall").unwrap().unwrap(), 18.0, 1e-9);
    assert_near(m.first_gap("wall", "bar").unwrap().unwrap(), 18.0, 1e-9);
    assert_eq!(m.first_gap("bar", "rider"), Ok(None));
    let name = "door".to_owned();
    assert_eq!(
        m.first_gap("bar", "door"),
        Err(MotionError::NoSuchPart { name })
    );
}

#[test]
fn parts_that_ride_on_another_one_are_checked_against_it() {
    // the planet turns around its own pin while the carrier takes it around the sun
    let own = Axis {
        through: v3(20.0, 0.0, 0.0),
        direction: Direction::Z,
    };
    let planet = [
        PartMove::Turn {
            around: own,
            ratio: 3.0,
        },
        SPIN,
    ];
    let at = v3(20.0, 0.0, -5.0);
    let bolt = pin(3.0, 10.0, at);
    let wheel = around(v3(20.0, 0.0, 0.0), 12.0, 12.0, 4.0)
        .cut(&pin(3.3, 10.0, at))
        .unwrap();
    let post = v3(0.0, 30.0, -5.0);
    let train = Motion::new(70.0, 110.0)
        .and_then(|m| m.with_part("pin", bolt.clone(), &[SPIN]))
        .and_then(|m| m.with_part("wheel", wheel, &planet))
        .and_then(|m| m.with_part("post", pin(2.0, 10.0, post), &[]))
        .unwrap();
    // a corner of the wheel swings past the post, which follows from the path of that corner alone
    let polar = |radius: f64, angle: f64| {
        let (s, c) = sin_cos(angle);
        v3(radius * c, radius * s, 0.0)
    };
    let least = (0..16_000)
        .map(|k| {
            let carried = (70.0 + f64::from(k) / 400.0) * PI / 180.0;
            let corner = polar(20.0, carried) + polar(72.0f64.sqrt(), 4.0 * carried + PI / 4.0);
            (corner - v3(0.0, 30.0, 0.0)).len() - 2.0
        })
        .fold(9.0, f64::min);
    let near = closest(&train, 0.003);
    assert_eq!((&*near.first, &*near.second), ("wheel", "post"));
    assert!(least > 0.01, "{least}");
    assert_near(near.gap, least, 8e-3);
    // a slightly thicker post is hit, and the thin gap of the pin is never the reason
    let thick = train
        .with_part("thick", pin(2.1, 10.0, post), &[])
        .and_then(|m| m.with_touching("post", "thick", 0.05))
        .unwrap();
    let met = hit(&thick);
    assert_eq!((&*met.first, &*met.second), ("wheel", "thick"));
    assert!(met.value > 80.0 && met.value < 82.8, "{met:?}");
    // nothing moves against anything, so there is no gap to report
    let alone = Motion::new(0.0, 360.0)
        .and_then(|m| m.with_part("pin", bolt, &[SPIN]))
        .and_then(|m| m.with_part("arm", span((0.0, 15.0), (0.0, 4.0), (0.0, 2.0)), &[SPIN]))
        .unwrap();
    assert_eq!(alone.check(FINE), Ok(MotionReport::Clear { closest: None }));
}

#[test]
fn a_motion_that_starts_inside_another_part_says_so() {
    let clear = Ok(MotionReport::Clear { closest: None });
    let cube = centered(10.0, 10.0, 10.0);
    let core = centered(2.0, 2.0, 2.0);
    // no surfaces meet at the start, as one is all inside of the other
    let within = hit(&against(
        0.0,
        1.0,
        ("core", &core, &[ALONG_X]),
        ("block", &cube),
    ));
    assert_eq!(within.value, 0.0);
    assert_near(within.place.len(), 0.0, 1e-9);
    // parts that move together may touch, but not overlap
    let fixed = Motion::new(0.0, 1.0)
        .and_then(|m| m.with_part("block", cube.clone(), &[ALONG_X]))
        .unwrap();
    let lid = shifted(&cube, v3(0.0, 0.0, 10.0));
    let lidded = fixed.clone().with_part("lid", lid.clone(), &[ALONG_X]);
    assert_eq!(lidded.unwrap().check(FINE), clear);
    let filled = fixed.with_part("core", core, &[ALONG_X]).unwrap();
    assert_eq!(hit(&filled).value, 0.0);
    // a ratio of 0 is no move, and an overlap below what the kernel can measure is contact
    let still = PartMove::Slide {
        along: Direction::Y,
        ratio: 0.0,
    };
    for x in [10.0, 10.0 - 1e-5] {
        let beside = shifted(&cube, v3(x, 1.0, 0.0));
        let resting = against(0.0, 1.0, ("lid", &beside, &[still]), ("block", &cube));
        assert_eq!(resting.check(FINE), clear);
    }
    // it slides on the block, which counts as meeting unless it is meant
    let slider = against(0.0, 5.0, ("slider", &lid, &[ALONG_X]), ("block", &cube));
    assert_near(hit(&slider).value, 0.0, 1e-5);
    let meant = slider.with_touching("slider", "block", 0.05).unwrap();
    assert_eq!(meant.check(FINE), clear);
}

#[test]
fn every_pair_that_meets_is_told_with_its_first_time() {
    let rod = span((0.0, 5.0), (0.0, 30.0), (0.0, 5.0));
    let post = |x: f64, y: f64| span((x, x + 1.0), (y, y + 2.0), (0.0, 5.0));
    let m = Motion::new(0.0, 50.0)
        .and_then(|m| m.with_part("rod", rod, &[ALONG_X]))
        .and_then(|m| m.with_part("late", post(40.0, 1.0), &[]))
        .and_then(|m| m.with_part("never", post(20.0, 31.0), &[]))
        .and_then(|m| m.with_part("early", post(15.0, 20.0), &[]))
        .unwrap();
    let all = m.collisions().unwrap();
    let names: Vec<_> = all.iter().map(|a| &*a.second).collect();
    assert_eq!(names, ["late", "early"]);
    assert_near(all[0].value, 35.0, 1e-3);
    assert_near(all[1].value, 10.0, 1e-3);
    assert_eq!(hit(&m).second, "early");
}
