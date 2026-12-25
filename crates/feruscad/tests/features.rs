//! How a model finds out what a part has, and what it hears when a feature is not there

use feruscad::{
    BoreEnd, Direction, FaultCode, FaultPlace, FeatureFinder, FeatureKind, HoleEnd, Length,
    OutlineShape, Point3, Quantity, Solid, degrees, features, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn pin(radius: f64, height: f64, foot: Point3) -> Solid {
    Solid::cylinder(mm(radius), mm(height), foot).unwrap()
}

#[track_caller]
fn assert_near(found: Length, wanted: f64) {
    assert!(
        (found.in_mm() - wanted).abs() < 1e-9,
        "{found} is not {wanted}"
    );
}

/// A block of 60 x 20 x 20 around the origin with a stepped bore down it and a pin of 5 mm on top
/// that has a flat
fn part() -> Solid {
    let block = Solid::block(mm(60.0), mm(20.0), mm(20.0), Point3::ORIGIN).unwrap();
    let flat = Solid::block(mm(10.0), mm(10.0), mm(8.0), at(-13.0, 0.0, 21.0)).unwrap();
    let shaft = pin(2.5, 15.0, at(-20.0, 0.0, 10.0)).cut(&flat).unwrap();
    block
        .cut(&pin(2.0, 30.0, at(15.0, 0.0, -15.0)))
        .unwrap()
        .cut(&pin(4.0, 10.0, at(15.0, 0.0, 6.0)))
        .unwrap()
        .join(&shaft)
        .unwrap()
}

#[test]
fn a_part_tells_its_features_with_typed_sizes() {
    let part = part();
    let all = part.features().unwrap();
    let told: Vec<String> = all.iter().map(ToString::to_string).collect();
    assert_eq!(
        told,
        [
            "hole, 4 mm, through, 20 mm long, counterbore 8 mm wide and 4 mm deep, \
             at (15, 0, 10) along -z",
            "boss, 5 mm, 15 mm high, at (-20, 0, 10) along z",
        ]
    );
    let hole = part.find_feature(&features().holes()).unwrap();
    assert!(hole.is_same(&all[0]) && !hole.is_same(&all[1]));
    let FeatureKind::Hole {
        radius,
        depth,
        mouth: HoleEnd::Counterbore { radius: head, .. },
        floor: HoleEnd::Open,
    } = hole.kind()
    else {
        panic!("{hole}")
    };
    assert_near(radius, 2.0);
    assert_near(head, 4.0);
    assert_near(depth, 20.0);
    assert_eq!(hole.goes_through(), Some(true));
    assert_eq!(hole.axis(), Some(-Direction::Z));
    assert_eq!(all[1].goes_through(), None);
}

#[test]
fn a_bore_has_all_widths_of_a_hole_and_a_shaft_has_its_flat() {
    let part = part();
    let hole = part.find_feature(&features().holes()).unwrap();
    let bore = hole.bore().unwrap();
    assert!(bore.is_hollow() && bore.open_toward().is_none() && bore.slot().is_none());
    assert_eq!(bore.ends(), [BoreEnd::Level; 2]);
    assert_near(bore.length(), 20.0);
    let [head, rest] = bore.steps()[..] else {
        panic!("{bore:?}")
    };
    assert_near(head.from, 4.0);
    assert_near(head.length, 4.0);
    assert_near(rest.to, 2.0);
    assert_near(rest.length, 16.0);
    assert_near(bore.axis().through.z, 10.0);
    assert_near(bore.turned().axis().through.z, -10.0);

    let shaft = part.find_feature(&features().bosses()).unwrap();
    let topology = part.topology().unwrap();
    let flats = topology.flats_on(&shaft).unwrap();
    let [flat] = flats[..] else {
        panic!("{flats:?}")
    };
    assert_eq!((flat.toward, flat.whole), (Direction::X, true));
    assert_near(flat.off, 2.0);
    // from the free end at z = 25 down to z = 17
    assert_near(flat.along[0], 0.0);
    assert_near(flat.along[1], 8.0);
}

#[test]
fn a_miss_names_the_feature_that_comes_nearest_with_its_size() {
    let part = part();
    let asked = features().holes().with_radius(mm(2.5));
    let fault = part.find_feature(&asked).unwrap_err();
    assert_eq!(fault.code, FaultCode::NotFound);
    let sizes = [fault.measured, fault.required];
    assert_eq!(sizes, [2.0, 2.5].map(|r| Some(Quantity::from(mm(r)))));
    let Some(FaultPlace::Space(place)) = fault.place else {
        panic!("{fault}")
    };
    assert_near(place.x, 15.0);
    assert!(
        fault.to_string().contains("no feature is a hole"),
        "{fault}"
    );
    assert_eq!(
        part.find_features(&asked).unwrap_err().code,
        FaultCode::NotFound
    );
    let topology = part.topology().unwrap();
    assert_eq!(topology.find_features(&asked).unwrap().len(), 0);
    let nearest = topology.nearest_feature(&asked, at(0.0, 0.0, 0.0));
    assert_eq!(nearest.unwrap_err().code, FaultCode::NotFound);
    // a plain block has nothing that could come near
    let block = Solid::block(mm(1.0), mm(1.0), mm(1.0), Point3::ORIGIN).unwrap();
    let fault = block.find_feature(&asked).unwrap_err();
    assert!(fault.to_string().contains("no features at all"), "{fault}");
}

#[test]
fn a_search_that_fits_several_or_has_a_wrong_number_says_so() {
    let part = part();
    let topology = part.topology().unwrap();
    let code = |finder: FeatureFinder| part.find_feature(&finder).unwrap_err().code;
    assert_eq!(code(features()), FaultCode::Several);
    let bad = features().with_radius(mm(-1.0));
    assert_eq!(code(bad), FaultCode::OutOfRange);
    let bad = features().along_up_to(Direction::Z, degrees(400.0));
    assert_eq!(code(bad), FaultCode::OutOfRange);
    // both are 17.5 mm from there
    let middle = topology.nearest_feature(&features(), at(-2.5, 0.0, 10.0));
    assert_eq!(middle.unwrap_err().code, FaultCode::Several);
    let near = topology.nearest_feature(&features(), at(1.0, 3.0, 0.0));
    assert_eq!(near.unwrap().radius(), Some(mm(2.0)));
}

#[test]
fn a_feature_of_another_solid_is_refused_with_the_one_most_like_it() {
    let before = part();
    let shaft = before.find_feature(&features().bosses()).unwrap();
    let after = before.moved(at(0.0, 0.0, 5.0)).unwrap();
    let fault = after.topology().unwrap().flats_on(&shaft).unwrap_err();
    assert_eq!(fault.code, FaultCode::WrongSolid);
    let text = fault.to_string();
    assert!(
        text.contains("boss, 5 mm, 15 mm high, at (-20, 0, 15) along z"),
        "{text}"
    );
}

#[test]
fn the_faces_of_a_feature_can_get_a_name() {
    let part = part();
    let hole = part.find_feature(&features().holes()).unwrap();
    let named = part.with_faces_named("screw", &hole.faces()).unwrap();
    assert_eq!(named.face_names(), ["screw"]);
}

#[test]
fn a_pocket_and_a_post_have_the_sizes_of_their_outlines() {
    let block = Solid::block(mm(40.0), mm(30.0), mm(10.0), Point3::ORIGIN).unwrap();
    let room = Solid::block(mm(12.0), mm(8.0), mm(6.0), at(-8.0, 0.0, 5.0)).unwrap();
    let stud = Solid::block(mm(5.0), mm(5.0), mm(6.0), at(10.0, 0.0, 6.0)).unwrap();
    let part = block.cut(&room).unwrap().join(&stud).unwrap();
    let pocket = part.find_feature(&features().pockets().blind()).unwrap();
    let FeatureKind::Pocket {
        shape: OutlineShape::Rectangle { width, length },
        depth,
        through: false,
    } = pocket.kind()
    else {
        panic!("{pocket}")
    };
    assert_near(width, 8.0);
    assert_near(length, 12.0);
    assert_near(depth, 3.0);
    let post = part.find_feature(&features().posts()).unwrap();
    assert!(matches!(post.kind(), FeatureKind::Post { height, .. }
        if (height.in_mm() - 4.0).abs() < 1e-9));
}
