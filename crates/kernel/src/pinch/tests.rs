use super::*;
use crate::affine::Affine;
use crate::mesh::Mesh;
use crate::path::Loop;
use crate::plane::Direction;
use crate::primitive::{BoxPosition, RingOptions, RoundOptions, block, cylinder, torus};
use crate::profile::Profile;
use crate::sweep::extrude;
use crate::tolerance::Tolerance;
use crate::vector::v2;

fn at(low: V3, size: V3) -> Solid {
    block(size, BoxPosition::Corner(low)).unwrap()
}

/// A rod along y through everything
fn bore(radius: f64, x: f64, z: f64) -> Solid {
    let options = RoundOptions {
        at: v3(x, -5.0, z),
        axis: Direction::Y,
        ..RoundOptions::default()
    };
    cylinder(radius, 50.0, options).unwrap()
}

/// A prism along y with an outline in x and z
fn prism(outline: &[(f64, f64)]) -> Solid {
    let outline: Vec<V2> = outline.iter().map(|&(x, z)| v2(x, z)).collect();
    let profile = Profile::new(Loop::polygon(&outline).unwrap()).unwrap();
    let flat = extrude(&profile, 30.0, Tolerance::STANDARD).unwrap();
    flat.moved(Affine::turn_x(90.0)).unwrap()
}

fn look(s: &Solid, below: f64) -> ThinStarts {
    s.thin_starts(below, f64::NEG_INFINITY).unwrap()
}

fn thinnest(s: &Solid, below: f64) -> ThinStart {
    let found = look(s, below);
    assert!(found.is_whole && !found.starts.is_empty());
    found.starts[0]
}

fn is_near(found: f64, wanted: f64, within: f64) {
    assert!((found - wanted).abs() <= within, "{found} and not {wanted}");
}

#[test]
fn a_web_between_level_bores_is_found_at_their_middle() {
    let s = at(v3(0.0, 0.0, 0.0), v3(40.0, 20.0, 20.0));
    let s = s
        .cut_all(&[&bore(2.5, 15.0, 5.0), &bore(2.5, 20.2, 5.0)])
        .unwrap();
    let p = thinnest(&s, 0.5);
    is_near(p.width, 0.2, 1e-3);
    is_near(p.at.x, 17.6, 1e-3);
    is_near(p.at.z, 5.0, 0.2);
    assert!(look(&s, 0.19).starts.is_empty());
}

#[test]
fn a_thin_foot_and_a_groove_are_found_where_they_are_thinnest() {
    let slot = prism(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 10.0),
        (16.3, 10.0),
        (19.75, 4.0),
        (4.0, 4.0),
        (4.0, 10.0),
        (0.0, 10.0),
    ]);
    let p = thinnest(&slot, 0.5);
    is_near(p.width, 0.25, 1e-6);
    is_near(p.at.z, 4.0, 0.03);
    let notched = prism(&[
        (0.0, 0.0),
        (1.6, 0.0),
        (1.6, 6.45),
        (1.05, 7.0),
        (1.6, 7.55),
        (1.6, 20.0),
        (0.0, 20.0),
    ]);
    let p = thinnest(&notched, 1.2);
    is_near(p.width, 1.05, 1e-6);
    is_near(p.at.z, 7.0, 0.03);
}

#[test]
fn diagonal_upright_web_places_start_at_minimum_width_midpoint() {
    // a short upright 0.2 mm web whose quad faces are split diagonally across z = 0..0.3
    let web = at(v3(0.0, 0.0, 0.0), v3(0.2, 10.0, 0.3));
    let found = look(&web, 0.5);
    assert!(found.is_whole && !found.starts.is_empty());
    assert!(found.starts.iter().any(|s| {
        (s.width - 0.2).abs() < 1e-6 && s.at.z > 0.05 && s.at.z < 0.25 && web.contains(s.at)
    }));
}

#[test]
fn a_rod_with_three_sides_and_pointed_apex_are_found() {
    let slim = cone_with_three_sides(0.3, 0.6, 10.0);
    let p = thinnest(&slim, 0.5);
    assert!(p.at.z < 1e-2);
    is_near(p.width, 0.15, 1e-3);

    // an upright uniform three-sided rod places its start at the middle height
    let upright = cone_with_three_sides(0.3, 0.3, 10.0);
    let p = thinnest(&upright, 0.5);
    is_near(p.at.z, 5.0, 1e-3);

    // a pointed pyramid emits an apex start 0.02 mm inside the tip
    let point = cone_with_three_sides(20.0, 0.0, 10.0);
    let found = look(&point, 0.5);
    assert!(found.is_whole);
    assert!(
        found
            .starts
            .iter()
            .any(|s| (s.at.z - 9.98).abs() < 1e-3 && s.width < 0.5),
        "{:?}",
        found.starts
    );
}

/// A pyramid with the circles that touch its three sides at both ends
fn cone_with_three_sides(low: f64, high: f64, height: f64) -> Solid {
    let corner = |size: f64, i: usize| {
        let (x, y) = [(1.0, 0.0), (-0.5, 0.75f64.sqrt()), (-0.5, -0.75f64.sqrt())][i];
        v2(size * x, size * y)
    };
    let ring = |size: f64, z: f64| (0..3).map(move |i| corner(size, i).at_height(z));
    let mut points: Vec<V3> = ring(low, 0.0).collect();
    let mut triangles = vec![[0, 2, 1]];
    if high > 0.0 {
        points.extend(ring(high, height));
        triangles.push([3, 4, 5]);
        for i in 0..3 {
            let next = (i + 1) % 3;
            triangles.extend([[i, next, 3 + next], [i, 3 + next, 3 + i]]);
        }
    } else {
        points.push(v3(0.0, 0.0, height));
        triangles.extend((0..3).map(|i| [i, (i + 1) % 3, 3]));
    }
    let places: Vec<[V3; 3]> = triangles.iter().map(|t| t.map(|i| points[i])).collect();
    Mesh::from_places(&places).unwrap().to_solid().unwrap()
}

#[test]
fn a_tilted_floor_is_skipped_while_a_leaning_wall_is_found() {
    // a 0.4 mm plate tilted 20 degrees is a floor; tilted 46 degrees it is a leaning wall
    let plate = block(v3(20.0, 6.0, 0.4), BoxPosition::Center(v3(0.0, 0.0, 0.0))).unwrap();
    let floor = plate
        .moved(Affine::turn_x(20.0).then(Affine::shift(v3(0.0, 0.0, 10.0))))
        .unwrap();
    let found = look(&floor, 2.0);
    assert!(found.is_whole);
    // no face-to-face pair from the 1.17 mm horizontal floor span in the middle of the plate is
    // emitted (only the bevel ends near z ~ 8.8 and 11.2)
    assert!(
        found.starts.iter().all(|s| (s.at.z - 10.0).abs() > 0.5),
        "floor pair leaked: {:?}",
        found.starts
    );
    let wall = plate
        .moved(Affine::turn_x(46.0).then(Affine::shift(v3(0.0, 0.0, 10.0))))
        .unwrap();
    let found = look(&wall, 2.0);
    assert!(found.is_whole);
    assert!(
        found.starts.iter().any(|s| (s.width - 0.556).abs() < 0.05),
        "{:?}",
        found.starts
    );

    // a coarse torus has no saddle false corners producing thin waists
    let ring = torus(
        10.0,
        3.0,
        RingOptions {
            at: v3(0.0, 0.0, 10.0),
            axis: Direction::Z,
            tolerance: Tolerance::new(0.5, 25.0).unwrap(),
        },
    )
    .unwrap();
    let found = look(&ring, 0.5);
    assert!(found.is_whole);
}

#[test]
fn pair_and_rod_caps_mark_the_search_not_whole() {
    // hitting `max_pairs` during pair search marks `is_whole = false`
    let thin = at(v3(0.0, 0.0, 0.0), v3(0.3, 10.0, 10.0));
    let sides = Sides::of(&thin, 0.0);
    let mut found = PairSearch {
        sides: &sides,
        below: 0.5,
        max_pairs: 1,
        pairs: BTreeMap::new(),
        is_whole: true,
    };
    found.faces().unwrap();
    assert!(!found.is_whole);

    // hitting `most_passed` during rod tracing marks `is_whole = false`
    let rod = crate::extrude(
        &crate::Profile::new(
            crate::Loop::polygon(&[v2(0.0, 0.0), v2(0.4, 0.0), v2(0.2, 0.35)]).unwrap(),
        )
        .unwrap(),
        10.0,
        Tolerance::default(),
    )
    .unwrap();
    let sides = Sides::of(&rod, 0.0);
    let mut out = Vec::new();
    let whole = super::rod::starts_within(&sides, 0.5, 2, &mut out).unwrap();
    assert!(!whole);
}

#[test]
fn solid_thin_starts_order_is_deterministic_across_repeated_calls() {
    let mut s = at(v3(0.0, 0.0, 0.0), v3(20.0, 20.0, 20.0));
    for (x, z) in [(5.0, 6.0), (10.2, 6.0), (15.4, 6.0)] {
        s = s.cut(&bore(2.5, x, z)).unwrap();
    }
    let acute = {
        let (sin, cos) = crate::trig::sin_cos_degrees(80.0);
        let dir = Direction::new(v3(-cos, sin, 0.0)).unwrap();
        let center = v3(20.0 - 3.2 * sin, 20.0 - 3.2 * cos, 10.0);
        cylinder(
            3.0,
            40.0,
            RoundOptions {
                at: center,
                axis: dir,
                centered: true,
                ..RoundOptions::default()
            },
        )
        .unwrap()
    };
    let s = s.cut(&acute).unwrap();
    let baseline = look(&s, 0.5);
    assert!(baseline.is_whole && baseline.starts.len() > 2);
    for _ in 0..8 {
        assert_eq!(look(&s, 0.5), baseline);
    }
}

#[test]
fn thin_starts_preserves_boundary_identity_and_shared_acute_edge_candidates() {
    let blade = crate::extrude(
        &crate::Profile::new(
            crate::Loop::polygon(&[v2(0.0, 0.0), v2(60.0, -0.55), v2(60.0, 0.55)]).unwrap(),
        )
        .unwrap(),
        10.0,
        Tolerance::default(),
    )
    .unwrap();
    let found = look(&blade, 0.5);
    assert!(found.is_whole && !found.starts.is_empty());
    assert!(found.starts.iter().any(|s| {
        matches!(s.origin, ThinOrigin::Faces(_))
            && s.heights[1] - s.heights[0] > 9.0
            && blade.contains(s.at)
    }));
}

#[test]
fn corner_face_exact_interval_solver_finds_narrow_off_center_clear_window() {
    // a concave corner edge running diagonally across a drafted pocket leaves a thin corner-to-wall
    // web only on a narrow off-center height sub-interval where endpoints and midpoint are outside
    // the corner cone; exact analytical clipping finds it reliably
    let main = at(v3(0.0, 0.0, 0.0), v3(30.0, 30.0, 10.0));
    let pocket_a = at(v3(5.0, 10.0, 2.0), v3(10.0, 5.0, 9.0));
    // second pocket tilted around X so its edge sweeps past pocket_a's corner on a narrow z band
    let pocket_b = at(v3(15.22, 15.18, 2.0), v3(10.0, 10.0, 9.0))
        .moved(Affine::shift(v3(-15.22, -15.18, -5.0)))
        .unwrap()
        .moved(Affine::turn_x(18.0))
        .unwrap()
        .moved(Affine::shift(v3(15.22, 15.18, 5.0)))
        .unwrap();
    let part = main.cut_all(&[&pocket_a, &pocket_b]).unwrap();
    let found = look(&part, 0.5);
    assert!(found.is_whole);
    assert!(
        found
            .starts
            .iter()
            .any(|s| matches!(s.origin, ThinOrigin::CornerFace { .. }) && s.width < 0.45),
        "expected CornerFace start on skewed pocket web, got {:?}",
        found.starts
    );
}
