//! Solids with fewer triangles

#[path = "engine/support.rs"]
#[allow(dead_code, reason = "shared with other tests")]
mod support;

use std::f64::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use bloodcad_kernel::{
    Affine, Affine2, Budget, FewerOptions, FewerTriangles, Id, Limit, Loop, Mesh, ORIGIN, Profile,
    RectanglePosition, RingOptions, RoundOptions, ShapeErrorKind, SimplifyErrorKind, Solid,
    Surface, Taper, Tolerance, V2, V3, cylinder, extrude, sphere, torus,
    trig::{acos, cos, sin},
    v2, v3,
};
use support::{assert_near, assert_sound, cornered, mesh_of_two, tolerance};

fn fewer(s: &Solid, within: f64) -> FewerTriangles {
    let f = s
        .with_fewer_triangles(within, &FewerOptions::default())
        .unwrap();
    assert_sound(&f.solid);
    assert_eq!(f.solid.triangle_count() + f.removed, s.triangle_count());
    assert!(f.farthest <= within);
    f
}

/// The same surface with every triangle cut in four, several times
fn finely_cut(s: &Solid, times: usize) -> Solid {
    let mut places: Vec<[V3; 3]> = s.places().collect();
    for _ in 0..times {
        places = places
            .into_iter()
            .flat_map(|[p, q, r]| {
                let [a, b, c] = [(p + q) * 0.5, (q + r) * 0.5, (r + p) * 0.5];
                [[p, a, c], [a, q, b], [c, b, r], [a, b, c]]
            })
            .collect();
    }
    Mesh::from_places(&places).unwrap().to_solid().unwrap()
}

/// The area of all triangles in the plane `x` that look along it
fn area_at(s: &Solid, x: f64) -> f64 {
    s.triangles()
        .filter(|&t| s.triangle(t).iter().all(|p| p.x == x))
        .map(|t| s.normal(t).len() / 2.0)
        .sum()
}

/// The least cosine between two neighbors
fn turns(s: &Solid) -> impl Iterator<Item = (f64, f64)> {
    s.pair().numbered().map(|(h, g)| {
        let [n, m] = [h, *g].map(|h| s.normal(h.triangle()).unit());
        let [from, to] = [h, h.after()].map(|h| s.points()[s.corners()[h]]);
        (n.dot(m), (to - from).len())
    })
}

/// The largest turn between two neighbors, in degrees
fn sharpest(s: &Solid) -> f64 {
    acos(turns(s).fold(1.0, |least, t| least.min(t.0))) * 180.0 / PI
}

/// How long all edges together are that turn by at least this many degrees
fn length_of_edges(s: &Solid, turn: f64) -> f64 {
    let least = cos(turn * PI / 180.0);
    turns(s).filter(|t| t.0 <= least).map(|t| t.1).sum::<f64>() / 2.0
}

fn round(tolerance: Tolerance, at: V3) -> RoundOptions {
    RoundOptions {
        at,
        tolerance,
        ..RoundOptions::default()
    }
}

fn ring(tolerance: Tolerance, at: V3) -> RingOptions {
    RingOptions {
        at,
        tolerance,
        ..RingOptions::default()
    }
}

/// A prism from z = 0 with these corners, and holes through it
fn prism(corners: &[V2], holes: &[Loop], height: f64) -> Solid {
    let outline = Loop::polygon(corners).unwrap();
    let p = Profile::with_holes(outline, holes.to_vec()).unwrap();
    extrude(&p, height, Tolerance::STANDARD).unwrap()
}

/// The corners of a regular polygon around the origin
fn ring_of(sides: usize, radius: f64) -> Vec<V2> {
    let turn = |i: usize| TAU * i as f64 / sides as f64;
    (0..sides)
        .map(|i| v2(radius * cos(turn(i)), radius * sin(turn(i))))
        .collect()
}

#[test]
fn a_finely_cut_block_goes_back_to_its_twelve_triangles_and_moves_nowhere() {
    let dense = finely_cut(&cornered(10.0, 8.0, 6.0), 3);
    assert_eq!(dense.triangle_count(), 768);
    let f = fewer(&dense, 0.01);
    assert_eq!((f.solid.triangle_count(), f.removed), (12, 756));
    assert!(f.farthest < 1e-9);
    assert_near(f.solid.volume(), 480.0, 1e-9);
    assert_near(f.solid.area(), 376.0, 1e-9);
}

#[test]
fn a_ball_gets_as_coarse_as_the_distance_allows_and_no_coarser() {
    let ball = sphere(10.0, ring(tolerance(0.005, 4.0), ORIGIN)).unwrap();
    let mut last = ball.triangle_count();
    for within in [0.03, 0.1, 0.3] {
        let f = fewer(&ball, within);
        assert!(f.solid.euler() == 2 && f.farthest > within / 2.0);
        assert!(f.solid.triangle_count() < last / 2);
        last = f.solid.triangle_count();
        // the points stay on the ball, and the middle of every triangle is the part of it that is
        // deepest inside
        for p in f.solid.points().iter() {
            assert_near(p.len(), 10.0, 1e-9);
        }
        for [a, b, c] in f.solid.places() {
            assert!((a + b + c).len() / 3.0 > 10.0 - within - 0.005);
        }
    }
}

#[test]
fn a_smooth_surface_that_bends_both_ways_gets_no_ridges() {
    let options = RingOptions {
        tolerance: tolerance(0.005, 4.0),
        ..RingOptions::default()
    };
    let ring = torus(10.0, 4.0, options).unwrap();
    let f = fewer(&ring, 0.15);
    assert!(f.solid.triangle_count() < ring.triangle_count() / 10);
    let turn = sharpest(&f.solid);
    assert!(turn < 30.1, "turns by {turn}");
}

#[test]
fn flat_faces_beside_a_rounding_stay_whole_and_so_do_sharp_edges() {
    let outline =
        Loop::rounded_rectangle(20.0, 10.0, 3.0, RectanglePosition::Center(v2(0.0, 0.0))).unwrap();
    let bar = extrude(&Profile::new(outline).unwrap(), 5.0, tolerance(0.0005, 1.0)).unwrap();
    let f = fewer(&bar, 0.02);
    assert!(f.solid.triangle_count() < bar.triangle_count() / 5);
    // the sides between the roundings are 4 mm wide, and nothing may lean out of them
    for x in [-10.0, 10.0] {
        assert_near(area_at(&f.solid, x), 20.0, 1e-9);
        assert_near(area_at(&bar, x), 20.0, 1e-9);
    }
    assert!(f.solid.points().iter().all(|p| p.z == 0.0 || p.z == 5.0));
    // every point is on the rim of the top or the bottom, so the edge around both is still one line
    // each
    assert_eq!(f.solid.points().len() * 2 - 4, f.solid.triangle_count());
}

#[test]
fn a_thin_wall_and_a_thin_gap_keep_more_than_half_of_their_width() {
    let rod = |radius: f64, height: f64, z: f64| {
        let options = round(tolerance(0.005, 4.0), v3(0.0, 0.0, z));
        cylinder(radius, height, options).unwrap()
    };
    // 0.4 mm of wall, 0.4 mm of air, and a core
    let tube = rod(10.0, 12.0, 0.0).cut(&rod(9.6, 10.0, 2.0)).unwrap();
    let part = tube.union(&rod(9.2, 12.0, 0.0)).unwrap();
    let f = fewer(&part, 1.0);
    assert_eq!(f.solid.self_crossing(), None);
    assert_eq!(f.solid.euler(), part.euler());
    assert!(f.solid.triangle_count() < part.triangle_count() / 2);
    let wall = f.solid.thinnest_wall(Taper::STANDARD).unwrap();
    let gap = f.solid.narrowest_gap(Taper::STANDARD).unwrap();
    for size in [wall.size, gap.size] {
        assert!((0.2..=0.4 + 1e-9).contains(&size), "{size}");
    }
}

#[test]
fn the_tip_of_a_wedge_keeps_its_distance_from_the_face_before_it() {
    let half = PI / 16.0;
    let loose = FewerOptions { sharp: 60.0 };
    let r = 0.4 / cos(half) / (1.0 - cos(2.0 * half));
    let hole = Loop::polygon(&ring_of(16, r)).unwrap();
    let frame = Profile::with_holes(
        Loop::rectangle(20.0, 20.0, RectanglePosition::Center(v2(0.0, 0.0))).unwrap(),
        vec![hole],
    )
    .unwrap();
    let frame = extrude(&frame, 5.0, Tolerance::STANDARD).unwrap();
    let turned = |corners: &[V2], turn: f64| -> Loop {
        let turn = Affine2::turn(turn * 180.0 / PI);
        Loop::polygon(corners).unwrap().moved(turn).unwrap()
    };
    for i in 0..4 {
        let turn = 2.0 * half * f64::from(i);
        // in a hole with sixteen sides, the tip ends 0.4 mm before the place where the hole gets
        // when it loses a corner
        let spike = [
            v2(r * cos(2.0 * half), 0.0),
            v2(-r / 3.0, r / 100.0),
            v2(-r / 3.0, -r / 100.0),
        ];
        let spike = Profile::new(turned(&spike, turn)).unwrap();
        let spike = extrude(&spike, 5.0, Tolerance::STANDARD).unwrap();
        let both = mesh_of_two(&frame, &spike, false)
            .to_solid()
            .unwrap()
            .moved(Affine::turn_x(33.0))
            .unwrap();
        let f = both.with_fewer_triangles(0.5, &loose).unwrap();
        let parts = f.solid.bodies();
        assert_eq!(parts.len(), 2);
        let gap = parts[0].closest_points(&parts[1]).distance;
        assert!(gap >= 0.2, "spike {i} keeps {gap} mm");

        // the same tip as a hole that ends within the material, 0.4 mm below a side
        let slot = [
            v2(5.0 - 0.4 / cos(half), 0.0),
            v2(-5.0 / 3.0, 0.05),
            v2(-5.0 / 3.0, -0.05),
        ];
        let rod = prism(&ring_of(16, 5.0), &[turned(&slot, turn)], 5.0);
        let f = rod.with_fewer_triangles(0.5, &loose).unwrap();
        // the tip is a sharp edge, so it stays where it is
        let tip = v3(slot[0].x * cos(turn), slot[0].x * sin(turn), 2.5);
        let out = v3(cos(turn), sin(turn), 0.0);
        let wall = f.solid.triangles().fold(f64::INFINITY, |wall, t| {
            let n = f.solid.normal(t).unit();
            let beyond = n.dot(f.solid.triangle(t)[0] - tip);
            // the other end of the slot looks the same way, far behind the tip
            if n.dot(out) > 0.5 && beyond > -3.0 {
                wall.min(beyond)
            } else {
                wall
            }
        });
        assert!(wall >= 0.2, "slot {i} keeps {wall} mm");
    }
}

#[test]
fn a_face_that_does_not_stay_flat_does_not_keep_its_plane() {
    for sides in [12, 16] {
        let f = fewer(&prism(&ring_of(sides, 1.0), &[], 5.0), 0.2);
        let mut flats = 0;
        for t in f.solid.triangles() {
            let number = f.solid.face_numbers()[t];
            if let Some(Surface::Flat { through, outward }) = f.solid.surface(number) {
                flats += 1;
                for p in f.solid.triangle(t) {
                    assert_near((p - through).dot(outward.vector()), 0.0, 1e-9);
                }
            }
        }
        // the top and the bottom at least
        assert!(flats >= 4);
    }
}

#[test]
fn faces_keep_their_numbers_and_surfaces_and_the_border_between_two_of_them_stays() {
    let fine = tolerance(0.005, 5.0);
    // a ball on a rod of the same width, without any edge between them
    let rod = cylinder(5.0, 20.0, round(fine, ORIGIN)).unwrap();
    let top = v3(0.0, 0.0, 20.0);
    let pin = rod.union(&sphere(5.0, ring(fine, top)).unwrap()).unwrap();
    let f = fewer(&pin, 0.05);
    assert!(f.solid.triangle_count() < pin.triangle_count() / 2);
    assert_eq!(f.solid.face_count(), pin.face_count());
    let (mut balls, mut rods) = (0, 0);
    for t in f.solid.triangles() {
        let corners = f.solid.triangle(t);
        match f.solid.surface(f.solid.face_numbers()[t]) {
            Some(Surface::Sphere { .. }) => {
                balls += 1;
                for q in corners {
                    assert!(q.z >= 20.0 - 1e-6);
                    assert_near((q - top).len(), 5.0, 1e-6);
                }
            }
            Some(Surface::Cylinder { .. }) => {
                rods += 1;
                for q in corners {
                    assert!(q.z <= 20.0 + 1e-6);
                    assert_near(v3(q.x, q.y, 0.0).len(), 5.0, 1e-6);
                }
            }
            _ => assert!(corners.iter().all(|q| q.z == 0.0)),
        }
    }
    assert!(balls > 20 && rods > 10);
}

#[test]
fn a_distance_as_large_as_the_solid_does_not_compare_every_triangle_with_every_other() {
    // 7,000 triangles, all within reach of each other
    let ball = sphere(10.0, ring(tolerance(0.008, 5.5), ORIGIN)).unwrap();
    let f = fewer(&ball, 10.0);
    assert!(f.solid.triangle_count() < 300 && f.farthest < 2.5);
    assert!(f.solid.volume() > ball.volume() * 0.8);
}

#[test]
fn sharp_edges_between_curved_or_rough_faces_stay_however_small_the_triangles_are() {
    let fine = tolerance(0.01, 2.0);
    // two balls that meet at 90 degrees, as from a file, where nothing but triangles is known
    let ball = |z: f64| sphere(10.0, ring(fine, v3(0.0, 0.0, z))).unwrap();
    let lens = ball(-7.07).intersect(&ball(7.07)).unwrap();
    let lens = lens.to_mesh().to_solid().unwrap();
    let rim = TAU * (100.0f64 - 7.07 * 7.07).sqrt();
    assert_near(length_of_edges(&lens, 60.0), rim, 0.1);
    let f = fewer(&lens, 0.2);
    assert!(f.solid.triangle_count() < lens.triangle_count() / 50);
    assert_near(length_of_edges(&f.solid, 60.0), rim, 0.5);

    // a block of which no point is where it should be
    let block = finely_cut(&cornered(10.0, 8.0, 6.0), 4);
    let mut r = 0.5f64;
    let mut next = || {
        r = sin(r * 1234.5 + 0.7).abs() * 43.7;
        r -= r.floor();
        (r - 0.5) * 0.04
    };
    let points = block.points().iter();
    let points = points.map(|&p| p + v3(next(), next(), next())).collect();
    let triangles = block.triangles();
    let triangles = triangles.map(|t| t.sides().map(|h| block.corners()[h].row() as u32));
    let rough = Mesh::new(points, triangles.collect()).unwrap();
    let g = fewer(&rough.to_solid().unwrap(), 0.3);
    assert!(g.solid.triangle_count() < 60);
    assert_near(length_of_edges(&g.solid, 60.0), 96.0, 1.0);
}

#[test]
fn a_round_face_of_long_thin_triangles_does_not_compare_every_one_with_every_other() {
    // the boxes around the triangles of both ends all lie over each other
    let rod = cylinder(10.0, 10.0, round(tolerance(0.001, 0.75), ORIGIN)).unwrap();
    assert_eq!(rod.triangle_count(), 1916);
    assert!(fewer(&rod, 1.0).solid.triangle_count() < 120);
}

#[test]
fn a_distance_or_an_angle_out_of_range_is_refused() {
    let cube_of_one = cornered(1.0, 1.0, 1.0);
    let refused = |s: &Solid, within: f64, sharp: f64| {
        s.with_fewer_triangles(within, &FewerOptions { sharp })
            .unwrap_err()
    };
    for within in [0.0, -1.0, 0.00009, 10.1, f64::NAN, f64::INFINITY] {
        let e = refused(&cube_of_one, within, 30.0);
        assert_eq!((e.kind, e.place), (SimplifyErrorKind::BadDistance, None));
    }
    for sharp in [0.0, 91.0, f64::NAN] {
        let e = refused(&cube_of_one, 0.1, sharp);
        assert_eq!((e.kind, e.place), (SimplifyErrorKind::BadAngle, None));
    }
}

#[test]
fn the_search_ends_with_the_budget() {
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    let stop = Arc::new(AtomicBool::new(true));
    let tight = |stop, triangles| Budget {
        stop,
        triangles,
        ..Budget::default()
    };
    let nearly_as_many = ball.triangle_count() / 100;
    for (budget, limit) in [
        (tight(Some(stop), None), Limit::Stopped),
        (tight(None, Some(nearly_as_many)), Limit::Triangles),
    ] {
        let mut seen = None;
        let ran = budget.run(|| {
            let made = ball.with_fewer_triangles(0.01, &FewerOptions::default());
            seen = made.err().map(|e| e.kind);
        });
        assert_eq!(ran, Err(limit));
        let kind = SimplifyErrorKind::Shape(ShapeErrorKind::OverBudget(limit));
        assert_eq!(seen, Some(kind));
    }
}
