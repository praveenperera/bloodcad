//! Parts that go together by mates, and what a model hears when they do not

use bloodcad::{
    Assembly, Axis, Body, Color, Direction, Drawing, Fault, FaultCode, FaultPlace, Filament,
    Length, Loop, Mate, Move, Part, Plane, Point2, Point3, Result, Seat, Solid, degrees, edges,
    faces, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A block with one corner in the origin
fn block(x: f64, y: f64, z: f64) -> Solid {
    let middle = at(x / 2.0, y / 2.0, z / 2.0);
    Solid::block(mm(x), mm(y), mm(z), middle).unwrap()
}

fn part(name: &str, solid: &Solid) -> Part {
    Part::new(name, solid).unwrap()
}

fn all(parts: &[&Part]) -> Assembly {
    parts
        .iter()
        .fold(Assembly::group("all").unwrap(), |tree, p| {
            tree.with(Assembly::of(p).unwrap()).unwrap()
        })
}

fn plane(z: f64, normal: Direction) -> Plane {
    Plane::facing(at(0.0, 0.0, z), normal).unwrap()
}

#[track_caller]
fn fault<T>(made: Result<T>, code: FaultCode, subject: &str) -> Fault {
    let fault = made.err().expect("a fault");
    assert_eq!((fault.code, &*fault.subject), (code, subject), "{fault}");
    fault
}

#[track_caller]
fn assert_bounds(solid: &Solid, low: Point3, high: Point3) {
    let b = solid.bounds();
    let off = b.low().distance_to(low).max(b.high().distance_to(high));
    assert!(off <= mm(1e-9), "{:?} to {:?}", b.low(), b.high());
}

/// The solid of a part where the assembly has it
fn placed(tree: &Assembly, name: &str) -> Solid {
    let parts = tree.parts().unwrap();
    let part = parts.iter().find(|p| p.name().as_str() == name).unwrap();
    let place = tree.place_of(name).unwrap();
    part.bodies()[0].solid().moved(place).unwrap()
}

#[test]
fn a_lid_goes_onto_its_box_by_faces_and_edges() {
    let (base, lid) = (block(20.0, 10.0, 5.0), block(20.0, 10.0, 2.0));
    let tipped = lid.moved(Move::turn(degrees(70.0), Direction::Y)).unwrap();
    let (base, lid) = (part("base", &base), part("lid", &tipped));
    let on = |p: &Part, d: Direction| {
        let face = p.bodies()[0].solid().find_face(&faces().facing(d)).unwrap();
        Seat::face(p, &face).unwrap()
    };
    let tip = |d: Direction| {
        let plane = Plane::facing(Point3::ORIGIN, d).unwrap();
        plane
            .moved(Move::turn(degrees(70.0), Direction::Y))
            .unwrap()
            .normal()
    };
    let mates = [
        Mate::coincident(&on(&base, Direction::Z), &on(&lid, tip(-Direction::Z))).unwrap(),
        Mate::coincident(&on(&base, Direction::X), &on(&lid, tip(Direction::X))).unwrap(),
        Mate::distance(
            &on(&base, Direction::Y),
            &on(&lid, tip(Direction::Y)),
            mm(-3.0),
        )
        .unwrap(),
    ];
    let mated = all(&[&base, &lid]).mated(&["base"], &mates).unwrap();
    assert_eq!(mated.freedom(), 0);
    let tree = mated.assembly();
    assert_bounds(&placed(tree, "lid"), at(0.0, -3.0, 5.0), at(20.0, 7.0, 7.0));
    // the lid lies on its box, which only a named pair may do
    let near = fault(
        tree.check_clearance(mm(0.2), &[]),
        FaultCode::TooClose,
        "base, lid",
    );
    assert_eq!(
        (near.measured, near.required),
        (Some(Length::ZERO.into()), Some(mm(0.2).into()))
    );
    assert!(matches!(near.place, Some(FaultPlace::Space(p)) if (p.z - mm(5.0)).abs() < mm(1e-9)));
    tree.check_clearance(mm(0.2), &[["lid", "base"]]).unwrap();
}

#[test]
fn a_pin_keeps_its_turn_and_its_slide() {
    let hole = Solid::cylinder(mm(3.0), mm(20.0), at(10.0, 5.0, -1.0)).unwrap();
    let plate = part("plate", &block(20.0, 10.0, 5.0).cut(&hole).unwrap());
    let pin = part(
        "pin",
        &Solid::cylinder(mm(2.8), mm(9.0), Point3::ORIGIN).unwrap(),
    );
    let rim = plate.bodies()[0]
        .solid()
        .find_edge(&edges().round().on_plane(plane(5.0, Direction::Z)))
        .unwrap();
    let wall = pin.bodies()[0]
        .solid()
        .find_face(&faces().cylinder())
        .unwrap();
    let mate = Mate::concentric(
        &Seat::edge(&plate, &rim).unwrap(),
        &Seat::face(&pin, &wall).unwrap(),
    );
    let tree = all(&[&plate, &pin]);
    let mated = tree.mated(&["plate"], &[mate.unwrap()]).unwrap();
    assert_eq!(mated.freedom_of("pin").unwrap(), 2);
    let middle = placed(mated.assembly(), "pin").centroid();
    assert!((middle.x - mm(10.0)).abs() < mm(1e-9) && (middle.y - mm(5.0)).abs() < mm(1e-9));
    mated.assembly().check_clearance(mm(0.18), &[]).unwrap();
    let near = fault(
        mated.assembly().check_clearance(mm(0.3), &[]),
        FaultCode::TooClose,
        "plate, pin",
    );
    let gap = near.measured.unwrap().value;
    assert!((0.18..=0.2).contains(&gap), "{gap}");
}

#[test]
fn a_group_carries_its_parts() {
    let (a, b) = (
        part("a", &block(1.0, 1.0, 1.0)),
        part("b", &block(1.0, 1.0, 1.0)),
    );
    let b = b.with_place(at(5.0, 0.0, 0.0)).unwrap();
    let pair = all(&[&a, &b]).with_place(at(0.0, 0.0, 7.0)).unwrap();
    let tree = Assembly::group("top").unwrap().with(pair).unwrap();
    assert_bounds(&placed(&tree, "a"), at(0.0, 0.0, 7.0), at(1.0, 1.0, 8.0));
    assert_bounds(&placed(&tree, "b"), at(5.0, 0.0, 7.0), at(6.0, 1.0, 8.0));
    // a mate of the group moves both
    let up = Mate::distance(
        &Seat::plane("top", plane(0.0, Direction::Z)),
        &Seat::point("all", Point3::ORIGIN),
        mm(2.0),
    );
    let mated = tree.mated(&["top"], &[up.unwrap()]).unwrap();
    assert_bounds(
        &placed(mated.assembly(), "b"),
        at(5.0, 0.0, 2.0),
        at(6.0, 1.0, 3.0),
    );
}

#[test]
fn parts_that_overlap_are_refused_by_name() {
    let (a, b) = (
        part("post", &block(4.0, 4.0, 4.0)),
        part("beam", &block(4.0, 4.0, 4.0)),
    );
    let b = b.with_place(at(3.0, 3.0, 3.0)).unwrap();
    let tree = all(&[&a, &b]);
    for touching in [&[][..], &[["post", "beam"]]] {
        let shared = fault(
            tree.check_clearance(Length::ZERO, touching),
            FaultCode::Overlap,
            "post, beam",
        );
        assert!(shared.reason.contains("share 1 mm³"), "{shared}");
        assert!(shared.place.is_some());
    }
    fault(
        tree.check_clearance(mm(-1.0), &[]),
        FaultCode::OutOfRange,
        "clearance",
    );
    let known = fault(
        tree.check_clearance(mm(0.1), &[["post", "bean"]]),
        FaultCode::UnknownPart,
        "part bean",
    );
    assert_eq!(known.hints, ["the names are all, post, beam"]);
}

#[test]
fn posts_with_one_outline_are_refused_when_a_leaning_end_goes_into_the_other() {
    // all walls lie in each other, so no edge goes through a face. Only a thin wedge at one side is shared
    let post = |wide: f64, corners: [[f64; 2]; 4]| {
        let corners = corners.map(|[x, y]| Point2::new(mm(x), mm(y)));
        let outline = Drawing::from(Loop::polygon(&corners).unwrap());
        outline.extrude(mm(wide)).unwrap()
    };
    for wide in [0.1, 0.4, 2.0, 10.0, 60.0] {
        let lower = [[0.0, -5.0], [wide, -5.0], [wide, 0.0], [0.0, 0.0]];
        let lower = part("lower", &post(wide, lower));
        for deep in [-0.01, 0.0, 0.0005, 0.0008, 0.0016, 0.0019, 0.01, 0.04, 0.09] {
            let high = wide + 5.0;
            let upper = [[0.0, -deep], [wide, wide - deep], [wide, high], [0.0, high]];
            let tree = all(&[&lower, &part("upper", &post(wide, upper))]);
            // to name them as touching allows a touch, never an overlap
            for touching in [&[][..], &[["lower", "upper"]]] {
                let checked = tree.check_clearance(Length::ZERO, touching);
                if deep > 0.0 {
                    fault(checked, FaultCode::Overlap, "lower, upper");
                } else if deep == 0.0 && touching.is_empty() {
                    fault(checked, FaultCode::TooClose, "lower, upper");
                } else {
                    assert!(checked.is_ok(), "{wide} {deep}: {checked:?}");
                }
            }
        }
    }
}

#[test]
fn a_part_of_several_bodies_is_one_thing() {
    let color = |name: &str| Filament::new(1, name, Color::rgb(0, 0, 0)).unwrap();
    let (low, high) = (
        block(4.0, 4.0, 1.0),
        block(4.0, 4.0, 1.0).moved(at(0.0, 0.0, 1.0)).unwrap(),
    );
    let sign = Part::of_bodies(
        "sign",
        vec![
            Body::new("back", &low, &color("black")).unwrap(),
            Body::new("front", &high, &color("black")).unwrap(),
        ],
    )
    .unwrap();
    let top = high.find_face(&faces().facing(Direction::Z)).unwrap();
    let wall = part("wall", &block(4.0, 4.0, 4.0));
    let mate = Mate::distance(
        &Seat::plane("wall", plane(0.0, -Direction::Z)),
        &Seat::face(&sign, &top).unwrap(),
        mm(0.5),
    );
    let mated = all(&[&wall, &sign]).mated(&["wall"], &[mate.unwrap()]);
    let mated = mated.unwrap();
    mated.assembly().check_clearance(mm(0.49), &[]).unwrap();
    let near = mated.assembly().check_clearance(mm(0.51), &[]);
    fault(near, FaultCode::TooClose, "wall, sign");
}

#[test]
fn mates_that_cannot_hold_name_their_parts() {
    let (a, b) = (
        part("a", &block(1.0, 1.0, 1.0)),
        part("b", &block(1.0, 1.0, 1.0)),
    );
    let c = part("c", &block(1.0, 1.0, 1.0));
    let tree = all(&[&a, &b, &c]);
    let floor = |of: &str| Seat::plane(of, plane(0.0, Direction::Z));
    let gap = |from: &str, to: &str, d: f64| Mate::distance(&floor(from), &floor(to), mm(d));
    let two = [gap("a", "b", 1.0).unwrap(), gap("a", "b", 2.0).unwrap()];
    let torn = fault(tree.mated(&["a"], &two), FaultCode::Conflict, "a, b");
    assert_eq!(torn.hints.len(), 2);
    // each waits for the other one
    let round = [gap("b", "c", 1.0).unwrap(), gap("c", "b", -1.0).unwrap()];
    fault(tree.mated(&["a"], &round), FaultCode::Loose, "b, c");
    // nothing moves b, so it stays and holds c
    let held = tree.mated(&["a"], &round[..1]).unwrap();
    assert_eq!(held.freedom_of("c").unwrap(), 3);
    fault(tree.mated(&[], &[]), FaultCode::EmptyList, "mates");
    fault(
        tree.mated(&["a"], &[gap("a", "a", 1.0).unwrap()]),
        FaultCode::BadMate,
        "mate",
    );
    fault(
        tree.mated(&["a"], &[gap("b", "all", 1.0).unwrap()]),
        FaultCode::BadMate,
        "b, all",
    );
    let nobody = fault(tree.mated(&["d"], &[]), FaultCode::UnknownPart, "part d");
    assert_eq!(nobody.hints, ["the names are all, a, b, c"]);
}

#[test]
fn mates_need_seats_that_go_together() {
    let hole = Solid::cylinder(mm(0.4), mm(3.0), at(0.5, 0.5, -1.0)).unwrap();
    let a = part("a", &block(1.0, 1.0, 1.0).cut(&hole).unwrap());
    let (flat, line) = (
        Seat::plane("a", plane(0.0, Direction::Z)),
        Seat::axis("b", Axis::from(Direction::X)),
    );
    let point = Seat::point("b", Point3::ORIGIN);
    let of = "mate of a and b";
    fault(Mate::coincident(&flat, &line), FaultCode::BadMate, of);
    fault(Mate::concentric(&flat, &point), FaultCode::BadMate, of);
    fault(
        Mate::angle(&flat, &point, degrees(5.0)),
        FaultCode::BadMate,
        of,
    );
    // a line has no side to count from
    let tree = all(&[&a, &part("b", &block(1.0, 1.0, 1.0))]);
    let seat = Seat::axis("a", Axis::from(Direction::X));
    let behind = Mate::distance(&seat, &line, mm(-1.0)).unwrap();
    let side = fault(tree.mated(&["a"], &[behind]), FaultCode::OutOfRange, "mate");
    assert_eq!(side.required, Some(mm(1.0).into()));
    // a face belongs to one solid
    let other = block(1.0, 1.0, 1.0);
    let top = other.find_face(&faces().facing(Direction::Z)).unwrap();
    fault(Seat::face(&a, &top), FaultCode::WrongSolid, "part a");
    // a cone has no axis of a cylinder, but its rim has one
    let cone = part(
        "cone",
        &Solid::cone(mm(5.0), mm(2.0), mm(4.0), Point3::ORIGIN).unwrap(),
    );
    let solid = cone.bodies()[0].solid().clone();
    let side = solid.find_face(&faces().cone()).unwrap();
    fault(Seat::face(&cone, &side), FaultCode::BadMate, "part cone");
}

#[test]
fn names_and_places_of_a_tree_are_checked() {
    let a = part("a", &block(1.0, 1.0, 1.0));
    let tree = all(&[&a]);
    fault(
        tree.clone().with(Assembly::of(&a).unwrap()),
        FaultCode::NameTaken,
        "part a",
    );
    fault(
        Assembly::group("Gear Box"),
        FaultCode::BadName,
        "\"Gear Box\"",
    );
    let mirrored = Move::mirror(plane(0.0, Direction::X));
    fault(tree.with_place(mirrored), FaultCode::BadPlace, "all");
}
