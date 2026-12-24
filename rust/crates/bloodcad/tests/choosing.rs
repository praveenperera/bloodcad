//! How a model points at faces and edges, and what it hears when they are not there

use bloodcad::{
    Direction, EdgeShape, FaceName, Fault, FaultCode, FaultPlace, Length, Order, Point3, Quantity,
    Result, Solid, Surface, corners, degrees, edges, faces, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A plate from the origin with a hole through it at a quarter of its width, both named
fn plate(width: Length, radius: Length) -> Solid {
    let deep = mm(40.0);
    let middle = Point3::new(width / 2.0, deep / 2.0, mm(2.5));
    let plate = Solid::block(width, deep, mm(5.0), middle).unwrap();
    let place = Point3::new(width / 4.0, deep / 2.0, mm(-1.0));
    let bore = Solid::cylinder(radius, mm(9.0), place).unwrap();
    plate
        .named("plate")
        .unwrap()
        .cut(&bore.named("bore").unwrap())
        .unwrap()
}

fn feature(name: &str) -> FaceName {
    FaceName::feature(name)
}

#[track_caller]
fn fault<T: std::fmt::Debug>(made: Result<T>, code: FaultCode) -> Fault {
    let fault = made.unwrap_err();
    assert_eq!(fault.code, code, "{fault}");
    fault
}

#[test]
fn a_name_leads_to_its_face_at_every_size() {
    for width in [50.0, 80.0, 200.0] {
        let part = plate(mm(width), mm(3.0));
        assert_eq!(part.face_names(), ["bore", "plate"]);
        let wall = part.named_surface(&feature("bore").side(0, 1)).unwrap();
        let Surface::Cylinder {
            axis,
            radius,
            hollow,
        } = wall
        else {
            panic!("{wall:?}");
        };
        assert_eq!((radius, hollow), (mm(3.0), true));
        assert!((axis.through.x - mm(width / 4.0)).in_mm().abs() < 1e-9);
        let Surface::Flat(top) = part.named_surface(&feature("plate").end()).unwrap() else {
            panic!("the top is not flat");
        };
        assert_eq!((top.origin().z, top.normal()), (mm(5.0), Direction::Z));
    }
}

#[test]
fn a_model_finds_faces_and_edges_by_what_they_are() {
    let part = plate(mm(80.0), mm(3.0));
    let wall = part
        .find_face(&faces().cylinder().with_radius(mm(3.0)))
        .unwrap();
    assert_eq!(wall.outward(), None);
    let t = part.topology().unwrap();
    assert!(wall.is_same(&t.named_face(&feature("bore").side(0, 1)).unwrap()));
    let rims = t.edges_of(&wall).unwrap();
    assert_eq!(rims.len(), 2);
    for rim in &rims {
        assert!(rim.is_closed());
        let EdgeShape::Round { radius, whole, .. } = rim.shape() else {
            panic!("{rim}");
        };
        assert!(whole && (radius - mm(3.0)).in_mm().abs() < 1e-9);
        assert!((rim.angle() - degrees(90.0)).in_degrees().abs() < 1e-6);
    }
    let high = t.first_edge(&edges().closed(), Order::Farthest(Direction::Z));
    assert_eq!(high.unwrap().center().z, mm(5.0));
    // the same edge by name and by description
    let top_rim = edges()
        .round()
        .on_plane(bloodcad::Plane::facing(at(0.0, 0.0, 5.0), Direction::Z).unwrap());
    let one = part.find_edges(&top_rim).unwrap();
    assert_eq!(one, (&t.find_edge(&top_rim).unwrap()).into());
    let both = t.faces_of(&t.find_edge(&top_rim).unwrap()).unwrap();
    assert!(both.iter().any(|f| f.is_same(&wall)));
    let named = part.named_edges(&feature("bore").side(0, 1), &feature("plate").end());
    assert_eq!(one, named.unwrap());
    // the top as a drawing on its plane
    let top = t.find_face(&faces().facing(Direction::Z)).unwrap();
    let (drawing, plane) = t.drawing_of(&top).unwrap();
    assert!((drawing.area() - top.area()).in_mm2().abs() < 0.2);
    assert_eq!(plane.origin().z, mm(5.0));
    let names: Vec<String> = t
        .names_of(&top)
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(names, ["plate end"]);
    let corner = t.find_corner(&corners().at(at(80.0, 40.0, 5.0))).unwrap();
    assert_eq!(corner.at(), at(80.0, 40.0, 5.0));
    let d = part.summary().unwrap();
    assert_eq!((d.bodies, d.faces, d.edges, d.corners), (1, 7, 14, 8));
}

#[test]
fn a_search_without_a_result_names_the_nearest_face_with_its_size() {
    let part = plate(mm(80.0), mm(3.2));
    let asked = faces().cylinder().with_radius(mm(3.0));
    let missing = fault(part.find_face(&asked), FaultCode::NotFound);
    assert_eq!(
        missing.reason,
        "no face is part of a cylinder, round with a radius of 3 mm"
    );
    assert_eq!(missing.measured, Some(Quantity::from(mm(3.2))));
    assert_eq!(missing.required, Some(Quantity::from(mm(3.0))));
    let Some(FaultPlace::Space(place)) = missing.place else {
        panic!("{missing}");
    };
    assert!(place.distance_to(at(20.0, 20.0, 2.5)) < mm(1e-6));
    assert!(
        missing.hints[0].starts_with("the nearest is the hollow cylinder face"),
        "{missing}"
    );
    fault(part.find_faces(&asked), FaultCode::NotFound);
    let level = edges().closed().with_length(mm(1.0));
    let missing = fault(part.find_edges(&level), FaultCode::NotFound);
    assert!(
        missing.hints[0].contains("round edge with a radius of 3.2 mm"),
        "{missing}"
    );
    // more than one answer shows some of them
    let two = fault(part.find_edge(&edges().closed()), FaultCode::Several);
    assert!(two.reason.starts_with("2 edges are without ends"), "{two}");
    assert_eq!(two.hints.len(), 3);
    let ball = Solid::sphere(mm(3.0), Point3::ORIGIN).unwrap();
    let none = fault(ball.find_edge(&edges()), FaultCode::NotFound);
    assert_eq!(none.hints, ["the solid has no edges at all"]);
    fault(
        part.find_face(&faces().with_radius(mm(-1.0))),
        FaultCode::OutOfRange,
    );
    fault(part.find_face(&faces().any_of([])), FaultCode::EmptyList);
}

#[test]
fn a_name_without_a_face_says_what_is_left_and_what_is_near() {
    let block = Solid::block(mm(20.0), mm(20.0), mm(2.0), at(0.0, 0.0, 4.5)).unwrap();
    let block = block.named("plate").unwrap();
    // a blind hole with its floor at 3 mm, in a plate that ends at 3.5 mm
    let bore = Solid::cylinder(mm(2.0), mm(9.0), at(0.0, 0.0, 3.0)).unwrap();
    let part = block.cut(&bore.named("bore").unwrap()).unwrap();
    let gone = fault(
        part.named_surface(&feature("bore").start()),
        FaultCode::Gone,
    );
    assert_eq!(gone.hints[0], "still there: bore side 0 of 1");
    assert!(
        gone.hints[1].starts_with("nearest to where it was is the flat face"),
        "{gone}"
    );
    assert!(gone.hints[1].ends_with(", named plate end"), "{gone}");
    let missing = fault(
        part.named_faces(&feature("boar")),
        FaultCode::UnknownFaceName,
    );
    assert!(missing.reason.contains("bore, plate"), "{missing}");
    let (top, bottom) = (feature("plate").end(), feature("plate").start());
    let apart = fault(part.named_edges(&top, &bottom), FaultCode::NotBeside);
    assert!(
        apart.hints[0].starts_with("its edge nearest to the other face is the"),
        "{apart}"
    );
    fault(
        part.named_surface(&feature("bore").side(0, 4)),
        FaultCode::OtherSides,
    );
    fault(
        part.named_surface(&feature("plate").side(4, 4)),
        FaultCode::OutOfRange,
    );
    fault(part.named("plate"), FaultCode::NameTaken);
    fault(part.named(" "), FaultCode::BadName);
    fault(part.named_surface(&feature("plate")), FaultCode::Several);
    fault(part.with_new_faces_named("new", &part), FaultCode::NotFound);
    fault(
        part.with_new_faces_named("new", &bore),
        FaultCode::WrongSolid,
    );
}

#[test]
fn a_face_of_the_part_before_is_refused_with_the_one_that_replaced_it() {
    let (old, new) = (plate(mm(80.0), mm(3.0)), plate(mm(80.0), mm(4.0)));
    let wall = old.find_face(&faces().cylinder()).unwrap();
    let t = new.topology().unwrap();
    let wrong = fault(t.edges_of(&wall), FaultCode::WrongSolid);
    let near = wrong.hints.last().unwrap();
    assert!(
        near.contains("cylinder face with a radius of 4 mm"),
        "{wrong}"
    );
    let rim = old.topology().unwrap().edges_of(&wall).unwrap().remove(0);
    let wrong = fault(t.faces_of(&rim), FaultCode::WrongSolid);
    let near = wrong.hints.last().unwrap();
    assert!(near.contains("round edge with a radius of 4 mm"), "{wrong}");
    let chosen = old.find_faces(&faces().cylinder()).unwrap();
    fault(new.with_faces_named("wall", &chosen), FaultCode::WrongSolid);
    let named = old.with_faces_named("wall", &chosen).unwrap();
    assert_eq!(named.face_names(), ["bore", "plate", "wall"]);
    fault(
        t.drawing_of(&t.find_face(&faces().cylinder()).unwrap()),
        FaultCode::NotFlat,
    );
}
