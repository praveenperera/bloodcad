//! How a model rounds and cuts edges, and what it hears when there is no room

use std::f64::consts::PI;

use bloodcad::{
    Across, Direction, Edges, FaceName, FaultCode, FaultPlace, Length, Point3, RadiusAt, RoundRoom,
    Solid, degrees, edges, faces, features, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A block of 40 x 30 x 10 whose top is at z = 10
fn block() -> Solid {
    let made = Solid::block(mm(40.0), mm(30.0), mm(10.0), at(0.0, 0.0, 5.0)).unwrap();
    made.named("block").unwrap()
}

fn uprights(s: &Solid) -> Edges {
    s.find_edges(&edges().along(Direction::Z)).unwrap()
}

/// The edge between the top and the front, 40 mm long
fn front(s: &Solid) -> Edges {
    let name = FaceName::feature("block");
    s.named_edges(&name.end(), &name.side(0, 4)).unwrap()
}

/// `slack` is for facets, which lie up to 0.01 mm inside of an outward round
#[track_caller]
fn assert_volume(s: &Solid, wanted: f64, slack: f64) {
    let found = s.volume().in_mm3();
    assert!((found - wanted).abs() < slack, "{found} and not {wanted}");
}

/// What a round of 1 mm takes from each mm of a square edge
const GAP: f64 = 1.0 - PI / 4.0;

#[test]
fn a_round_and_a_chamfer_take_what_they_should() {
    let s = block();
    let round = s.fillet(&uprights(&s), mm(3.0)).unwrap();
    assert_volume(&round, 12_000.0 - 4.0 * 10.0 * 9.0 * GAP, 1.0);
    let told: Vec<String> = round
        .features()
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(told.len(), 4, "{told:?}");
    assert!(told[0].contains("radius 3 mm"), "{told:?}");
    let flat = s.chamfer(&uprights(&s), mm(3.0)).unwrap();
    assert_volume(&flat, 12_000.0 - 4.0 * 10.0 * 4.5, 1e-6);
    // the names of the faces beside them stay
    assert!(round.named_faces(&FaceName::feature("block").end()).is_ok());
}

#[test]
fn each_edge_can_have_its_own_radius_and_one_that_changes() {
    let s = block();
    let name = FaceName::feature("block");
    let back = s.named_edges(&name.end(), &name.side(2, 4)).unwrap();
    let both = [(front(&s), mm(2.0)), (back, mm(4.0))];
    let made = s.fillet_each(&both).unwrap();
    assert_volume(&made, 12_000.0 - 40.0 * (4.0 + 16.0) * GAP, 2.5);
    let stop = |part, radius| RadiusAt {
        part,
        radius: mm(radius),
    };
    let made = s.fillet_varying(&front(&s), &[stop(0.0, 1.0), stop(1.0, 4.0)]);
    // the square of the radius over the way
    assert_volume(
        &made.unwrap(),
        12_000.0 - 40.0 * (1.0 + 4.0 + 16.0) / 3.0 * GAP,
        1.0,
    );
    let fault = s.fillet_varying(&front(&s), &[stop(0.5, 1.0), stop(1.0, 4.0)]);
    assert_eq!(fault.unwrap_err().code, FaultCode::BadOptions);
}

#[test]
fn a_chamfer_from_a_face_has_two_sizes() {
    let s = block();
    let top = s.named_faces(&FaceName::feature("block").end()).unwrap();
    let made = s.chamfer_from(&front(&s), &top, mm(4.0), Across::Far(mm(2.0)));
    let made = made.unwrap();
    assert_volume(&made, 12_000.0 - 40.0 * 4.0, 1e-6);
    let highest = made.find_face(&faces().facing(Direction::Z)).unwrap();
    assert!((highest.area().in_mm2() - 40.0 * 26.0).abs() < 1e-6);
    let angle = Across::Angle(degrees(45.0));
    let even = s.chamfer_from(&front(&s), &top, mm(2.0), angle).unwrap();
    assert_volume(&even, 12_000.0 - 80.0, 1e-6);
    let bottom = s.named_faces(&FaceName::feature("block").start()).unwrap();
    let fault = s
        .chamfer_from(&front(&s), &bottom, mm(2.0), angle)
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::BadOptions);
    let steep = Across::Angle(degrees(90.0));
    let fault = s
        .chamfer_from(&front(&s), &top, mm(2.0), steep)
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::BadAngle);
}

#[test]
fn a_round_without_room_says_where_and_what_works() {
    let s = block();
    let fault = s.fillet(&front(&s), mm(12.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::NoEdgeRoom);
    assert_eq!(fault.measured, Some(mm(12.0).into()));
    let Some(FaultPlace::Space(place)) = fault.place else {
        panic!("{fault}");
    };
    assert_eq!((place.y, place.z), (mm(-15.0), mm(10.0)));
    let room = s.fillet_room(&front(&s), mm(12.0)).unwrap();
    let RoundRoom::Limited { radius, .. } = room else {
        panic!("the front is only 10 mm high");
    };
    assert_eq!(fault.required, Some(radius.into()), "{fault}");
    assert!(radius > mm(9.5) && radius <= mm(10.0), "{radius}");
    assert!(s.fillet(&front(&s), radius).is_ok());
    assert_eq!(
        s.fillet_room(&front(&s), mm(5.0)).unwrap(),
        RoundRoom::Enough
    );
    let fault = s.chamfer(&front(&s), mm(12.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::NoEdgeRoom);
    assert!(fault.required.is_some(), "{fault}");
    let fault = s.fillet(&front(&s), mm(-1.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadSize);
    // edges of another solid
    let other = s.moved(at(1.0, 0.0, 0.0)).unwrap();
    let fault = other.fillet(&front(&s), mm(1.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::WrongSolid);
}

#[test]
fn faces_go_away_and_the_part_closes() {
    let s = block();
    let drill = Solid::cylinder(mm(3.0), mm(20.0), at(5.0, 0.0, -5.0)).unwrap();
    let round = s.cut(&drill).unwrap();
    let round = round.fillet(&uprights(&round), mm(3.0)).unwrap();
    let hole = round.find_feature(&features().holes()).unwrap();
    let whole = round.without_faces(&hole.faces()).unwrap();
    assert_volume(&whole, 12_000.0 - 4.0 * 10.0 * 9.0 * GAP, 1.0);
    let rounds = whole
        .find_faces(&faces().cylinder().with_radius(mm(3.0)))
        .unwrap();
    assert_volume(&whole.without_faces(&rounds).unwrap(), 12_000.0, 1e-6);
    let top = s.find_faces(&faces().facing(Direction::Z)).unwrap();
    let fault = s.without_faces(&top).unwrap_err();
    assert_eq!(fault.code, FaultCode::CannotClose);
    assert!(fault.place.is_some());
    let all = s.find_faces(&faces()).unwrap();
    assert_eq!(
        s.without_faces(&all).unwrap_err().code,
        FaultCode::NothingLeft
    );
}

#[test]
fn a_size_of_nothing_changes_nothing() {
    let s = block();
    for made in [
        s.fillet(&front(&s), Length::mm(0.0)),
        s.chamfer(&front(&s), Length::mm(0.0)),
    ] {
        assert_volume(&made.unwrap(), 12_000.0, 1e-9);
    }
}
