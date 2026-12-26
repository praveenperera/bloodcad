//! Holes, pockets and bosses on a finished solid, and edits of what it has

use feruscad::{
    Direction, Drawing, Drill, EdgeFinish, Face, Fault, FaultCode, FaultPlace, FeatureKind,
    HoleEnd, Length, Loop, Point3, Solid, degrees, edges, faces, features, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn down() -> Direction {
    -Direction::Z
}

#[track_caller]
fn assert_near(found: f64, wanted: f64) {
    assert!((found - wanted).abs() < 1e-6, "{found} is not {wanted}");
}

/// 60 x 40 x 10 mm around the origin
fn plate() -> Solid {
    Solid::block(mm(60.0), mm(40.0), mm(10.0), Point3::ORIGIN).unwrap()
}

fn face(s: &Solid, way: Direction) -> Face {
    s.find_face(&faces().facing(way)).unwrap()
}

fn drilled(radius: f64) -> Solid {
    let hole = Drill::through(at(10.0, 0.0, 5.0), down(), mm(radius));
    plate().drill(hole).unwrap()
}

fn rectangle(width: f64, height: f64) -> Drawing {
    Loop::rectangle(mm(width), mm(height)).unwrap().into()
}

/// The code, and whether a place shows it
#[track_caller]
fn told(done: feruscad::Result<Solid>) -> (FaultCode, bool) {
    let fault = done.unwrap_err();
    (fault.code, fault.place.is_some())
}

fn space(fault: &Fault) -> Point3 {
    match fault.place {
        Some(FaultPlace::Space(p)) => p,
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn a_drill_makes_holes_with_and_without_a_head() {
    let blind = Drill::blind(at(-10.0, 0.0, 5.0), down(), mm(2.0), mm(6.0));
    let step = Drill::through(at(10.0, 0.0, 5.0), down(), mm(1.7)).counterbored(mm(3.0), mm(2.0));
    let part = plate().drill(step).unwrap().drill(blind).unwrap();
    let found: Vec<FeatureKind> = part.features().unwrap().iter().map(|f| f.kind()).collect();
    let [
        FeatureKind::Hole {
            radius: narrow,
            mouth:
                HoleEnd::Counterbore {
                    radius: head,
                    depth: step,
                },
            ..
        },
        FeatureKind::Hole {
            radius,
            depth,
            floor,
            ..
        },
    ] = found[..]
    else {
        panic!("{found:?}");
    };
    assert_eq!(
        (radius, floor, narrow, head),
        (mm(2.0), HoleEnd::Flat, mm(1.7), mm(3.0))
    );
    assert_near(depth.in_mm(), 6.0);
    assert_near(step.in_mm(), 2.0);
}

#[test]
fn a_drill_that_makes_no_hole_says_why() {
    let from = |place, way| Drill::blind(place, way, mm(2.0), mm(4.0));
    let top = at(0.0, 0.0, 5.0);
    let why = |hole| plate().drill(hole).unwrap_err();
    let away = why(from(top, Direction::Z));
    assert_eq!(
        (away.code, &*away.hints[0]),
        (FaultCode::Missed, "let the drill move the other way")
    );
    let inside = why(from(Point3::ORIGIN, down()));
    assert_eq!(
        (inside.code, space(&inside)),
        (FaultCode::Blocked, Point3::ORIGIN)
    );
    let beside = why(Drill::through(at(50.0, 0.0, 0.0), down(), mm(2.0)));
    assert_eq!(beside.code, FaultCode::Missed);
    let head = Drill::through(top, down(), mm(2.0));
    assert_eq!(
        why(head.counterbored(mm(2.0), mm(1.0))).code,
        FaultCode::BadSize
    );
    assert_eq!(
        why(head.countersunk(mm(4.0), degrees(5.0))).code,
        FaultCode::BadAngle
    );
    assert_eq!(
        why(Drill::through(top, down(), mm(0.0))).code,
        FaultCode::BadSize
    );
}

#[test]
fn drawings_go_into_faces_and_out_of_them() {
    let s = plate();
    let two = rectangle(4.0, 4.0).moved((mm(-10.0), mm(0.0))).unwrap();
    let two = two
        .join(&rectangle(4.0, 4.0).moved((mm(10.0), mm(0.0))).unwrap())
        .unwrap();
    let top = face(&s, Direction::Z);
    let sunk = s.pocket(&top, &two, mm(3.0)).unwrap();
    assert_near(sunk.volume().in_mm3(), 24000.0 - 96.0);
    assert_eq!(sunk.find_features(&features().pockets()).unwrap().len(), 2);
    let wall = face(&s, Direction::X);
    let plane = s.sketch_plane(&wall).unwrap();
    assert_eq!(
        (plane.origin(), plane.normal()),
        (at(30.0, 0.0, 0.0), Direction::X)
    );
    let raised = s.boss(&wall, &rectangle(6.0, 2.0), mm(5.0)).unwrap();
    assert_eq!(raised.bounds().high().x, mm(35.0));
    assert_near(raised.volume().in_mm3(), 24000.0 + 60.0);

    let square = rectangle(4.0, 4.0);
    assert_eq!(told(s.pocket(&top, &square, mm(0.0))).0, FaultCode::BadSize);
    assert_eq!(
        told(s.boss(&top, &square, mm(f64::NAN))).0,
        FaultCode::BadSize
    );
    // the wall of a hole is not flat, and a face of another solid is no face of this one
    let bored = drilled(5.0);
    let round = bored.find_face(&faces().cylinder()).unwrap();
    assert_eq!(
        told(bored.boss(&round, &square, mm(1.0))).0,
        FaultCode::NotFlat
    );
    assert_eq!(
        told(bored.boss(&top, &square, mm(1.0))).0,
        FaultCode::WrongSolid
    );
}

#[test]
fn heights_make_a_landscape() {
    let rows = |all: &[&[f64]]| -> Vec<Vec<Length>> {
        all.iter()
            .map(|row| row.iter().map(|&z| mm(z)).collect())
            .collect()
    };
    let slope = Solid::relief(
        &rows(&[&[0.0, 2.0], &[0.0, 2.0]]),
        mm(10.0),
        mm(20.0),
        mm(1.0),
    );
    // on average one above the lowest point, which has one below it
    assert_near(slope.unwrap().volume().in_mm3(), 400.0);
    let torn = Solid::relief(&rows(&[&[0.0, 2.0], &[0.0]]), mm(10.0), mm(20.0), mm(1.0));
    assert_eq!(told(torn).0, FaultCode::BadRows);
    let thin = Solid::relief(
        &rows(&[&[0.0, 2.0], &[0.0, 2.0]]),
        mm(10.0),
        mm(20.0),
        mm(0.0),
    );
    assert_eq!(told(thin).0, FaultCode::BadSize);
}

#[test]
fn faces_move_and_what_is_beside_them_follows() {
    let part = drilled(3.0);
    let thick = part
        .push_faces(&face(&part, Direction::Z), mm(2.0))
        .unwrap();
    assert_eq!(thick.bounds().high().z, mm(7.0));
    let hole = thick.find_feature(&features().holes()).unwrap();
    assert_eq!((hole.at().z, hole.goes_through()), (mm(7.0), Some(true)));
    // the wall moves outward from the material, so into the hole
    let wall = part.find_face(&faces().cylinder()).unwrap();
    let narrow = part.push_faces(&wall, mm(1.0)).unwrap();
    assert_eq!(
        narrow.find_feature(&features().holes()).unwrap().radius(),
        Some(mm(2.0))
    );

    let top = face(&part, Direction::Z);
    assert_eq!(
        told(part.push_faces(&top, mm(0.0))),
        (FaultCode::BadSize, false)
    );
    assert_eq!(
        told(part.push_faces(&top, mm(-10.0))),
        (FaultCode::NoWallRoom, true)
    );
    assert_eq!(
        told(plate().push_faces(&top, mm(1.0))).0,
        FaultCode::WrongSolid
    );
    let ball = Solid::sphere(mm(5.0), Point3::ORIGIN).unwrap();
    let skin = ball.find_face(&faces().sphere()).unwrap();
    assert_eq!(
        told(ball.push_faces(&skin, mm(1.0))),
        (FaultCode::NotFlat, true)
    );
}

#[test]
fn a_feature_gets_another_place_and_size() {
    let part = drilled(3.0);
    let hole = part.find_feature(&features().holes()).unwrap();
    let moved = part
        .move_feature(&hole, (mm(-15.0), mm(4.0), mm(0.0)))
        .unwrap();
    assert_eq!(
        moved.find_feature(&features().holes()).unwrap().at(),
        at(-5.0, 4.0, 5.0)
    );
    assert_near(moved.volume().in_mm3(), part.volume().in_mm3());
    let wide = part.resize_feature(&hole, mm(4.5)).unwrap();
    assert_eq!(
        wide.find_feature(&features().holes()).unwrap().radius(),
        Some(mm(4.5))
    );

    let over = part.move_feature(&hole, (mm(18.0), mm(0.0), mm(0.0)));
    assert_eq!(told(over), (FaultCode::NoWallRoom, true));
    assert_eq!(
        told(part.resize_feature(&hole, mm(25.0))),
        (FaultCode::NoWallRoom, true)
    );
    assert_eq!(
        told(part.resize_feature(&hole, mm(3.0))).0,
        FaultCode::BadSize
    );
    assert_eq!(
        told(part.resize_feature(&hole, mm(-1.0))).0,
        FaultCode::BadSize
    );
    assert_eq!(
        told(part.move_feature(&hole, Point3::ORIGIN)).0,
        FaultCode::BadSize
    );
    let block = Solid::block(mm(20.0), mm(20.0), mm(10.0), Point3::ORIGIN).unwrap();
    let blind = Drill::blind(at(0.0, 0.0, 5.0), -Direction::Z, mm(2.0), mm(6.0));
    let blind = block.drill(blind).unwrap();
    let hole = blind.find_feature(&features().holes()).unwrap();
    let fault = blind.move_feature(&hole, (mm(0.0), mm(0.0), mm(-5.0)));
    let fault = fault.unwrap_err();
    assert_eq!(fault.code, FaultCode::NoWallRoom);
    assert!(fault.hints[1].contains("drill it through"), "{fault}");
    assert!(
        fault.to_string().contains("come out of the part"),
        "{fault}"
    );

    // the fault names the feature that took the place of the lost one
    let near = "most like it here is the hole, 6 mm, through, 10 mm long, at (-5, 4, 5)";
    for lost in [
        moved.resize_feature(&hole, mm(4.0)),
        moved.move_feature(&hole, (mm(1.0), mm(0.0), mm(0.0))),
    ] {
        let fault = lost.unwrap_err();
        assert_eq!(fault.code, FaultCode::WrongSolid);
        assert!(fault.to_string().contains(near), "{fault}");
    }
}

#[test]
fn an_edge_gets_another_shape() {
    let s = plate();
    let upright = edges()
        .along(Direction::Z)
        .within(at(29.0, 19.0, -6.0), at(31.0, 21.0, 6.0));
    let part = s.fillet(&s.find_edges(&upright).unwrap(), mm(3.0)).unwrap();
    let round = part.find_feature(&features().rounds()).unwrap();
    let sharp = part.change_edge(&round, EdgeFinish::Sharp).unwrap();
    assert_near(sharp.volume().in_mm3(), 24000.0);
    let cut = part
        .change_edge(&round, EdgeFinish::Chamfer(mm(2.0)))
        .unwrap();
    assert_near(cut.volume().in_mm3(), 24000.0 - 20.0);
    let wide = part
        .change_edge(&round, EdgeFinish::Round(mm(5.0)))
        .unwrap();
    assert_eq!(
        wide.find_feature(&features().rounds()).unwrap().radius(),
        Some(mm(5.0))
    );

    let lost = wide.change_edge(&round, EdgeFinish::Sharp).unwrap_err();
    assert_eq!(lost.code, FaultCode::WrongSolid);
    let near = "most like it here is the round, radius 5 mm";
    assert!(lost.to_string().contains(near), "{lost}");

    let huge = part.change_edge(&round, EdgeFinish::Round(mm(45.0)));
    assert_eq!(told(huge), (FaultCode::NoEdgeRoom, true));
    let none = part.change_edge(&round, EdgeFinish::Chamfer(mm(0.0)));
    assert_eq!(told(none).0, FaultCode::BadSize);
    // a round has no place of its own, and a plain hole no edge
    let moved = part.move_feature(&round, (mm(1.0), mm(0.0), mm(0.0)));
    assert_eq!(told(moved).0, FaultCode::OtherFeature);
    assert_eq!(
        told(part.resize_feature(&round, mm(1.0))).0,
        FaultCode::OtherFeature
    );
    let bored = drilled(3.0);
    let hole = bored.find_feature(&features().holes()).unwrap();
    assert_eq!(
        told(bored.change_edge(&hole, EdgeFinish::Sharp)).0,
        FaultCode::OtherFeature
    );
}
