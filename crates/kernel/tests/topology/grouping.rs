use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use feruscad_kernel::{
    Budget, Direction, Drawing, Edge, EdgeFinder, EdgeKind, Face, FaceNumber, FaceSpot, Found,
    InspectError, InspectErrorKind, Limit, Loop, Mesh, ORIGIN, Path, RoundOptions, ShapeErrorKind,
    Solid, Surface, Tolerance, Topology, V2, cone, cylinder, sphere, trig, v2, v3,
};

use super::support::{
    around, assert_at, assert_near, kinds, raised, rod, rounded_bar, shifted, stood,
};

/// The only face that a test picks
fn face_where<'t>(t: &'t Topology<'_>, keep: impl Fn(&Face) -> bool) -> &'t Face {
    let found: Found<&Face> = t.faces().iter().filter(|f| keep(f)).collect();
    found.one().unwrap()
}

fn top<'t>(t: &'t Topology<'_>) -> &'t Face {
    face_where(t, |f| f.outward() == Some(Direction::Z))
}

fn is_round(f: &Face, size: f64, off: f64) -> bool {
    matches!(f.surface(), Surface::Cylinder { radius, .. } if (radius - size).abs() <= off)
}

fn kind_of<T: std::fmt::Debug>(answer: Result<T, InspectError>) -> InspectErrorKind {
    answer.unwrap_err().kind
}

#[test]
fn a_box_has_six_faces_twelve_edges_and_eight_corners() {
    for size in [v3(0.4, 1.0, 2.0), v3(400.0, 300.0, 0.4)] {
        let s = stood(size.x, size.y, size.z);
        let t = s.topology().unwrap();
        let counts = (t.faces().len(), t.edges().len(), t.vertices().len());
        assert_eq!((counts, kinds(&t)), ((6, 12, 8), [6, 0, 0, 0, 0]));
        let lid = top(&t);
        assert_near(lid.area(), size.x * size.y, 1e-9 * size.x * size.y);
        assert_near(lid.center().z, size.z, 1e-12);
        assert_eq!(lid.bounds().low, v3(0.0, 0.0, size.z));
        assert_eq!(lid.bounds().high, size);
        assert_eq!(t.edges_of(lid).unwrap().count(), 4);
        assert_eq!(t.vertices_of(lid).unwrap().count(), 4);
        assert_eq!(t.neighbors_of(lid).unwrap().count(), 4);
        for e in t.edges() {
            assert_near(e.angle(), 90.0, 1e-9);
            assert!(e.is_convex() && matches!(e.kind(), EdgeKind::Straight { .. }));
            let [a, b] = t.faces_of(e).unwrap();
            assert!(t.edges_between(b, a).unwrap().one().unwrap().is_same(e));
        }
        for c in t.vertices() {
            assert_eq!(t.edges_at(c).unwrap().count(), 3);
            assert_eq!(t.faces_at(c).unwrap().count(), 3);
        }
    }
}

#[test]
fn a_drilled_plate_has_a_hollow_wall_with_two_closed_rims() {
    let plate = around(30.0, 20.0, 5.0, ORIGIN);
    let hole = rod(3.0, 10.0, v3(4.0, 1.0, 0.0), Direction::Z);
    let s = plate.cut(&hole).unwrap();
    let t = s.topology().unwrap();
    assert_eq!(kinds(&t), [6, 1, 0, 0, 0]);
    assert_eq!((t.edges().len(), t.vertices().len()), (14, 8));
    let wall = face_where(&t, |f| is_round(f, 3.0, 0.0));
    let Surface::Cylinder { axis, hollow, .. } = wall.surface() else {
        panic!("{wall}");
    };
    assert!(hollow && wall.outward().is_none());
    assert_near(axis.direction.vector().z.abs(), 1.0, 1e-9);
    let rims = t.edges_of(wall).unwrap().all().unwrap();
    assert_eq!(rims.len(), 2);
    for rim in rims {
        let EdgeKind::Round {
            center,
            axis,
            radius,
            whole,
        } = rim.kind()
        else {
            panic!("{rim}");
        };
        assert!(whole && rim.is_closed() && t.ends_of(rim).unwrap().is_none());
        assert_near(radius, 3.0, 1e-5);
        assert_near(axis.vector().z.abs(), 1.0, 1e-9);
        assert_at(center, v3(4.0, 1.0, center.z), 1e-5);
        assert_near(rim.angle(), 90.0, 1e-3);
    }
    let lid = top(&t);
    let outlines = t.flat_outlines_of(lid).unwrap();
    assert_eq!(outlines.holes.len(), 1);
    assert_near(outlines.outer.length(), 100.0, 1e-4);
    // the middle of the hole is in no face, a place on the plate is, and a corner is on the border
    let spot = |x, y, z| t.spot_on(lid, v3(x, y, z), 1e-4).unwrap();
    assert_eq!(spot(4.0, 1.0, 2.5), FaceSpot::Off);
    assert_eq!(spot(-8.0, 0.0, 2.5), FaceSpot::Inside);
    assert_eq!(spot(15.0, 10.0, 2.5), FaceSpot::Border);
    assert_eq!(spot(-8.0, 0.0, 9.0), FaceSpot::Off);
    let above = v3(-8.0, 0.0, 9.0);
    assert_at(t.nearest_on(lid, above).unwrap(), v3(-8.0, 0.0, 2.5), 1e-6);
    let out = t.outward_at(wall, v3(4.5, 1.0, 0.0)).unwrap();
    assert!(out.vector().x < -0.99);
    for bad in [-1.0, f64::NAN, f64::INFINITY] {
        let asked = t.spot_on(lid, ORIGIN, bad);
        assert_eq!(kind_of(asked), InspectErrorKind::BadNumber);
        let far = t.nearest_on(lid, v3(bad * 1e9, 0.0, 0.0));
        assert_eq!(kind_of(far), InspectErrorKind::BadNumber);
    }
}

#[test]
fn round_corners_stay_apart_from_the_flat_faces_they_run_into() {
    for (chord, degrees) in [(0.01, 8.0), (0.002, 3.0), (0.1, 15.0)] {
        for scale in [1.0, 40.0] {
            let tolerance = Tolerance::new(chord, degrees).unwrap();
            let s = rounded_bar(5.0 * scale, 3.0 * scale, scale, 4.0, tolerance);
            let t = s.topology().unwrap();
            assert_eq!((kinds(&t), t.edges().len()), ([6, 4, 0, 0, 0], 24));
            let round = t.faces().iter().filter(|f| is_round(f, scale, 1e-12));
            assert_eq!(round.count(), 4);
        }
    }
}

#[test]
fn cones_spheres_and_rings_have_their_sizes() {
    let options = RoundOptions::default();
    let s = cone(4.0, 2.0, 3.0, options).unwrap();
    let t = s.topology().unwrap();
    assert_eq!(kinds(&t), [2, 0, 1, 0, 0]);
    let side = face_where(&t, |f| matches!(f.surface(), Surface::Cone { .. }));
    let Surface::Cone {
        axis,
        degrees,
        hollow,
    } = side.surface()
    else {
        panic!("{side}");
    };
    assert!(!hollow);
    assert_near(degrees, trig::atan(2.0 / 3.0) * 180.0 / PI, 1e-6);
    assert_at(axis.through, v3(0.0, 0.0, 6.0), 1e-6);
    let whole = cone(4.0, 0.0, 3.0, options).unwrap();
    let t = whole.topology().unwrap();
    assert_eq!((kinds(&t), t.edges().len()), ([1, 0, 1, 0, 0], 1));
    let ball = sphere(7.0, Default::default()).unwrap();
    let t = ball.topology().unwrap();
    let only = face_where(&t, |_| true);
    assert_eq!((t.edges().len(), t.loops().len()), (0, 0));
    assert_eq!(t.edges_of(only).unwrap(), Found::None);
    // half a ball in a block leaves a hollow one
    let block = around(20.0, 20.0, 10.0, v3(0.0, 0.0, -5.0));
    let bowl = block.cut(&ball).unwrap();
    let t = bowl.topology().unwrap();
    let dent = face_where(&t, |f| matches!(f.surface(), Surface::Sphere { .. }));
    let Surface::Sphere {
        center,
        radius,
        hollow,
    } = dent.surface()
    else {
        panic!("{dent}");
    };
    assert_eq!((center, radius, hollow), (ORIGIN, 7.0, true));
}

#[test]
fn faces_that_booleans_cut_through_keep_their_shape() {
    // a shaft with a flat, and a cross hole through it
    let shaft = cylinder(5.0, 40.0, RoundOptions::default()).unwrap();
    let flat = shaft
        .cut(&around(10.0, 20.0, 15.0, v3(8.5, 0.0, 32.5)))
        .unwrap();
    let t = flat.topology().unwrap();
    assert_eq!(kinds(&t), [4, 1, 0, 0, 0]);
    let hole = rod(1.5, 20.0, v3(0.0, 0.0, 10.0), Direction::X);
    let drilled = flat.cut(&hole).unwrap();
    let u = drilled.topology().unwrap();
    assert_eq!(kinds(&u), [4, 2, 0, 0, 0]);
    let side = |t: &Topology<'_>| face_where(t, |f| is_round(f, 5.0, 0.0)).area();
    // the hole goes through both sides, and each opening is a little larger than its circle
    let lost = side(&t) - side(&u);
    assert!(
        lost > 2.0 * PI * 2.25 * 0.99 && lost < 2.0 * PI * 2.25 * 1.03,
        "{lost}"
    );
    let bore = face_where(&u, |f| is_round(f, 1.5, 0.0));
    let rims = u.edges_of(bore).unwrap().all().unwrap();
    assert!(rims.len() == 2 && rims.iter().all(|e| e.is_closed()));
    // two flush boxes give one top face, and a step an inner edge
    let step = stood(10.0, 10.0, 4.0)
        .union(&around(5.0, 10.0, 9.0, v3(12.5, 5.0, 4.5)))
        .unwrap();
    let t = step.topology().unwrap();
    assert_eq!(t.faces().len(), 8);
    let inner: Found<&Edge> = t.edges().iter().filter(|e| !e.is_convex()).collect();
    let inner = inner.one().unwrap();
    assert_near(inner.angle(), 270.0, 1e-9);
    assert_near(inner.length(), 10.0, 1e-9);
}

#[test]
fn points_and_directions_along_edges() {
    let pin = cylinder(2.0, 5.0, RoundOptions::default()).unwrap();
    let t = pin.topology().unwrap();
    let rim: Found<&Edge> = t.edges().iter().filter(|e| e.center().z > 4.0).collect();
    let rim = rim.one().unwrap();
    let start = rim.point_at(0.0).unwrap();
    assert_at(rim.point_at(1.0).unwrap(), start, 1e-9);
    assert_at(rim.point_at(0.5).unwrap() + start, v3(0.0, 0.0, 10.0), 1e-9);
    // at a corner of the facets the direction is that of the circle
    let along = rim.tangent_at(0.0).unwrap().vector();
    assert_near(along.dot(start), 0.0, 1e-9);
    let s = stood(4.0, 1.0, 1.0);
    let t = s.topology().unwrap();
    let line = t.edges().iter().find(|e| e.length() > 3.0).unwrap();
    let places = [0.25, 0.75].map(|part| line.point_at(part).unwrap().x);
    assert_near(places[0].min(places[1]), 1.0, 1e-12);
    let [a, b] = t.ends_of(line).unwrap().unwrap();
    assert_near((a.at() - b.at()).len(), 4.0, 1e-12);
    // an edge walked backwards
    let back = line.reversed();
    assert!(back.is_same(line) && back.is_reversed() && !line.is_reversed());
    assert_eq!((back.start(), back.end()), (line.end(), line.start()));
    let turn = back.tangent_at(0.5).unwrap().vector();
    assert_near(
        turn.dot(line.tangent_at(0.5).unwrap().vector()),
        -1.0,
        1e-12,
    );
    for bad in [-1.0, 1.1, f64::NAN, f64::INFINITY] {
        assert_eq!(kind_of(line.point_at(bad)), InspectErrorKind::BadNumber);
        assert_eq!(kind_of(line.tangent_at(bad)), InspectErrorKind::BadNumber);
    }
}

#[test]
fn a_built_part_has_its_exact_surfaces_however_few_facets_it_has() {
    let rough = Tolerance::new(5.0, 45.0).unwrap();
    // eight facets, whose corners lie on the true cylinder
    let pin = shifted(
        &raised(Loop::circle(3.0).unwrap(), 10.0, rough),
        1.0,
        2.0,
        0.0,
    );
    let t = pin.topology().unwrap();
    assert_eq!((t.faces().len(), t.edges().len()), (3, 2));
    assert!(t.vertices().is_empty() && t.faces().iter().all(Face::is_exact));
    let side = face_where(&t, |f| is_round(f, 3.0, 0.0));
    assert_eq!(side.number(), FaceNumber::wall(0));
    let out = t.outward_at(side, v3(9.0, 2.0, 5.0)).unwrap().vector();
    assert_at(out, v3(1.0, 0.0, 0.0), 1e-9);
    // so has a pin with a flat, whose two corners are real
    let cut = pin.cut(&around(9.0, 9.0, 12.0, v3(7.5, 2.5, 5.0))).unwrap();
    let t = cut.topology().unwrap();
    let counts = (t.faces().len(), t.edges().len(), t.vertices().len());
    assert_eq!(counts, (4, 6, 4));
}

#[test]
fn a_built_polygon_with_many_sides_has_as_many_flat_faces() {
    // nobody asked for a circle here, so there is none
    let corner = |i: u32| {
        let angle = f64::from(i) * 2.0 * PI / 40.0;
        v2(5.0 * trig::cos(angle), 5.0 * trig::sin(angle))
    };
    let corners: Vec<V2> = (0..40).map(corner).collect();
    let s = raised(Loop::polygon(&corners).unwrap(), 3.0, Tolerance::STANDARD);
    assert_eq!(kinds(&s.topology().unwrap()), [42, 0, 0, 0, 0]);
}

/// A place on a circle around (4, y)
fn round_at(r: f64, y: f64, degrees: f64) -> V2 {
    let (sin, cos) = trig::sin_cos_degrees(degrees);
    v2(4.0 + r * cos, y + r * sin)
}

#[test]
fn arcs_that_run_into_each_other_stay_faces_of_their_own() {
    // a quarter circle of radius 2 in two pieces goes on as a quarter of radius 6, without a corner
    let mut p = Path::start(v2(6.0, -4.0)).unwrap();
    p.line_to(v2(6.0, 0.0)).unwrap();
    for (middle, to) in [
        (round_at(2.0, 0.0, 22.5), round_at(2.0, 0.0, 45.0)),
        (round_at(2.0, 0.0, 67.5), v2(4.0, 2.0)),
        (round_at(6.0, -4.0, 135.0), v2(-2.0, -4.0)),
    ] {
        p.arc_through(middle, to).unwrap();
    }
    let s = raised(p.close().unwrap(), 3.0, Tolerance::STANDARD);
    let t = s.topology().unwrap();
    assert_eq!(kinds(&t), [4, 2, 0, 0, 0]);
    let small = face_where(&t, |f| is_round(f, 2.0, 1e-9));
    let large = face_where(&t, |f| is_round(f, 6.0, 1e-9));
    assert_near(small.area(), PI * 3.0, 0.02);
    assert_near(large.area(), 9.0 * PI, 0.05);
    // both pieces are flush and make one face, which has the lower number
    assert_eq!(small.number(), FaceNumber::wall(1));
    assert_eq!(large.number(), FaceNumber::wall(3));
}

#[test]
fn walks_go_around_faces_and_a_flat_face_becomes_a_profile() {
    let window = around(4.0, 6.0, 20.0, v3(10.0, 8.0, 0.0));
    let plate = stood(30.0, 20.0, 5.0).cut(&window).unwrap();
    let t = plate.topology().unwrap();
    // 10 faces have one walk each, and the top and bottom one more around the hole
    let loops = t.loops();
    assert_eq!((t.faces().len(), loops.len()), (10, 12));
    assert!(loops.iter().all(|l| l.edges().len() == 4));
    let lid = top(&t);
    let lengths = t.flat_outlines_of(lid).unwrap();
    assert_near(lengths.outer.length(), 100.0, 1e-9);
    assert_near(lengths.holes[0].length(), 20.0, 1e-9);
    let (profile, plane) = t.profile_of(lid).unwrap();
    assert_near(profile.area(), 576.0, 1e-9);
    assert_near(plane.origin().z, 5.0, 1e-12);
    let full = profile.without_holes();
    assert_near(full.area(), 600.0, 1e-9);
    // a lid on the plate that covers the hole
    let cover = Drawing::from(full)
        .on(plane)
        .extrude(2.0, Tolerance::STANDARD);
    let cover = cover.unwrap();
    assert_near(cover.volume(), 1200.0, 1e-9);
    assert_near(cover.bounds().low.z, 5.0, 1e-12);
    assert_near(cover.bounds().high.x, 30.0, 1e-12);
    let pin = cylinder(2.0, 3.0, RoundOptions::default()).unwrap();
    let t = pin.topology().unwrap();
    let wall = face_where(&t, |f| is_round(f, 2.0, 0.0));
    assert_eq!(kind_of(t.profile_of(wall)), InspectErrorKind::NotFlat);
    assert_eq!(kind_of(t.flat_outlines_of(wall)), InspectErrorKind::NotFlat);
}

#[test]
fn parts_of_another_solid_are_refused() {
    let (s, other) = (stood(1.0, 2.0, 3.0), stood(1.0, 2.0, 3.5));
    let (t, u) = (s.topology().unwrap(), other.topology().unwrap());
    let lid = top(&t);
    let foreign = InspectErrorKind::Foreign;
    let edge = t.edges().iter().next().unwrap();
    let corner = t.vertices().iter().next().unwrap();
    assert_eq!(kind_of(u.edges_of(lid)), foreign);
    assert_eq!(kind_of(u.neighbors_of(lid)), foreign);
    assert_eq!(kind_of(u.vertices_of(lid)), foreign);
    assert_eq!(kind_of(u.outlines_of(lid)), foreign);
    assert_eq!(kind_of(u.nearest_on(lid, ORIGIN)), foreign);
    assert_eq!(kind_of(u.edges_between(top(&u), lid)), foreign);
    assert_eq!(kind_of(u.faces_of(edge)), foreign);
    assert_eq!(kind_of(u.ends_of(edge)), foreign);
    assert_eq!(kind_of(u.edges_at(corner)), foreign);
    assert_eq!(kind_of(u.faces_at(corner)), foreign);
    assert_eq!(kind_of(u.pick_faces([lid])), foreign);
    assert_eq!(kind_of(u.pick_edges([edge])), foreign);
    // a copy is the same solid
    let copy = s.clone();
    let again = copy.topology().unwrap();
    assert!(top(&again).is_same(lid) && again.edges_of(lid).is_ok());
    assert_eq!(again.faces_of(edge).unwrap().len(), 2);
    assert_eq!(kind_of(t.pick_faces([])), InspectErrorKind::Empty);
    assert_eq!(kind_of(t.pick_edges([])), InspectErrorKind::Empty);
    assert_eq!(
        t.pick_faces(t.faces()).unwrap(),
        t.pick_faces(t.faces()).unwrap()
    );
}

#[test]
fn triangles_without_a_recorded_surface_are_grouped_by_what_they_show() {
    let coarse = Tolerance::new(5.0, 45.0).unwrap();
    let pin: Solid = raised(Loop::circle(3.0).unwrap(), 10.0, coarse);
    let unknown = pin.with_faces_by_angle(50.0).unwrap();
    let (known, fitted) = (pin.topology().unwrap(), unknown.topology().unwrap());
    // the same three faces have two round edges, or one for each side of the coarse circle
    assert_eq!((known.faces().len(), known.edges().len()), (3, 2));
    assert_eq!(fitted.faces().len(), 3);
    assert!(fitted.edges().len() > 2);
    let edge = fitted.edges().iter().next().unwrap();
    let corner = fitted.vertices().iter().next().unwrap();
    assert_eq!(kind_of(known.ends_of(edge)), InspectErrorKind::Foreign);
    assert_eq!(kind_of(known.edges_at(corner)), InspectErrorKind::Foreign);
}

#[test]
fn a_run_that_was_asked_to_stop_groups_nothing() {
    let pin = cylinder(3.0, 10.0, RoundOptions::default()).unwrap();
    let stopped = Budget {
        stop: Some(Arc::new(AtomicBool::new(true))),
        ..Budget::default()
    };
    let mut asked = None;
    let limit = stopped.run(|| asked = pin.topology().err());
    assert_eq!(limit, Err(Limit::Stopped));
    let kind = ShapeErrorKind::OverBudget(Limit::Stopped);
    assert_eq!(asked.map(|e| e.kind), Some(InspectErrorKind::Shape(kind)));
}

#[test]
fn an_edge_whose_ends_the_file_put_at_one_place_runs_nowhere() {
    // a roof whose ridge has lost its length to cut off decimals
    let top = v3(5.0, 5.0, 100.0);
    let points = vec![
        v3(0.0, 0.0, 0.0),
        v3(10.0, 0.0, 0.0),
        v3(10.0, 10.0, 0.0),
        v3(0.0, 10.0, 0.0),
        top,
        top,
    ];
    let triangles = vec![
        [0, 2, 1],
        [0, 3, 2],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 4],
        [2, 4, 5],
        [3, 0, 4],
        [1, 2, 5],
    ];
    let roof = Mesh::new(points, triangles).unwrap().to_solid().unwrap();
    let t = roof.topology().unwrap();
    let ridge = t.edges().iter().find(|e| e.length() == 0.0).unwrap();
    let e = ridge.tangent_at(0.5).unwrap_err();
    assert_eq!((e.kind, e.place), (InspectErrorKind::NoLength, Some(top)));
    assert_eq!(ridge.point_at(0.5).unwrap(), top);
    let along = |way| EdgeFinder::new().in_direction(way, 90.0);
    let found = t.find_edges(&along(Direction::X)).unwrap().count();
    assert_eq!(found, t.edges().len() - 1);
    let wires = t.linear_props().unwrap();
    assert!(wires.length > 40.0 && wires.center.is_finite());
}
