//! Points along directions, how a drawing lies on a plane, and shapes that are made from both

use feruscad::{
    Angle, Axis, Direction, FaultCode, Length, Loop, Move, Plane, Point2, Point3, Solid, Surface,
    faces, mm,
};
use feruscad_trig::tan;

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn toward(x: f64, y: f64, z: f64) -> Direction {
    Direction::toward(at(x, y, z)).unwrap()
}

#[test]
fn a_direction_reads_back_and_has_an_angle_to_others() {
    let way = toward(3.0, 0.0, -4.0);
    for (part, wanted) in [(way.x(), 0.6), (way.y(), 0.0), (way.z(), -0.8)] {
        assert!((part - wanted).abs() < 1e-15, "{part}");
    }
    assert_eq!(way.to_string(), "(0.6, 0, -0.8)");
    assert_eq!((-Direction::Z).to_string(), "(0, 0, -1)");
    let angle = |a: Direction, b| a.angle_to(b).in_degrees();
    assert!((angle(Direction::Z, way) - 143.130_102_354_156).abs() < 1e-12);
    assert_eq!(angle(way, way), 0.0);
    assert_eq!(angle(Direction::X, -Direction::X), 180.0);
    // the cosine of so small an angle is 1, which would hide it
    let near = toward(1.0, 1e-9, 0.0);
    assert!((angle(Direction::X, near) / 1e-9f64.to_degrees() - 1.0).abs() < 1e-12);
}

#[test]
fn a_direction_times_a_length_is_a_step_to_a_point() {
    let way = toward(3.0, 0.0, -4.0);
    let close = |found: Point3, wanted| {
        assert!(
            found.distance_to(wanted) < mm(1e-12),
            "{found} is not {wanted}"
        );
    };
    close(way * mm(10.0), at(6.0, 0.0, -8.0));
    close(mm(-10.0) * way, at(-6.0, 0.0, 8.0));
    assert_eq!(Direction::X * mm(-3.0), at(-3.0, 0.0, 0.0));
    let axis = Axis {
        through: at(1.0, 2.0, 3.0),
        direction: way,
    };
    close(axis.at(mm(5.0)), at(4.0, 2.0, -1.0));
    close(axis.at(mm(-5.0)), at(-2.0, 2.0, 7.0));
    assert_eq!(axis.at(Length::ZERO), axis.through);
}

#[test]
fn a_bore_goes_straight_into_a_leaning_face() {
    // a block turned by 30 degrees around the x axis, so that its top leans to the front
    let block = Solid::block(mm(40.0), mm(30.0), mm(20.0), Point3::ORIGIN).unwrap();
    let part = block
        .moved(Move::turn(Angle::degrees(30.0), Direction::X))
        .unwrap();
    let out = toward(0.0, -0.5, 0.75f64.sqrt());
    let t = part.topology().unwrap();
    let top = t
        .find_face(&faces().facing_up_to(out, Angle::degrees(0.1)))
        .unwrap();
    let Surface::Flat(plane) = top.surface() else {
        panic!("the top of a block is flat");
    };
    let middle = plane.origin();
    let tool = Solid::cylinder_along(mm(3.0), middle + out * mm(5.0), middle + out * mm(-8.0));
    let bored = part.cut(&tool.unwrap()).unwrap();
    let taken = (part.volume() - bored.volume()).in_mm3();
    let whole = std::f64::consts::PI * 9.0 * 8.0;
    assert!((taken / whole - 1.0).abs() < 0.005, "{taken} for {whole}");
}

/// The box around a sheet of 1 mm that is 3 mm wide and 5 mm high, right of and above the origin of
/// the drawing
fn sheet_on(plane: Plane) -> [Point3; 2] {
    let corner = |x, y| Point2::new(mm(x), mm(y));
    let corners = [
        corner(1.0, 2.0),
        corner(4.0, 2.0),
        corner(4.0, 7.0),
        corner(1.0, 7.0),
    ];
    let outline = Loop::polygon(&corners).unwrap().drawing();
    let bounds = outline.extrude_on(plane, mm(1.0)).unwrap().bounds();
    [bounds.low(), bounds.high()]
}

#[track_caller]
fn assert_near(found: [Point3; 2], want: [Point3; 2], slack: Length) {
    for (f, w) in found.into_iter().zip(want) {
        assert!(f.distance_to(w) <= slack, "{found:?} is not {want:?}");
    }
}

#[test]
fn a_drawing_on_a_plane_stands_upright_and_lies_like_the_ground() {
    let (x, y, z) = (Direction::X, Direction::Y, Direction::Z);
    let cases = [
        (z, at(1.0, 2.0, 0.0), at(4.0, 7.0, 1.0)),
        (-z, at(1.0, -7.0, -1.0), at(4.0, -2.0, 0.0)),
        (-y, at(1.0, -1.0, 2.0), at(4.0, 0.0, 7.0)),
        (y, at(-4.0, 0.0, 2.0), at(-1.0, 1.0, 7.0)),
        (x, at(0.0, 1.0, 2.0), at(1.0, 4.0, 7.0)),
        (-x, at(-1.0, -4.0, 2.0), at(0.0, -1.0, 7.0)),
    ];
    for (normal, low, high) in cases {
        let plane = Plane::facing(Point3::ORIGIN, normal).unwrap();
        assert_near(sheet_on(plane), [low, high], Length::ZERO);
    }
    let ground = Plane::facing(Point3::ORIGIN, z).unwrap();
    assert_eq!(ground, Plane::ground());
    // on a slope the drawing runs up the slope
    let slope = Plane::facing(Point3::ORIGIN, toward(0.0, -3.0, 4.0)).unwrap();
    let want = [at(1.0, 1.0, 1.2), at(4.0, 5.6, 5.0)];
    assert_near(sheet_on(slope), want, mm(1e-9));
}

#[test]
fn rounding_does_not_turn_a_drawing_on_a_level_face() {
    let want = [at(1.0, 2.0, 0.0), at(4.0, 7.0, 1.0)];
    for (x, y) in [(1e-6, 0.0), (-1e-6, 0.0), (0.0, 1e-6), (2e-7, -3e-5)] {
        let plane = Plane::facing(Point3::ORIGIN, toward(x, y, 1.0)).unwrap();
        assert_near(sheet_on(plane), want, mm(1e-3));
    }
}

#[test]
fn the_planes_of_faces_turn_drawings_the_same_way() {
    let part = Solid::block(mm(80.0), mm(40.0), mm(5.0), at(0.0, 0.0, 2.5)).unwrap();
    let t = part.topology().unwrap();
    let sizes = [
        (Direction::Z, 80.0, 40.0),
        (-Direction::Z, 80.0, 40.0),
        (-Direction::Y, 80.0, 5.0),
        (Direction::X, 40.0, 5.0),
    ];
    for (way, wide, high) in sizes {
        let face = t.find_face(&faces().facing(way)).unwrap();
        let Surface::Flat(plane) = face.surface() else {
            panic!("a side of a box is flat");
        };
        assert_eq!(plane, Plane::facing(plane.origin(), way).unwrap());
        let (drawing, on) = t.drawing_of(&face).unwrap();
        let bounds = drawing.bounds();
        assert_eq!((bounds.width(), bounds.height()), (mm(wide), mm(high)));
        // a lid out of the drawing covers the face, and the box grows by it
        let lid = drawing.extrude_on(on, mm(1.0)).unwrap();
        let grown = part.join(&lid).unwrap().volume() - part.volume();
        assert!((grown.in_mm3() - wide * high).abs() < 1e-6);
    }
}

#[test]
fn a_cylinder_runs_from_one_point_to_another() {
    let rod = Solid::cylinder_along(mm(2.0), at(1.0, 2.0, 3.0), at(1.0, 14.0, 8.0)).unwrap();
    // 13 mm long, with a rim that stands square to it
    let b = rod.bounds();
    let (low, high) = (b.low(), b.high());
    assert!((low.y.in_mm() - (2.0 - 2.0 * 5.0 / 13.0)).abs() < 0.01);
    assert!((high.z.in_mm() - (8.0 + 2.0 * 12.0 / 13.0)).abs() < 0.01);
    assert!((low.x.in_mm() + 1.0).abs() < 0.01 && (high.x.in_mm() - 3.0).abs() < 0.01);
    let whole = std::f64::consts::PI * 4.0 * 13.0;
    assert!((rod.volume().in_mm3() / whole - 1.0).abs() < 0.005);
    // straight up it is the upright cylinder
    let post = Solid::cylinder_along(mm(2.0), at(0.0, 0.0, 1.0), at(0.0, 0.0, 6.0)).unwrap();
    let upright = Solid::cylinder(mm(2.0), mm(5.0), at(0.0, 0.0, 1.0)).unwrap();
    assert_eq!(post.kernel().points(), upright.kernel().points());
    let nowhere = Solid::cylinder_along(mm(2.0), Point3::ORIGIN, Point3::ORIGIN).unwrap_err();
    assert_eq!(nowhere.code, FaultCode::Degenerate);
}

#[test]
fn a_regular_outline_stands_on_a_side_and_measures_from_flat_to_flat() {
    let size = |sides: u8| {
        let made = Loop::regular(sides.into(), mm(10.0)).unwrap();
        let bounds = made.bounds();
        // each side is the foot of a triangle to the middle, 5 mm high
        let count = f64::from(sides);
        let side = 10.0 * tan(std::f64::consts::PI / count);
        let area = made.area().in_mm2() / (2.5 * side * count);
        assert!((area - 1.0).abs() < 1e-12, "{sides} sides: {area}");
        assert!((bounds.low().y.in_mm() + 5.0).abs() < 1e-12);
        assert!((bounds.low().x + bounds.high().x).abs() < mm(1e-12));
        [bounds.width().in_mm(), bounds.high().y.in_mm()]
    };
    let root = 3f64.sqrt();
    let cases = [
        // the corner of a triangle lies twice as far from the middle as its sides
        (3, [10.0 * root, 10.0]),
        (4, [10.0, 5.0]),
        (6, [20.0 / root, 5.0]),
        (8, [10.0, 5.0]),
    ];
    for (sides, wanted) in cases {
        for (found, wanted) in size(sides).into_iter().zip(wanted) {
            assert!((found - wanted).abs() < 1e-12, "{sides} sides: {found}");
        }
    }
    size(5);
    size(97);
    let refused = |sides, across| Loop::regular(sides, across).unwrap_err().code;
    assert_eq!(refused(2, mm(10.0)), FaultCode::BadCount);
    assert_eq!(refused(0, mm(10.0)), FaultCode::BadCount);
    assert_eq!(refused(6, mm(0.0)), FaultCode::Degenerate);
    assert_eq!(refused(6, mm(-1.0)), FaultCode::Degenerate);
    assert_eq!(refused(6, mm(f64::NAN)), FaultCode::OutOfReach);
    assert_eq!(refused(usize::MAX, mm(10.0)), FaultCode::TooFine);
}
