use feruscad_kernel::{Direction, InspectErrorKind, Size, v3};

use super::super::support::stood;
use super::parts::{UP, any, drilled, told};

/// A bar with three holes of 4.2 mm through it, and one of 2 mm with a floor
fn bar() -> feruscad_kernel::Solid {
    let mut part = stood(60.0, 20.0, 5.0);
    for x in [10.0, 30.0, 50.0] {
        part = drilled(&part, v3(x, 10.0, 5.0), 2.1, None);
    }
    drilled(&part, v3(20.0, 10.0, 5.0), 1.0, Some(2.0))
}

#[test]
fn a_feature_is_picked_by_what_it_is_and_where() {
    let part = bar();
    let t = part.topology().unwrap();
    let all = t.features();
    let count = |finder| all.find(&finder).unwrap().count();
    assert_eq!(all.len(), 4);
    assert_eq!(count(any().holes()), 4);
    assert_eq!(count(any().holes().with_radius(2.1)), 3);
    assert_eq!(count(any().along(UP, 0.1)), 4);
    assert_eq!(count(any().along(UP.reversed(), 0.1)), 4);
    assert_eq!(count(any().along(Direction::X, 0.1)), 0);
    assert_eq!(
        count(any().within(v3(0.0, 0.0, 0.0), v3(25.0, 20.0, 6.0))),
        2
    );
    assert_eq!(count(any().blind().or(any().at(v3(50.0, 10.0, 5.0)))), 2);
    let small = all.one(&any().holes().blind()).unwrap();
    assert_eq!(small.number(), 1);
    assert!(all.numbered(1).unwrap().is_same(small));
    assert_eq!(
        small.to_string(),
        "hole, 2 mm, blind, 2 mm deep, flat floor, at (20, 10, 5) along -z"
    );
    let near = all.nearest(&any().through(), v3(33.0, 9.0, 0.0)).unwrap();
    assert!((near.at() - v3(30.0, 10.0, 5.0)).len() < 1e-6);
    assert_eq!(all.one(&any().at(v3(50.0, 10.0, 5.0))).unwrap().number(), 4);
}

#[test]
fn the_faces_of_a_feature_are_its_walls_and_its_floor() {
    let part = bar();
    let t = part.topology().unwrap();
    let all = t.features();
    let small = all.one(&any().blind()).unwrap();
    let chosen = small.faces();
    let on = chosen.triangles_on(&part).unwrap();
    let area = on.iter().map(|&k| part.normal(k).len() / 2.0).sum::<f64>();
    // the wall of 2 x 2 mm and the floor, less what the facets take off
    let exact = std::f64::consts::PI * (2.0 * 2.0 + 1.0);
    assert!(area < exact && area > 0.98 * exact, "{area}");
    assert_eq!(small.face_ids().len(), 2);
    assert!(chosen.triangles_on(&stood(1.0, 1.0, 1.0)).is_err());
}

#[test]
fn a_search_without_one_answer_says_why() {
    let part = bar();
    let t = part.topology().unwrap();
    let all = t.features();
    let one = |finder| all.one(&finder).map(|f| f.number()).unwrap_err().kind;
    assert_eq!(one(any().slots()), InspectErrorKind::NotFound);
    assert_eq!(one(any().holes()), InspectErrorKind::Several);
    for number in [0, 5] {
        let kind = all.numbered(number).unwrap_err().kind;
        assert_eq!(kind, InspectErrorKind::NotFound);
    }
    // two holes are equally far from a point between them
    let between = all.nearest(&any().through(), v3(40.0, 10.0, 5.0));
    assert_eq!(between.unwrap_err().kind, InspectErrorKind::Several);
    for bad in [
        any().with_radius(-1.0),
        any().with_radius(f64::NAN),
        any().along(Direction::X, 400.0),
        any().at(v3(1e12, 0.0, 0.0)),
        any().within(v3(0.0, 0.0, 0.0), v3(f64::NAN, 0.0, 0.0)),
    ] {
        assert_eq!(
            all.find(&bad).unwrap_err().kind,
            InspectErrorKind::BadNumber
        );
    }
    let nowhere = all.nearest(&any(), v3(f64::NAN, 0.0, 0.0));
    assert_eq!(nowhere.unwrap_err().kind, InspectErrorKind::BadNumber);
}

#[test]
fn a_miss_tells_the_feature_that_comes_nearest() {
    let part = bar();
    let t = part.topology().unwrap();
    let all = t.features();
    let asked = any().holes().with_radius(1.5).blind();
    let miss = all.near_miss(&asked).unwrap().unwrap();
    assert!(miss.part.is_same(all.numbered(1).unwrap()));
    assert_eq!(miss.missing.len(), 1);
    let sizes = miss.missing[0].sizes.unwrap();
    let (Size::Length(found), Size::Length(wanted)) = (sizes.found, sizes.wanted) else {
        panic!("{sizes:?}")
    };
    assert!((found - 1.0).abs() < 1e-9 && wanted == 1.5);
    assert_eq!(
        miss.to_string(),
        format!("{}, which is not of radius 1.5 mm", told(&part)[0])
    );
    // no miss where one fits
    assert!(all.near_miss(&any().blind()).unwrap().is_none());
}

#[test]
fn a_part_without_features_has_none() {
    assert_eq!(told(&stood(3.0, 4.0, 5.0)), [""; 0]);
}
