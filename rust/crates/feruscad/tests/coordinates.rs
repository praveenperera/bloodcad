//! Points, vectors and moves that know their coordinate frame

use feruscad::{
    Assembly, AssemblyFrame, BedFrame, Direction, FaultCode, Frame, FrameMove, Joint, Length, Move,
    Part, PartFrame, Plane, Point3, PointIn, Seam, Solid, VectorIn, degrees, mm,
};

/// More than rounding does to coordinates of a few hundred millimeters
const TINY: f64 = 1e-10;

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A block from the origin to its far corner
fn block(x: f64, y: f64, z: f64) -> Solid {
    Solid::block(mm(x), mm(y), mm(z), at(x / 2.0, y / 2.0, z / 2.0)).unwrap()
}

fn part(name: &str) -> Part {
    Part::new(name, &block(10.0, 20.0, 30.0)).unwrap()
}

#[track_caller]
fn assert_at<F: Frame>(found: PointIn<F>, wanted: Point3) {
    let off = found.distance_to(PointIn::new(wanted));
    assert!(off < mm(TINY), "{found:?} is not {wanted}");
}

#[track_caller]
fn assert_way<F: Frame>(found: VectorIn<F>, wanted: Point3) {
    let off = (found - VectorIn::new(wanted)).len();
    assert!(off < mm(TINY), "{found:?} is not {wanted}");
}

fn skew(by: f64) -> Move {
    Move::turn(degrees(by), Direction::toward(at(1.0, -2.0, 0.5)).unwrap())
}

#[test]
fn a_way_around_all_frames_ends_where_it_started() {
    let quarter = Move::turn(degrees(90.0), Direction::Z);
    let over = Move::turn(degrees(180.0), Direction::X);
    let places = [
        Move::NONE,
        Move::shift(at(100.0, -50.0, 7.0)),
        quarter,
        quarter.then(at(100.0, -50.0, 7.0)),
        skew(37.0).then(at(-3.0, 250.0, 11.0)),
    ];
    for place in places {
        for print in [Move::NONE, over, skew(-71.0)] {
            let part = part("arm").with_place(place).unwrap();
            let part = part.with_print(print).unwrap();
            let to_assembly = part.to_assembly_frame();
            let to_bed = part.assembly_to_bed_frame().unwrap();
            let back = part.to_bed_frame().unwrap().inverse();
            for p in [
                at(0.0, 0.0, 0.0),
                at(10.0, 20.0, 30.0),
                at(-1.5, 0.25, 88.0),
            ] {
                let start = PointIn::<PartFrame>::new(p);
                let placed: PointIn<AssemblyFrame> = to_assembly.apply_point(start);
                let laid: PointIn<BedFrame> = to_bed.apply_point(placed);
                assert_at(back.apply_point(laid), p);
                assert_at(to_assembly.inverse().apply_point(placed), p);

                let way = VectorIn::<PartFrame>::new(p);
                let turned = to_bed.apply_vector(to_assembly.apply_vector(way));
                assert_way(back.apply_vector(turned), p);
            }
        }
    }
}

#[test]
fn points_turn_and_move_and_vectors_only_turn() {
    let place = Move::turn(degrees(90.0), Direction::Z).then(at(100.0, 0.0, 5.0));
    let part = part("arm").with_place(place).unwrap();
    let part = part
        .with_print(Move::turn(degrees(180.0), Direction::X))
        .unwrap();
    let to_assembly = part.to_assembly_frame();
    let to_bed = part.to_bed_frame().unwrap();

    let p = PointIn::<PartFrame>::new(at(1.0, 2.0, 3.0));
    let v = VectorIn::<PartFrame>::new(at(1.0, 2.0, 3.0));
    assert_at(to_assembly.apply_point(p), at(98.0, 1.0, 8.0));
    assert_way(to_assembly.apply_vector(v), at(-2.0, 1.0, 3.0));
    // the part is 30 mm tall and prints upside down
    assert_at(to_bed.apply_point(p), at(1.0, -2.0, 27.0));
    assert_way(to_bed.apply_vector(v), at(1.0, -2.0, -3.0));

    // the way over the finished object is the same as the one straight to the bed
    let over: FrameMove<PartFrame, BedFrame> =
        to_assembly.then(part.assembly_to_bed_frame().unwrap());
    assert_at(over.apply_point(p), at(1.0, -2.0, 27.0));
    assert_way(over.apply_vector(v), at(1.0, -2.0, -3.0));
}

#[test]
fn the_lowest_point_of_a_part_is_on_the_bed() {
    for print in [Move::NONE, skew(20.0), skew(155.0)] {
        let solid = block(10.0, 20.0, 30.0).moved(at(4.0, 5.0, -60.0)).unwrap();
        let part = Part::new("arm", &solid).unwrap().with_print(print).unwrap();
        let laid = solid
            .moved(part.to_bed_frame().unwrap().into_raw())
            .unwrap();
        assert!(laid.bounds().low().z.abs() < mm(TINY));
    }
}

#[test]
fn frames_of_a_user_go_together_like_the_others() {
    struct CarriageFrame;
    struct RailFrame;
    impl Frame for CarriageFrame {}
    impl Frame for RailFrame {}

    let on_rail = |travel: f64| FrameMove::<CarriageFrame, RailFrame>::new(at(travel, 0.0, 12.0));
    let upright = Move::turn(degrees(-90.0), Direction::Y).then(at(0.0, 0.0, 200.0));
    let rail = part("rail").with_place(upright).unwrap();
    let to_assembly: FrameMove<RailFrame, AssemblyFrame> = rail.to_assembly_frame().for_part();

    let nozzle = PointIn::<CarriageFrame>::new(at(5.0, 0.0, -2.0));
    let down = on_rail(30.0).unwrap().then(to_assembly);
    assert_at(down.apply_point(nozzle), at(-10.0, 0.0, 235.0));
    let up = on_rail(80.0).unwrap().then(to_assembly);
    let travel = up.apply_point(nozzle) - down.apply_point(nozzle);
    assert_way(travel, at(0.0, 0.0, 50.0));

    // three moves in a row are the same, whichever two are taken together first
    let to_bed = rail.assembly_to_bed_frame().unwrap();
    let first = on_rail(30.0).unwrap().then(to_assembly).then(to_bed);
    let last = on_rail(30.0).unwrap().then(to_assembly.then(to_bed));
    let end = last.apply_point(nozzle).point();
    assert_at(first.apply_point(nozzle), end);
    assert_at(
        first.inverse().apply_point(PointIn::new(end)),
        nozzle.point(),
    );
}

#[test]
fn an_assembly_knows_the_frames_of_its_parts_and_groups() {
    struct ArmFrame;
    impl Frame for ArmFrame {}

    let motor = part("motor").with_place(at(0.0, 0.0, 10.0)).unwrap();
    let arm = Assembly::group("arm")
        .and_then(|g| g.with(Assembly::of(&motor)?))
        .and_then(|g| {
            g.with_place(Move::turn(degrees(90.0), Direction::Z).then(at(50.0, 0.0, 0.0)))
        })
        .unwrap();
    let robot = Assembly::group("robot").unwrap().with(arm).unwrap();

    let shaft = PointIn::<PartFrame>::new(at(1.0, 0.0, 0.0));
    let placed = robot.to_assembly_frame("motor").unwrap().apply_point(shaft);
    assert_at(placed, at(50.0, 1.0, 10.0));
    let [part] = &robot.parts().unwrap()[..] else {
        panic!("the robot has one part")
    };
    assert_eq!(part.to_assembly_frame().apply_point(shaft), placed);

    let arm: FrameMove<ArmFrame, AssemblyFrame> =
        robot.to_assembly_frame("arm").unwrap().for_part();
    let in_arm = arm.inverse().apply_point(placed);
    assert_at(in_arm, at(1.0, 0.0, 10.0));
    let missing = robot.to_assembly_frame("leg").unwrap_err();
    assert_eq!(missing.code, FaultCode::UnknownPart);
}

#[test]
fn points_and_vectors_of_one_frame_reckon_with_units() {
    type Point = PointIn<PartFrame>;
    type Vector = VectorIn<PartFrame>;

    let (a, b) = (Point::new(at(1.0, 2.0, 3.0)), Point::new(at(4.0, 6.0, 3.0)));
    let way = b - a;
    assert_eq!(way, Vector::new(at(3.0, 4.0, 0.0)));
    assert_eq!(way.len(), mm(5.0));
    assert_eq!(a.distance_to(b), mm(5.0));
    assert_eq!((a + way, b - way), (b, a));
    assert_eq!(Point::ORIGIN + Vector::new(a.into_raw()), a);
    assert_eq!((way * 2.0).into_raw(), at(6.0, 8.0, 0.0));
    assert_eq!((-way).components(), [mm(-3.0), mm(-4.0), Length::ZERO]);

    let up = Vector::new(at(0.0, 0.0, 2.0));
    assert_eq!((way + up).into_raw(), at(3.0, 4.0, 2.0));
    assert_eq!((way + up - way), up);
    assert_eq!(way.dot(up).in_mm2(), 0.0);
    assert_eq!(way.dot(way).sqrt(), way.len());
    // two lengths make an area, also as a vector
    let normal = way.cross(up);
    assert_eq!(normal.components().map(|x| x.in_mm2()), [8.0, -6.0, 0.0]);
    assert_eq!(normal.len().in_mm2(), 10.0);
}

#[test]
fn products_turn_along_with_their_vectors() {
    let to =
        FrameMove::<PartFrame, AssemblyFrame>::new(skew(64.0).then(at(9.0, 8.0, 7.0))).unwrap();
    let a = VectorIn::new(at(3.0, -1.0, 4.0));
    let b = VectorIn::new(at(-2.0, 5.0, 1.0));
    let [c, d] = [a, b].map(|v| to.apply_vector(v));
    assert!((c.dot(d) - a.dot(b)).abs().in_mm2() < TINY);
    let off = c.cross(d) - to.apply_vector(a.cross(b));
    assert!(off.len().in_mm2() < TINY);
}

#[test]
fn a_move_between_frames_keeps_all_sizes() {
    let ground = Plane::ground();
    for bad in [
        Move::mirror(ground),
        Move::stretch(2.0, 1.0, 1.0, Point3::ORIGIN),
    ] {
        let fault = FrameMove::<PartFrame, AssemblyFrame>::new(bad).unwrap_err();
        assert_eq!(fault.code, FaultCode::BadPlace);
        assert!(fault.hints[0].contains("mirror or stretch"));
    }
    for x in [2e6, f64::NAN, f64::INFINITY] {
        let bad = Move::shift(at(x, 0.0, 0.0));
        let fault = FrameMove::<PartFrame, AssemblyFrame>::new(bad).unwrap_err();
        assert_eq!(fault.code, FaultCode::OutOfReach);
        assert!(fault.hints[0].contains("1 km"));
    }
}

#[test]
fn a_split_part_has_no_single_frame_on_the_bed() {
    let whole = block(400.0, 20.0, 10.0);
    let seams = Seam::evenly(&whole, Direction::X, 2, Joint::Flat).unwrap();
    let beam = Part::split("beam", &whole, seams).unwrap();
    let beam = beam.with_place(at(0.0, 0.0, 5.0)).unwrap();
    for fault in [
        beam.to_bed_frame().unwrap_err(),
        beam.assembly_to_bed_frame().unwrap_err(),
    ] {
        assert_eq!(fault.code, FaultCode::BadOptions);
        assert_eq!(fault.subject, "part beam, bed");
    }
    let end = PointIn::new(at(400.0, 0.0, 0.0));
    assert_at(
        beam.to_assembly_frame().apply_point(end),
        at(400.0, 0.0, 5.0),
    );
}

#[test]
fn a_frame_costs_nothing_and_needs_no_abilities() {
    // no derive at all, which the values may not ask for either
    struct Bare;
    impl Frame for Bare {}
    fn is_plain<T: Copy + PartialEq + std::fmt::Debug + Send + Sync + 'static>() {}

    is_plain::<PointIn<Bare>>();
    is_plain::<VectorIn<Bare>>();
    is_plain::<FrameMove<Bare, PartFrame>>();

    // A raw pointer is neither Send nor Sync.
    struct Raw {
        _ptr: *const u8,
    }
    impl Frame for Raw {}
    is_plain::<PointIn<Raw>>();
    is_plain::<VectorIn<Raw>>();
    is_plain::<FrameMove<Raw, Raw>>();

    assert_eq!(size_of::<PointIn<Bare>>(), size_of::<Point3>());
    assert_eq!(size_of::<VectorIn<Bare>>(), size_of::<Point3>());
    assert_eq!(size_of::<FrameMove<Bare, PartFrame>>(), size_of::<Move>());

    let p = PointIn::<Bare>::new(at(1.0, 2.5, 0.0));
    assert_eq!(format!("{p:?}"), "PointIn<Bare>(1mm, 2.5mm, 0mm)");
    let v = p - PointIn::ORIGIN;
    assert_eq!(format!("{v:?}"), "VectorIn<Bare>(1mm, 2.5mm, 0mm)");
    let still = FrameMove::<Bare, PartFrame>::new(Move::NONE).unwrap();
    assert!(format!("{still:?}").starts_with("FrameMove<Bare, PartFrame>("));
}

#[test]
fn debug_keeps_the_arguments_of_a_generic_frame() {
    struct Mount<T>(T);
    impl<T> Frame for Mount<T> {}

    let point = PointIn::<Mount<PartFrame>>::ORIGIN;
    let argument = std::any::type_name::<PartFrame>();
    let expected = format!("PointIn<Mount<{argument}>>(0mm, 0mm, 0mm)");
    assert_eq!(format!("{point:?}"), expected);
}
