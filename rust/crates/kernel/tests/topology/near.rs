//! What a message can say when a face, an edge or a corner is not there

use feruscad_kernel::{
    Direction, EdgeFinder, FaceFinder, FaceName, ORIGIN, Size, SizeGap, Solid, VertexFinder, v3,
};

use super::support::{around, assert_near, rod, shifted, stood};

const UP: Direction = Direction::Z;

fn drilled(radius: f64) -> Solid {
    let plate = stood(30.0, 20.0, 5.0).named("plate").unwrap();
    let bore = rod(radius, 20.0, v3(10.0, 10.0, 0.0), UP);
    plate.cut(&bore.named("bore").unwrap()).unwrap()
}

#[test]
fn the_face_that_lacks_the_least_is_the_near_miss() {
    let s = drilled(3.2);
    let t = s.topology().unwrap();
    let asked = FaceFinder::new().cylinder().with_radius(3.0);
    let miss = t.near_miss_face(&asked).unwrap().unwrap();
    assert_eq!(
        miss.to_string(),
        "hollow cylinder face with a radius of 3.2 mm, 100.4592 mm2 around (10, 10, 2.5), \
         which is not round with a radius of 3 mm"
    );
    let sizes = SizeGap {
        found: Size::Length(3.2),
        wanted: Size::Length(3.0),
    };
    assert_eq!(miss.missing[0].sizes, Some(sizes));
    // what fits has no near miss
    let any = FaceFinder::new().cylinder();
    assert!(t.near_miss_face(&any).unwrap().is_none());
    // of two that lack one thing each, the one that is less off
    let high = FaceFinder::new().facing(UP, 0.0).at_distance(6.0, ORIGIN);
    let miss = t.near_miss_face(&high).unwrap().unwrap();
    assert_eq!(miss.part.outward(), Some(UP));
    assert_eq!(miss.missing[0].asked, "6 mm from (0, 0, 0)");
}

#[test]
fn edges_and_corners_have_near_misses_too() {
    let s = stood(30.0, 20.0, 5.0);
    let t = s.topology().unwrap();
    let asked = EdgeFinder::new()
        .in_direction(Direction::X, 0.0)
        .with_length(29.0);
    let miss = t.near_miss_edge(&asked).unwrap().unwrap();
    assert_eq!(miss.part.length(), 30.0);
    assert_eq!(miss.missing.len(), 1);
    assert_eq!(miss.missing[0].asked, "29 mm long");
    let round = EdgeFinder::new().round().with_radius(2.0);
    let miss = t.near_miss_edge(&round).unwrap().unwrap();
    assert_eq!(miss.missing.len(), 2);
    let corner = VertexFinder::new().at(v3(31.0, 20.0, 5.0));
    let miss = t.near_miss_vertex(&corner).unwrap().unwrap();
    assert_eq!(miss.part.at(), v3(30.0, 20.0, 5.0));
    assert_eq!(miss.missing[0].asked, "at (31, 20, 5)");
}

#[test]
fn finders_say_what_they_ask_for() {
    let window = FaceFinder::new()
        .within(ORIGIN, v3(1.0, 2.0, 3.0))
        .named(FaceName::feature("boss").side(0, 4));
    let asked = FaceFinder::new()
        .flat()
        .facing(UP, 5.0)
        .not(window)
        .or(FaceFinder::new().torus().with_area(7.5));
    assert_eq!(
        asked.to_string(),
        "(flat, facing (0, 0, 1) up to 5 degrees off, other than (in the box from (0, 0, 0) to \
         (1, 2, 3), named boss side 0 of 4)) or (part of a ring, 7.5 mm2 large)"
    );
    let edges = EdgeFinder::new().closed().between(
        FaceFinder::new().cylinder(),
        FaceFinder::new().in_direction(UP, 0.0),
    );
    assert_eq!(
        edges.to_string(),
        "without ends, between a face that is (part of a cylinder) and one that is (facing \
         (0, 0, 1) or away from it)"
    );
    assert_eq!(FaceFinder::new().to_string(), "any");
}

#[test]
fn a_gone_face_leads_to_the_nearest_one_and_to_what_is_left_of_its_feature() {
    let bore = rod(2.0, 10.0, v3(10.0, 10.0, 8.0), UP);
    let bore = bore.named("bore").unwrap();
    // the floor of the hole is at 3 mm, and this plate ends above it
    let plate = shifted(&stood(20.0, 20.0, 2.0), 0.0, 0.0, 3.5);
    let part = plate.named("plate").unwrap().cut(&bore).unwrap();
    let t = part.topology().unwrap();
    let floor = FaceName::feature("bore").start();
    assert!(t.named_face(&floor).is_err());
    let near = t.face_beside_gone(&floor).unwrap();
    let names: Vec<String> = t
        .names_of(near)
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    // the floor looked up, and so does the top of the plate
    assert_eq!(names, ["plate end"]);
    let left: Vec<String> = part
        .parts_of("bore")
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(left, ["bore side 0 of 1"]);
    // the surface goes along when the part moves
    let away = shifted(&part, 0.0, 0.0, 50.0);
    let t = away.topology().unwrap();
    let near = t.face_beside_gone(&floor).unwrap();
    assert_near(near.center().z, 55.5, 1e-9);
    assert!(t.face_beside_gone(&FaceName::feature("nut")).is_none());
}

#[test]
fn a_face_or_an_edge_of_the_part_before_leads_to_the_one_that_replaced_it() {
    let (old, new) = (drilled(3.0), drilled(4.0));
    let (t, u) = (old.topology().unwrap(), new.topology().unwrap());
    let bore = FaceName::feature("bore").side(0, 1);
    let wall = t.named_face(&bore).unwrap();
    assert!(
        u.face_like(wall)
            .unwrap()
            .is_same(u.named_face(&bore).unwrap())
    );
    let top = EdgeFinder::new()
        .closed()
        .within(v3(0.0, 0.0, 4.0), v3(30.0, 20.0, 6.0));
    let rim = t.find_edge(&top).unwrap();
    assert!(
        u.edge_like(rim)
            .unwrap()
            .is_same(u.find_edge(&top).unwrap())
    );
    // a ball has no edge at all
    let ball = feruscad_kernel::sphere(3.0, Default::default()).unwrap();
    assert!(ball.topology().unwrap().edge_like(rim).is_none());
}

#[test]
fn faces_that_do_not_meet_lead_to_the_edge_between_them_that_is_nearest() {
    let block = around(10.0, 10.0, 10.0, ORIGIN).named("block").unwrap();
    let t = block.topology().unwrap();
    let (top, bottom) = (
        FaceName::feature("block").end(),
        FaceName::feature("block").start(),
    );
    assert!(block.named_edges(&top, &bottom).is_err());
    let near = t.edge_toward(&top, &bottom).unwrap();
    assert_eq!(near.center().z, 5.0);
}
