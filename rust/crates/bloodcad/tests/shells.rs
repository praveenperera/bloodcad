//! How a model makes walls and moves faces, and what it hears when that does not work

use std::f64::consts::PI;
use std::fmt::Write;

use bloodcad::{
    Direction, Drawing, FaceName, FaultCode, FaultPlace, FileUnit, Length, Loop, MeshFile, Order,
    Plane, Point2, Point3, Solid, WallWay, degrees, faces, mm, polar,
};

fn block(x: f64, y: f64, z: f64) -> Solid {
    let made = Solid::block(mm(x), mm(y), mm(z), Point3::ORIGIN).unwrap();
    made.named("block").unwrap()
}

#[track_caller]
fn assert_volume(s: &Solid, wanted: f64, slack: f64) {
    let found = s.volume().in_mm3();
    assert!((found - wanted).abs() < slack, "{found} and not {wanted}");
}

#[test]
fn walls_and_plates_have_the_volume_that_their_sizes_say() {
    let s = block(20.0, 10.0, 8.0);
    let top = s.named_faces(&FaceName::feature("block").end()).unwrap();
    assert_volume(
        &s.shell(&top, mm(1.0)).unwrap(),
        1600.0 - 18.0 * 8.0 * 7.0,
        1e-6,
    );
    assert_volume(&s.hollow(mm(1.0)).unwrap(), 1600.0 - 18.0 * 8.0 * 6.0, 1e-6);
    let round = 2.0 * (20.0 + 10.0) + 4.0 * 8.0;
    // four sides and the floor, with a quarter of a rod at 8 edges and of a ball at 4 corners
    let around =
        2.0 * (20.0 + 10.0) * 8.0 + 20.0 * 10.0 + round * PI / 4.0 + 4.0 / 8.0 * 4.0 / 3.0 * PI;
    assert_volume(&s.shell_around(&top, mm(1.0)).unwrap(), around, 0.3);
    assert_volume(&s.offset(mm(-1.0)).unwrap(), 18.0 * 8.0 * 6.0, 1e-6);
    assert_volume(&s.thicken(&top, mm(3.0)).unwrap(), 600.0, 1e-6);
    assert_volume(&s.thicken(&top, mm(-3.0)).unwrap(), 600.0, 1e-6);
    assert_volume(&s.move_faces(&top, mm(2.0)).unwrap(), 2000.0, 1e-6);
    let more = s.move_all_faces(&top, mm(2.0), mm(1.0)).unwrap();
    assert_volume(&more, 22.0 * 12.0 * 11.0, 1e-6);
    // the faces keep their names
    let tray = s.shell(&top, mm(1.0)).unwrap();
    assert!(
        tray.named_faces(&FaceName::feature("block").start())
            .is_ok()
    );
}

#[test]
fn a_wall_without_room_is_refused() {
    let s = block(20.0, 10.0, 8.0);
    let top = s.find_faces(&faces().facing(Direction::Z)).unwrap();
    for made in [
        s.shell(&top, mm(5.0)),
        s.hollow(mm(4.0)),
        s.offset(mm(-4.0)),
        s.move_faces(&top, mm(-8.0)),
    ] {
        assert_eq!(made.unwrap_err().code, FaultCode::NoWallRoom);
    }
    assert_eq!(s.hollow(Length::ZERO).unwrap_err().code, FaultCode::BadSize);
    let all = s.find_faces(&faces()).unwrap();
    let fault = s.shell(&all, mm(1.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::EmptyList);
    let other = block(5.0, 5.0, 5.0);
    let fault = other.shell(&top, mm(1.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::WrongSolid);
}

/// A pipe from round to oval as other programs write it, with 12 long pairs of facets
fn jagged_pipe() -> Solid {
    let mut text = String::from("v 0 0 0\nv 0 0 40\n");
    for i in 0..12 {
        let at = polar(mm(1.0), degrees(30.0 * f64::from(i)));
        let (x, y) = (at.x.in_mm(), at.y.in_mm());
        writeln!(
            text,
            "v {} {} 0\nv {} {} 40",
            12.0 * x,
            12.0 * y,
            7.0 * x,
            22.0 * y
        )
        .unwrap();
    }
    for i in 0..12 {
        let (a, b) = (3 + 2 * i, 3 + 2 * ((i + 1) % 12));
        let (over, next) = (a + 1, b + 1);
        writeln!(text, "f 1 {b} {a}\nf 2 {over} {next}").unwrap();
        writeln!(text, "f {a} {b} {next}\nf {a} {next} {over}").unwrap();
    }
    let file = MeshFile::obj(text.as_bytes(), FileUnit::Millimeter).unwrap();
    file.solid().unwrap()
}

#[test]
fn a_wall_that_would_be_uneven_names_the_place_and_what_builds_it() {
    let s = jagged_pipe();
    let ends = s.find_faces(&faces().facing(Direction::Z)).unwrap();
    let fault = s.shell_around(&ends, mm(2.4)).unwrap_err();
    assert_eq!(fault.code, FaultCode::NoExactWall, "{fault}");
    assert!(matches!(fault.place, Some(FaultPlace::Space(_))), "{fault}");
    assert_eq!(fault.required, Some(mm(2.4).into()));
    assert_ne!(fault.measured, fault.required);
    assert!(fault.hints[0].contains("`any_shell_around`"), "{fault}");
    let made = s.any_shell_around(&ends, mm(2.4), None).unwrap();
    let WallWay::Grid {
        cell,
        error,
        left_out,
    } = made.way
    else {
        panic!("{:?}", made.way);
    };
    assert!(cell <= mm(1.2) && error < mm(0.6), "{cell} {error}");
    assert!(made.solid.grid_error() >= error.max(left_out));
    // cells of half the thickness are the largest
    let fault = s
        .any_shell_around(&ends, mm(2.4), Some(mm(1.3)))
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::BadCells, "{fault}");
}

#[test]
fn a_bottle_opened_at_its_top_keeps_its_shoulder() {
    let z = |z: f64| Point3::new(mm(0.0), mm(0.0), mm(z));
    let side = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 10.0),
        (10.0, 20.0),
        (10.0, 30.0),
        (0.0, 30.0),
    ];
    let side = side.map(|(x, y)| Point2::new(mm(x), mm(y)));
    let upright = Plane::facing(Point3::ORIGIN, -Direction::Y).unwrap();
    let side = Drawing::from(Loop::polygon(&side).unwrap());
    let turned = side
        .revolve_on(upright, Direction::Z, degrees(360.0))
        .unwrap();
    // without its shoulder it would be 1,300 mm3 less. In the space inside, the shoulder moves in
    // by 1 mm along its slope of 45 degrees
    let step = 2f64.sqrt() - 1.0;
    let cone = |a: f64, b: f64, h: f64| PI * h * (a * a + a * b + b * b) / 3.0;
    let space = cone(19.0, 19.0, 9.0 - step) + cone(19.0, 9.0, 10.0) + cone(9.0, 9.0, 10.0 + step);
    let up = faces().facing(Direction::Z);
    let mouth = turned.find_faces(&up).unwrap();
    let open = turned.shell(&mouth, mm(1.0)).unwrap();
    assert_volume(&open, turned.volume().in_mm3() - space, 20.0);

    // the neck has fewer facets than the shoulder when each is made by itself, and the slivers
    // between both face up too. Such a wall is refused, and the largest face alone is the mouth
    let joined = Solid::join_all(&[
        Solid::cylinder(mm(20.0), mm(10.0), z(0.0)).unwrap(),
        Solid::cone(mm(20.0), mm(10.0), mm(10.0), z(10.0)).unwrap(),
        Solid::cylinder(mm(10.0), mm(10.0), z(20.0)).unwrap(),
    ])
    .unwrap();
    let all = joined.find_faces(&up).unwrap();
    let fault = joined.shell(&all, mm(1.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::NoExactWall, "{fault}");
    let mouth = joined.topology().unwrap();
    let mouth = mouth.first_face(&up, Order::Largest).unwrap();
    let open = joined.shell(&mouth, mm(1.0)).unwrap();
    assert_volume(&open, joined.volume().in_mm3() - space, 20.0);
}
