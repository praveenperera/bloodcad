//! Copies of a part, and what a model hears about a count, a spacing or an angle that no copies have

use feruscad::{
    Angle, Direction, Fault, FaultCode, Length, Plane, Point3, Quantity, Result, Row, Solid,
    degrees, mm,
};

fn peg() -> Solid {
    let place = Point3::new(mm(8.0), mm(0.0), mm(0.0));
    Solid::block(mm(1.0), mm(1.0), mm(2.0), place).unwrap()
}

fn row(along: Direction, count: usize, spacing: Length) -> Row {
    Row {
        along,
        count,
        spacing,
    }
}

#[track_caller]
fn fault(made: Result<Solid>, code: FaultCode) -> Fault {
    let fault = made.unwrap_err();
    assert_eq!(fault.code, code, "{fault}");
    fault
}

#[track_caller]
fn assert_size(s: &Solid, wanted: [f64; 3]) {
    let size = s.bounds().size();
    let found = [size.x, size.y, size.z].map(Length::in_mm);
    let is_close = |(a, b): (&f64, &f64)| (a - b).abs() < 1e-9;
    assert!(found.iter().zip(&wanted).all(is_close), "{found:?}");
}

#[test]
fn copies_count_the_solid_itself() {
    let grid = peg().in_grid(
        row(Direction::X, 3, mm(5.0)),
        row(-Direction::Y, 2, mm(4.0)),
    );
    let grid = grid.unwrap();
    assert_eq!(grid.surface_count(), 6);
    assert_size(&grid, [11.0, 5.0, 2.0]);
    let up = peg().in_row(row(Direction::Z, 2, mm(-2.0))).unwrap();
    assert_eq!((up.surface_count(), up.bounds().low().z), (1, mm(-3.0)));

    let ring = peg().in_circle(Direction::Z, 4).unwrap();
    assert_eq!(ring.surface_count(), 4);
    assert_size(&ring, [17.0, 17.0, 2.0]);
    // the last one stands at the angle
    let arc = peg().in_arc(Direction::Z, 3, degrees(90.0)).unwrap();
    assert_eq!(arc.surface_count(), 3);
    assert_size(&arc, [9.0, 9.0, 2.0]);

    let mirror = Plane::facing(Point3::ORIGIN, Direction::X).unwrap();
    let pair = peg().with_mirror(mirror).unwrap();
    assert_eq!(pair.surface_count(), 2);
    assert_size(&pair, [17.0, 1.0, 2.0]);
}

#[test]
fn a_fault_says_what_no_copies_have() {
    let good = row(Direction::Y, 2, mm(5.0));
    let none = row(Direction::X, 0, mm(5.0));
    fault(peg().in_row(none), FaultCode::BadCount);
    fault(peg().in_grid(good, none), FaultCode::BadCount);
    fault(peg().in_circle(Direction::Z, 0), FaultCode::BadCount);
    fault(
        peg().in_arc(Direction::Z, 0, degrees(90.0)),
        FaultCode::BadCount,
    );

    let flat = row(Direction::X, 2, mm(0.0));
    fault(peg().in_row(flat), FaultCode::BadSize);
    let many = row(Direction::X, 1_000_000, mm(1.5));
    fault(peg().in_row(many), FaultCode::TooFine);

    let around = |angle: Angle| peg().in_arc(Direction::Z, 3, angle);
    fault(around(degrees(0.0)), FaultCode::BadAngle);
    for (asked, most) in [(400.0, 360.0), (-361.0, -360.0)] {
        let far = fault(around(degrees(asked)), FaultCode::BadAngle);
        assert_eq!(far.measured, Some(Quantity::from(degrees(asked))));
        assert_eq!(far.required, Some(Quantity::from(degrees(most))));
    }
}
