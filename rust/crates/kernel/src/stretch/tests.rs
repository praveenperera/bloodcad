use super::StretchErrorKind::NotFlat;
use crate::chosen::{ChosenFaces, FacesFrom};
use crate::faces::names::NamePlace;
use crate::ids::Triangle;
use crate::path::{Loop, RectanglePosition};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::Tolerance;
use crate::{
    Affine, BoxPosition, Direction, FaceNumber, Id, ORIGIN, Plane, Profile, block, extrude, v2, v3,
};

fn chosen(s: &Solid, places: &[&[Triangle]], all: &[Triangle]) -> ChosenFaces {
    let places = places.iter().map(|p| p.to_vec()).collect();
    ChosenFaces::new(s.mark(), all.to_vec(), FacesFrom::Places(places)).unwrap()
}

#[test]
fn a_choice_by_places_means_the_flat_face_there_without_its_rounds() {
    let outline = Loop::rounded_rectangle(20.0, 18.0, 3.0, RectanglePosition::default()).unwrap();
    let part = extrude(
        &Profile::new(outline).unwrap(),
        4.0,
        Tolerance::new(0.01, 5.0).unwrap(),
    )
    .unwrap();
    let is_end = |&t: &Triangle| part.normal(t).unit().dot(Direction::X.vector()) > 1.0 - 1e-9;
    let is_round = |t: &Triangle| {
        let surface = part.faces().surfaces[part.faces().of[*t]];
        matches!(surface, Surface::Cylinder { axis, .. } if axis.through.x > 0.0)
    };
    let end: Vec<Triangle> = part.triangles().filter(is_end).collect();
    let rounds: Vec<Triangle> = part.triangles().filter(is_round).collect();
    let all = [end.clone(), rounds.clone()].concat();

    // the place shows one of the two triangles, and the face has both
    let at_end = chosen(&part, &[&end[..1]], &all);
    let made = part.stretched_at(&at_end, 2.0).unwrap();
    assert_eq!(made.bounds().high.x, 12.0);
    assert!((made.volume() - part.volume() - 2.0 * 18.0 * 4.0).abs() < 1e-9);
    let by_itself = part.choose_faces(&end).unwrap();
    let same = part.stretched_at(&by_itself, 2.0).unwrap();
    assert_eq!(made.points(), same.points());
    assert_eq!(made.corners(), same.corners());

    // chosen one by one, or with a place on a round too, they are not one flat face
    let one_by_one = part.choose_faces(&all).unwrap();
    let on_both = chosen(&part, &[&end[..1], &rounds[..1]], &all);
    for face in [one_by_one, on_both] {
        let refused = part.stretched_at(&face, 2.0).unwrap_err();
        assert_eq!(refused.kind, NotFlat);
        assert!(refused.place.is_some());
    }
}

#[test]
fn a_piece_of_a_face_that_the_cleaning_takes_leaves_no_number_behind() {
    // a wall that leans too little to count as bent ends a hair above the plane
    let hair = 1.9e-5;
    let base = [
        v2(0.0, -10.0),
        v2(10.0, -10.0),
        v2(10.0, hair),
        v2(5e-4, hair),
    ];
    let base = extrude(
        &Profile::new(Loop::polygon(&base).unwrap()).unwrap(),
        6.0,
        Tolerance::STANDARD,
    )
    .unwrap()
    .with_blur(0.25)
    .named("base")
    .unwrap();
    let tower = block(v3(3.0, 20.0, 6.0), BoxPosition::Corner(v3(4.0, -10.0, 0.0))).unwrap();
    let part = base.union(&tower).unwrap();
    let plane = Plane::facing(ORIGIN, Direction::Y).unwrap();
    for by in [2.0, -2.0] {
        let made = part.stretched(plane, by).unwrap();
        let count = made.face_count();
        let gone = made.faces().names.iter().filter_map(|r| match r.place {
            NamePlace::Gone(was) => was,
            _ => None,
        });
        assert!(gone.into_iter().all(|f| f.index() < count));
        // what comes after the faces of the part has only errors of its own
        for error in [0.0, 0.75] {
            let next = block(v3(1.0, 1.0, 1.0), BoxPosition::Corner(v3(50.0, 0.0, 0.0)))
                .unwrap()
                .with_blur(error);
            let both = made.union(&next).unwrap();
            let behind = (count..both.face_count()).map(FaceNumber::new);
            let found: Vec<f64> = behind.map(|f| both.grid_error(f)).collect();
            assert_eq!(found, [error; 6]);
        }
        assert_eq!(made.with_flush_faces_joined().most_grid_error(), 0.25);
    }
}
