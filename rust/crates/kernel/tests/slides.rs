//! How far a solid slides until another one stops it, and how wide a ball fits into a solid

use std::f64::consts::SQRT_2;

use feruscad_kernel::{
    Affine, BallOver, BoxPosition, Direction, PressedCorners, ShapeErrorKind, Slide, SlideError,
    Solid, V3, block, v3,
};

/// A box between two places along each axis
fn rest((x0, x1): (f64, f64), (y0, y1): (f64, f64), (z0, z1): (f64, f64)) -> Solid {
    let size = v3(x1 - x0, y1 - y0, z1 - z0);
    let center = v3((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0);
    block(size, BoxPosition::Center(center)).unwrap()
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[track_caller]
fn stop(s: &Solid, other: &Solid, along: Direction) -> (f64, V3) {
    match s.slide_to(other, along).unwrap() {
        Slide::Stops { travel, place } => (travel, place),
        Slide::Free { travel } => panic!("nothing stops it on {travel} mm"),
    }
}

#[track_caller]
fn free(s: &Solid, other: &Solid, along: Direction) -> f64 {
    match s.slide_to(other, along).unwrap() {
        Slide::Free { travel } => travel,
        Slide::Stops { travel, place } => panic!("it stops after {travel} mm at {place:?}"),
    }
}

#[test]
fn a_lid_goes_up_freely_and_stops_at_its_box_to_all_sides() {
    // a cup with walls 2 mm thick, and a lid whose plug goes 3 mm into it with 0.3 mm to all sides.
    // It lies on the rim
    let cup = rest((0.0, 40.0), (0.0, 30.0), (0.0, 20.0))
        .cut(&rest((2.0, 38.0), (2.0, 28.0), (2.0, 30.0)))
        .unwrap();
    let lid = rest((0.0, 40.0), (0.0, 30.0), (20.0, 22.0))
        .union(&rest((2.3, 37.7), (2.3, 27.7), (17.0, 21.0)))
        .unwrap();
    assert_near(free(&lid, &cup, Direction::Z), 3.0, 1e-9);
    // it lies on the cup, so it cannot go down
    assert_eq!(stop(&lid, &cup, Direction::Z.reversed()).0, 0.0);
    // to the side it slides on the rim, until the plug meets the wall
    for (along, wall) in [
        (Direction::X, v3(38.0, 15.0, 18.5)),
        (Direction::X.reversed(), v3(2.0, 15.0, 18.5)),
        (Direction::Y, v3(20.0, 28.0, 18.5)),
        (Direction::Y.reversed(), v3(20.0, 2.0, 18.5)),
    ] {
        let (travel, place) = stop(&lid, &cup, along);
        assert_near(travel, 0.3, 0.002);
        assert_near((place - wall).dot(along.vector()), 0.0, 0.1);
        assert!(place.z < 20.0, "{place:?}");
    }
    // lifted by 0.5 mm, it touches nothing and the way is exact
    let lifted = lid.moved(Affine::shift(v3(0.0, 0.0, 0.5))).unwrap();
    assert_near(stop(&lifted, &cup, Direction::X).0, 0.3, 1e-3);
    assert_near(stop(&lifted, &cup, Direction::Z.reversed()).0, 0.5, 1e-3);
}

#[test]
fn a_part_that_pushes_from_the_start_goes_nowhere() {
    let bar = rest((0.0, 10.0), (0.0, 1.0), (0.0, 1.0));
    let wall = rest((0.0, 10.0), (1.0, 2.0), (0.0, 1.0));
    assert_eq!(stop(&bar, &wall, Direction::Y).0, 0.0);
    // the wall is behind it
    assert_eq!(free(&bar, &wall, Direction::Y.reversed()), 0.0);
}

#[test]
fn a_post_stops_a_slider_however_little_that_shares_with_its_floor() {
    let slider = rest((0.0, 60.0), (0.0, 60.0), (0.0, 5.0));
    for deep in [0.0, 0.00002, 0.0005, 0.01, 0.018] {
        let floor = rest((0.0, 200.0), (0.0, 60.0), (-5.0, deep))
            .union(&rest((70.0, 72.0), (29.0, 31.0), (-1.0, 3.0)))
            .unwrap();
        let (travel, place) = stop(&slider, &floor, Direction::X);
        assert_near(travel, 10.0, 0.02);
        assert_near(place.x, 70.0, 0.05);
        assert_near(place.y, 30.0, 1.1);
    }
}

#[test]
fn a_neighbor_in_line_with_the_floor_is_no_stop_and_a_step_up_to_it_is() {
    let slider = rest((0.0, 20.0), (0.0, 20.0), (0.0, 5.0));
    let first = rest((0.0, 50.0), (0.0, 20.0), (-5.0, 0.0));
    assert_near(free(&slider, &first, Direction::X), 50.0, 0.001);
    let level = rest((50.0, 100.0), (0.0, 20.0), (-5.0, 0.0));
    assert_near(free(&slider, &level, Direction::X), 100.0, 0.001);
    let step = rest((50.0, 100.0), (0.0, 20.0), (-5.0, 0.5));
    assert_near(stop(&slider, &step, Direction::X).0, 30.0, 0.001);
}

#[test]
fn a_stop_is_found_wherever_it_is_across_the_way() {
    let slider = rest((0.0, 20.0), (0.0, 20.0), (0.0, 5.0));
    let near_one = rest((29.99, 32.0), (0.0, 5.0), (0.0, 5.0));
    let far_one = rest((30.0, 32.0), (10.0, 15.0), (0.0, 5.0));
    assert_near(stop(&slider, &near_one, Direction::X).0, 9.99, 0.001);
    assert_near(stop(&slider, &far_one, Direction::X).0, 10.0, 0.001);
    // beside the way
    let beside = rest((30.0, 32.0), (20.5, 25.0), (0.0, 5.0));
    assert_near(free(&slider, &beside, Direction::X), 32.0, 1e-9);
}

#[test]
fn a_way_out_of_the_reach_of_the_kernel_is_refused() {
    let slider = rest((-900_000.0, -899_990.0), (0.0, 10.0), (0.0, 10.0));
    let other = rest((900_000.0, 900_010.0), (0.0, 10.0), (0.0, 10.0));
    assert_eq!(
        slider.slide_to(&other, Direction::X),
        Err(SlideError::OutOfReach)
    );
    let nothing = SlideError::Shape(ShapeErrorKind::Nothing.into());
    assert_eq!(
        nothing.to_string(),
        feruscad_kernel::ShapeError::from(ShapeErrorKind::Nothing).to_string()
    );
}

#[test]
fn the_widest_ball_is_as_wide_as_a_wall_and_stays_inside() {
    let sheet = rest((0.0, 30.0), (0.0, 20.0), (0.0, 0.4));
    let step = sheet
        .union(&rest((0.0, 3.0), (0.0, 20.0), (0.0, 1.0)))
        .unwrap();
    let thin = sheet.widest_ball(0.0, f64::INFINITY).unwrap();
    assert_near(thin.radius, 0.2, 1e-6);
    assert_near(thin.center.z, 0.2, 1e-6);
    // a small thick place counts, however large the thin one is
    let thick = step.widest_ball(0.0, f64::INFINITY).unwrap();
    assert!(thick.radius > 0.45 && thick.center.x < 3.0, "{thick:?}");
    assert_eq!(step.widest_ball(0.6, f64::INFINITY), None);
    assert_near(step.widest_ball(0.0, 0.3).unwrap().radius, 0.3, 1e-6);
}

/// What two solids share, after a proof that a ball of this radius fits into both of them
#[track_caller]
fn shared_around(a: &Solid, b: &Solid, middle: V3, radius: f64) -> Solid {
    for s in [a, b] {
        assert!(s.contains(middle), "{middle:?}");
        let away = (s.nearest(middle).unwrap() - middle).len();
        assert!(away > radius - 1e-6, "{away} instead of {radius}");
    }
    a.intersect(b).unwrap()
}

fn told(shared: &Solid) -> f64 {
    shared.widest_ball(0.0, f64::INFINITY).unwrap().radius
}

/// Proves that the widest ball inside has this radius
#[track_caller]
fn assert_widest(shared: &Solid, radius: f64) {
    let over = |r: f64| shared.ball_over(r, PressedCorners::Count).unwrap();
    let found = over(radius - 1e-5);
    assert!(matches!(found, BallOver::Found(_)), "{radius}: {found:?}");
    let found = over(radius + 1e-5);
    let is_proven = matches!(found, BallOver::Nowhere { most } if most < radius + 2e-5);
    assert!(is_proven, "{radius}: {found:?}");
}

/// How much wider than the skin of two walls a ball is in the corner where they meet
const TWO_WALLS: f64 = 2.0 * SQRT_2 / (1.0 + SQRT_2);

#[test]
fn corners_between_pressed_walls_are_left_out() {
    let three_walls = 2.0 * 3.0_f64.sqrt() / (1.0 + 3.0_f64.sqrt());
    let block = rest((-20.0, 20.0), (-20.0, 20.0), (0.0, 12.0));
    for skin in [0.1, 0.5] {
        let wide = (-10.0 - skin, 10.0 + skin);
        // a hole that goes through, and one with a floor that is pressed too
        for (floor, peg, times) in [(-1.0, 0.0, TWO_WALLS), (2.0, 2.0 - skin, three_walls)] {
            let hole = block
                .cut(&rest((-10.0, 10.0), (-10.0, 10.0), (floor, 13.0)))
                .unwrap();
            let peg = rest(wide, wide, (peg, 12.0));
            let radius = times * skin / 2.0;
            let aside = 10.0 + skin - radius;
            let up = if floor > 0.0 {
                2.0 - skin + radius
            } else {
                6.0
            };
            let shared = shared_around(&hole, &peg, v3(aside, aside, up), radius);
            assert_near(2.0 * told(&shared), skin, 1e-6);
        }
    }
}

#[test]
fn a_block_that_leans_is_told_as_deep_as_its_corner() {
    let ground = rest((-10.0, 10.0), (-10.0, 10.0), (-20.0, 0.0));
    for (x, y, deep) in [(0.75, 0.35, 0.05), (3.0, 2.0, 0.2)] {
        let lean = Affine::turn_x(x).then(Affine::turn_y(y));
        let block = rest((-5.0, 5.0), (-5.0, 5.0), (0.0, 5.0));
        let (up_x, up_y, up_z) = (
            lean.vector(v3(1.0, 0.0, 0.0)).z,
            lean.vector(v3(0.0, 1.0, 0.0)).z,
            lean.vector(v3(0.0, 0.0, 1.0)).z,
        );
        // the ball that touches the three faces at the lowest corner and the top of the ground
        let radius = deep / (1.0 + up_x.abs() + up_y.abs() + up_z);
        let inside = v3(
            (radius - 5.0) * up_x.signum(),
            (radius - 5.0) * up_y.signum(),
            radius,
        );
        let low = lean
            .point(v3(-5.0 * up_x.signum(), -5.0 * up_y.signum(), 0.0))
            .z;
        let set_down = lean.then(Affine::shift(v3(0.0, 0.0, -deep - low)));
        let block = block.moved(set_down).unwrap();
        let shared = shared_around(&ground, &block, set_down.point(inside), radius);
        assert_widest(&shared, radius);
    }
}

#[test]
fn a_tapered_peg_is_told_as_deep_as_its_wide_end() {
    // it fits at the bottom and is 0.5 mm too wide on each side at the top
    let hole = rest((-20.0, 20.0), (-20.0, 20.0), (0.0, 5.0))
        .cut(&rest((-10.0, 10.0), (-10.0, 10.0), (-1.0, 6.0)))
        .unwrap();
    let corners = |half: f64, z: f64| {
        [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)].map(|(x, y)| v3(x * half, y * half, z))
    };
    let peg = Solid::hull_of_points(&[corners(10.0, 0.0), corners(10.5, 5.0)].concat()).unwrap();
    // the ball that touches both leaning sides, the edge of the hole and the top
    let radius = 0.5 / (0.1 + 1.01_f64.sqrt() + SQRT_2 / 2.0);
    let aside = 10.0 + radius / SQRT_2;
    let shared = shared_around(&hole, &peg, v3(aside, aside, 5.0 - radius), radius);
    assert_widest(&shared, radius);
}

#[test]
fn a_thin_wall_stops_a_thin_plate_between_two_looks() {
    // a plate stands on a long rail, with a wall across the way
    for (plate, wall, way) in [
        (0.05, 0.05, 97.0),
        (0.03, 1.0, 433.3),
        (0.8, 0.03, 433.3),
        (0.021, 0.021, 31.7),
    ] {
        let part = rest((0.0, plate), (-5.0, 5.0), (0.0, 10.0));
        let rail = rest((-5.0, way + 30.0), (-8.0, 8.0), (-3.0, 0.0));
        let whole = rest((way, way + wall), (-8.0, 8.0), (-2.0, 14.0));
        let along = Direction::X;
        let (travel, place) = stop(&part, &rail.union(&whole).unwrap(), along);
        assert_near(travel, way - plate, 0.02);
        assert_near(place.x, way, 0.05);
        // through a window in the wall it goes on
        let window = rest((way - 1.0, way + 2.0), (-6.0, 6.0), (-1.0, 11.0));
        let open = rail.union(&whole.cut(&window).unwrap()).unwrap();
        assert_near(free(&part, &open, along), way + 30.0, 1e-6);
        // a wall that leans, and so meets the plate at one side first
        let turned = |s: &Solid| s.moved(Affine::turn_z(20.0)).unwrap();
        let leaning = rest((way, way + wall), (-30.0, 30.0), (-2.0, 14.0));
        let leaning = leaning
            .moved(Affine::shift(v3(-way, 0.0, 0.0)).then(Affine::turn_z(20.0)))
            .and_then(|s| s.moved(Affine::shift(v3(way, 0.0, 0.0))))
            .unwrap();
        let (travel, _) = stop(&part, &rail.union(&leaning).unwrap(), along);
        // the tangent of 20 degrees is 0.364
        assert_near(travel, way - plate - 5.0 * 0.364, 0.12);
        // the way does not have to be along an axis
        let along = Direction::new(Affine::turn_z(20.0).vector(v3(1.0, 0.0, 0.0))).unwrap();
        let (travel, _) = stop(&turned(&part), &turned(&rail.union(&whole).unwrap()), along);
        assert_near(travel, way - plate, 0.02);
    }
}

#[test]
fn a_narrow_ledge_stops_a_lid_where_the_two_meet() {
    // the lid covers so much of a ledge that is 3 mm wide, and the rest of it is in the air
    let ledge = rest((0.0, 3.0), (0.0, 20.0), (0.0, 9.5));
    let cup = rest((0.0, 40.0), (0.0, 30.0), (0.0, 20.0))
        .cut(&rest((2.0, 38.0), (2.0, 28.0), (9.5, 30.0)))
        .unwrap()
        .cut(&rest((5.0, 35.0), (5.0, 25.0), (2.0, 30.0)))
        .unwrap();
    let down = Direction::Z.reversed();
    for cover in [0.022, 0.03, 0.05, 0.08, 0.3, 1.0] {
        // the search looks at places all along the way, and one of them may lie less behind where
        // the two meet than the 0.02 mm that stop a part
        for above in (0..200).map(|k| 2.4 + 0.0017 * f64::from(k)) {
            let low = 9.5 + above;
            let lid = rest((3.0 - cover, 23.0), (-1.0, 21.0), (low, low + 2.0));
            let plug = rest((5.0 - cover, 34.0), (6.0, 24.0), (low, low + 2.0));
            for (part, under) in [(&lid, &ledge), (&plug, &cup)] {
                let (travel, place) = stop(part, under, down);
                assert!(
                    (travel - above).abs() <= 1e-3 && (place.z - 9.5).abs() <= 1e-3,
                    "{cover} mm of it stop after {travel} of {above} mm, at {place:?}"
                );
            }
        }
    }
}
