use super::*;
use crate::mesh::Mesh;
use crate::path::Loop;
use crate::primitive::{BoxPosition, RingOptions, RoundOptions, block, cylinder, sphere, torus};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::extrude;
use crate::test_support::finely_cut;
use crate::tolerance::Tolerance;
use crate::vector::v2;

fn target(s: &Solid, within: f64) -> Target {
    Target::new(s.places().collect(), within)
}

/// The room beside every triangle whose number is a multiple of `step`, by a look at all others.
/// Slivers have no direction, so they get all the room and are the other side of nothing
fn room_by_all(o: &Target, within: f64, step: usize) -> Vec<(Triangle, f64)> {
    let mut search = OtherSide::new(o);
    let mut room = |t: Triangle| {
        let mut least = 4.0 * within;
        for u in o.triangles.ids() {
            let turn = o.normals[t].dot(o.normals[u]);
            if o.normals[t] == ORIGIN || o.normals[u] == ORIGIN || turn > SIDEWAYS {
                continue;
            }
            let gap = triangle_gap2(o.triangles[t], o.triangles[u]).sqrt();
            if gap < least && (turn <= OPPOSED || search.are_apart(t, u, gap)) {
                least = gap;
            }
        }
        (t, (least / 4.0).max(SPECK))
    };
    o.triangles.ids().step_by(step).map(&mut room).collect()
}

fn assert_same_room(quick: &Table<Triangle, f64>, all: &[(Triangle, f64)]) {
    for &(t, room) in all {
        assert!(
            (quick[t] - room).abs() <= 1e-9,
            "{t:?}: {} and {room}",
            quick[t]
        );
    }
}

#[test]
fn the_search_finds_the_same_face_as_a_look_at_every_pair() {
    let tolerance = Tolerance::new(0.1, 12.0).unwrap();
    let fine = RingOptions {
        tolerance,
        ..RingOptions::default()
    };
    let ball = sphere(10.0, fine).unwrap();
    let hollow = RingOptions {
        at: v3(0.7, 0.0, 0.0),
        ..fine
    };
    // neither side of an edge of 40 degrees looks back at the floor below it, and there is a gap
    // between them
    let wedge = Loop::polygon(&[v2(0.0, 8.0), v2(2.9, 16.0), v2(-2.9, 16.0)]).unwrap();
    let wedge = extrude(&Profile::new(wedge).unwrap(), 8.0, tolerance).unwrap();
    let floor = block(v3(8.0, 10.0, 8.0), BoxPosition::Center(v3(0.0, -5.0, 4.0))).unwrap();
    let plate = block(v3(20.0, 12.0, 6.0), BoxPosition::Center(ORIGIN)).unwrap();
    let hole = RoundOptions {
        at: v3(1.0, 1.0, -10.0),
        tolerance,
        ..RoundOptions::default()
    };
    let solids = [
        ball.cut(&sphere(8.0, hollow).unwrap()).unwrap(),
        ball,
        torus(12.0, 5.0, fine).unwrap(),
        finely_cut(&Solid::gathered(&[floor, wedge]), 3),
        plate.cut(&cylinder(2.0, 20.0, hole).unwrap()).unwrap(),
    ];
    for s in solids {
        let o = target(&s, 10.0);
        let quick = OtherSide::with_most_seen(&o, usize::MAX)
            .room_beside(10.0)
            .unwrap();
        let step = (s.triangle_count() / 16) | 1;
        assert_same_room(&quick, &room_by_all(&o, 10.0, step));
    }
}

#[test]
fn a_sliver_has_all_the_room_and_takes_none_from_others() {
    // a point close to the end of one edge of a box, which both triangles beside it share
    let s = block(v3(10.0, 8.0, 6.0), BoxPosition::Center(ORIGIN)).unwrap();
    let t = Triangle::new(0);
    let g = s.pair()[t.side(0)];
    let ([a, b, c], d) = (s.triangle(t), s.corner(g.before()));
    let p = a + (b - a) * 1e-7;
    let mut places = vec![[a, p, c], [p, b, c], [p, a, d], [b, p, d]];
    let rest = s.triangles().filter(|&u| u != t && u != g.triangle());
    places.extend(rest.map(|u| s.triangle(u)));
    let thin = Mesh::from_places(&places).unwrap().to_solid().unwrap();
    assert_eq!(thin.triangle_count(), 14);

    let o = target(&thin, 10.0);
    let quick = OtherSide::new(&o).room_beside(10.0).unwrap();
    assert_same_room(&quick, &room_by_all(&o, 10.0, 1));
    let (slivers, others): (Vec<Triangle>, Vec<Triangle>) =
        o.triangles.ids().partition(|&t| o.normals[t] == ORIGIN);
    assert_eq!((slivers.len(), others.len()), (2, 12));
    assert!(slivers.iter().all(|&t| quick[t] == 10.0));
    assert!(others.iter().all(|&t| quick[t] <= 2.5));
}
