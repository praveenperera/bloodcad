use std::f64::consts::PI;

use bloodcad_kernel::{
    Direction, Edge, EdgeFinder, EdgeKind, EdgeRule, FaceFinder, FaceName, FaceNumber, FaceRule,
    FinderOrder, Found, InspectError, InspectErrorKind, Loop, LoopFinder, ORIGIN, Path, Plane,
    PlaneName, RingOptions, RoundOptions, ShapeError, ShapeErrorKind, Surface, Tolerance, V3,
    VertexFinder, VertexRule, cone, cylinder, sphere, torus, v2, v3,
};

use super::support::{around, assert_at, assert_near, raised, rod, shifted, stood};

const UP: Direction = Direction::Z;

fn faces() -> FaceFinder {
    FaceFinder::new()
}

fn edges() -> EdgeFinder {
    EdgeFinder::new()
}

fn corners() -> VertexFinder {
    VertexFinder::new()
}

fn walks() -> LoopFinder {
    LoopFinder::new()
}

/// Faces that look exactly along a direction
fn facing(way: Direction) -> FaceFinder {
    faces().facing(way, 0.0)
}

fn level(z: f64) -> Plane {
    Plane::named(PlaneName::Xy, z).unwrap()
}

#[track_caller]
fn assert_fails<T: std::fmt::Debug>(answer: Result<T, InspectError>, kind: InspectErrorKind) {
    assert_eq!(answer.unwrap_err().kind, kind);
}

#[test]
fn a_box_is_searched_by_direction_plane_size_and_place() {
    for size in [v3(0.4, 1.0, 2.0), v3(400.0, 300.0, 0.4)] {
        let s = stood(size.x, size.y, size.z);
        let t = s.topology().unwrap();
        let top = t.find_face(&faces().flat().facing(UP, 0.0)).unwrap();
        assert_eq!(top.bounds().low, v3(0.0, 0.0, size.z));
        let count = |f: &FaceFinder| t.find_faces(f).unwrap().count();
        let edge_count = |f: &EdgeFinder| t.find_edges(f).unwrap().count();
        assert_eq!(count(&faces().in_direction(UP, 0.0)), 2);
        let on_top = faces().on_plane(level(size.z));
        assert!(t.find_face(&on_top).unwrap().is_same(top));
        let highest = t.first_face(&faces(), FinderOrder::Farthest(UP)).unwrap();
        assert!(highest.is_same(top));
        assert_eq!(edge_count(&edges().in_direction(Direction::X, 0.0)), 4);
        assert_eq!(edge_count(&edges().beside(facing(UP))), 4);
        let square = edges().with_angle(90.0, 90.0).convex().straight();
        assert_eq!(edge_count(&square), 12);
        let corner = t.nearest_vertex(&corners(), size * 2.0).unwrap();
        assert_at(corner.at(), size, 1e-12);
        let right_top = edges().between(facing(UP), facing(Direction::X));
        let edge = t.find_edge(&right_top).unwrap();
        assert_near(edge.length(), size.y, 1e-9);
        let [a, b] = t.faces_of(edge).unwrap();
        assert!(a.is_same(top) || b.is_same(top));
    }
}

#[test]
fn equally_large_rims_have_no_largest() {
    let hole = rod(3.0, 10.0, v3(4.0, 1.0, 0.0), UP);
    let s = around(30.0, 20.0, 5.0, ORIGIN).cut(&hole).unwrap();
    let t = s.topology().unwrap();
    let wall = t.find_face(&faces().cylinder().with_radius(3.0)).unwrap();
    assert!(matches!(
        wall.surface(),
        Surface::Cylinder { hollow: true, .. }
    ));
    let closed = edges().closed();
    let largest = t.first_edge(&closed, FinderOrder::Largest);
    assert_fails(largest, InspectErrorKind::Several);
    let high = t.first_edge(&closed, FinderOrder::Farthest(UP)).unwrap();
    assert!(high.center().z > 2.4 && high.is_closed());
    let rims = t.find_edges(&edges().round().with_radius(3.0)).unwrap();
    assert_eq!(rims.count(), 2);
    // the nearest place decides, not the center
    let near = FinderOrder::Nearest(v3(14.0, 1.0, 9.0));
    let lid = t.first_face(&faces(), near).unwrap();
    assert_eq!(lid.outward(), Some(UP));
}

#[test]
fn kinds_of_faces_are_found_by_name() {
    let s = cone(4.0, 2.0, 3.0, RoundOptions::default()).unwrap();
    let t = s.topology().unwrap();
    let side = t.find_face(&faces().cone()).unwrap();
    assert!(t.find_face(&faces().round()).unwrap().is_same(side));
    let ball = RingOptions {
        at: v3(1.0, 2.0, 3.0),
        ..RingOptions::default()
    };
    let s = sphere(7.0, ball).unwrap();
    let t = s.topology().unwrap();
    let only = t.find_face(&faces().sphere().with_radius(7.0)).unwrap();
    let place = Surface::Sphere {
        center: ball.at,
        radius: 7.0,
        hollow: false,
    };
    assert_eq!(only.surface(), place);
    let s = torus(10.0, 2.0, RingOptions::default()).unwrap();
    let t = s.topology().unwrap();
    let ring = t.find_face(&faces().torus()).unwrap();
    let Surface::Torus {
        ring_radius,
        tube_radius,
        hollow,
        ..
    } = ring.surface()
    else {
        panic!("{ring}");
    };
    assert_eq!((ring_radius, tube_radius, hollow), (10.0, 2.0, false));
    // two flush boxes give one top face, and a step an inner edge
    let step = stood(10.0, 10.0, 4.0)
        .union(&around(5.0, 10.0, 9.0, v3(12.5, 5.0, 4.5)))
        .unwrap();
    let t = step.topology().unwrap();
    let inner = t.find_edge(&edges().concave()).unwrap();
    assert_near(inner.angle(), 270.0, 1e-9);
    assert_near(inner.length(), 10.0, 1e-9);
}

#[test]
fn finders_combine() {
    let s = stood(1.0, 2.0, 3.0);
    let t = s.topology().unwrap();
    let count = |f: FaceFinder| t.find_faces(&f).unwrap().count();
    let edge_count = |f: EdgeFinder| t.find_edges(&f).unwrap().count();
    let corner_count = |f: VertexFinder| t.find_vertices(&f).unwrap().count();
    let z = || faces().in_direction(UP, 0.0);
    assert_eq!(count(faces().not(z())), 4);
    assert_eq!(count(z().or(facing(Direction::X))), 3);
    assert_eq!(count(z().and(facing(UP))), 1);
    let sizes = vec![faces().with_area(6.0), faces().with_area(2.0)];
    assert_eq!(count(faces().any_of(sizes)), 4);
    let nothing = t.find_faces(&z().and(facing(Direction::X))).unwrap();
    assert_eq!(nothing, Found::None);
    assert_eq!(count(faces().beside(facing(UP))), 4);
    assert_eq!(count(faces().at_distance(3.0, ORIGIN)), 1);
    assert_eq!(count(faces().at_distance(0.0, ORIGIN)), 3);
    let front = faces().within(v3(-1.0, 5.0, 0.5), v3(5.0, -1.0, -0.5));
    assert_eq!(count(front), 1);
    let between = Direction::new(v3(0.0, 1.0, 1.0)).unwrap();
    assert_eq!(count(faces().facing(between, 45.0)), 2);
    let sorted = t.sorted_faces(&z().or(facing(Direction::X)), FinderOrder::Largest);
    let areas: Vec<f64> = sorted.unwrap().iter().map(|f| f.area()).collect();
    assert_eq!(areas, [6.0, 2.0, 2.0]);
    let small = t.sorted_edges(&edges(), FinderOrder::Smallest).unwrap();
    assert_eq!((small[0].length(), small[11].length()), (1.0, 3.0));
    let top = t.find_face(&facing(UP)).unwrap();
    assert!(t.find_face(&faces().among([top])).unwrap().is_same(top));
    assert_eq!(edge_count(edges().with_length(3.0)), 4);
    let along_x = || edges().in_direction(Direction::X, 0.0);
    assert_eq!(edge_count(edges().on_plane(level(0.0)).not(along_x())), 2);
    let two = along_x().straight().or(edges().with_length(2.0));
    assert_eq!(edge_count(two), 8);
    assert_eq!(edge_count(edges().at_distance(0.0, ORIGIN)), 3);
    let floor = v3(1.0, 2.0, 0.0);
    assert_eq!(edge_count(edges().within(ORIGIN, floor)), 4);
    let round = edges().round().or(edges().curved()).or(edges().concave());
    assert_eq!(edge_count(round), 0);
    let rims: Vec<Edge> = t.edges().iter().cloned().collect();
    assert_eq!(edge_count(edges().among(&rims[3..5])), 2);
    assert_eq!(corner_count(corners().within(ORIGIN, floor)), 4);
    let far = t.find_vertex(&corners().at(v3(1.0, 2.0, 3.0))).unwrap();
    assert_eq!(far.at().z, 3.0);
    assert_eq!(corner_count(corners().at_distance(1.0, ORIGIN)), 1);
    let others = corners().beside(z()).not(corners().at(ORIGIN));
    assert_eq!(corner_count(others), 7);
    assert_eq!(corner_count(corners().among([far])), 1);
}

#[test]
fn finders_refuse_what_has_no_single_answer() {
    let s = stood(1.0, 2.0, 3.0);
    let t = s.topology().unwrap();
    let z = faces().in_direction(UP, 0.0);
    let none = z.clone().round();
    let largest = FinderOrder::Largest;
    assert_fails(t.find_face(&z), InspectErrorKind::Several);
    assert_fails(t.find_face(&none), InspectErrorKind::NotFound);
    assert_fails(
        t.find_faces(&none).unwrap().all(),
        InspectErrorKind::NotFound,
    );
    assert_fails(t.sorted_faces(&none, largest), InspectErrorKind::NotFound);
    assert_fails(t.first_face(&none, largest), InspectErrorKind::NotFound);
    assert_fails(t.first_face(&z, largest), InspectErrorKind::Several);
    let middle = v3(0.5, 1.0, 1.5);
    assert_fails(
        t.nearest_vertex(&corners(), middle),
        InspectErrorKind::Several,
    );
}

#[test]
fn numbers_that_nothing_can_fit_are_refused() {
    let s = stood(1.0, 2.0, 3.0);
    let t = s.topology().unwrap();
    let bad_faces = |f: FaceFinder| assert_fails(t.find_faces(&f), InspectErrorKind::BadNumber);
    let bad_edges = |f: EdgeFinder| assert_fails(t.find_edges(&f), InspectErrorKind::BadNumber);
    let bad_corners =
        |f: VertexFinder| assert_fails(t.find_vertices(&f), InspectErrorKind::BadNumber);
    let bad_walks = |f: LoopFinder| assert_fails(t.find_loops(&f), InspectErrorKind::BadNumber);
    for bad in [-1.0, f64::NAN, f64::INFINITY] {
        bad_faces(faces().with_area(bad));
        bad_faces(faces().with(FaceRule::Area {
            size: 1.0,
            slack: bad,
        }));
        bad_faces(faces().with_radius(bad));
        bad_faces(faces().at_distance(bad, ORIGIN));
        // also inside another finder, and behind a rule that nothing fits
        bad_faces(faces().not(faces().facing(UP, bad)));
        bad_faces(faces().cone().beside(faces().in_direction(UP, bad)));
        bad_edges(edges().with_length(bad));
        bad_edges(edges().with_radius(bad));
        bad_edges(edges().at_distance(bad, ORIGIN));
        bad_edges(edges().in_direction(UP, bad));
        bad_edges(edges().with_angle(bad, 90.0));
        bad_edges(edges().closed().between(faces(), faces().with_area(bad)));
        bad_corners(corners().at_distance(bad, ORIGIN));
        bad_corners(corners().beside(faces().with_area(bad)));
        bad_walks(walks().with_length(bad));
        bad_walks(walks().around(faces().with_area(bad)));
    }
    bad_faces(faces().at_angle(Direction::X, 200.0));
    bad_edges(edges().at_angle(Direction::X, 200.0));
    bad_edges(edges().with_angle(91.0, 90.0));
    bad_edges(edges().with_angle(0.0, 361.0));
    let far = v3(2.0, 2.0, 2.0);
    for bad in [
        v3(f64::NAN, 0.0, 0.0),
        v3(0.0, f64::NAN, 0.0),
        v3(0.0, 0.0, f64::INFINITY),
    ] {
        for (a, b) in [(bad, far), (far, bad)] {
            bad_faces(faces().within(a, b));
            bad_edges(edges().within(a, b));
            bad_corners(corners().within(a, b));
        }
        bad_faces(faces().at_distance(1.0, bad));
        bad_edges(edges().at_distance(1.0, bad));
        bad_corners(corners().with(VertexRule::Distance {
            size: 1.0,
            from: bad,
        }));
        bad_corners(corners().at(bad));
        let nearest = FinderOrder::Nearest(bad);
        assert_fails(t.first_face(&faces(), nearest), InspectErrorKind::BadNumber);
        assert_fails(t.first_edge(&edges(), nearest), InspectErrorKind::BadNumber);
        assert_fails(
            t.nearest_vertex(&corners(), bad),
            InspectErrorKind::BadNumber,
        );
    }
    let all = faces().within(v3(9.0, 9.0, 9.0), v3(-1.0, -1.0, -1.0));
    assert_eq!(t.find_faces(&all).unwrap().count(), 6);
    let empty = InspectErrorKind::Empty;
    assert_fails(t.find_faces(&faces().any_of(vec![])), empty);
    assert_fails(t.find_faces(&faces().among([])), empty);
    assert_fails(t.find_edges(&edges().among([])), empty);
    assert_fails(t.find_vertices(&corners().among([])), empty);
    assert_fails(t.find_loops(&walks().among([])), empty);
}

#[test]
fn faces_edges_and_corners_of_another_grouping_are_foreign() {
    let s = cylinder(3.0, 4.0, RoundOptions::default()).unwrap();
    let facets = raised(
        Loop::polysides(3.0, 32, 0.0).unwrap(),
        4.0,
        Tolerance::STANDARD,
    );
    let (t, u) = (s.topology().unwrap(), facets.topology().unwrap());
    assert_eq!((t.faces().len(), u.faces().len()), (3, 34));
    let foreign = |answer: Result<usize, InspectError>| {
        assert_fails(answer, InspectErrorKind::Foreign);
    };
    let search = |f: FaceFinder| u.find_faces(&f).map(|found| found.count());
    foreign(search(faces().among(t.faces())));
    // also behind a rule that nothing fits
    foreign(search(faces().cylinder().among(t.faces())));
    foreign(search(faces().cone().not(faces().torus().among(t.faces()))));
    let far_edges = edges().with_length(1e6).among(t.edges());
    foreign(u.find_edges(&far_edges).map(|found| found.count()));
    let others = corners().among(u.vertices());
    foreign(t.find_vertices(&others).map(|found| found.count()));
    let (face, edge) = (t.faces().iter().next(), t.edges().iter().next());
    let (face, edge) = (face.unwrap(), edge.unwrap());
    assert_fails(u.face_matches(face, &faces()), InspectErrorKind::Foreign);
    assert_fails(u.edge_matches(edge, &edges()), InspectErrorKind::Foreign);
    let corner = u.vertices().iter().next().unwrap();
    assert_fails(
        t.vertex_matches(corner, &corners()),
        InspectErrorKind::Foreign,
    );
    // a number that no face has is refused too, wherever it stands
    let ninth = || faces().cone().numbered(FaceNumber::wall(9));
    for bad in [ninth(), faces().not(ninth())] {
        assert_fails(t.find_faces(&bad), InspectErrorKind::BadNumber);
    }
    let first = faces().numbered(FaceNumber::wall(0));
    assert!(
        t.find_face(&first)
            .unwrap()
            .is_same(t.find_face(&faces().cylinder()).unwrap())
    );
    // a selection holds triangles, and fits its own solid only
    let chosen = t.find_face(&facing(UP)).unwrap().chosen();
    assert!(!chosen.triangles_on(&s).unwrap().is_empty());
    let wrong = chosen.triangles_on(&facets).unwrap_err();
    assert_eq!(wrong, ShapeError::from(ShapeErrorKind::WrongSolid));
}

#[test]
fn exact_angles_and_directions_of_round_faces() {
    let corner = [v2(0.0, 0.0), v2(4.0, 0.0), v2(0.0, 4.0)];
    let s = raised(Loop::polygon(&corner).unwrap(), 3.0, Tolerance::STANDARD);
    let t = s.topology().unwrap();
    let count = |f: FaceFinder| t.find_faces(&f).unwrap().count();
    assert_eq!(count(faces().at_angle(Direction::X, 45.0)), 1);
    assert_eq!(count(faces().flat().in_direction(Direction::X, 45.0)), 2);
    let edge_count = |f: EdgeFinder| t.find_edges(&f).unwrap().count();
    assert_eq!(edge_count(edges().at_angle(Direction::X, 45.0)), 2);
    assert_eq!(edge_count(edges().at_angle(UP, 90.0)), 6);

    let away = |way: Direction, wanted: V3| assert_at(way.vector(), wanted.unit(), 0.01);
    let pin = cone(4.0, 0.0, 4.0, RoundOptions::default()).unwrap();
    let t = pin.topology().unwrap();
    let side = t.find_face(&faces().cone()).unwrap();
    let out = t.outward_at(side, v3(3.0, 0.3, 2.0)).unwrap();
    away(out, v3(3.0, 0.3, 9.09f64.sqrt()));
    let ball = sphere(3.0, RingOptions::default()).unwrap();
    let hollow = around(9.0, 9.0, 9.0, ORIGIN).cut(&ball).unwrap();
    let t = hollow.topology().unwrap();
    let inside = t.find_face(&faces().sphere()).unwrap();
    let at = v3(1.0, 1.1, 0.7);
    let out = t.outward_at(inside, at.unit() * 3.0).unwrap();
    away(out, at * -1.0);
}

#[test]
fn pieces_of_an_arc_answer_to_both_of_their_numbers() {
    let mut p = Path::start(v2(3.0, 0.0)).unwrap();
    p.arc_through(v2(1.5 * 3f64.sqrt(), 1.5), v2(1.5, 1.5 * 3f64.sqrt()))
        .unwrap();
    p.arc_through(v2(0.0, 3.0), v2(-3.0, 0.0)).unwrap();
    let s = raised(p.close().unwrap(), 2.0, Tolerance::STANDARD);
    let t = s.topology().unwrap();
    let round = t.find_face(&faces().cylinder()).unwrap();
    for n in [0, 1] {
        let numbered = faces().numbered(FaceNumber::wall(n));
        assert!(t.find_face(&numbered).unwrap().is_same(round));
    }
    let flat = faces().numbered(FaceNumber::wall(2));
    assert_eq!(
        t.find_face(&flat).unwrap().outward(),
        Some(Direction::Y.reversed())
    );
}

#[test]
fn walks_are_found_by_edges_length_and_face() {
    let window = around(4.0, 6.0, 20.0, v3(10.0, 8.0, 0.0));
    let s = stood(30.0, 20.0, 5.0).cut(&window).unwrap();
    let t = s.topology().unwrap();
    let count = |f: LoopFinder| t.find_loops(&f).unwrap().count();
    assert_eq!(count(walks().with_edge_count(4)), 12);
    assert_eq!(count(walks().with_edge_count(5)), 0);
    let on_top = || walks().around(facing(UP));
    assert_eq!(count(on_top()), 2);
    let hole = t.find_loops(&on_top().with_length(20.0)).unwrap();
    let hole = hole.one().unwrap();
    assert_eq!((hole.edges().len(), hole.points().len()), (4, 4));
    let outer = t.find_loops(&on_top().not(walks().with_length(20.0)));
    assert_eq!(outer.unwrap().one().unwrap().length(), 100.0);
    let sizes = vec![walks().with_length(20.0), walks().with_length(100.0)];
    assert_eq!(count(walks().any_of(sizes)), 4);
    let short = t.find_loops(&walks().with_length(20.0)).unwrap();
    let short = short.all().unwrap();
    assert!(short.len() == 2 && !short[0].is_same(&short[1]));
    let listed = || walks().among(&short);
    let both = t.find_loops(&listed().around(facing(UP))).unwrap();
    assert!(both.one().unwrap().is_same(&hole));
    assert!(t.loop_matches(&hole, &listed()).unwrap());
    assert!(!t.loop_matches(&hole, &walks().not(listed())).unwrap());
    let taller = stood(30.0, 20.0, 6.0).cut(&window).unwrap();
    let u = taller.topology().unwrap();
    let absent = walks().with_edge_count(5).among(&short);
    assert_fails(u.find_loops(&absent), InspectErrorKind::Foreign);
    assert_fails(u.loop_matches(&hole, &walks()), InspectErrorKind::Foreign);
}

#[test]
fn single_parts_are_tested_against_a_finder() {
    let s = stood(1.0, 2.0, 3.0);
    let t = s.topology().unwrap();
    let top = t.find_face(&facing(UP)).unwrap();
    assert!(t.face_matches(top, &faces().flat()).unwrap());
    assert!(!t.face_matches(top, &facing(Direction::X)).unwrap());
    let upright = t.find_edges(&edges().with_length(3.0)).unwrap();
    let edge = upright.as_slice()[0];
    let along_z = edges().in_direction(UP, 0.0);
    assert!(t.edge_matches(edge, &along_z).unwrap());
    assert!(!t.edge_matches(edge, &edges().concave()).unwrap());
    let corner = t.vertices().iter().next().unwrap();
    assert!(t.vertex_matches(corner, &corners()).unwrap());
    let elsewhere = corners().at(v3(9.0, 9.0, 9.0));
    assert!(!t.vertex_matches(corner, &elsewhere).unwrap());
}

#[test]
fn faces_edges_and_corners_say_what_they_are() {
    let s = shifted(&stood(1.0, 2.0, 3.0), 0.0, 0.0, 1.0);
    let t = s.topology().unwrap();
    let edge = t.edges().iter().next().unwrap();
    assert!(matches!(edge.kind(), EdgeKind::Straight { .. }));
    let top = t.find_face(&facing(UP)).unwrap();
    assert_eq!(
        top.to_string(),
        "flat face looking along (0, 0, 1), 2 mm2 around (0.5, 1, 4)"
    );
    let way = edges()
        .on_plane(level(1.0))
        .at_distance(0.0, v3(0.0, 0.0, 1.0));
    let front = t.find_edge(&way.in_direction(Direction::X, 0.0)).unwrap();
    let words = front.to_string();
    assert!(words.starts_with("straight edge, 1 mm from ("), "{words}");
    assert!(
        words.ends_with(", 90 degrees through the material"),
        "{words}"
    );
    let corner = t.nearest_vertex(&corners(), v3(9.0, 9.0, 9.0)).unwrap();
    assert_eq!(corner.to_string(), "corner at (1, 2, 4)");
    let words = t.loops().into_iter().map(|l| l.to_string());
    let around = words.filter(|w| w == "walk of 10 mm over 4 points");
    // around both sides of 2 by 3 mm
    assert_eq!(around.count(), 2);
    let hole = rod(0.25, 9.0, v3(0.5, 0.5, 1.0), UP);
    let drilled = s.cut(&hole).unwrap();
    let u = drilled.topology().unwrap();
    let words = u.find_face(&faces().cylinder()).unwrap().to_string();
    assert!(
        words.starts_with("hollow cylinder face with a radius of 0.25 mm, "),
        "{words}"
    );
    let rule = edges().with(EdgeRule::Length {
        size: 2.9,
        slack: 0.2,
    });
    assert_eq!(t.find_edges(&rule).unwrap().count(), 4);
}

#[test]
fn a_name_in_a_finder_narrows_it() {
    let bolt = cylinder(2.0, 6.0, RoundOptions::default())
        .unwrap()
        .named("bolt")
        .unwrap();
    let placed = |i: u8| {
        let own = bolt.named(&format!("place {i}")).unwrap();
        shifted(&own, 10.0 * f64::from(i), 0.0, 0.0)
    };
    let s = placed(0).union(&placed(1)).unwrap();
    let s = s.union(&placed(2)).unwrap();
    let (bolt, place) = (FaceName::feature("bolt"), FaceName::feature("place 1"));
    let surface = s.named_surface(&FaceName::feature("place 2").side(0, 1));
    let Ok(Surface::Cylinder { axis, .. }) = surface else {
        panic!("{surface:?}");
    };
    assert_near(axis.through.x, 20.0, 1e-9);
    let t = s.topology().unwrap();
    let sides = faces().named(bolt.side(0, 1));
    assert_eq!(t.find_faces(&sides).unwrap().count(), 3);
    let one = faces().named(bolt.end()).named(place.clone());
    assert_near(t.find_face(&one).unwrap().center().x, 10.0, 1e-9);
    assert_eq!(
        t.find_faces(&faces().named(place).flat()).unwrap().count(),
        2
    );
    let nut = faces().named(FaceName::feature("nut"));
    assert_fails(t.find_faces(&nut), InspectErrorKind::NoSuchName);
}

#[test]
fn curvature_of_flat_and_round_faces() {
    let pin = cylinder(4.0, 9.0, RoundOptions::default()).unwrap();
    let t = pin.topology().unwrap();
    let side = t.find_face(&faces().cylinder()).unwrap();
    let bend = t.curvature_at(side, v3(9.0, 0.0, 3.0)).unwrap();
    assert_eq!((bend.most, bend.least), (0.25, 0.0));
    assert_eq!((bend.mean(), bend.gaussian()), (0.125, 0.0));
    let lid = t.find_face(&facing(UP)).unwrap();
    let bend = t.curvature_at(lid, ORIGIN).unwrap();
    assert_eq!((bend.most, bend.least), (0.0, 0.0));
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    let t = ball.topology().unwrap();
    let only = t.find_face(&faces()).unwrap();
    let bend = t.curvature_at(only, v3(9.0, 2.0, 1.0)).unwrap();
    assert_near(bend.gaussian(), 0.04, 1e-9);
    let hole = rod(2.0, 20.0, ORIGIN, UP);
    let bore = around(9.0, 9.0, 9.0, ORIGIN).cut(&hole).unwrap();
    let t = bore.topology().unwrap();
    let wall = t.find_face(&faces().cylinder()).unwrap();
    assert_eq!(t.curvature_at(wall, ORIGIN).unwrap().most, -0.5);
    // halfway up a cone with a half angle of 45 degrees, the normal meets the axis at r times the
    // root of 2
    let tip = cone(4.0, 0.0, 4.0, RoundOptions::default()).unwrap();
    let t = tip.topology().unwrap();
    let side = t.find_face(&faces().cone()).unwrap();
    let bend = t.curvature_at(side, v3(2.0, 0.0, 2.0)).unwrap();
    assert_near(bend.most, 1.0 / 8f64.sqrt(), 1e-3);
    assert_eq!(bend.least, 0.0);
    let top = t.curvature_at(side, v3(0.0, 0.0, 9.0)).unwrap_err();
    assert_eq!(top.kind, InspectErrorKind::UnknownCurve);
    assert_at(top.place.unwrap(), v3(0.0, 0.0, 4.0), 1e-9);
}

#[test]
fn a_wall_over_a_free_curve_has_no_curvature() {
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    p.cubic_to(v2(3.0, 4.0), v2(6.0, 4.0), v2(9.0, 0.0))
        .unwrap();
    let s = raised(p.close().unwrap(), 2.0, Tolerance::STANDARD);
    let t = s.topology().unwrap();
    let wall = t.find_face(&faces().round()).unwrap();
    assert!(wall.is_exact() && wall.surface() == Surface::Free);
    assert_fails(t.curvature_at(wall, ORIGIN), InspectErrorKind::UnknownCurve);
}

#[test]
fn a_ring_bends_by_its_tube_and_around_its_axis_by_its_size() {
    let s = torus(10.0, 2.0, RingOptions::default()).unwrap();
    let t = s.topology().unwrap();
    let ring = t.find_face(&faces().torus()).unwrap();
    let outside = t.curvature_at(ring, v3(12.0, 0.0, 0.0)).unwrap();
    assert_eq!(outside.most, 0.5);
    assert_near(outside.least, 1.0 / 12.0, 1e-3);
    let inside = t.curvature_at(ring, v3(8.0, 0.0, 0.0)).unwrap();
    assert_eq!(inside.most, 0.5);
    assert_near(inside.least, -1.0 / 8.0, 1e-3);
    let above = t.curvature_at(ring, v3(10.0, 0.0, 2.0)).unwrap();
    assert_near(above.least, 0.0, 1e-2);
    let out = t.outward_at(ring, v3(0.0, 8.0, 0.0)).unwrap().vector();
    assert_at(out, v3(0.0, -1.0, 0.0), 1e-3);
}

#[test]
fn a_summary_counts_bodies_surfaces_faces_edges_and_corners() {
    let cube = |size: f64| around(size, size, size, ORIGIN);
    let hollow = cube(6.0).cut(&cube(4.0)).unwrap();
    let pin = rod(1.0, 2.0, v3(9.0, 0.0, 0.0), UP);
    let s = hollow.union(&pin).unwrap();
    let d = s.describe().unwrap();
    assert_eq!((d.bodies, d.surfaces, d.faces), (2, 3, 15));
    assert_eq!((d.edges, d.corners, d.loops), (26, 16, 16));
    assert_eq!(d.triangles, s.triangle_count());
    assert!(d.bounds.high.x == 10.0 && !d.crosses_itself);
    let mut volumes: Vec<f64> = s.surfaces().unwrap().iter().map(|m| m.volume()).collect();
    volumes.sort_by(f64::total_cmp);
    assert_eq!(volumes.len(), 3);
    assert_near(volumes[0], -64.0, 1e-9);
    assert_near(volumes[1], 2.0 * PI, 0.03);
    assert_near(volumes[2], 216.0, 1e-9);
}

#[test]
fn an_edge_where_the_faces_go_on_level_is_neither_convex_nor_concave() {
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    p.line_to(v2(10.0, 0.0)).unwrap();
    p.cubic_to(v2(13.0, 0.0), v2(17.0, 0.0), v2(20.0, 0.0))
        .unwrap();
    p.line_to(v2(20.0, 5.0)).unwrap();
    p.line_to(v2(0.0, 5.0)).unwrap();
    let s = raised(p.close().unwrap(), 4.0, Tolerance::STANDARD);
    let t = s.topology().unwrap();
    let count = |f: EdgeFinder| t.find_edges(&f).unwrap().count();
    assert_eq!(count(edges()), 15);
    assert_eq!(count(edges().with_angle(180.0, 180.0)), 1);
    assert_eq!(count(edges().convex()), 14);
    assert_eq!(count(edges().concave()), 0);
    assert_eq!(edges().convex().to_string(), "convex");
    assert_eq!(edges().concave().to_string(), "concave");
}
