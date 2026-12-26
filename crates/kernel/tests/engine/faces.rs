use std::cmp::Ordering;
use std::f64::consts::PI;

use feruscad_kernel::{
    Affine, Axis, BoxPosition, ChamferSize, ChosenFaces, Direction, Drawing, DrillOptions,
    END_FACE, FaceNumber, Loop, ORIGIN, Plane, PlaneName, Profile, RectanglePosition, RingOptions,
    RoundOptions, Section, ShapeErrorKind, Solid, Surface, Tolerance, V2, V3, block, cone,
    cylinder, extrude, extrude_beveled, loft, revolve, sphere, torus,
    trig::{hypot, sin_cos_degrees},
    v2, v3,
};

use crate::support::{
    aside, assert_near, assert_refused, assert_sound, circle, cornered, cube, drawing, mesh_of_two,
    polygon, profile, rectangle, stood,
};

const FINE: Tolerance = Tolerance::STANDARD;

/// The area that each face number covers
fn areas(s: &Solid) -> Vec<f64> {
    let mut out = vec![0.0; s.face_count()];
    for t in s.triangles() {
        out[s.face_numbers()[t].index()] += s.normal(t).len() / 2.0;
    }
    out
}

fn sorted(mut sizes: Vec<f64>) -> Vec<f64> {
    sizes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    sizes
}

/// The part of an arm across an axis
fn squared(arm: V3, up: V3) -> V3 {
    arm - up * arm.dot(up)
}

/// A place as seen from an axis: the distance from it, and the way along it
fn seen(axis: Axis, p: V3) -> V2 {
    let arm = p - axis.through;
    let up = axis.direction.vector();
    v2(arm.cross(up).len(), arm.dot(up))
}

/// How far a place lies off a surface
fn miss(surface: Surface, p: V3) -> f64 {
    match surface {
        Surface::Flat { through, outward } => (p - through).dot(outward.vector()),
        Surface::Cylinder { axis, radius, .. } => seen(axis, p).x - radius,
        Surface::Cone { axis, degrees, .. } => {
            let (s, c) = sin_cos_degrees(degrees);
            let at = seen(axis, p);
            at.x * c - at.y * s
        }
        Surface::Sphere { center, radius, .. } => p.distance_to(center) - radius,
        Surface::Torus {
            axis,
            ring_radius,
            tube_radius,
            ..
        } => {
            let at = seen(axis, p);
            hypot(at.x - ring_radius, at.y) - tube_radius
        }
        Surface::Turned { axis, curve, off } => curve.nearest(seen(axis, p)).distance - off.abs(),
        Surface::Free | Surface::Unknown { .. } => f64::INFINITY,
    }
}

/// The way out of the material at a place near a surface, up to its length
fn way_out(surface: Surface, p: V3) -> V3 {
    let (away, hollow) = match surface {
        Surface::Flat { outward, .. } => (outward.vector(), false),
        Surface::Cylinder { axis, hollow, .. } | Surface::Cone { axis, hollow, .. } => {
            (squared(p - axis.through, axis.direction.vector()), hollow)
        }
        Surface::Sphere { center, hollow, .. } => (p - center, hollow),
        Surface::Torus {
            axis,
            ring_radius,
            hollow,
            ..
        } => {
            let arm = p - axis.through;
            let flat = squared(arm, axis.direction.vector());
            (arm - flat.unit() * ring_radius, hollow)
        }
        Surface::Turned { axis, curve, .. } => {
            let heading = curve.heading(curve.nearest(seen(axis, p)).t);
            let up = axis.direction.vector();
            let arm = squared(p - axis.through, up).unit();
            (arm * heading.y + up * -heading.x, false)
        }
        Surface::Free | Surface::Unknown { .. } => panic!("nothing tells the way out"),
    };
    if hollow { -away } else { away }
}

/// Every corner lies on the surface that its triangle names, and each triangle faces away from the
/// material on the side that its surface tells
#[track_caller]
fn assert_follows_its_surfaces(s: &Solid) {
    for t in s.triangles() {
        let surface = s.surface(s.face_numbers()[t]).unwrap();
        let [a, b, c] = s.triangle(t);
        for p in [a, b, c] {
            let off = miss(surface, p).abs();
            assert!(off < 1e-9, "{off} off {surface:?}");
        }
        let middle = (a + b + c) * (1.0 / 3.0);
        assert!(
            s.normal(t).dot(way_out(surface, middle)) > 0.0,
            "a triangle faces into {surface:?}"
        );
    }
}

fn axis_of(direction: Direction) -> Axis {
    Axis {
        direction,
        ..Axis::default()
    }
}

fn leaning(x: f64, y: f64, z: f64) -> Direction {
    Direction::new(v3(x, y, z)).unwrap()
}

#[test]
fn every_primitive_names_its_faces_and_their_exact_surfaces() {
    let (at, axis) = (v3(3.0, -2.0, 5.0), leaning(1.0, 2.0, 3.0));
    let tilted = RoundOptions {
        at,
        axis,
        ..RoundOptions::default()
    };
    let ring = RingOptions {
        at,
        axis,
        ..RingOptions::default()
    };
    let shapes = [
        (cornered(1.0, 2.0, 3.0), 6),
        (cylinder(2.0, 5.0, tilted).unwrap(), 3),
        (cone(3.0, 1.0, 4.0, tilted).unwrap(), 3),
        (cone(0.0, 2.0, 4.0, tilted).unwrap(), 2),
        (cone(2.0, 0.0, 4.0, tilted).unwrap(), 2),
        (sphere(2.0, ring).unwrap(), 1),
        (torus(5.0, 1.0, ring).unwrap(), 1),
    ];
    for (s, used) in &shapes {
        assert_eq!(areas(s).iter().filter(|&&a| a > 0.0).count(), *used);
        assert_follows_its_surfaces(s);
    }
    // bottom, top, front, right, back, left
    let sides = areas(&cornered(1.0, 2.0, 3.0));
    for (side, wanted) in sides.iter().zip([2.0, 2.0, 3.0, 6.0, 3.0, 6.0]) {
        assert_near(*side, wanted, 1e-12);
    }
    let base = areas(&cone(3.0, 0.0, 4.0, RoundOptions::default()).unwrap());
    assert!(base[0] > 28.0 && base[1] == 0.0 && base[2] > 47.0);
}

#[test]
fn a_hole_has_the_surface_of_its_tool_turned_inside_out() {
    let plate = cornered(10.0, 10.0, 4.0);
    let at = RoundOptions {
        at: v3(5.0, 5.0, -1.0),
        ..RoundOptions::default()
    };
    let part = plate.cut(&cylinder(2.0, 6.0, at).unwrap()).unwrap();
    let hole = FaceNumber::wall(0).behind(&plate);
    assert_eq!((hole.index(), part.face_count()), (8, 9));
    let Some(Surface::Cylinder {
        radius,
        hollow,
        axis,
    }) = part.surface(hole)
    else {
        panic!("a drill leaves a cylinder");
    };
    assert_eq!((radius, hollow, axis.through.x), (2.0, true, 5.0));
    assert_follows_its_surfaces(&part);
    let sizes = areas(&part);
    // the lid lost what the bottom lost, and the ends of the drill are gone
    assert_near(sizes[0], sizes[1], 1e-9);
    assert!(sizes[1] < 100.0 - 12.0);
    assert_eq!((sizes[6], sizes[7]), (0.0, 0.0));
    assert_near(sizes[8], 4.0 * PI * 4.0, 0.1);
    // a groove across the lid splits it, and both pieces keep its number
    let groove = stood(2.0, 20.0, 1.0, v3(4.0, -5.0, 3.0));
    let split = areas(&plate.cut(&groove).unwrap());
    assert_near(split[1], 80.0, 1e-9);
    assert_near(split[0], 100.0, 1e-9);
    // nobody has given out a number behind the last one
    assert_eq!(part.surface(FaceNumber::wall(97)), None);
}

#[test]
fn surfaces_follow_every_move_that_keeps_them_exact() {
    let glass = Plane::new(v3(1.0, 2.0, 3.0), Direction::X, leaning(0.0, 1.0, 2.0)).unwrap();
    let m = Affine::scale(2.0, 2.0, 3.0, ORIGIN)
        .then(Affine::turn(40.0, axis_of(leaning(1.0, 1.0, 0.0))))
        .then(Affine::mirror(glass));
    let centered = RoundOptions {
        centered: true,
        ..RoundOptions::default()
    };
    let cube = block(v3(4.0, 4.0, 4.0), BoxPosition::Center(ORIGIN)).unwrap();
    // stretching along the axis keeps a cylinder and a cone, but no ball
    for s in [
        cornered(1.0, 2.0, 3.0),
        cylinder(2.0, 5.0, RoundOptions::default()).unwrap(),
        cone(3.0, 1.0, 4.0, RoundOptions::default()).unwrap(),
        cube.cut(&cylinder(1.0, 9.0, centered).unwrap()).unwrap(),
    ] {
        assert_follows_its_surfaces(&s.moved(m).unwrap());
    }
    let ball = sphere(1.0, RingOptions::default()).unwrap();
    let round = FaceNumber::wall(0);
    assert_eq!(ball.moved(m).unwrap().surface(round), Some(Surface::Free));
    let grown = ball
        .moved(Affine::scale(-3.0, 3.0, 3.0, v3(1.0, 0.0, 0.0)))
        .unwrap();
    assert_follows_its_surfaces(&grown);
    let Some(Surface::Sphere { center, radius, .. }) = grown.surface(round) else {
        panic!("a ball stays one");
    };
    assert_near(radius, 3.0, 1e-12);
    assert_near(center.x, 4.0, 1e-12);
}

#[test]
fn flush_faces_of_two_solids_stay_apart_until_they_are_joined() {
    let a = cornered(4.0, 4.0, 2.0);
    let b = stood(4.0, 4.0, 2.0, v3(4.0, 0.0, 0.0));
    let both = a.union(&b).unwrap();
    let sizes = areas(&both);
    assert_near(sizes[1], 16.0, 1e-9);
    assert_near(sizes[7], 16.0, 1e-9);
    assert_eq!((sizes[3], sizes[11]), (0.0, 0.0));
    let one = both.with_flush_faces_joined();
    let joined = areas(&one);
    assert_near(joined[1], 32.0, 1e-9);
    assert_eq!(joined[7], 0.0);
    assert_near(joined[2], 16.0, 1e-9);
    assert_near(joined[9], 8.0, 1e-9);
    assert_eq!(one.triangle_count(), both.triangle_count());
    // the next Boolean sees a single face and drops the points in the middle
    let far = stood(1.0, 1.0, 1.0, v3(20.0, 0.0, 0.0));
    assert_eq!(one.union(&far).unwrap().triangle_count(), 24);
}

#[test]
fn a_profile_with_holes_and_roundings_names_one_wall_per_edge() {
    let outline = Loop::rounded_rectangle(20.0, 10.0, 2.0, RectanglePosition::default()).unwrap();
    let plate = Profile::with_holes(outline, vec![circle(1.5)]).unwrap();
    for height in [3.0, -3.0] {
        let s = extrude(&plate, height, FINE).unwrap();
        assert_eq!(s.face_count(), 2 + 8 + 1);
        assert_follows_its_surfaces(&s);
        let round = |n| match s.surface(FaceNumber::wall(n)) {
            Some(Surface::Cylinder { radius, hollow, .. }) => (radius, hollow),
            other => panic!("wall {n} is {other:?}"),
        };
        assert_eq!(round(8), (1.5, true));
        let (radius, hollow) = round(1);
        assert_near(radius, 2.0, 1e-9);
        assert!(!hollow);
    }
    // no exact surface runs between a square and a turned one
    let square = profile(rectangle(4.0, 4.0));
    let turned = Section {
        profile: square.clone(),
        place: Affine::turn_z(20.0).then(Affine::shift(v3(0.0, 0.0, 5.0))),
    };
    let twisted = loft(&[Section::at_height(square, 0.0), turned], FINE).unwrap();
    assert_eq!(twisted.surface(FaceNumber::wall(0)), Some(Surface::Free));
    assert!(matches!(
        twisted.surface(END_FACE),
        Some(Surface::Flat { .. })
    ));
}

#[test]
fn a_part_turn_has_two_ends_and_a_wall_for_each_edge_off_the_axis() {
    let half = profile(polygon(&[
        v2(0.0, 0.0),
        v2(3.0, 0.0),
        v2(2.0, 1.0),
        v2(2.0, 4.0),
        v2(0.0, 5.0),
    ]));
    let whole = revolve(&half, 360.0, FINE).unwrap();
    assert_eq!(whole.face_count(), 2 + 4);
    assert_follows_its_surfaces(&whole);
    let part = revolve(&half, 100.0, FINE).unwrap();
    assert_eq!(part.face_count(), 2 + 4);
    assert_follows_its_surfaces(&part);
    let sizes = areas(&part);
    assert_near(sizes[0], half.area(), 1e-9);
    assert_near(sizes[1], half.area(), 1e-9);
}

#[test]
fn a_mesh_from_a_file_gets_its_faces_by_angle() {
    let tube = cylinder(2.0, 5.0, RoundOptions::default()).unwrap();
    let read = tube.to_mesh().to_solid().unwrap();
    let sizes = sorted(areas(&read));
    assert_eq!(read.face_count(), 3);
    assert_near(sizes[0], areas(&tube)[0], 1e-9);
    assert_near(sizes[2], areas(&tube)[2], 1e-9);
    let fine = read.with_faces_by_angle(1.0).unwrap();
    assert_eq!(fine.face_count(), 2 + 48);
    assert_refused(read.with_faces_by_angle(90.0), ShapeErrorKind::BadAngle);
    let first = read_block().face_numbers().iter().next().copied().unwrap();
    let Some(Surface::Flat { outward, .. }) = read_block().surface(first) else {
        panic!("a block has flat faces");
    };
    assert_eq!(first.index(), 0);
    assert_near(outward.vector().z, -1.0, 1e-12);
}

fn read_block() -> Solid {
    cornered(1.0, 2.0, 3.0).to_mesh().to_solid().unwrap()
}

#[test]
fn a_beveled_prism_has_a_ring_of_faces_at_both_ends_and_one_between() {
    let outline = Loop::rounded_rectangle(20.0, 10.0, 2.0, RectanglePosition::default()).unwrap();
    let plate = Profile::with_holes(outline, vec![circle(1.5)]).unwrap();
    let beveled = extrude_beveled(&plate, 5.0, 0.5, FINE).unwrap();
    assert_eq!(beveled.face_count(), 2 + 3 * 9);
    assert!(areas(&beveled).iter().all(|&a| a > 0.1));
    assert_follows_its_surfaces(&beveled);
    // the hole gets wider toward its mouth
    let mouth = beveled.surface(FaceNumber::wall(8));
    let is_hollow_cone = matches!(mouth, Some(Surface::Cone { hollow: true, .. }));
    assert!(is_hollow_cone, "{mouth:?}");
}

#[test]
fn a_file_with_two_bodies_gives_each_its_own_faces() {
    let at = RoundOptions {
        at: v3(9.0, 0.0, 0.0),
        ..RoundOptions::default()
    };
    let rod = cylinder(1.0, 3.0, at).unwrap();
    let file = mesh_of_two(&cube(2.0, 0.0, 0.0, 0.0), &rod, false);
    let bodies = file.to_solids().unwrap();
    let counts: Vec<usize> = bodies.iter().map(Solid::face_count).collect();
    assert_eq!(counts, [6, 3]);
    for (body, made) in bodies.iter().zip([cube(2.0, 0.0, 0.0, 0.0), rod]) {
        for (found, wanted) in sorted(areas(body)).into_iter().zip(sorted(areas(&made))) {
            assert_near(found, wanted, 1e-9);
        }
    }
}

#[test]
fn bodies_that_are_made_or_taken_apart_together_keep_their_face_numbers() {
    let plate = rectangle(4.0, 2.0);
    let far = aside(&plate, 9.0, 0.0);
    let both = Drawing::join_all(&[&drawing(plate), &drawing(far)]).unwrap();
    let ground = Plane::named(PlaneName::Xy, 0.0).unwrap();
    let s = both.on(ground).extrude(3.0, FINE).unwrap();
    // each prism has a bottom, a top and four walls
    assert_eq!((s.face_count(), s.shell_count()), (12, 2));
    let own = |f: FaceNumber| (f.index() / 6, f.index() % 6);
    let mut tops = 0.0;
    for t in s.triangles() {
        if own(s.face_numbers()[t]).1 == END_FACE.index() {
            assert!(s.triangle(t).iter().all(|p| (p.z - 3.0).abs() < 1e-12));
            tops += s.normal(t).len() / 2.0;
        }
    }
    assert_near(tops, 16.0, 1e-12);
    let bodies = s.bodies().unwrap();
    let from: Vec<usize> = bodies
        .iter()
        .map(|b| {
            assert_eq!(b.triangle_count(), 12);
            let mut from: Vec<_> = b.face_numbers().iter().map(|&f| own(f).0).collect();
            from.dedup();
            assert_eq!(from.len(), 1);
            from[0]
        })
        .collect();
    assert!(from == [0, 1] || from == [1, 0], "{from:?}");
}

/// All triangles with one face number
fn numbered(s: &Solid, f: FaceNumber) -> ChosenFaces {
    let on: Vec<_> = s
        .triangles()
        .filter(|&t| s.face_numbers()[t] == f)
        .collect();
    s.choose_faces(&on).unwrap()
}

/// How many faces of a block still have their number, their plane and some area on `made`
fn kept_faces(block: &Solid, made: &Solid) -> usize {
    let mut area = vec![0.0; block.face_count()];
    for t in made.triangles() {
        let f = made.face_numbers()[t];
        let Some(old) = block.surface(f) else {
            continue;
        };
        let now = made.surface(f).unwrap();
        assert!(now.is_flush_with(old), "{now:?} was {old:?}");
        for p in made.triangle(t) {
            assert_near(miss(now, p), 0.0, 1e-5);
        }
        area[f.index()] += made.normal(t).len() / 2.0;
    }
    area.iter().filter(|&&a| a > 1.0).count()
}

#[test]
fn features_keep_the_numbers_of_the_faces_that_they_leave_alone() {
    let b = block(v3(20.0, 16.0, 12.0), BoxPosition::Center(ORIGIN)).unwrap();
    let top = numbered(&b, END_FACE);
    let edge = b.edges_at(&[v3(10.0, 8.0, 0.0)]).unwrap();
    let t = b.topology().unwrap();
    let every = t.pick_edges(t.edges().iter()).unwrap();
    let hole = DrillOptions::through(v3(0.0, 0.0, 6.0), Direction::Z.reversed(), 2.0);
    let cup = b.shell(&top, 1.0, FINE).unwrap();
    // each with the faces that the feature adds
    for (made, more) in [
        (b.fillet(&edge, 2.0, FINE).unwrap(), 1),
        (b.chamfer(&edge, ChamferSize::Even(2.0), None).unwrap(), 1),
        (b.fillet(&every, 2.0, FINE).unwrap(), 12 + 8),
        // the hollow has one face for each wall and the floor, and not one for every piece that it
        // was cut with
        (cup, 5),
        (b.hollow(1.0, FINE).unwrap(), 6),
        (b.drill(&hole).unwrap(), 1),
        (b.boss(&drawing(circle(3.0)), 4.0, None, FINE).unwrap(), 2),
    ] {
        // opening the top leaves its rim
        assert_eq!(kept_faces(&b, &made), 6);
        let all = areas(&made).iter().filter(|&&a| a > 0.0).count();
        assert_eq!(all, 6 + more);
        assert_sound(&made);
    }
}

#[test]
fn moved_and_closed_faces_keep_their_numbers_and_get_the_right_surface() {
    let b = cornered(20.0, 16.0, 12.0);
    let at = RoundOptions {
        at: v3(10.0, 8.0, -5.0),
        ..RoundOptions::default()
    };
    let holed = b.cut(&cylinder(3.0, 30.0, at).unwrap()).unwrap();
    let bore = FaceNumber::wall(0).behind(&b);
    let on = numbered(&holed, bore);
    // away from the material around it, so the hole gets narrower
    let tight = holed.move_faces(&on, 0.5, 0.0).unwrap();
    let Some(Surface::Cylinder { radius, hollow, .. }) = tight.surface(bore) else {
        panic!("{:?}", tight.surface(bore));
    };
    assert_near(radius, 2.5, 1e-9);
    assert!(hollow);
    assert_eq!(kept_faces(&b, &tight), 6);
    // every corner of the hole lies on the new surface, up to the facets
    let wall: Vec<V3> = tight
        .triangles()
        .filter(|&t| tight.face_numbers()[t] == bore)
        .flat_map(|t| tight.triangle(t))
        .collect();
    assert!(wall.len() > 60);
    for p in wall {
        assert_near(hypot(p.x - 10.0, p.y - 8.0), 2.5, 0.01);
    }
    let lid = numbered(&holed, END_FACE);
    let tall = holed.move_faces(&lid, 3.0, 0.0).unwrap();
    let Some(Surface::Flat { through, .. }) = tall.surface(END_FACE) else {
        panic!("{:?}", tall.surface(END_FACE));
    };
    assert_near(through.z, 15.0, 1e-9);
    assert_near(tall.bounds().high.z, 15.0, 1e-9);
    // closing the hole leaves the six faces of the block, whole again
    let closed = holed.without_faces(&on).unwrap();
    assert_eq!((kept_faces(&b, &closed), closed.triangle_count()), (6, 12));
    assert!(closed.face_numbers().iter().all(|&f| f != bore));
}
