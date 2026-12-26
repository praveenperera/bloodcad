//! What a model hears when it puts drawings on the faces of a part

use feruscad::{
    Budget, Direction, Drawing, FaceName, Fault, FaultCode, FaultPlace, Length, Loop, Path, Plane,
    Point2, Point3, Projection, Quantity, Result, Skin, Solid, Surface, degrees, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn rod(radius: f64, height: f64, foot: Point3) -> Solid {
    Solid::cylinder(mm(radius), mm(height), foot).unwrap()
}

/// A tube with a wall of 2 mm
fn tube() -> Solid {
    rod(10.0, 20.0, Point3::ORIGIN)
        .cut(&rod(8.0, 30.0, at(0.0, 0.0, -5.0)))
        .unwrap()
}

/// Its wall in front, with the drawing upright
fn front(part: &Solid) -> Skin {
    part.skin_at(at(0.0, -10.0, 10.0), Direction::Z).unwrap()
}

fn bar(width: f64, height: f64) -> Drawing {
    Loop::rectangle(mm(width), mm(height)).unwrap().into()
}

#[track_caller]
fn fault<T: std::fmt::Debug>(made: Result<T>, code: FaultCode) -> Fault {
    let fault = made.unwrap_err();
    assert_eq!(fault.code, code, "{fault}");
    assert!(!fault.hints.is_empty(), "{fault}");
    fault
}

/// The length that would have worked instead of the one that was asked for
#[track_caller]
fn what_works(fault: &Fault, asked: f64) -> Length {
    let found: Length = fault.measured.unwrap().typed().unwrap();
    assert!((found - mm(asked)).abs() < mm(1e-9), "{fault}");
    fault.required.unwrap().typed().unwrap()
}

#[test]
fn a_part_gets_a_raised_an_engraved_and_a_cut_drawing() {
    let part = tube();
    let on = front(&part);
    let label = bar(8.0, 4.0);
    // the sides stand square to the wall, so the block gets wider outwards
    let raised = part.raised(&label, &on, mm(1.0)).unwrap();
    let added = (raised.volume() - part.volume()).in_mm3();
    assert!((added - 32.0 * 10.5 / 10.0).abs() < 0.1, "{added}");
    let engraved = part.engraved(&label, &on, mm(1.0)).unwrap();
    let taken = (part.volume() - engraved.volume()).in_mm3();
    assert!((taken - 32.0 * 9.5 / 10.0).abs() < 0.2, "{taken}");
    let slot = part.pierced(&label, &on).unwrap();
    let taken = (part.volume() - slot.volume()).in_mm3();
    assert!((taken - 32.0 * 9.0 / 10.0 * 2.0).abs() < 0.2, "{taken}");
    // the far side of the tube stays whole
    let back = slot.nearest_to(at(0.0, 10.0, 10.0)).unwrap();
    assert!(back.distance_to(at(0.0, 10.0, 10.0)) < mm(0.02));

    // the new faces take a name, and the label has the exact shape of a wall of 11 mm
    let named = raised.with_new_faces_named("label", &part).unwrap();
    let top = named
        .topology()
        .unwrap()
        .faces()
        .iter()
        .filter_map(|f| match f.surface() {
            Surface::Cylinder { radius, hollow, .. } => Some((radius, hollow)),
            _ => None,
        })
        .any(|(radius, hollow)| radius == mm(11.0) && !hollow);
    assert!(top);
    assert!(named.named_faces(&FaceName::feature("label")).is_ok());
}

#[test]
fn a_skin_tells_where_a_point_of_the_drawing_goes() {
    let part = tube();
    let on = front(&part);
    let quarter = on.turn_length().unwrap() / 4.0;
    let side = on.place((quarter, mm(3.0)), mm(1.0));
    // to the right for a reader in front of the part
    assert!(side.distance_to(at(11.0, 0.0, 13.0)) < mm(1e-9), "{side}");
    let back = on.point(side);
    assert!((back.x - quarter).abs() < mm(1e-9) && (back.y - mm(3.0)).abs() < mm(1e-9));
    // an outline that follows the edge of the face goes back onto it
    let wall = part
        .unrolled_at(at(0.0, -10.0, 10.0), Direction::Z)
        .unwrap();
    assert_eq!(wall.skin(), on);
    let frame = wall.outline().drawing().offset(mm(-1.0)).unwrap();
    let framed = part.raised(&frame, &wall.skin(), mm(0.5)).unwrap();
    assert!((framed.bounds().high().x - mm(10.5)).abs() < mm(0.02));
}

#[test]
fn a_cut_that_breaks_through_hears_the_deepest_that_does_not() {
    let part = tube();
    let on = front(&part);
    let cut = |depth: Length| part.engraved(&bar(4.0, 2.0), &on, depth);
    let through = fault(cut(mm(2.5)), FaultCode::ThroughWall);
    let most = what_works(&through, 2.5);
    // facets of the bore stand 0.01 mm out of it
    assert!(most > mm(1.95) && most < mm(2.0), "{most}");
    assert!(cut(most).unwrap().volume() < part.volume());
    let Some(FaultPlace::Space(place)) = through.place else {
        panic!("{through}")
    };
    assert!((place.y + mm(8.0)).abs() < mm(1.0), "{place}");
    let solid = rod(10.0, 20.0, Point3::ORIGIN);
    let deep = solid.engraved(&bar(4.0, 2.0), &front(&solid), mm(12.0));
    let most = what_works(&fault(deep, FaultCode::DetailTooDeep), 12.0);
    assert!(most > mm(9.9) && most < mm(10.0), "{most}");
    let none = fault(
        solid.pierced(&bar(4.0, 2.0), &front(&solid)),
        FaultCode::DetailTooDeep,
    );
    assert!(none.hints[0].contains("no space behind"), "{none}");

    // the same along a direction, through a plate that is 3 mm thick
    let plate = Solid::block(mm(20.0), mm(20.0), mm(3.0), Point3::ORIGIN).unwrap();
    let down = Plane::facing(at(0.0, 0.0, 9.0), Direction::Z).unwrap();
    let cut = |depth: Length| plate.engraved_along(&bar(4.0, 2.0), down, depth);
    let through = fault(cut(mm(3.0)), FaultCode::ThroughWall);
    let most = what_works(&through, 3.0);
    assert_eq!(most, mm(2.99));
    assert_eq!(cut(most).unwrap().least_depth, most);
}

#[test]
fn a_label_below_a_step_hears_how_high_it_may_be() {
    // an overhang 1.5 mm over the floor
    let floor = Solid::block(mm(20.0), mm(20.0), mm(2.0), at(0.0, 0.0, -1.0)).unwrap();
    let post = Solid::block(mm(2.0), mm(20.0), mm(4.0), at(-9.0, 0.0, 1.0)).unwrap();
    let roof = Solid::block(mm(20.0), mm(20.0), mm(2.0), at(0.0, 0.0, 2.5)).unwrap();
    let part = floor.join(&post).unwrap().join(&roof).unwrap();
    let on = part.skin_at(at(3.0, 0.0, 0.0), Direction::Y).unwrap();
    let raise = |height: Length| part.raised(&bar(4.0, 2.0), &on, height);
    let hidden = fault(raise(mm(2.0)), FaultCode::Blocked);
    let most = what_works(&hidden, 2.0);
    assert!(most >= mm(1.48) && most < mm(1.5), "{most}");
    assert!(raise(most).is_ok());
}

#[test]
fn a_drawing_that_does_not_fit_hears_the_size_that_does() {
    let part = tube();
    let on = front(&part);
    let raise = |width: Length| {
        let band = Loop::rectangle(width, mm(2.0)).unwrap();
        part.raised(&band.into(), &on, mm(0.5))
    };
    let long = fault(raise(mm(70.0)), FaultCode::OverlapsItself);
    let most = what_works(&long, 70.0);
    assert_eq!(most, mm(62.83));
    assert!(raise(most).is_ok());

    let ball = Solid::sphere(mm(10.0), Point3::ORIGIN).unwrap();
    let on = ball.skin_at(at(10.0, 0.0, 0.0), Direction::Z).unwrap();
    let dot = |radius: Length| {
        let dot = Loop::circle(radius).unwrap();
        ball.engraved(&dot.into(), &on, mm(0.5))
    };
    let far = fault(dot(mm(14.0)), FaultCode::TooSteep);
    let most = what_works(&far, 14.0);
    assert_eq!(most, mm(11.3));
    assert!(dot(most).is_ok());

    // over an end of the tube no height helps
    let off = fault(
        part.raised(&bar(4.0, 24.0), &front(&part), mm(0.5)),
        FaultCode::OffFace,
    );
    assert_eq!((off.measured, off.required), (None, None));
    assert!(off.place.is_some());
    let none = part.raised(&bar(4.0, 2.0), &front(&part), mm(0.0));
    fault(none, FaultCode::BadSize);
}

#[test]
fn a_drawing_falls_onto_a_leaning_face_and_tells_its_stretch() {
    let ball = Solid::sphere(mm(10.0), Point3::ORIGIN).unwrap();
    let plane = Plane::facing(at(30.0, 0.0, 0.0), Direction::X).unwrap();
    let dot: Drawing = Loop::circle(mm(8.0)).unwrap().into();
    let steep = fault(ball.raised_along(&dot, plane, mm(1.0)), FaultCode::TooSteep);
    assert_eq!(steep.required, Some(Quantity::number(1.25)));
    let found = steep.measured.unwrap().value;
    assert!(found > 1.0 / 0.6, "{steep}");
    let wide = Projection::from(plane).with_stretch(2.0).unwrap();
    let made = ball.raised_along(&dot, wide, mm(1.0)).unwrap();
    assert_eq!(made.longest_stretch, found);
    let thin = mm(1.0) / found;
    assert!((made.least_depth - thin).abs() < mm(1e-12));
    assert!((made.solid.bounds().high().x - mm(11.0)).abs() < mm(0.02));
    for bad in [0.9, f64::NAN, f64::INFINITY] {
        let refused = Projection::from(plane).with_stretch(bad);
        assert_eq!(refused.unwrap_err().code, FaultCode::OutOfRange);
    }
}

#[test]
fn a_place_without_a_surface_or_a_face_that_only_bends_is_refused() {
    let part = tube();
    let off = part.skin_at(at(0.0, -11.0, 10.0), Direction::Z);
    let off = fault(off, FaultCode::NotFound);
    assert_eq!(off.subject, "place on a face");
    let rim = part.skin_at(at(0.0, -10.0, 20.0), Direction::Z);
    fault(rim, FaultCode::Several);
    let out = part.skin_at(at(0.0, -10.0, 10.0), Direction::Y);
    fault(out, FaultCode::ParallelDirections);
}

#[test]
fn a_budget_ends_the_search_for_a_size_that_fits() {
    let part = tube();
    let on = front(&part);
    let deep = || part.engraved(&bar(4.0, 2.0), &on, mm(2.5));
    let spent = Budget::new().time(std::time::Duration::ZERO).run(deep);
    assert_eq!(spent.unwrap_err().code, FaultCode::OverBudget);
    let turned = bar(4.0, 2.0).turned(degrees(45.0)).unwrap();
    assert!(part.engraved(&turned, &on, mm(1.0)).is_ok());
}

#[test]
fn a_line_on_a_face_goes_around_the_part_and_keeps_off_the_tip_of_a_cone() {
    let on = front(&tube());
    // two turns that climb by 8 mm
    let around = on.turn_length().unwrap();
    let climb = Path::start(Point2::ORIGIN)
        .unwrap()
        .line((2.0 * around, mm(8.0)))
        .unwrap();
    let coil = climb.on_skin(&on).unwrap();
    assert!(coil.end().distance_to(at(0.0, -10.0, 18.0)) < mm(1e-6));
    assert!(coil.length() > 2.0 * around && coil.length() < 2.0 * around + mm(1.0));

    let hat = Solid::cone(mm(20.0), mm(0.0), mm(20.0), Point3::ORIGIN).unwrap();
    let side = hat.skin_at(at(0.0, -10.0, 10.0), Direction::Z).unwrap();
    // the tip lies 14.1 mm up the side
    let behind = Path::start((mm(-5.0), mm(17.0)))
        .unwrap()
        .line((mm(5.0), mm(17.0)))
        .unwrap();
    fault(behind.on_skin(&side), FaultCode::OverlapsItself);
    let into = Path::start(Point2::ORIGIN)
        .unwrap()
        .line((mm(0.0), mm(200.0_f64.sqrt())))
        .unwrap();
    let tip = fault(into.on_skin(&side), FaultCode::DetailTooDeep);
    assert!(matches!(tip.place, Some(FaultPlace::Space(p)) if (p.z - mm(20.0)).abs() < mm(0.01)));
}

#[test]
fn a_drawing_lands_below_its_plane_and_a_plane_in_the_material_is_refused() {
    // a floor up to 4 mm and a roof from 16 to 20 mm on a post at the left
    let slab = |x: f64, width: f64, low: f64, high: f64| {
        let middle = at(x, 0.0, f64::midpoint(low, high));
        Solid::block(mm(width), mm(20.0), mm(high - low), middle).unwrap()
    };
    let part = slab(0.0, 20.0, 0.0, 4.0)
        .join(&slab(-9.0, 2.0, 1.0, 19.0))
        .unwrap()
        .join(&slab(0.0, 20.0, 16.0, 20.0))
        .unwrap();
    let plane = |z: f64| Plane::facing(at(0.0, 0.0, z), Direction::Z).unwrap();
    let dot = bar(4.0, 4.0);
    // from above the bar goes onto the roof, and from in between onto the floor
    for (from, high) in [(30.0, 21.0), (10.0, 20.0)] {
        let made = part.raised_along(&dot, plane(from), mm(1.0)).unwrap();
        assert!((made.solid.bounds().high().z - mm(high)).abs() < mm(1e-6));
        let more = made.solid.volume() - part.volume();
        assert!((more / (mm(4.0) * mm(4.0) * mm(1.0)) - 1.0).abs() < 1e-6);
        let inlay = feruscad::Inlay::new(mm(1.0));
        let laid = part.inlaid_along(&dot, plane(from), inlay).unwrap();
        let top = if from > 20.0 { 20.0 } else { 4.0 };
        assert!((laid.inlay.bounds().high().z - mm(top)).abs() < mm(1e-6));
        assert_eq!(laid.inlay.surface_count(), 1);
    }
    for from in [2.0, 18.0] {
        let inside = part.engraved_along(&dot, plane(from), mm(1.0));
        let inside = fault(inside, FaultCode::Blocked);
        assert!(inside.to_string().contains("in front of"), "{inside}");
    }
    let under = part.raised_along(&dot, plane(-1.0), mm(1.0));
    fault(under, FaultCode::OffFace);

    // a bar raised all the way through the roof reports the roof, not its foot on the floor
    let through = fault(
        part.raised_along(&dot, plane(10.0), mm(17.0)),
        FaultCode::Blocked,
    );
    assert!(matches!(
        through.place,
        Some(FaultPlace::Space(p)) if (p.z - mm(16.0)).abs() < mm(0.05)
    ));
    let most = what_works(&through, 17.0);
    assert!((most - mm(11.99)).abs() < mm(0.02), "{through}");
}
