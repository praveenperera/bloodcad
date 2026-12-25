use super::*;
use crate::affine::Affine;
use crate::drawing::WidthAt;
use crate::mesh::Mesh;
use crate::path::Loop;
use crate::plane::{Direction, Plane, PlaneName};
use crate::primitive::{BoxPosition, RingOptions, RoundOptions, block, cone, cylinder, torus};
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

fn look(s: &Solid, below: f64) -> Pinches {
    let search = PinchSearch {
        below,
        from: f64::NEG_INFINITY,
        beside: &[0.31],
        rim: 0.4,
    };
    s.pinches(search).unwrap()
}

fn thinnest(s: &Solid, below: f64) -> Pinch {
    let found = look(s, below);
    assert!(found.is_whole);
    found.all[0].clone()
}

fn is_near(found: f64, wanted: f64, within: f64) {
    assert!((found - wanted).abs() <= within, "{found} and not {wanted}");
}

/// The thinnest stroke that a level cut shows
fn stroke_at(s: &Solid, height: f64, below: f64) -> Option<WidthAt> {
    let plane = Plane::named(PlaneName::Xy, height).unwrap();
    let sheet = s.section(plane).ok()??;
    let stroke = sheet.drawing().stroke_below(below, Tolerance::default());
    stroke.unwrap()
}

/// Whether a place is in the last 0.7 mm of a point, which `pinches` does not promise anything about
fn is_in_point(s: &Solid, at: V3) -> bool {
    let sides = Sides::of(s, f64::NEG_INFINITY);
    s.corners().ids().any(|h| {
        let end = s.corner(h);
        let up = (end.z - at.z).signum();
        let is_end = || {
            sides
                .around(h)
                .all(|o| (s.corner(o.after()).z - end.z) * up <= 0.0)
        };
        (end.z - at.z).abs() < 0.7 && end.distance_to(at) < 1.5 && is_end()
    })
}

/// What `pinches` promises, asked at many heights. Gives how many strokes it was asked about
fn check_promise(s: &Solid, below: f64, heights: usize) -> usize {
    let found = look(s, below);
    assert!(found.is_whole);
    let around = s.bounds();
    let mut asked = 0;
    for i in 0..heights {
        let height = around.low.z + around.size().z * (i as f64 + 0.37) / heights as f64;
        let Some(stroke) = stroke_at(s, height, below) else {
            continue;
        };
        if is_in_point(s, stroke.at.at_height(height)) {
            continue;
        }
        asked += 1;
        let width = stroke.width;
        let holds = |p: &Pinch| {
            p.width <= width + 1e-5 && p.reach[0] - 1e-5 <= height && height <= p.reach[1] + 1e-5
        };
        let beside = |p: &&Pinch| p.place.at.distance_to(stroke.at.at_height(height)) < 1.0;
        assert!(
            found.all.iter().any(holds),
            "a stroke of {width} at {:?} and height {height} leads to none of the {} pinches, not \
             even to {:?}",
            stroke.at,
            found.all.len(),
            found.all.iter().filter(beside).collect::<Vec<_>>()
        );
    }
    asked
}

#[test]
fn a_web_between_level_bores_is_found_at_their_middle() {
    let s = at(v3(0.0, 0.0, 0.0), v3(40.0, 20.0, 20.0));
    let s = s
        .cut_all(&[&bore(2.5, 15.0, 5.0), &bore(2.5, 20.2, 5.0)])
        .unwrap();
    let p = thinnest(&s, 0.5);
    is_near(p.width, 0.2, 1e-3);
    is_near(p.place.at.x, 17.6, 1e-3);
    is_near(p.place.at.z, 5.0, 0.2);
    assert!(p.kind == PinchKind::Waist);
    assert!(p.reach[0] < 4.5 && p.reach[1] > 5.5);
    assert!(look(&s, 0.19).all.is_empty());
    assert!(check_promise(&s, 0.5, 100) > 5);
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
    is_near(p.place.at.z, 4.0, 2e-3);
    assert_eq!(p.kind, PinchKind::Waist);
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
    is_near(p.place.at.z, 7.0, 2e-3);
    is_near(p.reach[0], 6.85, 1e-3);
    is_near(p.reach[1], 7.15, 1e-3);
}

#[test]
fn a_ridge_is_a_tip_and_a_thin_wall_below_it_is_not() {
    // a roof of 5 mm, and a wall 0.4 mm wide with a sharpened top
    let roof = prism(&[(0.0, 0.0), (5.0, 0.0), (2.5, 5.0)]);
    let all = look(&roof, 0.5).all;
    assert_eq!(all.len(), 1);
    assert!(all[0].kind == PinchKind::Tip && all[0].width < 1e-6);
    let wall = prism(&[(0.0, 0.0), (0.4, 0.0), (0.4, 5.0), (0.2, 5.4), (0.0, 5.0)]);
    let all = look(&wall, 0.5).all;
    let upright: Vec<&Pinch> = all
        .iter()
        .filter(|p| p.kind == PinchKind::Upright)
        .collect();
    assert_eq!(upright.len(), 1);
    is_near(upright[0].width, 0.4, 1e-9);
}

#[test]
fn a_crest_is_an_edge_at_each_of_its_dips() {
    // the crest of a ring that leans rises and falls from facet to facet
    let ring = torus(
        12.0,
        4.0,
        RingOptions {
            axis: Direction::new(v3(0.1, 0.02, 1.0)).unwrap(),
            ..RingOptions::default()
        },
    )
    .unwrap();
    let all = look(&ring, 0.5).all;
    assert!(all.len() > 10, "{}", all.len());
    for p in &all {
        assert!(p.width < 1e-6 && p.kind != PinchKind::Waist, "{p:?}");
        assert!(p.reach[1] - p.reach[0] < 0.3, "{p:?}");
    }
    assert!(check_promise(&ring, 0.5, 100) < 5);
}

#[test]
fn a_ridge_that_carries_something_along_a_part_of_it_is_found_there() {
    // a roof of 5 mm whose ridge is 0.01 mm deep in a plate, for 10 of its 30 mm. The plate lies level
    // or leans along the ridge
    let roof = prism(&[(0.0, 0.0), (5.0, 0.0), (2.5, 5.0)]);
    let around = roof.bounds();
    for lean in [0.0, 5.0] {
        let plate = at(v3(-5.0, -5.0, 0.0), v3(10.0, 10.0, 3.0))
            .moved(Affine::turn_x(lean))
            .unwrap();
        let place = v3(2.5, around.center().y, 4.99);
        let plate = plate.moved(Affine::shift(place)).unwrap();
        let both = roof.union(&plate).unwrap();
        let all = look(&both, 0.5).all;
        let feet: Vec<&Pinch> = all.iter().filter(|p| p.kind == PinchKind::Waist).collect();
        assert!(!feet.is_empty(), "{all:?}");
        for p in feet {
            assert!(
                p.width < 0.45 && (p.place.at.y - place.y).abs() < 5.1,
                "{p:?}"
            );
        }
    }
}

#[test]
fn a_rod_with_three_sides_is_slim_at_its_thin_end() {
    let slim = cone_with_three_sides(0.3, 0.6, 10.0);
    let p = thinnest(&slim, 0.5);
    assert!(p.kind == PinchKind::Waist && p.place.at.z < 1e-3);
    // the circle in it has the diameter 0.3, and half of that is sure
    is_near(p.width, 0.15, 1e-3);
    assert!(check_promise(&slim, 0.5, 40) > 20);
    // the circle in it is 1.4 mm wide where it is asked, and half of that is sure
    // no needle, but a point that opens fast
    let point = cone_with_three_sides(20.0, 0.0, 10.0);
    assert!(look(&point, 0.5).all.is_empty());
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
fn from_every_thin_stroke_a_way_leads_to_a_pinch() {
    // a small generator, so that each number stands for the same solid for ever
    let mut state = 45u64;
    let mut next = |low: f64, high: f64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((state >> 11) as f64 / (1u64 << 53) as f64)
    };
    let mut asked = 0;
    for _ in 0..60 {
        let mut s = at(v3(0.0, 0.0, 0.0), v3(16.0, 8.0, 8.0));
        for _ in 0..4 {
            let place = v3(next(0.0, 16.0), next(0.0, 8.0), next(0.0, 8.0));
            let way = v3(next(-1.0, 1.0), next(-1.0, 1.0), next(-1.0, 1.0));
            let options = RoundOptions {
                at: place,
                axis: Direction::new(way).unwrap(),
                centered: true,
                tolerance: Tolerance::new(0.05, 20.0).unwrap(),
            };
            let tool = match next(0.0, 3.0) as usize {
                0 => cylinder(next(0.5, 2.0), 40.0, options),
                1 => cone(next(0.5, 2.0), next(0.0, 2.0), 12.0, options),
                _ => block(
                    v3(next(1.0, 4.0), next(1.0, 4.0), next(1.0, 9.0)),
                    BoxPosition::Corner(place),
                ),
            };
            // two tools can leave nothing, or hollows that touch
            if let Ok(cut) = s.cut(&tool.unwrap()) {
                s = cut;
            }
        }
        asked += check_promise(&s, 0.6, 24);
    }
    assert!(asked > 200, "only {asked} strokes");
}

#[test]
fn a_tilted_floor_is_told_apart_from_a_leaning_wall_and_a_saddle_has_no_false_corners() {
    // a 0.4 mm plate tilted 20 degrees is a floor; tilted 46 degrees it is a leaning wall
    let plate = block(v3(20.0, 6.0, 0.4), BoxPosition::Center(v3(0.0, 0.0, 0.0))).unwrap();
    let floor = plate
        .moved(Affine::turn_x(20.0).then(Affine::shift(v3(0.0, 0.0, 10.0))))
        .unwrap();
    let found = look(&floor, 2.0);
    assert!(found.is_whole && !found.all.is_empty());
    assert!(found.all.iter().all(|p| p.kind == PinchKind::Floor));
    let wall = plate
        .moved(Affine::turn_x(46.0).then(Affine::shift(v3(0.0, 0.0, 10.0))))
        .unwrap();
    let found = look(&wall, 2.0);
    assert!(found.is_whole);
    assert!(found.all.iter().any(|p| p.kind == PinchKind::Waist));

    // a coarse torus has >15 deg concave hole edges and a twisted waisted spool has 3D-concave
    // saddle edges that are convex in level cuts; neither has a thin waist
    let ring = torus(
        10.0,
        3.0,
        RingOptions {
            at: v3(0.0, 0.0, 10.0),
            tolerance: Tolerance::new(0.5, 25.0).unwrap(),
        },
    )
    .unwrap();
    let spool = {
        let n = 12usize;
        let ring = |r: f64, z: f64, shift: f64| -> Vec<V3> {
            (0..n)
                .map(|i| {
                    let deg = 360.0 * i as f64 / n as f64 + shift;
                    let (s, c) = crate::trig::sin_cos_degrees(deg);
                    v3(r * c, r * s, z)
                })
                .collect()
        };
        let (bot, mid, top) = (
            ring(10.0, 0.0, 0.0),
            ring(7.0, 5.0, 15.0),
            ring(10.0, 10.0, 0.0),
        );
        let mut faces = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            faces.push([v3(0.0, 0.0, 0.0), bot[j], bot[i]]);
            faces.push([v3(0.0, 0.0, 10.0), top[i], top[j]]);
            faces.push([bot[i], bot[j], mid[i]]);
            faces.push([bot[j], mid[j], mid[i]]);
            faces.push([mid[i], mid[j], top[j]]);
            faces.push([mid[i], top[j], top[i]]);
        }
        Mesh::from_places(&faces).unwrap().to_solid().unwrap()
    };
    for solid in [ring, spool] {
        let found = look(&solid, 0.5);
        assert!(found.is_whole);
        assert!(
            found.all.iter().all(|p| p.kind != PinchKind::Waist),
            "{:?}",
            found.all
        );
    }
}
