//! Which round faces look along a direction, and which go around it and look nowhere

use std::f64::consts::PI;

use feruscad_kernel::{
    Affine, Affine2, ChamferSize, Curve, Direction, FaceFinder, FinderOrder, Loop, Mesh, ORIGIN,
    Profile, RingOptions, RoundOptions, Solid, Surface, Tolerance, Topology, V3, cone, cylinder,
    revolve, sphere, v2, v3,
};

use super::support::{assert_near, rod, shifted, stood};

const UP: Direction = Direction::Z;
const STANDARD: Tolerance = Tolerance::STANDARD;

fn facing(way: Direction) -> FaceFinder {
    FaceFinder::new().facing(way, 0.0)
}

/// The areas of the faces that look exactly along a direction, the largest first
fn areas_facing(t: &Topology<'_>, way: Direction) -> Vec<f64> {
    let found = t.find_faces(&facing(way)).unwrap();
    let mut all: Vec<f64> = found.as_slice().iter().map(|f| f.area()).collect();
    all.sort_by(|a, b| b.total_cmp(a));
    all
}

/// The part that something joined on top, whose foot is at the height `at`
fn topped(s: &Solid, top: &Solid, at: f64) -> Solid {
    s.union(&shifted(top, 0.0, 0.0, at)).unwrap()
}

/// The outline of a bottle turned around its axis: a foot with a radius of 20, a shoulder and a neck
/// with a radius of 10, each 10 mm high
fn bottle() -> Solid {
    let side = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 10.0),
        (10.0, 20.0),
        (10.0, 30.0),
        (0.0, 30.0),
    ];
    let outline = Loop::polygon(&side.map(|(x, y)| v2(x, y))).unwrap();
    revolve(&Profile::new(outline).unwrap(), 360.0, STANDARD).unwrap()
}

/// The same triangles without what the solid knows about them
fn as_from_a_file(s: &Solid) -> Solid {
    let all: Vec<[V3; 3]> = s.triangles().map(|t| s.triangle(t)).collect();
    Mesh::from_places(&all).unwrap().to_solid().unwrap()
}

#[test]
fn the_shoulder_of_a_bottle_looks_nowhere() {
    let bottle = bottle();
    for s in [&bottle, &as_from_a_file(&bottle)] {
        let t = s.topology().unwrap();
        let shoulder = t.find_face(&FaceFinder::new().cone()).unwrap();
        // it is the largest face around the axis, and its directions add up to one straight up
        assert_eq!(shoulder.outward(), None);
        let lid = t.find_face(&facing(UP)).unwrap();
        assert_near(lid.area(), 314.0, 0.5);
        assert_near(lid.bounds().low.z, 30.0, 1e-9);
        let both = t.find_faces(&FaceFinder::new().in_direction(UP, 0.0));
        assert_eq!(both.unwrap().count(), 2);
        // not with an angle that the mean direction would be within either
        let wide = t.find_faces(&FaceFinder::new().facing(UP, 45.0)).unwrap();
        assert_eq!(wide.count(), 1);
    }
    // a wall of 1 mm everywhere but in the mouth
    let t = bottle.topology().unwrap();
    let mouth = t.find_faces(&facing(UP)).unwrap().all().unwrap();
    let open = t.pick_faces(mouth).unwrap();
    let shell = bottle.shell(&open, 1.0, STANDARD).unwrap();
    assert_eq!(shell.bodies().unwrap().len(), 1);
}

#[test]
fn a_cap_over_its_axis_looks_along_it() {
    // tall enough that the lower half of the ball stays inside the foot
    let foot = cylinder(20.0, 25.0, RoundOptions::default()).unwrap();
    let ball = sphere(20.0, RingOptions::default()).unwrap();
    let domed = topped(&foot, &ball, 25.0);
    let tip = topped(
        &foot,
        &cone(20.0, 0.0, 10.0, RoundOptions::default()).unwrap(),
        25.0,
    );
    // a hole beside the axis changes the mean, and does not make a ring of the dome
    let beside = rod(2.0, 100.0, v3(12.0, 0.0, 0.0), UP);
    for (name, s, is_straight) in [
        ("dome", domed.clone(), true),
        ("tip", tip, true),
        ("dome with a hole", domed.cut(&beside).unwrap(), false),
    ] {
        let t = s.topology().unwrap();
        let high = FinderOrder::Farthest(UP);
        let cap = t
            .first_face(&FaceFinder::new().round(), high)
            .unwrap()
            .outward();
        let cap = cap.unwrap_or_else(|| panic!("{name} looks nowhere"));
        assert!(cap.vector().z > 0.98, "{name}: {cap:?}");
        assert_eq!(cap.angle_to(UP) < 1e-6, is_straight, "{name}: {cap:?}");
    }
    // with a neck in the middle the dome goes around it
    let neck = cylinder(5.0, 55.0, RoundOptions::default()).unwrap();
    let t_of = topped(&domed, &neck, 0.0);
    let t = t_of.topology().unwrap();
    let dome = t.find_face(&FaceFinder::new().sphere()).unwrap();
    assert_eq!(dome.outward(), None);
    assert_eq!(areas_facing(&t, UP).len(), 1);
}

#[test]
fn a_broken_rim_does_not_come_along_with_its_top() {
    let rod = cylinder(10.0, 10.0, RoundOptions::default()).unwrap();
    let t = rod.topology().unwrap();
    let rim = t
        .edges_of(t.find_face(&facing(UP)).unwrap())
        .unwrap()
        .all()
        .unwrap();
    let rim = t.pick_edges(rim).unwrap();
    let sharp = rod.chamfer(&rim, ChamferSize::Even(2.0), None).unwrap();
    let round = rod.fillet(&rim, 2.0, STANDARD).unwrap();
    // a rim like that of a cup, which turns over from the inside to the outside as a torus
    let wall = Loop::from_curves(&[
        Curve::Line {
            from: v2(6.0, 0.0),
            to: v2(10.0, 0.0),
        },
        Curve::Line {
            from: v2(10.0, 0.0),
            to: v2(10.0, 10.0),
        },
        Curve::Arc {
            from: v2(10.0, 10.0),
            to: v2(6.0, 10.0),
            center: v2(8.0, 10.0),
            u: v2(2.0, 0.0),
            v: v2(0.0, 2.0),
            start: 0.0,
            sweep: PI,
        },
        Curve::Line {
            from: v2(6.0, 10.0),
            to: v2(6.0, 0.0),
        },
    ])
    .unwrap();
    let cup = revolve(&Profile::new(wall).unwrap(), 360.0, STANDARD).unwrap();
    let cup_t = cup.topology().unwrap();
    assert!(cup_t.find_face(&FaceFinder::new().torus()).is_ok());
    for (name, s, tops) in [("chamfer", sharp, 1), ("fillet", round, 1), ("cup", cup, 0)] {
        for (from, s) in [("built", &s), ("file", &as_from_a_file(&s))] {
            let t = s.topology().unwrap();
            let round = t.faces().iter().filter(|f| {
                let is_flat = matches!(f.surface(), Surface::Flat { .. });
                !is_flat && f.outward().is_some()
            });
            assert_eq!(round.count(), 0, "{name}, {from}");
            let areas = areas_facing(&t, UP);
            assert_eq!(areas.len(), tops, "{name}, {from}: {areas:?}");
        }
    }
}

#[test]
fn a_part_of_a_cone_keeps_its_direction() {
    let whole = cone(20.0, 10.0, 10.0, RoundOptions::default()).unwrap();
    let quarter = whole.intersect(&stood(30.0, 30.0, 30.0)).unwrap();
    let t = quarter.topology().unwrap();
    let side = t.find_face(&FaceFinder::new().cone()).unwrap();
    let out = side.outward().unwrap().vector();
    assert_near(out.x, out.y, 1e-9);
    // over a quarter turn the mean of the cosine is 2 / pi, and the side leans by 45 degrees
    let flat = 2.0 / std::f64::consts::PI;
    assert_near(out.x / out.z, flat, 1e-3);
}

#[test]
fn a_wall_around_a_line_looks_nowhere_with_holes_and_slanted_ends() {
    // without its hole the directions of the wall add up to nothing
    let pipe = rod(10.0, 40.0, ORIGIN, UP);
    let side = rod(3.0, 20.0, v3(10.0, 0.0, 0.0), Direction::X);
    let drilled = pipe.cut(&side).unwrap();
    let half = stood(100.0, 100.0, 100.0);
    let slant = Affine::shift(v3(-50.0, -50.0, 5.0)).then(Affine::turn_x(30.0));
    let slanted = pipe.cut(&half.moved(slant).unwrap()).unwrap();
    for (name, s) in [("hole", drilled), ("slant", slanted)] {
        let t = s.topology().unwrap();
        let wall = FaceFinder::new().cylinder().with_radius(10.0);
        let wall = t.find_face(&wall).unwrap();
        assert_eq!(wall.outward(), None, "{name}");
    }
}

#[test]
fn a_shoulder_without_a_known_axis_looks_nowhere() {
    let oval = bottle()
        .moved(Affine::scale(1.0, 1.4, 1.0, ORIGIN))
        .unwrap();
    let t = oval.topology().unwrap();
    let shoulder = t
        .faces()
        .iter()
        .filter(|f| matches!(f.surface(), Surface::Free));
    // the foot, the shoulder and the neck
    assert_eq!(shoulder.clone().count(), 3);
    for f in shoulder {
        assert_eq!(f.outward(), None, "{f}");
    }
    assert_eq!(areas_facing(&t, UP).len(), 1);
    // an oval dome is a cap still
    let ball = sphere(20.0, RingOptions::default()).unwrap();
    let ball = ball.moved(Affine::scale(1.0, 1.4, 0.5, ORIGIN)).unwrap();
    let dome = ball.intersect(&shifted(&stood(80.0, 80.0, 80.0), -40.0, -40.0, 0.0));
    let dome = dome.unwrap();
    let t = dome.topology().unwrap();
    let cap = t.find_face(&facing(UP)).unwrap();
    assert!(matches!(cap.surface(), Surface::Free), "{cap}");
}

#[test]
fn a_curved_lid_with_a_hole_keeps_its_direction() {
    // a cylinder bent only one way has all normals in one plane through the mean
    let base = rod(20.0, 60.0, v3(0.0, -30.0, 0.0), Direction::Y);
    let upper = shifted(&stood(100.0, 100.0, 100.0), -50.0, -50.0, 0.0);
    for k in [0.3, 0.6, 1.0, 1.4] {
        let lid = base
            .moved(Affine::scale(1.0, 1.0, k, ORIGIN))
            .unwrap()
            .intersect(&upper)
            .unwrap();
        let t = lid.topology().unwrap();
        assert!(t.find_face(&facing(UP)).is_ok(), "plain lid k={k}");
        for r in [2.0, 3.0, 5.0] {
            let hole = rod(r, 100.0, v3(0.0, 0.0, -20.0), UP);
            let drilled = lid.cut(&hole).unwrap();
            let t = drilled.topology().unwrap();
            let found = t.find_face(&facing(UP));
            assert!(found.is_ok(), "lid k={k}, r={r}: {found:?}");
            // arbitrary turns must give the same answer
            if k == 0.6 && r == 3.0 {
                for turn in [
                    Affine::turn_x(27.0).then(Affine::turn_y(41.0)),
                    Affine::turn_z(73.0).then(Affine::turn_x(19.0)),
                    Affine::turn_y(55.0).then(Affine::turn_z(112.0)),
                    Affine::turn_x(131.0)
                        .then(Affine::turn_y(67.0))
                        .then(Affine::turn_z(23.0)),
                ] {
                    let rotated = drilled.moved(turn).unwrap();
                    let up = Direction::new(turn.vector(UP.vector())).unwrap();
                    let t = rotated.topology().unwrap();
                    let found = t.find_face(&FaceFinder::new().facing(up, 0.01));
                    assert!(found.is_ok(), "turned lid: {found:?}");
                }
            }
        }
    }
}

#[test]
fn a_pipe_bend_looks_nowhere_as_a_torus_or_scaled() {
    let section = Loop::circle(4.0)
        .unwrap()
        .moved(Affine2::shift(20.0, 0.0))
        .unwrap();
    let profile = Profile::new(section).unwrap();
    for degrees in [90.0, 180.0, 270.0] {
        let bend = revolve(&profile, degrees, STANDARD).unwrap();
        let scaled = bend.moved(Affine::scale(1.0, 1.0, 1.3, ORIGIN)).unwrap();
        for (kind, s) in [("torus", &bend), ("scaled", &scaled)] {
            let t = s.topology().unwrap();
            let wall = t
                .find_face(&FaceFinder::new().not(FaceFinder::new().flat()))
                .unwrap();
            assert_eq!(wall.outward(), None, "{kind} {degrees} deg");
        }
    }
    // half a pipe bend sliced lengthwise does not wrap around its tube and keeps its direction
    let bend = revolve(&profile, 180.0, STANDARD).unwrap();
    let upper = shifted(&stood(100.0, 100.0, 100.0), -50.0, -50.0, 0.0);
    let trough = bend.intersect(&upper).unwrap();
    let t = trough.topology().unwrap();
    let wall = t.find_face(&FaceFinder::new().torus()).unwrap();
    let out = wall.outward().expect("half bend faces outward").vector();
    assert!(out.z > 0.5, "half bend outward: {out:?}");
}
