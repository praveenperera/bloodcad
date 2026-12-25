use crate::*;

fn area_of(parts: &[Drawing]) -> f64 {
    parts.iter().map(Drawing::area).sum()
}

fn joined(parts: &[Drawing]) -> Drawing {
    Drawing::join_all(&parts.iter().collect::<Vec<_>>()).unwrap()
}

#[test]
fn strokes_that_are_too_thin_are_found_and_corners_are_not() {
    // two plates of 10 x 10 with a bridge of 4 x 0.8 between them
    let bridge = joined(&[
        plate_at(-7.0, 0.0, 10.0, 10.0),
        plate_at(7.0, 0.0, 10.0, 10.0),
        plate(6.0, 0.8),
    ]);
    assert_eq!(bridge.thin_parts(0.8).unwrap().len(), 0);
    assert_eq!(bridge.thin_parts(0.7).unwrap().len(), 0);
    let found = bridge.thin_parts(1.0).unwrap();
    // a disc of 1 mm sinks into both ends. Its radius is half a slack below 0.5
    let r = 0.4995_f64;
    let lens = r * r * trig::asin(0.4 / r) - 0.4 * (r * r - 0.16).sqrt();
    assert_eq!(found.len(), 1);
    assert_near(found[0].area(), 4.0 * 0.8 - 2.0 * lens, 1e-6);
    assert!(found[0].bounds().center().len() < 1e-9);
    // plain plates have eight thin corners, but no thin stroke
    assert_eq!(plate(10.0, 6.0).thin_parts(2.0).unwrap().len(), 0);
    // nothing is wide enough
    let all = bridge.thin_parts(50.0).unwrap();
    assert_near(area_of(&all), bridge.area(), 1e-9);
    for bad in [0.0, -1.0, f64::NAN, 1e-3] {
        let made = bridge.thin_parts(bad).map(|found| found.len());
        assert_eq!(made.map_err(|e| e.kind), Err(ShapeErrorKind::BadSize));
    }
}

#[test]
fn of_two_wedges_only_the_one_sharper_than_30_degrees_has_a_thin_tip() {
    for (half, count) in [(1.0, 1), (4.0, 0)] {
        let wedge = polygon(&[(0.0, 0.0), (10.0, -half), (10.0, half)]);
        assert_eq!(wedge.thin_parts(0.5).unwrap().len(), count, "{half}");
    }
}

#[test]
fn whiskers_walls_and_dots_are_thin() {
    let whisker = plate(10.0, 10.0)
        .join(&plate_at(6.0, 0.0, 4.0, 0.5))
        .and_then(|d| d.thin_parts(0.8))
        .unwrap();
    assert_eq!(whisker.len(), 1);
    assert_near(whisker[0].bounds().high().x, 8.0, 1e-9);
    let wall = disc(10.0, 0.0, 0.0)
        .cut(&disc(3.0, 6.6, 0.0))
        .and_then(|d| d.thin_parts(0.8))
        .unwrap();
    assert_eq!(wall.len(), 1);
    assert_eq!(wall[0].side_of(v2(9.8, 0.0)), PointSide::Inside);
    assert_eq!(wall[0].side_of(v2(-9.0, 0.0)), PointSide::Outside);
    let dots = joined(&[plate(3.0, 3.0), disc(0.3, 5.0, 0.0)]);
    let dots = dots.thin_parts(1.0).unwrap();
    assert_eq!(dots.len(), 1);
    assert_near(dots[0].area(), 0.09 * PI, 1e-9);
}

#[test]
fn parts_that_meet_in_a_point_come_on_their_own() {
    // a bar across the middle of a rhombus leaves two triangles, a square on its corners four
    let rhombus = polygon(&[(5.0, 0.0), (0.0, 5.0), (-5.0, 0.0), (0.0, -5.0)]);
    let square = plate(5.0, 5.0);
    assert_eq!(rhombus.cut_parts(&plate(20.0, 1.0)).unwrap().len(), 2);
    assert_refused(rhombus.cut(&square), ShapeErrorKind::Touching);
    let four = rhombus.cut_parts(&square).unwrap();
    assert_eq!(four.len(), 4);
    for p in &four {
        assert_near(p.area(), 25.0 / 4.0, 1e-9);
        assert_sound(&raised(p, 1.0));
    }
    // two discs that touch the sides of a plate leave its corners and the middle between them
    let two = joined(&[disc(1.0, -1.5, 0.0), disc(1.0, 1.5, 0.0)]);
    let holes = plate(5.0, 2.0).cut_parts(&two).unwrap();
    assert_eq!(holes.len(), 5);
    assert_near(area_of(&holes), 10.0 - 2.0 * PI, 1e-9);
    assert_eq!(rhombus.cut_parts(&rhombus).unwrap().len(), 0);
    let whole = rhombus.cut_parts(&plate_at(50.0, 0.0, 5.0, 5.0)).unwrap();
    assert_near(area_of(&whole), 50.0, 1e-9);
}

#[test]
fn an_opened_drawing_can_be_cut_from_its_own() {
    // the upper half of an X whose corners are nearly straight, as fonts have them
    let x = polygon(&[
        (3.254883, 0.0),
        (4.979004, 2.513672),
        (5.241272, 2.912476),
        (5.458801, 3.260254),
        (5.631592, 3.557007),
        (6.09082, 4.398926),
        (6.321472, 3.965881),
        (6.546021, 3.552979),
        (6.715637, 3.258484),
        (6.929138, 2.912048),
        (7.186523, 2.513672),
        (8.854248, 0.0),
        (11.770752, 0.0),
        (7.524902, 6.21167),
        (4.721191, 6.13916),
        (0.410889, 0.0),
    ]);
    for w in [0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0] {
        let wide = x
            .offset(-w, CornerJoin::Round)
            .and_then(|d| d.offset(w, CornerJoin::Round))
            .unwrap();
        // opening never adds anything
        let lost = area_of(&x.cut_parts(&wide).unwrap());
        assert_near(lost, x.area() - wide.area(), 1e-4);
        // its strokes are 2.3 mm wide, and the notch between them ends 1.775 mm below the edge
        let found = x.thin_parts(2.0 * w).unwrap();
        assert_eq!(found.len(), usize::from(2.0 * w > 1.775));
        for f in found {
            assert_near(f.bounds().center().x, 6.09, 0.1);
            assert!(f.bounds().low().y > 5.9);
        }
    }
}

#[test]
fn walls_that_a_corner_makes_thin_are_found() {
    // a groove, a diamond and a slot with a point, each 0.1 mm or 0.8 mm away from the lower edge
    let grooved = polygon(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 5.0),
        (14.9, 5.0),
        (10.0, 0.1),
        (5.1, 5.0),
        (0.0, 5.0),
    ]);
    let diamond = polygon(&[(0.0, -1.9), (3.0, 1.1), (0.0, 4.1), (-3.0, 1.1)]);
    let pierced = plate_at(0.0, 3.0, 10.0, 10.0).cut(&diamond).unwrap();
    let slotted = polygon(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 5.0),
        (10.1, 5.0),
        (10.0, 0.8),
        (9.9, 5.0),
        (0.0, 5.0),
    ]);
    for (d, at, wall) in [
        (grooved, v2(10.0, 0.0), 0.1),
        (pierced, v2(0.0, -2.0), 0.1),
        (slotted, v2(10.0, 0.0), 0.8),
    ] {
        let found = d.thin_parts(1.0).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].side_of(at + v2(0.0, 0.05)), PointSide::Inside);
        assert_eq!(d.thin_parts(0.95 * wall).unwrap().len(), 0);
    }
}

#[test]
fn a_part_that_meets_itself_ends_before_that_point() {
    // a disc in a plate that touches its lower side leaves a frame that is open there
    let plate = plate(10.0, 10.0);
    let left = plate.cut_parts(&disc(2.0, 0.0, -3.0)).unwrap();
    assert_eq!((left.len(), left[0].loops().count()), (1, 1));
    assert_near(left[0].area(), 100.0 - 4.0 * PI, 1e-6);
    assert_eq!(left[0].side_of(v2(0.0, -5.0)), PointSide::Outside);
    assert_eq!(left[0].side_of(v2(0.1, -4.999)), PointSide::Inside);
    assert_sound(&raised(&left[0], 1.0));
    // a square that stands on its corner on the side of a hole, so the material is wide there
    let room = plate.cut(&plate_at(0.0, 0.0, 4.0, 4.0)).unwrap();
    let square = polygon(&[(2.0, 0.0), (3.5, -1.5), (5.0, 0.0), (3.5, 1.5)]);
    let stood = room.cut_parts(&square).unwrap();
    assert_eq!(stood.len(), 1);
    assert_near(stood[0].area(), 84.0 - 4.5, 1e-5);
    assert_sound(&raised(&stood[0], 1.0));
}
