//! Rounds and chamfers that go away again, so that the edges are sharp

use bloodcad_kernel::{
    ChosenFaces, Direction, FaceReach, Place, RemoveError, RoundOptions, ShapeErrorKind, Solid,
    Surface, Triangle, V3, cylinder, v3,
};

use super::support::{STANDARD, assert_near, cornered, flat, rod, round, stood};

/// The faces that pass a check
pub(super) fn faces_where(s: &Solid, wanted: impl Fn(Surface, V3) -> bool) -> ChosenFaces {
    let t = s.topology().unwrap();
    let faces = t.faces().iter();
    let gone: Vec<Triangle> = faces
        .filter(|f| wanted(f.surface(), f.center()))
        .flat_map(|f| f.triangles().iter().copied())
        .collect();
    s.choose_faces(&gone).unwrap()
}

/// Both have the same faces and edges, and no point of one lies off the surface of the other
#[track_caller]
pub(super) fn assert_same_part(made: &Solid, whole: &Solid) {
    let [one, two] = [made, whole].map(|s| s.topology().unwrap());
    assert_eq!(one.faces().len(), two.faces().len());
    assert_eq!(one.edges().len(), two.edges().len());
    assert_near(made.volume(), whole.volume(), 1e-3);
    for (from, to) in [(made, whole), (whole, made)] {
        let far = from.points().iter().map(|&p| to.distance_to(p));
        assert!(far.fold(0.0, f64::max) < 1e-5);
    }
}

/// Takes the faces away that the sharp part does not have, which has to come out
#[track_caller]
fn assert_turns_back(made: &Solid, sharp: &Solid) {
    let t = sharp.topology().unwrap();
    let is_new = |f: Surface, _: V3| !t.faces().iter().any(|g| g.surface().is_flush_with(f));
    let gone = faces_where(made, is_new);
    let back = made.without_faces(&gone).unwrap();
    assert_same_part(&back, sharp);
}

const EDGE: V3 = v3(15.0, 0.0, 10.0);

const UPRIGHTS: [V3; 4] = [
    v3(0.0, 0.0, 5.0),
    v3(30.0, 0.0, 5.0),
    v3(0.0, 20.0, 5.0),
    v3(30.0, 20.0, 5.0),
];

const RIM: [V3; 4] = [
    EDGE,
    v3(15.0, 20.0, 10.0),
    v3(0.0, 10.0, 10.0),
    v3(30.0, 10.0, 10.0),
];

fn plate() -> Solid {
    stood(30.0, 20.0, 10.0)
}

#[test]
fn rounds_and_chamfers_of_a_block_go_away() {
    let s = plate();
    assert_turns_back(&round(&s, &[EDGE], 2.0).unwrap(), &s);
    assert_turns_back(&flat(&s, &[EDGE], 1.5).unwrap(), &s);
    assert_turns_back(&round(&s, &UPRIGHTS, 3.0).unwrap(), &s);
    assert_turns_back(&round(&s, &RIM, 2.0).unwrap(), &s);
    // three edges that meet in a corner
    let corner = [RIM[0], UPRIGHTS[0], RIM[2]];
    assert_turns_back(&round(&s, &corner, 2.0).unwrap(), &s);
}

#[test]
fn rounds_around_a_boss_go_away() {
    let s = plate().union(&rod(5.0, 8.0, v3(12.0, 10.0, 9.0))).unwrap();
    for z in [10.0, 17.0] {
        assert_turns_back(&round(&s, &[v3(17.0, 10.0, z)], 1.5).unwrap(), &s);
    }
}

#[test]
fn rounds_and_chamfers_around_a_hole_go_away() {
    let s = plate().cut(&rod(3.0, 20.0, v3(12.0, 10.0, -5.0))).unwrap();
    let rim = v3(15.0, 10.0, 10.0);
    assert_turns_back(&round(&s, &[rim], 1.0).unwrap(), &s);
    assert_turns_back(&flat(&s, &[rim], 1.0).unwrap(), &s);
}

#[test]
fn the_rest_of_a_round_goes_with_a_part_of_it() {
    let b = stood(10.0, 8.0, 6.0);
    let soft = round(&b, &[v3(10.0, 8.0, 3.0)], 2.0).unwrap();
    let is_bent = |t: &Triangle| {
        let n = soft.normal(*t).unit();
        n.x > 0.1 && n.y > 0.1
    };
    let part: Vec<Triangle> = soft.face_numbers().ids().filter(is_bent).collect();
    let sharp = soft
        .without_faces(&soft.choose_faces(&part).unwrap())
        .unwrap();
    assert_near(sharp.volume(), 480.0, 1e-9);
    assert_eq!(sharp.triangle_count(), 12);
}

#[test]
fn a_place_on_a_round_takes_the_round_away_and_the_walls_beside_it_stay() {
    let b = stood(6.0, 5.0, 4.0);
    let s = round(&b, &[v3(6.0, 5.0, 2.0)], 1.0).unwrap();
    let half = 0.5_f64.sqrt();
    let bend = s.faces_at(&[v3(5.0 + half, 4.0 + half, 2.0)], FaceReach::Smooth);
    let sharp = s.without_faces(&bend.unwrap()).unwrap();
    assert_near(sharp.volume(), 120.0, 1e-9);
    // two walls alone are no round, and nothing is left that could close them
    let walls = [v3(6.0, 2.0, 2.0), v3(3.0, 5.0, 2.0)];
    let walls = b.faces_at(&walls, FaceReach::Smooth).unwrap();
    assert!(matches!(
        b.without_faces(&walls),
        Err(RemoveError::NoEdge(_))
    ));
}

#[test]
fn choices_that_leave_nothing_or_belong_to_another_solid_are_refused() {
    let b = stood(6.0, 5.0, 4.0);
    let every: Vec<Triangle> = b.face_numbers().ids().collect();
    let every = b.choose_faces(&every).unwrap();
    assert!(matches!(
        b.without_faces(&every),
        Err(RemoveError::Everything)
    ));
    let other = cornered(6.0, 5.0, 4.0, v3(1.0, 0.0, 0.0));
    let Err(RemoveError::Shape(e)) = other.without_faces(&every) else {
        panic!("faces of another solid were taken away");
    };
    assert_eq!(
        (e.kind, e.place),
        (ShapeErrorKind::WrongSolid, None::<Place>)
    );
}

/// A rod along any way, from the middle of its foot
pub(super) fn slanted_rod(radius: f64, height: f64, at: V3, way: V3) -> Solid {
    let options = RoundOptions {
        at,
        axis: Direction::new(way).unwrap(),
        tolerance: STANDARD,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}
