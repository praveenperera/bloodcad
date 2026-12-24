use super::StretchErrorKind::NotFlat;
use crate::chosen::{ChosenFaces, FacesFrom};
use crate::ids::Triangle;
use crate::path::{Loop, RectanglePosition};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::Tolerance;
use crate::{Direction, Profile, extrude};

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
