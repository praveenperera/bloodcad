//! Parts cut into pieces, parts of another size, and roofs over drawings

use feruscad::{
    Direction, Drawing, FaultCode, Loop, Plane, Point3, Resize, Solid, degrees, faces, mm,
};

fn block(x: f64, y: f64, z: f64) -> Solid {
    Solid::block(mm(x), mm(y), mm(z), Point3::ORIGIN).unwrap()
}

#[track_caller]
fn assert_near(found: f64, wanted: f64) {
    assert!((found - wanted).abs() < 1e-6, "{found} is not {wanted}");
}

fn volume(s: &Solid) -> f64 {
    s.volume().in_mm3()
}

#[test]
fn a_plane_cuts_a_part_in_two() {
    let part = block(10.0, 8.0, 6.0);
    let at = |z: f64| Plane::facing((mm(0.0), mm(0.0), mm(z)), Direction::Z).unwrap();
    let halves = part.halved(at(1.0)).unwrap();
    assert_near(volume(&halves.front.unwrap()), 160.0);
    assert_near(volume(&halves.back.unwrap()), 320.0);
    let halves = part.halved(at(5.0)).unwrap();
    assert!(halves.front.is_none());
    assert_near(volume(&halves.back.unwrap()), 480.0);
}

#[test]
fn tools_cut_a_part_into_pieces_without_a_loss() {
    let bar = block(12.0, 2.0, 2.0);
    let pieces = bar.split_by(&[block(4.0, 3.0, 3.0)]).unwrap();
    let mut volumes: Vec<f64> = pieces.iter().map(volume).collect();
    volumes.sort_by(f64::total_cmp);
    assert_eq!(volumes.len(), 3);
    for v in volumes {
        assert_near(v, 16.0);
    }
}

#[test]
fn a_part_gets_the_size_it_should_have() {
    let part = block(10.0, 8.0, 6.0);
    let size = |to: Resize| {
        let size = part.resized(to).unwrap().bounds().size();
        [size.x.in_mm(), size.y.in_mm(), size.z.in_mm()]
    };
    assert_eq!(
        size(Resize::x(mm(25.0)).in_proportion()),
        [25.0, 20.0, 15.0]
    );
    assert_eq!(size(Resize::y(mm(4.0)).and_z(mm(9.0))), [10.0, 4.0, 9.0]);
    let fault = part.resized(Resize::z(mm(0.0))).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadSize);
}

#[test]
fn a_drawing_gets_a_roof() {
    let house: Drawing = Loop::rectangle(mm(10.0), mm(6.0)).unwrap().into();
    let roof = house.roof(degrees(45.0)).unwrap();
    assert_near(roof.bounds().size().z.in_mm(), 3.0);
    assert_near(volume(&roof), 72.0);
    // four slopes and the floor
    let slopes = roof
        .topology()
        .unwrap()
        .find_faces(&faces().flat())
        .unwrap();
    assert_eq!(slopes.len(), 5);
    assert_eq!(
        house.roof(degrees(90.0)).unwrap_err().code,
        FaultCode::BadAngle
    );
}
