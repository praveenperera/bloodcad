//! Drawings from rules, faces, wires and points, and what is said when that does not work

use bloodcad::{
    Direction, FaultCode, Loop, Path, Plane, Point2, Point3, Sketch, SketchRule, Solid, Wire,
    degrees, faces, mm,
};

fn at(x: f64, y: f64) -> Point2 {
    Point2::new(mm(x), mm(y))
}

fn above(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[test]
fn rules_that_contradict_each_other_are_named() {
    let mut sketch = Sketch::new();
    let [a, b, c] = [at(0.0, 0.0), at(9.0, 1.0), at(4.0, 5.0)].map(|p| sketch.pin(p));
    for rule in [
        SketchRule::At(a, Point2::ORIGIN),
        SketchRule::Horizontal(a, b),
        SketchRule::Distance(a, b, mm(10.0)),
        SketchRule::Angle([a, b], [a, c], degrees(90.0)),
        SketchRule::EqualLength([a, b], [a, c]),
    ] {
        sketch.require(rule);
    }
    let solved = sketch.solve().unwrap();
    assert_eq!(solved.freedom(), 0);
    let top = solved.place(c).unwrap();
    assert!(top.distance_to(at(0.0, 10.0)) < mm(1e-8), "{top}");
    sketch.require(SketchRule::Distance(b, c, mm(100.0)));
    let fault = sketch.solve().unwrap_err();
    assert_eq!(fault.code, FaultCode::Conflict);
    // the best that all of them can do is 50.5 mm for both legs, which is furthest off the 10 mm
    let named = "the rules contradict each other: two points cannot be 10mm apart";
    assert_eq!(fault.reason, named);
    let other = Sketch::new().pin(at(1.0, 1.0));
    let fault = solved.place(other).unwrap_err();
    assert_eq!(fault.code, FaultCode::WrongSketch);
}

#[test]
fn a_part_drops_into_a_pocket_of_its_shadow() {
    // a mushroom, which no pocket of its outline at the bottom would take
    let stem = Solid::cylinder(mm(3.0), mm(20.0), Point3::ORIGIN).unwrap();
    let cap = Solid::block(mm(10.0), mm(10.0), mm(2.0), above(0.0, 0.0, 9.0)).unwrap();
    let part = stem.join(&cap).unwrap();
    let seen = part.shadow(Plane::ground()).unwrap();
    assert_near(seen.area().in_mm2(), 100.0, 1e-9);
    let tray = Solid::block(mm(30.0), mm(30.0), mm(30.0), Point3::ORIGIN).unwrap();
    let hole = seen.offset(mm(0.2)).unwrap();
    let floor = Plane::ground().moved(above(0.0, 0.0, -10.0)).unwrap();
    let tray = tray
        .cut(&hole.extrude_on(floor, mm(40.0)).unwrap())
        .unwrap();
    let inside = tray.common(&part.moved(above(0.0, 0.0, 0.1)).unwrap());
    assert_eq!(inside.unwrap_err().code, FaultCode::NothingLeft);
}

#[test]
fn a_face_gives_its_outline_and_its_plane() {
    let plate = Solid::block(mm(20.0), mm(10.0), mm(4.0), Point3::ORIGIN).unwrap();
    let hole = Solid::cylinder(mm(2.0), mm(9.0), above(0.0, 0.0, -4.0)).unwrap();
    let part = plate.cut(&hole).unwrap();
    let top = part.find_face(&faces().facing(Direction::Z)).unwrap();
    let (outline, plane) = part.outline(&top).unwrap();
    assert_near(outline.area().in_mm2(), part.volume().in_mm3() / 4.0, 1e-9);
    // a lid of the same shape right on the face
    let lid = outline.extrude_on(plane, mm(1.0)).unwrap();
    assert_near(lid.bounds().low().z.in_mm(), 2.0, 1e-12);
    assert_near(lid.volume().in_mm3(), part.volume().in_mm3() / 4.0, 1e-6);
    assert!(outline.svg_path().starts_with("M "));

    let all = part.find_faces(&faces()).unwrap();
    let fault = part.outline(&all).unwrap_err();
    assert_eq!(fault.code, FaultCode::NotFlat);
}

#[test]
fn a_closed_wire_has_an_area_inside() {
    let corners = [
        above(0.0, 0.0, 5.0),
        above(8.0, 0.0, 5.0),
        above(0.0, 6.0, 5.0),
        above(0.0, 0.0, 5.0),
    ];
    let wire = Wire::lines(&corners).unwrap();
    let (area, plane) = wire.area_inside().unwrap();
    assert_near(area.area().in_mm2(), 24.0, 1e-9);
    let sail = area.extrude_on(plane, mm(1.0)).unwrap();
    assert_near(sail.bounds().high().z.in_mm(), 6.0, 1e-12);
    let open = Wire::lines(&corners[..3]).unwrap();
    let fault = open.area_inside().unwrap_err();
    assert_eq!(fault.code, FaultCode::OpenOutline);
}

#[test]
fn scanned_points_become_a_smooth_outline() {
    // points of a circle that are off by 0.05 mm in turn
    let points: Vec<Point2> = (0..120)
        .map(|i| {
            let angle = degrees(3.0 * f64::from(i));
            let radius = if i % 2 == 0 { 20.05 } else { 19.95 };
            at(radius * angle.cos(), radius * angle.sin())
        })
        .collect();
    let outline = Loop::near_points(&points, mm(0.05)).unwrap();
    assert_near(outline.area().in_mm2(), 400.0 * std::f64::consts::PI, 0.5);
    let fault = Loop::near_points(&points, mm(9.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadTolerance);
    // a side at a time keeps the corners
    let half = Path::start(at(20.0, 0.0)).unwrap();
    let half = half.near_points(&points[1..=60], mm(0.05)).unwrap();
    assert!(half.end().distance_to(points[60]) < mm(1e-12));
    let cut = half.close().unwrap();
    assert_near(cut.area().in_mm2(), 200.0 * std::f64::consts::PI, 2.0);
}
