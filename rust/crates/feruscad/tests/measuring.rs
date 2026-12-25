//! What a model hears when it weighs, measures or unrolls a solid

use feruscad::{
    Axis, Balance, Density, Dimension, Direction, Drawing, Fault, FaultCode, FaultPlace, Length,
    Loop, Mass, Move, Part, Point2, Point3, Quantity, Requirement, Result, Solid, Surface, Typed,
    degrees, faces, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A block from the origin
fn block(x: f64, y: f64, z: f64) -> Solid {
    let middle = at(x / 2.0, y / 2.0, z / 2.0);
    Solid::block(mm(x), mm(y), mm(z), middle).unwrap()
}

#[track_caller]
fn fault<T: std::fmt::Debug>(made: Result<T>, code: FaultCode) -> Fault {
    let fault = made.unwrap_err();
    assert_eq!(fault.code, code, "{fault}");
    fault
}

#[track_caller]
fn assert_near(found: Point3, wanted: Point3, slack: f64) {
    let gap = found.distance_to(wanted);
    assert!(gap <= mm(slack), "{found} is not {wanted}");
}

#[test]
fn a_part_of_two_materials_balances_as_one() {
    let (steel, plastic) = (Density::grams_per_cm3(7.8), Density::grams_per_cm3(1.3));
    let foot = block(20.0, 10.0, 10.0).balance(steel).unwrap();
    assert!((foot.mass() - Mass::grams(15.6)).abs() < Mass::grams(1e-9));
    // six times lighter, so its middle pulls six times less for each volume
    let arm = block(20.0, 10.0, 10.0).moved(at(20.0, 0.0, 0.0)).unwrap();
    let arm = arm.balance(plastic).unwrap();
    let both = Balance::together(&[foot, arm]).unwrap();
    assert!((both.mass() - Mass::grams(18.2)).abs() < Mass::grams(1e-9));
    assert_near(both.center(), at((6.0 * 10.0 + 30.0) / 7.0, 5.0, 5.0), 1e-9);
    // m (a² + b²) / 12 around its middle, and m d² more around an axis 10 mm away
    let axis = Axis {
        through: at(0.0, 5.0, 0.0),
        direction: Direction::Z,
    };
    let turn = foot.inertia_around(axis);
    let wanted = foot.mass().stored() * (500.0 / 12.0 + 100.0);
    assert_eq!(
        turn.dimension,
        Dimension::MASS.times(Dimension::AREA).unwrap()
    );
    assert!((turn.value - wanted).abs() < 1e-12 * wanted, "{turn}");
    fault(Balance::together(&[]), FaultCode::EmptyList);
}

#[test]
fn a_density_that_no_material_has_is_refused() {
    let part = block(10.0, 10.0, 10.0);
    let foot = Part::new("foot", &part).unwrap();
    for bad in [0.0, -1.0, 100.1, f64::NAN, f64::INFINITY] {
        let density = Density::grams_per_cm3(bad);
        fault(part.balance(density), FaultCode::OutOfRange);
        fault(part.mass(density), FaultCode::OutOfRange);
        let limit = Requirement::mass_at_most(&foot, Mass::grams(5.0), density);
        let refused = limit.unwrap_err();
        assert_eq!(refused.code, FaultCode::OutOfRange, "{bad}");
        assert_eq!(refused.subject, "part foot, density");
    }
    let heaviest = part.balance(Density::grams_per_cm3(100.0)).unwrap();
    assert!((heaviest.mass() - Mass::grams(100.0)).abs() < Mass::grams(1e-9));
}

#[test]
fn the_main_box_of_a_turned_part_has_its_own_sizes() {
    let (angle, place) = (degrees(30.0), at(3.0, -4.0, 5.0));
    let part = block(40.0, 12.0, 5.0)
        .moved(Move::turn(angle, Direction::Z))
        .unwrap()
        .moved(place)
        .unwrap();
    let b = part.main_box();
    for (found, wanted) in b.size.into_iter().zip([40.0, 12.0, 5.0]) {
        assert!((found - mm(wanted)).abs() < mm(1e-9), "{found}");
    }
    let middle = block(40.0, 12.0, 5.0)
        .moved(Move::turn(angle, Direction::Z))
        .unwrap()
        .centroid();
    assert_near(b.center, middle + place, 1e-9);
    // the box around it as it lies is larger
    assert!(part.bounds().size().x < mm(41.0) && part.bounds().size().y > mm(30.0));
}

#[test]
fn the_nearest_place_lies_on_the_surface() {
    let part = block(10.0, 10.0, 10.0);
    let near = part.nearest_to(at(15.0, 4.0, 20.0)).unwrap();
    assert_eq!(near, at(10.0, 4.0, 10.0));
    // from inside too
    assert_eq!(
        part.nearest_to(at(5.0, 5.0, 1.0)).unwrap(),
        at(5.0, 5.0, 0.0)
    );
    for bad in [f64::NAN, f64::INFINITY, 1e12] {
        fault(part.nearest_to(at(bad, 0.0, 0.0)), FaultCode::OutOfRange);
    }
}

#[test]
fn a_drawing_on_a_round_wall_keeps_its_lengths() {
    let radius = 6.0;
    let post = Solid::cylinder(mm(radius), mm(20.0), Point3::ORIGIN).unwrap();
    let wall = post.unrolled_at(at(6.0, 0.0, 8.0), Direction::Z).unwrap();
    let turn = wall.turn_length().unwrap();
    assert!((turn - mm(std::f64::consts::TAU * radius)).abs() < mm(1e-9));
    let b = wall.outline().bounds();
    assert!((b.low().y - mm(-8.0)).abs() < mm(1e-9) && (b.high().y - mm(12.0)).abs() < mm(1e-9));
    // a quarter turn to the right as seen from outside, 1 mm over the surface
    let quarter = Point2::new(turn / 4.0, mm(2.0));
    let place = wall.place(quarter, mm(1.0));
    assert_near(place, at(0.0, 7.0, 10.0), 1e-9);
    assert!(wall.point(place).distance_to(quarter) < mm(1e-9));
    let square = Loop::polygon(&[
        Point2::ORIGIN,
        Point2::new(mm(1.0), mm(0.0)),
        Point2::new(mm(1.0), mm(1.0)),
        Point2::new(mm(0.0), mm(1.0)),
    ]);
    let cover = wall
        .fitted(&Drawing::from(square.unwrap()))
        .unwrap()
        .bounds();
    assert!(cover.low().distance_to(b.low()) < mm(1e-9));
    assert!(cover.high().distance_to(b.high()) < mm(1e-9));
}

#[test]
fn a_place_that_nothing_unrolls_from_says_what_to_change() {
    let part = block(10.0, 10.0, 10.0);
    let off = part.unrolled_at(at(5.0, 5.0, 12.0), Direction::Y);
    let off = fault(off, FaultCode::NotFound);
    assert_eq!(off.place, Some(FaultPlace::Space(at(5.0, 5.0, 12.0))));
    let (found, needed): (Quantity, Quantity) = (Length::mm(2.0).into(), Length::mm(0.1).into());
    assert_eq!((off.measured, off.required), (Some(found), Some(needed)));
    assert!(off.to_string().contains(&at(5.0, 5.0, 10.0).to_string()));

    let rim = part.unrolled_at(at(5.0, 0.0, 10.0), Direction::X);
    fault(rim, FaultCode::Several);
    let out = part.unrolled_at(at(5.0, 5.0, 10.0), Direction::Z);
    fault(out, FaultCode::ParallelDirections);
    let ball = Solid::sphere(mm(5.0), Point3::ORIGIN).unwrap();
    let top = ball.find_face(&faces()).unwrap();
    assert!(matches!(top.surface(), Surface::Sphere { .. }));
    let bulge = ball.unrolled_at(at(5.0, 0.0, 0.0), Direction::Z);
    fault(bulge, FaultCode::CannotUnroll);
    let far = part.unrolled_at(at(f64::NAN, 0.0, 0.0), Direction::Y);
    fault(far, FaultCode::OutOfRange);
}
