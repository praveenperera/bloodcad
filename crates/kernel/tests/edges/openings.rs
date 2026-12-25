//! Holes, pockets, bosses and grooves that go away, so that the faces around them close

use feruscad_kernel::{
    ChosenFaces, Id, Mesh, RemoveError, RoundOptions, Solid, Surface, Triangle, V3, cone, v3,
};

use super::sharp::{assert_same_part, faces_where, slanted_rod};
use super::support::{assert_near, cornered, rod, stood};

/// A part, and the same part as an STL file keeps it: rounded triangles without surfaces
fn both_ways(s: Solid) -> [Solid; 2] {
    let short = |x: f64| f64::from(x as f32);
    let points = s.points().iter();
    let points = points.map(|p| v3(short(p.x), short(p.y), short(p.z)));
    let corners = |t: Triangle| t.sides().map(|h| s.corners()[h].row() as u32);
    let read = Mesh::new(points.collect(), s.triangles().map(corners).collect()).unwrap();
    let read = read.to_solid().unwrap();
    [s, read]
}

/// The triangles inside of a box
fn faces_within(s: &Solid, low: V3, high: V3) -> ChosenFaces {
    let is_in = |p: V3| {
        let (from, to) = (p - low, high - p);
        [from.x, from.y, from.z, to.x, to.y, to.z]
            .into_iter()
            .all(|x| x >= 0.0)
    };
    let inside: Vec<Triangle> = s
        .face_numbers()
        .ids()
        .filter(|&t| s.triangle(t).into_iter().all(is_in))
        .collect();
    s.choose_faces(&inside).unwrap()
}

#[test]
fn a_hole_and_a_pocket_go_away() {
    let holed = stood(20.0, 20.0, 4.0)
        .cut(&rod(3.0, 10.0, v3(6.0, 6.0, -1.0)))
        .unwrap();
    let wall = faces_within(&holed, v3(2.0, 2.0, -1.0), v3(10.0, 10.0, 5.0));
    let whole = holed.without_faces(&wall).unwrap();
    assert_near(whole.volume(), 1600.0, 1e-9);
    // nothing is left of the rims either
    assert_eq!(whole.triangle_count(), 12);
    let pocketed = holed
        .cut(&cornered(4.0, 4.0, 4.0, v3(13.0, 13.0, 2.0)))
        .unwrap();
    let pocket = faces_within(&pocketed, v3(12.0, 12.0, 1.0), v3(18.0, 18.0, 5.0));
    let filled = pocketed.without_faces(&pocket).unwrap();
    assert_same_part(&filled, &holed);
}

#[test]
fn a_boss_goes_away() {
    let s = stood(20.0, 20.0, 4.0)
        .union(&rod(3.0, 5.0, v3(10.0, 10.0, 3.0)))
        .unwrap();
    let boss = faces_within(&s, v3(5.0, 5.0, 3.9), v3(15.0, 15.0, 9.0));
    let bare = s.without_faces(&boss).unwrap();
    assert_near(bare.volume(), 1600.0, 1e-9);
    assert_eq!(bare.triangle_count(), 12);
}

#[test]
fn a_groove_in_a_flat_face_goes_away_around_what_stays() {
    let ring = rod(8.0, 4.0, v3(10.0, 10.0, 2.0))
        .cut(&rod(5.0, 9.0, v3(10.0, 10.0, 0.0)))
        .unwrap();
    let s = stood(20.0, 20.0, 4.0).cut(&ring).unwrap();
    let inside: Vec<Triangle> = s
        .face_numbers()
        .ids()
        .filter(|&t| {
            let low = s
                .triangle(t)
                .iter()
                .map(|p| p.z)
                .fold(f64::INFINITY, f64::min);
            low > 1.9 && low < 3.9
        })
        .collect();
    let whole = s.without_faces(&s.choose_faces(&inside).unwrap()).unwrap();
    assert_near(whole.volume(), 1600.0, 1e-9);
    assert_eq!(whole.triangle_count(), 12);
}

#[test]
fn the_outside_of_a_part_has_no_face_around_it() {
    let b = stood(10.0, 8.0, 6.0);
    let top = faces_where(&b, |_, center| center.z > 5.9);
    assert!(matches!(b.without_faces(&top), Err(RemoveError::NoEdge(_))));
}

#[test]
fn slots_and_notches_between_flat_faces_go_away() {
    let b = stood(20.0, 12.0, 8.0);
    for tool in [
        // a slot that is open at both ends, one that is open at one, a notch in an edge, one in a
        // corner, and a step along a whole edge
        cornered(4.0, 20.0, 4.0, v3(8.0, -4.0, 5.0)),
        cornered(4.0, 10.0, 4.0, v3(8.0, -4.0, 5.0)),
        cornered(4.0, 4.0, 20.0, v3(8.0, -2.0, -4.0)),
        cornered(6.0, 6.0, 6.0, v3(-2.0, -2.0, 5.0)),
        cornered(30.0, 6.0, 6.0, v3(-5.0, -2.0, 5.0)),
    ] {
        let s = b.cut(&tool).unwrap();
        let t = b.topology().unwrap();
        let is_new = |f: Surface, _: V3| !t.faces().iter().any(|g| g.surface().is_flush_with(f));
        let whole = s.without_faces(&faces_where(&s, is_new)).unwrap();
        assert_same_part(&whole, &b);
        assert_eq!(whole.triangle_count(), 12);
    }
}

#[test]
fn holes_and_pockets_in_round_walls_close_to_the_same_facets() {
    let bar = rod(10.0, 40.0, v3(0.0, 0.0, 0.0));
    let tube = bar.cut(&rod(7.0, 50.0, v3(0.0, 0.0, -5.0))).unwrap();
    let horn = cone(12.0, 6.0, 40.0, RoundOptions::default()).unwrap();
    for whole in [bar, tube, horn] {
        for tool in [
            slanted_rod(2.0, 20.0, v3(0.0, 0.5, 20.0), v3(1.0, 0.0, 0.0)),
            cornered(20.0, 3.0, 9.0, v3(5.0, -1.0, 12.0)),
            slanted_rod(4.0, 20.0, v3(0.0, 0.0, 15.0), v3(1.0, 1.0, 0.4)),
        ] {
            for s in both_ways(whole.cut(&tool).unwrap()) {
                // all faces that lie on neither the wall nor an end
                let gone = faces_where(&s, |surface, center| match surface {
                    Surface::Cylinder { axis, .. } => axis.direction.vector().z.abs() < 0.9,
                    Surface::Flat { outward, .. } => {
                        outward.vector().z.abs() < 0.9 || center.z > 1.0 && center.z < 39.0
                    }
                    _ => false,
                });
                assert_same_part(&s.without_faces(&gone).unwrap(), &whole);
            }
        }
    }
}

#[test]
fn a_groove_around_a_bore_or_a_pin_goes_away() {
    let bore = stood(40.0, 40.0, 30.0)
        .cut(&rod(9.0, 60.0, v3(20.0, 20.0, -10.0)))
        .unwrap()
        // a drill across the bore, outside of the groove
        .cut(&slanted_rod(
            2.0,
            60.0,
            v3(-10.0, 20.0, 5.0),
            v3(1.0, 0.0, 0.0),
        ))
        .unwrap();
    let pin = rod(8.0, 30.0, v3(20.0, 20.0, 0.0));
    let ring = rod(12.0, 4.0, v3(20.0, 20.0, 13.0))
        .cut(&rod(6.0, 9.0, v3(20.0, 20.0, 11.0)))
        .unwrap();
    for whole in [bore, pin] {
        for s in both_ways(whole.cut(&ring).unwrap()) {
            let gone = faces_where(&s, |surface, center| {
                let is_in = center.z > 12.9 && center.z < 17.1;
                is_in
                    && match surface {
                        Surface::Cylinder { radius, .. } => {
                            (radius - 12.0).abs() < 1e-3 || (radius - 6.0).abs() < 1e-3
                        }
                        Surface::Flat { outward, .. } => outward.vector().z.abs() > 0.9,
                        _ => false,
                    }
            });
            assert_same_part(&s.without_faces(&gone).unwrap(), &whole);
        }
    }
}
