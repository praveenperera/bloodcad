//! A hole and a boss that were joined from two, three or four pieces, and one that never was in
//! pieces, through the same edits
//!
//! A join keeps the face numbers of both parts, so one round wall has as many numbers as pieces.
//! Whatever an edit does has to be the same for all of them

use bloodcad_kernel::{
    Axis, Direction, EdgeFinish, EditError, Feature, ORIGIN, OffsetError, Plane, Solid, Surface,
    V3, v3,
};

use super::parts::{any, cube, flat_faces, nearest, pin, rounded, told, with, without};
use crate::support::assert_near;

/// Where the axis of each feature stands
const AT: V3 = V3 {
    x: 20.0,
    y: 20.0,
    z: 0.0,
};

/// What is made in pieces
#[derive(Clone, Copy, Debug, PartialEq)]
enum Made {
    Through,
    Blind,
    /// With a round at its mouth
    Soft,
    Boss,
}

impl Made {
    const ALL: [Self; 4] = [Self::Through, Self::Blind, Self::Soft, Self::Boss];

    /// The plate of 40 x 40 x 10 mm around the feature
    fn whole(self) -> Solid {
        let plate = cube([40.0, 40.0, 10.0], [0.0; 3]);
        let tool = |low: f64| pin(3.0, 20.0, [AT.x, AT.y, low]);
        match self {
            Self::Through => without(&plate, &tool(-5.0)),
            Self::Blind => without(&plate, &tool(4.0)),
            Self::Soft => {
                let holed = without(&plate, &tool(-5.0));
                rounded(&holed, &[v3(23.0, 20.0, 10.0)], 1.0)
            }
            Self::Boss => with(&plate, &pin(3.0, 18.0, [AT.x, AT.y, 0.0])),
        }
    }

    /// The same with cuts through the axis, which are closed again
    fn joined(self, count: usize) -> Solid {
        let whole = self.whole();
        let half = |at: [f64; 3]| cube([40.0, 20.0, 60.0], at);
        let quarter = |at: [f64; 3]| cube([20.0, 20.0, 60.0], at);
        let left = [quarter([0.0, 0.0, -20.0]), quarter([20.0, 0.0, -20.0])];
        let right = [quarter([0.0, 20.0, -20.0]), quarter([20.0, 20.0, -20.0])];
        let cuts: Vec<Solid> = match count {
            1 => return whole,
            2 => vec![half([0.0, 0.0, -20.0]), half([0.0, 20.0, -20.0])],
            3 => [half([0.0, 0.0, -20.0])].into_iter().chain(right).collect(),
            _ => left.into_iter().chain(right).collect(),
        };
        assert_eq!(cuts.len(), count);
        let pieces = cuts.iter().map(|c| whole.intersect(c).unwrap());
        pieces.reduce(|a, b| with(&a, &b)).unwrap()
    }

    fn feature(self, s: &Solid) -> Feature {
        let finder = if self == Self::Boss {
            any().bosses()
        } else {
            any().holes()
        };
        nearest(s, &finder, AT)
    }
}

fn round(x: f64) -> f64 {
    // without a minus in front of zero
    (x * 1e5).round() / 1e5 + 0.0
}

fn placed(p: V3) -> [f64; 3] {
    [p.x, p.y, p.z].map(round)
}

/// The place of an axis closest to the origin, and its direction up
fn line(axis: Axis) -> [[f64; 3]; 2] {
    let way = axis.direction.vector();
    let foot = axis.through - way * axis.through.dot(way);
    let up = if way.z < -0.5 { way * -1.0 } else { way };
    [placed(foot), placed(up)]
}

fn described(s: Surface) -> String {
    match s {
        Surface::Flat { through, outward } => {
            let n = outward.vector();
            format!("flat {:?} at {}", placed(n), round(through.dot(n)))
        }
        Surface::Cylinder {
            axis,
            radius,
            hollow,
        } => format!("cylinder {:?} {} {hollow}", line(axis), round(radius)),
        Surface::Cone {
            axis,
            degrees,
            hollow,
        } => {
            let way = placed(axis.direction.vector());
            let tip = placed(axis.through);
            format!("cone {tip:?} {way:?} {} {hollow}", round(degrees))
        }
        Surface::Torus {
            axis,
            ring_radius,
            tube_radius,
            hollow,
        } => {
            let center = placed(axis.through);
            let radii = [ring_radius, tube_radius].map(round);
            format!("torus {center:?} {radii:?} {hollow}")
        }
        other => format!("{other:?}"),
    }
}

/// The surfaces that the triangles of a part have, each once, over all its face numbers
fn surfaces(s: &Solid) -> Vec<String> {
    let of = |f| described(s.surface(f).expect("every number has a surface"));
    let mut all: Vec<String> = s.face_numbers().iter().map(|&f| of(f)).collect();
    all.sort();
    all.dedup();
    all
}

/// Holds the edited part of several pieces against the one that never was in pieces
#[track_caller]
fn assert_alike<E: std::fmt::Display>(name: &str, made: Result<Solid, E>, want: Result<Solid, E>) {
    match (made, want) {
        (Ok(made), Ok(want)) => {
            assert_eq!(surfaces(&made), surfaces(&want), "{name}");
            assert_eq!(told(&made), told(&want), "{name}");
            assert_near(made.volume(), want.volume(), 1e-6 * want.volume());
        }
        (Err(made), Err(want)) => assert_eq!(made.to_string(), want.to_string(), "{name}"),
        (Ok(_), Err(e)) => panic!("{name}: only the part in one piece fails with {e}"),
        (Err(e), Ok(_)) => panic!("{name}: only the part in several pieces fails with {e}"),
    }
}

/// Does the same edit to the features in one and in several pieces. `works` tells for which the
/// edit has to end well
fn compare<E: std::fmt::Display>(
    name: &str,
    works: impl Fn(Made) -> bool,
    edit: impl Fn(&Solid, &Feature) -> Result<Solid, E>,
) {
    for made in Made::ALL {
        let whole = made.joined(1);
        let want = || edit(&whole, &made.feature(&whole));
        assert_eq!(want().is_ok(), works(made), "{name} of {made:?}");
        for count in [2, 3, 4] {
            let part = made.joined(count);
            let feature = made.feature(&part);
            let name = format!("{name} of {made:?} in {count} pieces");
            assert!(part.face_count() > whole.face_count(), "{name}");
            assert_alike(&name, edit(&part, &feature), want());
        }
    }
}

#[test]
fn a_feature_in_pieces_is_like_a_whole_one_before_any_edit() {
    let same = |s: &Solid, _: &Feature| Ok::<_, EditError>(s.clone());
    compare("nothing", |_| true, same);
}

#[test]
fn a_feature_in_pieces_gets_another_size() {
    for diameter in [4.0, 9.0] {
        let name = format!("diameter {diameter}");
        compare(&name, |_| true, |s, f| s.resize_feature(f, diameter));
    }
}

#[test]
fn a_feature_in_pieces_moves() {
    for by in [v3(5.0, 0.0, 0.0), v3(-3.0, 4.0, 0.0)] {
        compare(&format!("{by:?}"), |_| true, |s, f| s.move_feature(f, by));
    }
    // along its axis a blind hole gets deeper and a boss longer
    let is_long = |made| matches!(made, Made::Blind | Made::Boss);
    compare("up", is_long, |s, f| s.move_feature(f, v3(0.0, 0.0, 1.0)));
}

#[test]
fn a_feature_in_pieces_goes_away() {
    compare("removed", |_| true, |s, f| s.without_faces(&f.faces()));
}

#[test]
fn the_faces_of_a_feature_in_pieces_move() {
    for by in [0.5, -0.5] {
        let is_plain = |made| made != Made::Soft;
        compare(&format!("pushed {by}"), is_plain, |s, f| {
            s.push_faces(&f.faces(), by)
        });
        compare(&format!("moved {by}"), is_plain, |s, f| {
            s.move_faces(&f.faces(), by, 0.0)
        });
        // every face, so nothing is left behind
        compare(
            &format!("all moved {by}"),
            |_| true,
            |s, f| s.move_faces(&f.faces(), by, by),
        );
    }
}

#[test]
fn the_wall_of_a_feature_in_pieces_tilts() {
    let ground = Plane::facing(ORIGIN, Direction::Z).unwrap();
    let is_upright = |made| matches!(made, Made::Through);
    compare("draft", is_upright, |s, f| s.draft(&f.faces(), ground, 3.0));
    // the wall alone, without the floor of the hole or the top of the boss
    let has_wall = |made| made != Made::Soft;
    compare("draft of the wall", has_wall, |s, f| {
        let faces = s.face_numbers();
        let all = f.faces();
        let chosen = all.triangles_on(s).unwrap().iter().copied();
        let is_wall = |t: &_| matches!(s.surface(faces[*t]), Some(Surface::Cylinder { .. }));
        let wall: Vec<_> = chosen.filter(is_wall).collect();
        let wall = s.choose_faces(&wall).unwrap();
        s.draft(&wall, ground, 3.0)
    });
}

#[test]
fn a_part_with_a_feature_in_pieces_gets_longer() {
    let across = |at: f64| Plane::facing(v3(0.0, 0.0, at), Direction::Z).unwrap();
    for by in [2.0, -2.0] {
        compare(
            &format!("longer {by}"),
            |_| true,
            |s, _| s.stretched(across(3.0), by),
        );
        let beside = Plane::facing(v3(32.0, 0.0, 0.0), Direction::X).unwrap();
        compare(
            &format!("wider {by}"),
            |_| true,
            |s, _| s.stretched(beside, by),
        );
        compare(
            &format!("side {by}"),
            |_| true,
            |s, _| s.stretched_at(&flat_faces(s, &[v3(40.0, 5.0, 5.0)]), by),
        );
    }
}

#[test]
fn the_round_at_the_mouth_of_a_hole_in_pieces_changes() {
    for finish in [
        EdgeFinish::Sharp,
        EdgeFinish::Round(1.5),
        EdgeFinish::Bevel(1.0),
    ] {
        for count in [1, 2, 3, 4] {
            let part = Made::Soft.joined(count);
            let round = nearest(&part, &any().rounds(), v3(23.0, 20.0, 10.0));
            let whole = Made::Soft.whole();
            let want = nearest(&whole, &any().rounds(), v3(23.0, 20.0, 10.0));
            let name = format!("{finish:?} in {count} pieces");
            assert_alike(
                &name,
                part.change_edge(&round, finish),
                whole.change_edge(&want, finish),
            );
        }
    }
}

#[test]
fn a_layer_around_a_feature_in_pieces_is_the_same() {
    let around = |s: &Solid, _: &Feature| -> Result<Solid, OffsetError> {
        s.offset(-0.5, super::parts::STANDARD)
    };
    compare("smaller", |_| true, around);
}
