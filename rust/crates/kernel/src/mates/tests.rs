use std::f64::consts::PI;

use super::*;
use crate::affine::Affine;
use crate::chosen::{ChosenEdges, ChosenFaces};
use crate::drawing::Drawing;
use crate::error::ShapeErrorKind;
use crate::ids::{Side, Triangle};
use crate::path::{CornerCut, Loop, RectanglePosition};
use crate::plane::Direction;
use crate::primitive::{RingOptions, RoundOptions, cylinder, sphere};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::extrude;
use crate::test_support::{are_close, is_same_place, stood};
use crate::tolerance::Tolerance;
use crate::trig::{atan2, hypot, sin_cos};
use crate::vector::{ORIGIN, v2, v3};

fn face(at: V3, normal: Direction) -> Plane {
    Plane::of_square(at, rule::square_to(normal), normal)
}

fn line(through: V3, direction: Direction) -> Axis {
    Axis { through, direction }
}

fn group(names: &[&str]) -> Mates {
    let root = Assembly::new("root").unwrap();
    let add = |tree: Assembly, name: &&str| tree.with_child(Assembly::new(name).unwrap()).unwrap();
    names.iter().fold(root, add).mates()
}

/// The solution for one mate between a fixed node a and a node b
fn solved(rule: MateRule) -> MateSolution {
    let mates = group(&["a", "b"]).fix("a").unwrap();
    mates.mate("a", "b", rule).unwrap().solve().unwrap()
}

fn place(rule: MateRule) -> Affine {
    pose(&solved(rule), "b")
}

fn pose(s: &MateSolution, node: &str) -> Affine {
    s.pose(node).unwrap().map()
}

fn touch(stays: V3, moves: V3) -> MateRule {
    MateRule::Coincident(MatePair::PointPoint { stays, moves })
}

fn lift(z: f64) -> MateRule {
    touch(v3(0.0, 0.0, z), ORIGIN)
}

fn flush(stays: Plane, moves: Plane) -> MateRule {
    MateRule::Coincident(MatePair::PlanePlane { stays, moves })
}

fn is_near(a: f64, b: f64, slack: f64) -> bool {
    (a - b).abs() <= slack
}

#[test]
fn mates_pin_a_box_face_to_face() {
    // the lower box is 10 by 10 by 10 at the origin, the upper one has its own corner at the origin
    let (x, y, z) = (Direction::X, Direction::Y, Direction::Z);
    let on_top = flush(
        face(v3(5.0, 5.0, 10.0), z),
        face(v3(5.0, 5.0, 0.0), z.reversed()),
    );
    let stack = group(&["lower", "upper"])
        .fix("lower")
        .and_then(|m| m.mate("lower", "upper", on_top))
        .unwrap();
    let loose = stack.solve().unwrap();
    let up = Affine::shift(v3(0.0, 0.0, 10.0));
    assert!(is_same_place(pose(&loose, "upper"), up, 0.0));
    // a box on a table still slides both ways and turns
    assert_eq!(loose.freedom_of("upper"), Ok(3));
    assert_eq!(loose.freedom_of("lower"), Ok(0));
    let side = flush(face(v3(10.0, 5.0, 5.0), x), face(v3(4.0, 1.0, 1.0), x));
    let front = MateRule::Distance {
        pair: MatePair::PlanePlane {
            stays: face(v3(5.0, 0.0, 5.0), y.reversed()),
            moves: face(v3(1.0, 0.0, 1.0), y.reversed()),
        },
        gap: 2.0,
    };
    let pinned = stack
        .mate("lower", "upper", side)
        .and_then(|m| m.mate("lower", "upper", front))
        .unwrap()
        .solve()
        .unwrap();
    let want = Affine::shift(v3(6.0, -2.0, 10.0));
    assert!(is_same_place(pose(&pinned, "upper"), want, 1e-12));
    assert_eq!(pinned.freedom(), 0);
    assert_eq!(pose(&pinned, "root"), Affine::IDENTITY);
    let missing = MateError::NoSuchNode { node: "lid".into() };
    assert_eq!(pinned.pose("lid"), Err(missing.clone()));
    assert_eq!(pinned.freedom_of("lid"), Err(missing));
}

#[test]
fn a_tilted_face_turns_flat_against_its_partner() {
    let tilt = Affine::turn_x(20.0)
        .then(Affine::turn_z(35.0))
        .then(Affine::shift(v3(1.0, 2.0, 3.0)));
    let slope = face(ORIGIN, Direction::Z).moved(tilt).unwrap();
    let at = place(MateRule::Distance {
        pair: MatePair::PlanePlane {
            stays: face(v3(0.0, 0.0, 5.0), Direction::Z),
            moves: slope,
        },
        gap: 1.5,
    });
    let normal = slope.normal().turned(at).vector();
    assert!(are_close(normal, v3(0.0, 0.0, 1.0), 1e-12));
    assert!(is_near(at.point(slope.origin()).z, 6.5, 1e-12));
}

#[test]
fn every_pair_of_geometry_lands_where_it_is_asked_to() {
    let up = Direction::Z;
    let pin = line(v3(1.0, 0.0, 0.0), up);
    let post = line(v3(3.0, 4.0, 5.0), up);
    let rail = line(ORIGIN, up);
    let touching = MateRule::Coincident;
    let distant = |pair, gap| MateRule::Distance { pair, gap };
    // each case has a point of the part and where it has to go
    let cases = [
        (lift(10.0), ORIGIN, v3(0.0, 0.0, 10.0)),
        // the gap keeps the direction in which the points were apart
        (
            distant(
                MatePair::PointPoint {
                    stays: ORIGIN,
                    moves: v3(0.0, 3.0, 4.0),
                },
                10.0,
            ),
            v3(0.0, 3.0, 4.0),
            v3(0.0, 6.0, 8.0),
        ),
        (
            distant(
                MatePair::PointPoint {
                    stays: ORIGIN,
                    moves: ORIGIN,
                },
                2.0,
            ),
            ORIGIN,
            v3(2.0, 0.0, 0.0),
        ),
        (
            touching(MatePair::PlanePoint {
                stays: face(v3(0.0, 0.0, 10.0), up),
                moves: v3(1.0, 2.0, 3.0),
            }),
            ORIGIN,
            v3(0.0, 0.0, 7.0),
        ),
        (
            distant(
                MatePair::PointPlane {
                    stays: v3(0.0, 0.0, 10.0),
                    moves: face(v3(0.0, 0.0, 2.0), up),
                },
                3.0,
            ),
            ORIGIN,
            v3(0.0, 0.0, 5.0),
        ),
        (
            touching(MatePair::AxisPoint {
                stays: rail,
                moves: v3(3.0, 4.0, 5.0),
            }),
            ORIGIN,
            v3(-3.0, -4.0, 0.0),
        ),
        (
            distant(
                MatePair::AxisPoint {
                    stays: rail,
                    moves: v3(3.0, 4.0, 5.0),
                },
                10.0,
            ),
            ORIGIN,
            v3(3.0, 4.0, 0.0),
        ),
        (
            distant(
                MatePair::PointAxis {
                    stays: ORIGIN,
                    moves: post,
                },
                10.0,
            ),
            ORIGIN,
            v3(3.0, 4.0, 0.0),
        ),
        (
            MateRule::Concentric {
                stays: rail,
                moves: pin,
            },
            ORIGIN,
            v3(-1.0, 0.0, 0.0),
        ),
        (
            distant(
                MatePair::AxisAxis {
                    stays: rail,
                    moves: pin,
                },
                5.0,
            ),
            ORIGIN,
            v3(4.0, 0.0, 0.0),
        ),
        // the first mate of axes also brings their points together
        (
            MateRule::Concentric {
                stays: line(v3(0.0, 0.0, 10.0), up),
                moves: rail,
            },
            ORIGIN,
            v3(0.0, 0.0, 10.0),
        ),
    ];
    for (rule, from, to) in cases {
        let at = place(rule).point(from);
        assert!(are_close(at, to, 1e-12), "{rule:?} puts it at {at:?}");
    }
    // axes that point against each other still end up in the same direction
    let down = line(v3(0.0, 0.0, 2.0), up.reversed());
    let at = place(MateRule::Concentric {
        stays: rail,
        moves: down,
    });
    let direction = down.direction.turned(at).vector();
    assert!(are_close(direction, v3(0.0, 0.0, 1.0), 1e-12));
}

#[test]
fn an_angle_mate_leaves_the_asked_angle() {
    let up = face(ORIGIN, Direction::Z);
    let angle = |moves, degrees| MateRule::Angle {
        stays: up,
        moves,
        degrees,
    };
    let cases = [
        (45.0, 45.0),
        (0.0, 0.0),
        (180.0, 180.0),
        (90.0, 90.0),
        (270.0, 90.0),
        (-30.0, 30.0),
    ];
    for (degrees, want) in cases {
        let at = place(angle(face(ORIGIN, Direction::X), degrees));
        let normal = Direction::X.turned(at).vector();
        let is = atan2(hypot(normal.x, normal.y), normal.z) * 180.0 / PI;
        assert!(is_near(is, want, 1e-9), "{degrees} gives {is}");
        assert_eq!(at.point(ORIGIN), ORIGIN);
    }
    assert_eq!(solved(angle(up, 45.0)).freedom_of("b"), Ok(5));
}

#[test]
fn a_shaft_in_a_bore_with_a_shoulder_and_a_key_has_no_freedom_left() {
    let (x, y, z) = (Direction::X, Direction::Y, Direction::Z);
    let bore = Affine::turn_y(30.0)
        .then(Affine::turn_z(50.0))
        .then(Affine::shift(v3(7.0, -2.0, 4.0)));
    let in_bore = MateRule::Concentric {
        stays: line(ORIGIN, z).carried(bore),
        moves: line(v3(0.0, 1.0, 0.0), x),
    };
    let shoulder = face(v3(8.0, 0.0, 20.0), z).moved(bore).unwrap();
    let base = group(&["housing", "shaft"])
        .fix("housing")
        .and_then(|m| m.mate("housing", "shaft", in_bore))
        .and_then(|m| {
            m.mate(
                "housing",
                "shaft",
                flush(shoulder, face(v3(3.0, 0.0, 0.0), x)),
            )
        })
        .unwrap();
    let turning = base.solve().unwrap();
    assert_eq!(turning.freedom_of("shaft"), Ok(1));
    let end = pose(&turning, "shaft").point(v3(3.0, 1.0, 0.0));
    assert!(are_close(end, bore.point(v3(0.0, 0.0, 20.0)), 1e-9));
    let key = face(ORIGIN, y).moved(bore).unwrap();
    let keyed = MateRule::Angle {
        stays: key,
        moves: face(ORIGIN, y),
        degrees: 0.0,
    };
    let keyed = base.mate("housing", "shaft", keyed).unwrap();
    let keyed = keyed.solve().unwrap();
    assert_eq!(keyed.freedom(), 0);
    let points = y.turned(pose(&keyed, "shaft")).vector();
    assert!(are_close(points, key.normal().vector(), 1e-6));
}

#[test]
fn a_chain_solves_whatever_the_order_of_its_mates() {
    let up = Direction::Z;
    let floor = face(ORIGIN, up.reversed());
    let above = MateRule::Distance {
        pair: MatePair::PlanePlane {
            stays: face(v3(0.0, 0.0, 5.0), up),
            moves: floor,
        },
        gap: 3.0,
    };
    let on = flush(face(v3(0.0, 0.0, 10.0), up), floor);
    let solved = group(&["base", "mid", "top"])
        .mate("mid", "top", above)
        .and_then(|m| m.mate("base", "mid", on))
        .unwrap()
        .solve()
        .unwrap();
    assert!(is_near(pose(&solved, "mid").origin.z, 10.0, 1e-12));
    assert!(is_near(pose(&solved, "top").origin.z, 18.0, 1e-12));
}

#[test]
fn a_later_mate_moves_earlier_parts_again() {
    let up = face(ORIGIN, Direction::Z);
    let far = v3(10.0, 0.0, 0.0);
    // b slides on a until c, which hangs on both of them, pulls it along
    let solved = group(&["a", "b", "c"])
        .fix("a")
        .and_then(|m| m.mate("a", "b", flush(up, up)))
        .and_then(|m| m.mate("b", "c", touch(ORIGIN, ORIGIN)))
        .and_then(|m| m.mate("a", "c", touch(far, ORIGIN)))
        .unwrap()
        .solve()
        .unwrap();
    for part in ["b", "c"] {
        assert!(are_close(pose(&solved, part).origin, far, 1e-9));
    }
    // b turns around z and c around every axis
    assert_eq!(solved.freedom_of("b"), Ok(1));
    assert_eq!(solved.freedom_of("c"), Ok(3));
    assert_eq!(solved.freedom(), 4);
}

/// A crank, a rod and a rocker between two pins of a frame, all along x
#[derive(Clone, Copy, Debug)]
struct FourBar {
    crank: f64,
    rod: f64,
    rocker: f64,
    apart: f64,
}

impl FourBar {
    fn mates(self) -> Mates {
        let pins = |stays: f64, moves: f64| MateRule::Concentric {
            stays: line(v3(stays, 0.0, 0.0), Direction::Z),
            moves: line(v3(moves, 0.0, 0.0), Direction::Z),
        };
        group(&["frame", "crank", "rod", "rocker"])
            .fix("frame")
            .and_then(|m| m.mate("frame", "crank", pins(0.0, 0.0)))
            .and_then(|m| m.mate("crank", "rod", pins(self.crank, 0.0)))
            .and_then(|m| m.mate("rod", "rocker", pins(self.rod, self.rocker)))
            .and_then(|m| m.mate("frame", "rocker", pins(self.apart, 0.0)))
            .unwrap()
    }

    /// Checks the distances between the pins of the solved linkage
    fn closes(self) -> MateSolution {
        let s = self.mates().solve().unwrap();
        let near = pose(&s, "crank").point(v3(self.crank, 0.0, 0.0));
        let far = pose(&s, "rocker").point(v3(self.rocker, 0.0, 0.0));
        let lengths = [
            (hypot(near.x, near.y), self.crank),
            (hypot(far.x - self.apart, far.y), self.rocker),
            (hypot(far.x - near.x, far.y - near.y), self.rod),
        ];
        for (is, want) in lengths {
            assert!(is_near(is, want, 1e-5), "{self:?} has a link of {is}");
        }
        s
    }
}

#[test]
fn a_loop_of_parts_closes() {
    let same = touch(ORIGIN, ORIGIN);
    let ring = group(&["a", "b", "c"])
        .fix("a")
        .and_then(|m| m.mate("a", "b", touch(v3(1.0, 0.0, 0.0), ORIGIN)))
        .and_then(|m| m.mate("b", "c", same))
        .and_then(|m| m.mate("c", "b", same))
        .unwrap()
        .solve()
        .unwrap();
    let at = pose(&ring, "c").origin;
    assert!(are_close(at, v3(1.0, 0.0, 0.0), 1e-9));

    // a crank of 3, a rod of 7 and a rocker of 6 between pins 8 apart start in one line
    let linkage = FourBar {
        crank: 3.0,
        rod: 7.0,
        rocker: 6.0,
        apart: 8.0,
    };
    // one turn of the crank, and each of the three links slides along its pins
    assert_eq!(linkage.closes().freedom(), 4);
    // this one only closes almost stretched out
    FourBar {
        crank: 65.0,
        rod: 96.0,
        rocker: 13.0,
        apart: 20.0,
    }
    .closes();
}

/// A repeatable number from 0 to 1
fn share(seed: u32, k: u32) -> f64 {
    let near = f64::from(seed * 7 + k + 1) * 0.754_877_666_246_692_7;
    (near + f64::from(seed * k) * 0.569_840_290_998_053_2).fract()
}

#[test]
fn a_linkage_of_any_size_that_can_close_does() {
    for seed in 0..200 {
        let [crank, rocker, apart] = [0, 1, 2].map(|k| 5.0 + 95.0 * share(seed, k));
        let [(s1, c1), (s2, c2)] = [3, 4].map(|k| sin_cos(2.0 * PI * share(seed, k)));
        FourBar {
            crank,
            // the rod is as long as two free angles need it
            rod: hypot(apart + rocker * c2 - crank * c1, rocker * s2 - crank * s1),
            rocker,
            apart,
        }
        .closes();
    }
}

/// Why the mates have no solution, in words
fn failure(m: &Mates) -> String {
    match m.solve() {
        Ok(_) => "solved".into(),
        Err(MateFailure::NoMates) => "no mates".into(),
        Err(MateFailure::Unanchored { nodes }) => format!("waiting {}", nodes.join(" ")),
        Err(MateFailure::OwnChild { stays, moves }) => format!("{stays} is part of {moves}"),
        Err(MateFailure::Conflict { stays, moves, miss }) => format!("{stays} {moves} {miss:.3}"),
        Err(MateFailure::Torn { group, nodes, .. }) => format!("{group} {}", nodes.join(" ")),
        Err(MateFailure::TooFar { node }) => format!("{node} too far"),
        Err(MateFailure::Shape(e)) => panic!("{e}"),
    }
}

#[test]
fn a_place_that_is_out_of_reach_is_refused() {
    // two planes that lean by a small angle cross far away
    let two = |lean: f64| {
        let leaning = Direction::new(v3(lean, 0.0, 1.0)).unwrap();
        let touches = |at: V3, normal| {
            let stays = face(at, normal);
            MateRule::Coincident(MatePair::PlanePoint {
                stays,
                moves: ORIGIN,
            })
        };
        group(&["a", "b"])
            .fix("a")
            .and_then(|m| m.mate("a", "b", touches(ORIGIN, Direction::Z)))
            .and_then(|m| m.mate("a", "b", touches(v3(0.0, 0.0, 100.0), leaning)))
            .unwrap()
    };
    assert_eq!(failure(&two(5e-5)), "b too far");
    let near = two(5e-4).solve().unwrap();
    assert!((pose(&near, "b").origin.x - 200_000.0).abs() < 1e-3);
}

#[test]
fn mates_without_a_solution_say_why() {
    let three = group(&["a", "b", "c"]);
    assert_eq!(failure(&three), "no mates");
    let held = three.clone().fix("a").unwrap();
    assert_eq!(held.solve().unwrap().freedom(), 0);
    let ring = three
        .clone()
        .mate("a", "b", lift(1.0))
        .and_then(|m| m.mate("b", "a", lift(-1.0)))
        .unwrap();
    assert_eq!(failure(&ring), "waiting a b");
    // two rings at once are both named, and a node that hangs on neither is not
    let rings = group(&["a", "b", "c", "d", "e"])
        .fix("e")
        .and_then(|m| m.mate("a", "b", lift(1.0)))
        .and_then(|m| m.mate("b", "a", lift(-1.0)))
        .and_then(|m| m.mate("c", "d", lift(1.0)))
        .and_then(|m| m.mate("d", "c", lift(-1.0)))
        .unwrap();
    assert_eq!(failure(&rings), "waiting a b c d");
    // an anchor opens the ring, and the second mate agrees with the first
    assert_eq!(failure(&ring.fix("a").unwrap()), "solved");
    // the best place is halfway between two contradicting points
    let torn = three
        .clone()
        .mate("a", "b", lift(1.0))
        .and_then(|m| m.mate("a", "b", lift(3.0)))
        .unwrap();
    assert_eq!(failure(&torn), "a b 1.000");
    let stuck = three
        .fix("b")
        .and_then(|m| m.mate("a", "b", lift(2.0)))
        .unwrap();
    assert_eq!(failure(&stuck), "a b 2.000");
}

#[test]
fn mates_that_make_no_sense_are_refused() {
    let three = group(&["a", "b", "c"]);
    let refused = |stays, moves, rule| three.clone().mate(stays, moves, rule).unwrap_err();
    let missing = MateError::NoSuchNode { node: "x".into() };
    assert_eq!(refused("a", "x", lift(1.0)), missing);
    assert_eq!(refused("x", "a", lift(1.0)), missing);
    assert_eq!(three.clone().fix("x").unwrap_err(), missing);
    assert_eq!(
        refused("a", "a", lift(1.0)),
        MateError::SameNode { node: "a".into() }
    );
    let up = face(ORIGIN, Direction::Z);
    let nowhere = line(v3(0.0, f64::INFINITY, 0.0), Direction::Z);
    let points = MatePair::PointPoint {
        stays: ORIGIN,
        moves: ORIGIN,
    };
    let planes = MatePair::PlanePlane {
        stays: up,
        moves: up,
    };
    let distance = |pair, gap| MateRule::Distance { pair, gap };
    let out_of_reach = [
        lift(f64::NAN),
        MateRule::Concentric {
            stays: nowhere,
            moves: nowhere,
        },
        MateRule::Angle {
            stays: up,
            moves: up,
            degrees: f64::NAN,
        },
        distance(planes, f64::NAN),
        distance(planes, -2e6),
        distance(points, f64::INFINITY),
    ];
    for rule in out_of_reach {
        assert_eq!(refused("a", "b", rule), MateError::OutOfReach);
    }
    assert_eq!(
        refused("a", "b", distance(points, -1.0)),
        MateError::NegativeDistance { distance: -1.0 }
    );
    assert!(three.mate("a", "b", distance(planes, -1.0)).is_ok());
    let flat = MateGeometry::Flat(up);
    let along = MateGeometry::Line(line(ORIGIN, Direction::Z));
    for (a, b) in [(flat, along), (along, flat)] {
        assert_eq!(MatePair::new(a, b), Err(MateError::PlaneWithAxis));
    }
    assert_eq!(
        MatePair::new(flat, MateGeometry::Point(ORIGIN)),
        Ok(MatePair::PlanePoint {
            stays: up,
            moves: ORIGIN
        })
    );
}

#[test]
fn three_points_in_any_pose_are_found_again() {
    for seed in 0..200 {
        let [a, b, c, x, y, z] = [0, 1, 2, 3, 4, 5].map(|k| share(seed, k));
        let hidden = Affine::turn_x(360.0 * a)
            .then(Affine::turn_y(180.0 * b))
            .then(Affine::turn_z(360.0 * c))
            .then(Affine::shift(v3(200.0 * x - 100.0, 50.0 * y, -30.0 * z)));
        let points = [v3(1.0, 2.0, 3.0), v3(10.0, 0.0, 0.0), v3(0.0, 12.0, -5.0)];
        let mates = group(&["a", "b"]).fix("a").unwrap();
        let mates = points.iter().fold(mates, |m, &p| {
            m.mate("a", "b", touch(hidden.point(p), p)).unwrap()
        });
        let solved = mates.solve().unwrap();
        assert_eq!(solved.freedom(), 0);
        assert!(is_same_place(pose(&solved, "b"), hidden, 1e-6), "{seed}");
    }
}

/// A repeatable pose somewhere in a cube of 60
fn hidden_pose(seed: u32, k: u32) -> Affine {
    let [x, y, z] = [3, 4, 5].map(|i| 60.0 * share(seed, k + i) - 30.0);
    Affine::turn_x(360.0 * share(seed, k))
        .then(Affine::turn_y(180.0 * share(seed, k + 1)))
        .then(Affine::turn_z(360.0 * share(seed, k + 2)))
        .then(Affine::shift(v3(x, y, z)))
}

#[test]
fn parts_that_hold_each_other_in_a_loop_find_a_place() {
    for seed in 0..100 {
        let (b, c) = (hidden_pose(seed, 0), hidden_pose(seed, 6));
        let back = |at: Affine, p: V3| Placement::of_rigid(at).inverse().point(p);
        // no part is held by one other part alone, so placing them one by one cannot work
        let p = v3(12.0, 3.0, -4.0);
        let (q, r) = (v3(-9.0, 5.0, 2.0), v3(1.0, -11.0, 6.0));
        let (s, t) = (v3(4.0, 8.0, 10.0), v3(-7.0, -6.0, 3.0));
        let (q_on_c, r_on_c) = (back(c, b.point(q)), back(c, b.point(r)));
        let solved = group(&["a", "b", "c"])
            .fix("a")
            .and_then(|m| m.mate("a", "b", touch(b.point(p), p)))
            .and_then(|m| m.mate("c", "b", touch(q_on_c, q)))
            .and_then(|m| m.mate("c", "b", touch(r_on_c, r)))
            .and_then(|m| m.mate("a", "c", touch(c.point(s), s)))
            .and_then(|m| m.mate("a", "c", touch(c.point(t), t)))
            .unwrap()
            .solve()
            .unwrap();
        let [found_b, found_c] = ["b", "c"].map(|n| pose(&solved, n));
        let pairs = [
            (found_b.point(p), b.point(p)),
            (found_c.point(s), c.point(s)),
            (found_c.point(t), c.point(t)),
            (found_b.point(q), found_c.point(q_on_c)),
            (found_b.point(r), found_c.point(r_on_c)),
        ];
        for (is, want) in pairs {
            assert!(are_close(is, want, 1e-6), "{seed}");
        }
    }
}

/// The triangles whose middle is within the box
fn within(s: &Solid, low: V3, high: V3) -> Vec<Triangle> {
    let is_in = |t: &Triangle| {
        let [a, b, c] = s.triangle(*t);
        let m = (a + b + c) * (1.0 / 3.0);
        m.low(low) == low && m.high(high) == high
    };
    s.triangles().filter(is_in).collect()
}

fn of_faces(s: &Solid, faces: &ChosenFaces) -> &'static str {
    match s.mate_faces(faces) {
        Ok(MateGeometry::Flat(_)) => "plane",
        Ok(MateGeometry::Line(_)) => "axis",
        Err(MateError::NoPlaneOrAxis) => "neither",
        Err(MateError::Shape(e)) if e.kind == ShapeErrorKind::WrongSolid => "wrong solid",
        other => panic!("{other:?}"),
    }
}

fn of_edges(s: &Solid, edges: &ChosenEdges) -> &'static str {
    match s.mate_edges(edges) {
        Ok(MateGeometry::Line(_)) => "axis",
        Err(MateError::NoPlaneOrAxis) => "neither",
        other => panic!("{other:?}"),
    }
}

fn axis_of(made: Result<MateGeometry, MateError>) -> Axis {
    match made {
        Ok(MateGeometry::Line(axis)) => axis,
        other => panic!("{other:?}"),
    }
}

#[test]
fn faces_and_edges_of_a_solid_give_planes_and_axes() {
    // a plate with a bore, cut open by a slot, leaning in space
    let bore = cylinder(
        4.0,
        20.0,
        RoundOptions {
            at: v3(10.0, 8.0, -5.0),
            ..RoundOptions::default()
        },
    );
    let bored = stood(30.0, 20.0, 8.0, ORIGIN)
        .cut(&bore.unwrap())
        .and_then(|s| s.cut(&stood(2.0, 30.0, 3.0, v3(9.0, 8.0, 3.0))))
        .unwrap();
    let lean = Affine::turn_x(20.0)
        .then(Affine::turn_z(35.0))
        .then(Affine::shift(v3(3.0, -40.0, 7.0)));
    let up = lean.vector(v3(0.0, 0.0, 1.0));
    let s = bored.moved(lean).unwrap();
    let choose = |low, high| s.choose_faces(&within(&bored, low, high)).unwrap();
    let top = choose(v3(0.0, 0.0, 8.0), v3(30.0, 20.0, 8.0));
    let Ok(MateGeometry::Flat(plane)) = s.mate_faces(&top) else {
        panic!("the top is flat");
    };
    let normal = plane.normal().vector();
    assert!(are_close(normal, up, 1e-9));
    let off = normal.dot(plane.origin() - lean.point(v3(0.0, 0.0, 8.0)));
    assert!(off.abs() < 1e-9);
    let wall = choose(v3(5.9, 3.9, 0.001), v3(14.1, 12.1, 7.999));
    let axis = axis_of(s.mate_faces(&wall));
    assert!(are_close(axis.direction.vector(), up, 1e-6));
    let middle = lean.point(v3(10.0, 8.0, 4.0));
    assert!(are_close(axis.through, middle, 1e-5));

    let edges = |is_on: &dyn Fn(V3) -> bool| {
        let both = |h: &Side| is_on(bored.corner(*h)) && is_on(bored.corner(h.after()));
        let sides: Vec<Side> = bored.corners().ids().filter(both).collect();
        s.choose_edges(&sides).unwrap()
    };
    let rim = edges(&|e| e.z == 0.0 && is_near(hypot(e.x - 10.0, e.y - 8.0), 4.0, 1e-6));
    let rim = axis_of(s.mate_edges(&rim));
    assert!(are_close(rim.direction.vector(), up, 1e-6));
    let below = lean.point(v3(10.0, 8.0, 0.0));
    assert!(are_close(rim.through, below, 1e-6));
    let edge = axis_of(s.mate_edges(&edges(&|e| e.x == 30.0 && e.z == 8.0)));
    let halfway = lean.point(v3(30.0, 10.0, 8.0));
    assert!(are_close(edge.through, halfway, 1e-9));
    let along = edge.direction.vector().dot(lean.vector(v3(0.0, 1.0, 0.0)));
    assert!(is_near(along.abs(), 1.0, 1e-12));

    // a flat side is a plane. All sides of the plate, a ball and edges around a corner are neither
    let side = choose(ORIGIN, v3(30.0, 0.0, 8.0));
    assert_eq!(of_faces(&s, &side), "plane");
    assert_eq!(of_faces(&s, &wall), "axis");
    let every: Vec<Triangle> = s.triangles().collect();
    assert_eq!(of_faces(&s, &s.choose_faces(&every).unwrap()), "neither");
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    let round: Vec<Triangle> = ball.triangles().collect();
    let round = ball.choose_faces(&round).unwrap();
    assert_eq!(of_faces(&ball, &round), "neither");
    assert_eq!(of_faces(&ball, &wall), "wrong solid");
    assert_eq!(of_edges(&s, &edges(&|_| true)), "neither");
}

/// The triangles of upright walls whose normal passes a test
fn walls(s: &Solid, is_wanted: impl Fn(V3) -> bool) -> ChosenFaces {
    let is_wall = |t: &Triangle| s.normal(*t).z == 0.0 && is_wanted(s.normal(*t));
    let all: Vec<Triangle> = s.triangles().filter(is_wall).collect();
    s.choose_faces(&all).unwrap()
}

/// The edges along the foot of all upright walls
fn foot(s: &Solid) -> ChosenEdges {
    let is_on = |h: &Side| {
        s.normal(h.triangle()).z == 0.0 && s.corner(*h).z == 0.0 && s.corner(h.after()).z == 0.0
    };
    let all: Vec<Side> = s.corners().ids().filter(is_on).collect();
    s.choose_edges(&all).unwrap()
}

#[test]
fn flat_walls_whose_corners_lie_on_a_circle_are_no_cylinder() {
    let block = stood(10.0, 8.0, 6.0, ORIGIN);
    assert_eq!(of_faces(&block, &walls(&block, |_| true)), "neither");
    assert_eq!(of_edges(&block, &foot(&block)), "neither");

    // the facets of a round pin turn by up to 30 degrees, so 12 of them count as round and 8 do not
    for (facets, want) in [(12, "axis"), (8, "neither")] {
        let options = RoundOptions {
            tolerance: Tolerance::new(10.0, 360.0 / f64::from(facets)).unwrap(),
            ..RoundOptions::default()
        };
        let pin = cylinder(5.0, 6.0, options).unwrap();
        let side = walls(&pin, |_| true);
        let count = side.triangles_on(&pin).unwrap().len();
        assert_eq!(count, 2 * facets as usize);
        assert_eq!(of_faces(&pin, &side), want);
        assert_eq!(of_edges(&pin, &foot(&pin)), want);
    }
}

/// A block of 10 by 8 by 6 whose corner at (10, 8) has a radius of 3, once from a drawing and once
/// rounded in the solid
fn rounded_blocks() -> [Solid; 2] {
    let outline = Loop::rectangle(10.0, 8.0, RectanglePosition::Corner(v2(0.0, 0.0))).unwrap();
    let round = Drawing::from(Profile::new(outline).unwrap())
        .cut_corners(CornerCut::Round(3.0), |c| c.at == v2(10.0, 8.0))
        .unwrap();
    let drawn = extrude(&round.profiles()[0], 6.0, Tolerance::default()).unwrap();
    let block = stood(10.0, 8.0, 6.0, ORIGIN);
    let edge = block.edges_at(&[v3(10.0, 8.0, 3.0)]).unwrap();
    [
        drawn,
        block.fillet(&edge, 3.0, Tolerance::default()).unwrap(),
    ]
}

#[test]
fn a_rounded_corner_has_an_axis_but_not_together_with_the_walls_beside_it() {
    for smooth in rounded_blocks() {
        let count = |c: &ChosenFaces| c.triangles_on(&smooth).unwrap().len();
        let bend = walls(&smooth, |n| n.x.abs() > 1e-9 && n.y.abs() > 1e-9);
        assert_eq!(of_faces(&smooth, &bend), "axis");
        let more = walls(&smooth, |n| n.x >= 0.0 && n.y >= 0.0);
        assert!(count(&more) > count(&bend));
        assert_eq!(of_faces(&smooth, &more), "neither");
    }
}

#[test]
fn groups_carry_their_parts_and_the_tree_takes_the_solution() {
    let node = |name: &str| Assembly::new(name).unwrap();
    let shift = |x, y, z| Placement::shift(v3(x, y, z)).unwrap();
    let solid = |x, y, z| stood(x, y, z, ORIGIN);
    // the lid is a group with a knob on it, and the ring hangs on the knob
    let knob = node("knob")
        .with_shape(solid(2.0, 2.0, 3.0))
        .with_placement(shift(1.0, 1.0, 4.0));
    let lid = node("lid").with_shape(solid(10.0, 10.0, 2.0));
    let cup = node("cup")
        .with_shape(solid(10.0, 10.0, 20.0))
        .with_placement(shift(50.0, 0.0, 0.0));
    let tree = node("tin")
        .with_placement(shift(0.0, 0.0, 100.0))
        .with_child(cup)
        .and_then(|t| t.with_child(lid.with_child(knob)?))
        .and_then(|t| t.with_child(node("ring").with_shape(solid(1.0, 1.0, 1.0))))
        .unwrap();
    let solved = tree
        .mates()
        .mate("knob", "ring", touch(v3(0.0, 0.0, 3.0), ORIGIN))
        .and_then(|m| m.mate("cup", "lid", touch(v3(0.0, 0.0, 20.0), ORIGIN)))
        .unwrap()
        .solve()
        .unwrap();
    assert_eq!(pose(&solved, "cup").origin, v3(50.0, 0.0, 100.0));
    assert_eq!(solved.freedom_of("cup"), Ok(0));
    let knob = pose(&solved, "knob").origin;
    assert!(are_close(knob, v3(51.0, 1.0, 124.0), 1e-9));
    assert_eq!(solved.freedom_of("knob"), Ok(3));
    let done = tree.clone().posed(&solved).unwrap();
    let parts = done.placed_parts().unwrap();
    let want = [
        v3(50.0, 0.0, 100.0),
        v3(50.0, 0.0, 120.0),
        v3(51.0, 1.0, 124.0),
        v3(51.0, 1.0, 127.0),
    ];
    assert_eq!(parts.len(), want.len());
    for (part, at) in parts.iter().zip(want) {
        assert!(are_close(part.solid.bounds().low, at, 1e-9));
    }
    // the knob did not move in its lid
    let knob = done.find("knob").unwrap().placement();
    assert_eq!(knob.point(ORIGIN), v3(1.0, 1.0, 4.0));
    // a solved assembly is already solved
    let again = done
        .mates()
        .mate("cup", "lid", touch(v3(0.0, 0.0, 20.0), ORIGIN))
        .unwrap()
        .solve()
        .unwrap();
    let [was, is] = [&solved, &again].map(|s| pose(s, "lid"));
    assert!(is_same_place(is, was, 1e-12));

    let own = tree.mates().mate("knob", "lid", lift(1.0)).unwrap();
    assert_eq!(failure(&own), "knob is part of lid");
    let other = node("pot").posed(&solved).unwrap_err();
    assert_eq!(other, AssemblyError::NoSuchNode { name: "pot".into() });
}

/// A fixed base beside a rigid carriage, in which a plate and a sub-group with a pin sit askew
fn carriage() -> Assembly {
    let node = |name: &str| Assembly::new(name).unwrap();
    let at = |map: Affine| Placement::new(map).unwrap();
    let tilt = Affine::turn_x(20.0).then(Affine::turn_z(35.0));
    let holder = node("holder")
        .with_child(node("pin").with_placement(at(tilt.then(Affine::shift(v3(1.0, 2.0, 3.0))))))
        .unwrap()
        .with_placement(at(Affine::turn_y(50.0)));
    let carriage = node("carriage")
        .with_child(node("plate").with_placement(at(Affine::shift(v3(4.0, 0.0, 0.0)))))
        .and_then(|c| c.with_child(holder))
        .unwrap()
        .with_placement(at(Affine::shift(v3(0.0, 9.0, 0.0))))
        .with_rigid();
    node("root")
        .with_child(node("base"))
        .and_then(|r| r.with_child(carriage))
        .unwrap()
}

#[test]
fn a_mate_of_a_node_deep_in_a_rigid_one_moves_all_of_it() {
    let tree = carriage();
    let up = flush(
        face(v3(0.0, 0.0, 7.0), Direction::Z),
        face(v3(1.0, 1.0, 1.0), Direction::Z),
    );
    let mates = |held: &str| tree.mates().fix(held).unwrap();
    let solution = mates("base")
        .mate("base", "pin", up)
        .and_then(|m| m.mate("base", "pin", touch(v3(5.0, 6.0, 7.0), v3(1.0, 1.0, 1.0))))
        .unwrap()
        .solve()
        .unwrap();
    // it only turns around the point now, and all of it has that one freedom
    for name in ["carriage", "plate", "holder", "pin"] {
        assert_eq!(solution.freedom_of(name), Ok(1), "{name}");
    }
    assert_eq!(solution.freedom(), 1);
    let pin = pose(&solution, "pin");
    assert!(are_close(
        pin.point(v3(1.0, 1.0, 1.0)),
        v3(5.0, 6.0, 7.0),
        1e-9
    ));
    let posed = tree.clone().posed(&solution).unwrap();
    // the places in the group are the same to the last bit, and only that of the group is new
    for name in ["plate", "holder", "pin"] {
        let local = |tree: &Assembly| tree.find(name).unwrap().placement();
        assert_eq!(local(&posed), local(&tree), "{name}");
    }
    let world = posed.walk().find(|v| v.node.name() == "pin").unwrap();
    assert!(is_same_place(world.world.map(), pin, 1e-12));

    // a part of it that stays holds the rest
    let away = lift(3.0);
    let other = mates("plate").mate("pin", "base", away).unwrap();
    let solution = other.solve().unwrap();
    let still = tree.walk().find(|v| v.node.name() == "pin").unwrap().world;
    assert!(is_same_place(pose(&solution, "pin"), still.map(), 1e-12));
    let want = still.point(v3(0.0, 0.0, 3.0));
    assert!(are_close(pose(&solution, "base").origin, want, 1e-9));
}

#[test]
fn every_kind_of_seat_works_on_a_node_that_a_rigid_one_carries() {
    let tree = carriage();
    let (flat, line, point) = (
        MateGeometry::Flat(face(v3(1.0, 2.0, 0.5), Direction::X)),
        MateGeometry::Line(line(v3(2.0, 0.0, 1.0), Direction::Y)),
        MateGeometry::Point(v3(0.5, -1.0, 2.0)),
    );
    let pairs = [
        [flat, flat],
        [flat, point],
        [point, flat],
        [point, point],
        [line, line],
        [line, point],
        [point, line],
    ];
    for [stays, moves] in pairs {
        let pair = MatePair::new(stays, moves).unwrap();
        for rule in [
            MateRule::Coincident(pair),
            MateRule::Distance { pair, gap: 1.5 },
        ] {
            let mates = tree.mates().fix("base").unwrap();
            let solution = mates.mate("base", "pin", rule).unwrap().solve().unwrap();
            // the rule holds between the base and the pin itself
            let mut misses = rule::Misses::default();
            rule.miss(pose(&solution, "pin"), 1.0, &mut misses);
            let worst = misses.0.iter().fold(0.0, |most, m| f64::max(most, m.abs()));
            assert!(worst <= 1e-6, "{rule:?} misses by {worst}");
        }
    }
}

#[test]
fn mates_do_not_pull_a_rigid_node_apart() {
    let tree = carriage();
    let torn = |mates: Mates, nodes: [&str; 2]| match mates.solve() {
        Err(MateFailure::Torn {
            group,
            nodes: found,
            miss,
        }) => {
            assert_eq!(
                (group.as_str(), found),
                ("carriage", nodes.map(str::to_owned).to_vec())
            );
            assert!(miss > 1e-3, "{miss}");
        }
        other => panic!("{other:?}"),
    };
    let base = || tree.mates().fix("base").unwrap();
    // two of its nodes are pulled to one place
    let both = base()
        .mate("base", "plate", lift(3.0))
        .and_then(|m| m.mate("base", "pin", lift(3.0)))
        .unwrap();
    torn(both, ["plate", "pin"]);
    // one is held, and the other one should move
    let one = tree.mates().fix("plate").and_then(|m| m.fix("base"));
    let one = one.unwrap().mate("base", "pin", lift(30.0)).unwrap();
    torn(one, ["plate", "pin"]);
    // a mate between the two themselves
    let inner = base().mate("plate", "pin", lift(1.0)).unwrap();
    torn(inner, ["plate", "pin"]);

    // mates of one node that contradict each other have nothing to do with the group
    let twice = base()
        .mate("base", "pin", lift(1.0))
        .and_then(|m| m.mate("base", "pin", lift(2.0)))
        .unwrap();
    assert!(matches!(twice.solve(), Err(MateFailure::Conflict { .. })));

    // a mate that already holds in the group asks for nothing
    let place = |name: &str| tree.walk().find(|v| v.node.name() == name).unwrap().world;
    let seen = place("pin").then(place("plate").inverse()).point(ORIGIN);
    let agreed = base().mate("plate", "pin", touch(seen, ORIGIN)).unwrap();
    let solution = agreed.solve().unwrap();
    assert!(is_same_place(
        pose(&solution, "carriage"),
        place("carriage").map(),
        0.0
    ));
    // mates of two nodes that agree with the group both hold
    let up = Affine::shift(v3(10.0, 0.0, 0.0));
    let goal = |name: &str| up.point(place(name).point(ORIGIN));
    let two = base()
        .mate("base", "plate", touch(goal("plate"), ORIGIN))
        .and_then(|m| m.mate("base", "pin", touch(goal("pin"), ORIGIN)))
        .unwrap();
    let solution = two.solve().unwrap();
    assert!(are_close(pose(&solution, "pin").origin, goal("pin"), 1e-6));
}

/// A bridge and a rigid carriage, whose pin is 4 mm above its plate, beside a base that stays
fn bridge() -> Assembly {
    let node = |name: &str| Assembly::new(name).unwrap();
    let above = Placement::new(Affine::shift(v3(0.0, 0.0, 4.0))).unwrap();
    let carriage = node("carriage")
        .with_child(node("plate"))
        .and_then(|c| c.with_child(node("pin").with_placement(above)))
        .unwrap()
        .with_rigid();
    [node("base"), node("bridge"), carriage]
        .into_iter()
        .try_fold(node("root"), Assembly::with_child)
        .unwrap()
}

#[test]
fn a_loop_names_the_rigid_node_that_is_in_its_way_whichever_mate_misses_most() {
    let tree = bridge();
    // the bridge is 10 mm up with the pin on it, and the plate 1 mm, so 5 mm are spread over the loop
    let mates = [
        ("base", "bridge", lift(10.0)),
        ("base", "plate", lift(1.0)),
        ("bridge", "pin", lift(0.0)),
    ];
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let all = order
            .iter()
            .map(|&i| mates[i])
            .try_fold(
                tree.mates().fix("base").unwrap(),
                |all, (stays, moves, rule)| all.mate(stays, moves, rule),
            )
            .unwrap();
        assert_eq!(failure(&all), "carriage plate pin", "{order:?}");
    }
    // what contradicts itself beside the group stays a conflict of those two
    let own = mates
        .into_iter()
        .chain([("base", "bridge", lift(30.0))])
        .try_fold(
            tree.mates().fix("base").unwrap(),
            |all, (stays, moves, rule)| all.mate(stays, moves, rule),
        )
        .unwrap();
    assert!(matches!(own.solve(), Err(MateFailure::Conflict { .. })));
}
