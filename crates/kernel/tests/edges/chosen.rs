//! Which edges a round takes, and that it leaves the others alone

use feruscad_kernel::trig::sin_cos_degrees;
use feruscad_kernel::{
    Affine, ChamferSize, InspectErrorKind, Loop, ORIGIN, RectanglePosition, ShapeErrorKind, Side,
    Solid, Tolerance, V3, v2, v3,
};

use super::support::{
    GAP, MIDDLE, around, assert_near, bar, cornered, fineness, flat, raised, rod_of, round,
    round_to, slanted, sound, stood,
};

/// A post of 8 x 8 on a slab, with its corners at 6 and 14 and its edges at heights 6 and 14
fn chosen_post() -> Solid {
    stood(20.0, 20.0, 6.0)
        .union(&cornered(8.0, 8.0, 14.0, v3(6.0, 6.0, 0.0)))
        .unwrap()
}

/// Which of the four feet, and then of the four top edges, of the post are worked on
///
/// In the order of the sides at low y, low x, high x and high y
fn worked_on(s: &Solid) -> String {
    let feet = [(10.0, 5.9), (5.9, 10.0), (14.1, 10.0), (10.0, 14.1)];
    let tops = [(10.0, 6.05), (6.05, 10.0), (13.95, 10.0), (10.0, 13.95)];
    let filled = feet.map(|(x, y)| s.contains(v3(x, y, 6.1)));
    let cut = tops.map(|(x, y)| !s.contains(v3(x, y, 13.95)));
    let mark = |is: bool| if is { 'x' } else { '-' };
    filled.into_iter().chain(cut).map(mark).collect()
}

#[test]
fn only_the_chosen_edges_of_a_post_are_worked_on() {
    let post = chosen_post();
    let upright = v3(6.0, 6.0, 10.0);
    let feet = [v3(10.0, 6.0, 6.0), v3(6.0, 10.0, 6.0)];
    let far_feet = [v3(14.0, 10.0, 6.0), v3(10.0, 14.0, 6.0)];
    let far_tops = [v3(14.0, 10.0, 14.0), v3(10.0, 14.0, 14.0)];
    let kinds: [(Vec<V3>, &str); 4] = [
        (vec![upright, feet[0], feet[1]], "xx------"),
        (
            vec![upright, feet[0], feet[1], far_feet[0], far_feet[1]],
            "xxxx----",
        ),
        (
            vec![upright, feet[0], feet[1], far_tops[0], far_tops[1]],
            "xx----xx",
        ),
        (feet.to_vec(), "xx------"),
    ];
    for (places, expected) in kinds {
        for r in [0.5, 1.0] {
            for made in [round(&post, &places, r), flat(&post, &places, r)] {
                let made = sound(made);
                assert_eq!(made.shell_count(), 1);
                assert_eq!(worked_on(&made), expected, "{r}");
            }
        }
    }
}

#[test]
fn a_flat_on_some_edges_of_a_post_leaves_the_others_sharp() {
    let s = chosen_post();
    let places = [
        v3(6.0, 6.0, 10.0),
        v3(10.0, 6.0, 6.0),
        v3(6.0, 10.0, 6.0),
        v3(14.0, 10.0, 14.0),
        v3(10.0, 14.0, 14.0),
    ];
    let made = sound(flat(&s, &places, 1.0));
    for at in [v3(10.0, 6.0, 14.0), v3(6.0, 10.0, 14.0)] {
        assert!(made.edges_at(&[at]).is_ok());
    }
    assert!(made.contains(v3(10.0, 6.1, 13.9)) && !made.contains(v3(10.0, 13.9, 13.9)));
}

#[test]
fn a_round_on_small_rims_works_at_any_tolerance() {
    let plate = around(10.0, 10.0, 4.0, ORIGIN);
    for chord in [0.01, 0.05, 0.1, 0.3] {
        let t = fineness(chord, 8.0);
        for r in [0.4, 0.8, 2.0] {
            // the rim of a hole, the top of a peg and its foot
            let hole = plate.cut(&rod_of(r, 6.0, v3(0.0, 0.0, -3.0), t)).unwrap();
            let peg = plate.union(&rod_of(r, 4.0, ORIGIN, t)).unwrap();
            // the way that the middle of the round is off the wall, and the sign of what it adds
            for (s, z, way, sign) in [
                (&hole, 2.0, 1.0, -1.0),
                (&peg, 4.0, -1.0, -1.0),
                (&peg, 2.0, 1.0, 1.0),
            ] {
                let size = 0.2;
                let made = sound(round_to(s, &[v3(r, 0.0, z)], size, t));
                let around = std::f64::consts::TAU * (r + way * size * MIDDLE);
                let want = size * size * GAP * around;
                let change = sign * (made.volume() - s.volume());
                // coarse facets cut deep into so small a round
                let slack = if chord <= 0.01 { 0.1 } else { 1.0 };
                assert!(change > 0.0, "{chord} {r} {z}");
                assert_near(change, want, slack * want);
            }
        }
    }
}

#[test]
fn a_round_on_a_post_with_round_corners_works_at_any_tolerance() {
    let outline = Loop::rounded_rectangle(12.0, 8.0, 1.0, RectanglePosition::default()).unwrap();
    let profile = feruscad_kernel::Profile::new(outline).unwrap();
    for chord in [0.01, 0.05, 0.1, 0.2, 0.4] {
        let t = fineness(chord, 8.0);
        let post = feruscad_kernel::extrude(&profile, 10.0, t).unwrap();
        let made = sound(round_to(&post, &[v3(0.0, 4.0, 10.0)], 0.6, t));
        assert_eq!(made.shell_count(), 1);
        let least = 0.36 * GAP * 32.0;
        let gone = post.volume() - made.volume();
        assert!(gone > 0.9 * least && gone < 1.6 * least, "{chord}: {gone}");
    }
}

/// How many sides of triangles an edge at a place has, or why there is none
fn sides_at(s: &Solid, at: V3) -> Result<usize, InspectErrorKind> {
    let edges = s.edges_at(&[at]).map_err(|e| e.kind)?;
    Ok(edges.sides_on(s).unwrap().len())
}

#[test]
fn shallow_edges_side_by_side_are_found() {
    for rise in [0.2, 0.4, 0.8, 1.2] {
        let outline = [
            v2(-15.0, -10.0),
            v2(15.0, -10.0),
            v2(15.0, 0.0),
            v2(5.0, rise),
            v2(-5.0, rise),
            v2(-15.0, 0.0),
        ];
        let roof = raised(Loop::polygon(&outline).unwrap(), 10.0);
        for x in [-5.0, 5.0] {
            assert_eq!(sides_at(&roof, v3(x, rise, 5.0)), Ok(1), "{rise}");
        }
    }
    // a block under a flat frustum
    let square = |half: f64| {
        [
            v2(-half, -half),
            v2(half, -half),
            v2(half, half),
            v2(-half, half),
        ]
    };
    for height in [0.5, 0.8, 2.0] {
        let cap = slanted(&square(10.0), &square(0.5), [0.0, 0.95 * height])
            .union(&cornered(20.0, 20.0, 20.0, v3(-10.0, -10.0, -20.0)))
            .unwrap();
        assert!(sides_at(&cap, v3(5.0, 5.0, height / 2.0)).unwrap() >= 1);
    }
}

#[test]
fn the_surfaces_of_two_faces_tell_an_edge_from_a_seam() {
    // three flat faces as close to an arc as its own facets would be
    let gable = [
        v2(-3.0, -3.0),
        v2(3.0, -3.0),
        v2(3.0, 0.0),
        v2(0.5, 0.1),
        v2(-0.5, 0.1),
        v2(-3.0, 0.0),
    ];
    let roof = raised(Loop::polygon(&gable).unwrap(), 10.0);
    for x in [-0.5, 0.5] {
        assert_eq!(sides_at(&roof, v3(x, 0.1, 5.0)), Ok(1));
    }
    // a cylinder cut by a plane at 5 degrees to its surface, and one that runs into flat sides
    // without an edge
    let whole = rod_of(10.0, 20.0, ORIGIN, Tolerance::STANDARD);
    let (sine, cosine) = sin_cos_degrees(5.0);
    let y = 10.0 * cosine;
    let planed = whole
        .cut(&cornered(40.0, 10.0, 40.0, v3(-20.0, y, -10.0)))
        .unwrap();
    assert!(sides_at(&planed, v3(10.0 * sine, y, 10.0)).unwrap() >= 1);
    let outline = Loop::rounded_rectangle(12.0, 8.0, 1.0, RectanglePosition::default()).unwrap();
    let soft = raised(outline, 10.0);
    for (x, y) in [(5.0, 4.0), (6.0, 3.0), (-5.0, -4.0)] {
        let at = v3(x, y, 5.0);
        assert_eq!(sides_at(&soft, at), Err(InspectErrorKind::NotFound));
    }
}

#[test]
fn edges_between_flat_faces_are_found_at_any_angle() {
    let blade = [v2(0.0, 0.0), v2(20.0, -1.0), v2(20.0, 1.0)];
    let blade = raised(Loop::polygon(&blade).unwrap(), 10.0);
    assert_eq!(sides_at(&blade, v3(0.0, 0.0, 5.0)), Ok(1));
    let roof = [
        v2(-10.0, -10.0),
        v2(10.0, -10.0),
        v2(10.0, 0.0),
        v2(0.0, 0.4),
        v2(-10.0, 0.0),
    ];
    let roof = raised(Loop::polygon(&roof).unwrap(), 10.0);
    assert_eq!(sides_at(&roof, v3(0.0, 0.4, 5.0)), Ok(1));
    // but not between two facets of a round face
    let whole = rod_of(5.0, 10.0, ORIGIN, Tolerance::STANDARD);
    let rims: Vec<V3> = whole
        .points()
        .iter()
        .copied()
        .filter(|p| p.len() > 1.0)
        .collect();
    assert!(rims.len() > 40);
    for p in rims {
        let seam = sides_at(&whole, v3(p.x, p.y, 5.0));
        assert_eq!(seam, Err(InspectErrorKind::NotFound));
    }
}

#[test]
fn a_place_picks_an_edge_between_curved_faces() {
    let up = Affine::shift(v3(0.0, 10.0, 0.0));
    let boss = bar(6.0, 60.0, feruscad_kernel::Direction::X)
        .moved(up)
        .unwrap();
    let s = bar(20.0, 60.0, feruscad_kernel::Direction::Z)
        .union(&boss)
        .unwrap();
    // the facets of both cylinders move this point of the rim by 0.02 mm
    let picked = s.edges_at(&[v3(12.0, 16.0, 0.0)]).unwrap();
    let place = |h: Side| s.points()[s.corners()[h]];
    let long: f64 = picked
        .sides_on(&s)
        .unwrap()
        .iter()
        .map(|&h| place(h).distance_to(place(s.pair()[h])))
        .sum();
    assert!(long > std::f64::consts::TAU * 6.0 && long < 60.0, "{long}");
}

#[test]
fn a_selection_works_on_its_own_solid_and_an_exact_copy_and_nowhere_else() {
    let a = stood(2.0, 3.0, 4.0);
    let sides: Vec<Side> = a.pair().ids().collect();
    let edges = a
        .choose_edges(&[sides[0], a.pair()[sides[0]], sides[5]])
        .unwrap();
    assert_eq!(edges.sides_on(&a).unwrap().len(), 2);
    assert_eq!(edges.sides_on(&a.clone()).unwrap().len(), 2);
    let triangles: Vec<_> = a.triangles().collect();
    let faces = a
        .choose_faces(&[triangles[7], triangles[3], triangles[7]])
        .unwrap();
    assert_eq!(
        faces.triangles_on(&a).unwrap(),
        [triangles[3], triangles[7]]
    );
    let other = stood(2.0, 3.0, 4.000001);
    let kind = edges.sides_on(&other).unwrap_err().kind;
    assert_eq!(kind, ShapeErrorKind::WrongSolid);
    let there = a.moved(Affine::shift(v3(1.0, 0.0, 0.0))).unwrap();
    let kind = faces.triangles_on(&there).unwrap_err().kind;
    assert_eq!(kind, ShapeErrorKind::WrongSolid);
    let nothing = [
        a.choose_edges(&[]).unwrap_err().kind,
        a.choose_faces(&[]).unwrap_err().kind,
    ];
    assert_eq!(nothing, [ShapeErrorKind::Nothing; 2]);
    // the same edges, chosen in the engine's own terms or by their place, get the same work
    let by_place = a.edges_at(&[v3(0.0, 0.0, 2.0)]).unwrap();
    let made = a.chamfer(&by_place, ChamferSize::Even(0.5), None).unwrap();
    assert_near(made.volume(), 24.0 - 0.5, 1e-12);
}
