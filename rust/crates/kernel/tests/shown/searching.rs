use std::f64::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use feruscad_kernel::trig::{cos, sin};
use feruscad_kernel::{
    Affine, Axis, Budget, Direction, Limit, Loop, Mesh, ORIGIN, Path, RingOptions, RoundOptions,
    ShapeErrorKind, SkinErrorKind, Solid, Sureness, Surface, Tolerance, V2, V3, block, cone,
    cylinder, sphere, torus, v2, v3,
};
use feruscad_kernel::{BoxPosition, Profile, revolve};

use super::files::{each_file, stored, with_points};
use crate::support::{around, assert_at, assert_near, kinds, raised, rod, shifted, stood};

const HALF: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Even numbers that look like chance
struct Rolls(u64);

impl Rolls {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((self.0 >> 11) as f64 / (1u64 << 53) as f64)
    }
}

fn at(radius: f64, angle: f64, height: f64) -> V3 {
    v3(radius * cos(angle), radius * sin(angle), height)
}

fn polygon(sides: usize, radius: f64) -> Loop {
    let corner = |i: usize| {
        let p = at(radius, TAU * i as f64 / sides as f64, 0.0);
        v2(p.x, p.y)
    };
    Loop::polygon(&(0..sides).map(corner).collect::<Vec<V2>>()).unwrap()
}

/// A block with a hole that has this many sides
fn drilled_with(sides: usize, radius: f64) -> Solid {
    let hole = raised(polygon(sides, radius), 20.0, Tolerance::default());
    let plate = around(60.0, 60.0, 5.0, v3(0.0, 0.0, 5.0));
    stored(&plate.cut(&hole).unwrap())
}

fn cylinder_of(s: Surface) -> (Axis, f64, bool) {
    let Surface::Cylinder {
        axis,
        radius,
        hollow,
    } = s
    else {
        panic!("{s:?} is no cylinder");
    };
    (axis, radius, hollow)
}

#[test]
fn a_hexagon_stays_one_and_a_circle_has_fifteen_sides_or_more() {
    for radius in [0.8, 2.5, 20.0] {
        for sides in [15, 16, 24, 37, 200] {
            let found = drilled_with(sides, radius).find_surfaces(None).unwrap();
            let [f] = found.as_slice() else {
                panic!("{} surfaces of {sides} sides", found.len());
            };
            assert_eq!((f.sureness, f.facets), (Sureness::Sure, sides));
            assert_eq!(f.triangles.len(), 2 * sides);
            let (axis, size, hollow) = cylinder_of(f.surface);
            // nobody drew 2.4999998 mm
            assert_eq!((axis, size, hollow), (Axis::default(), radius, true));
            assert_near(f.around, 360.0, 1e-6);
            assert!(f.off < 1e-5);
            assert_near(f.sag, radius * (1.0 - cos(PI / sides as f64)), 1e-5);
        }
        // nobody knows whether these were meant round
        for sides in [9, 12, 14] {
            let s = drilled_with(sides, radius);
            let found = s.find_surfaces(None).unwrap();
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].sureness, Sureness::Likely);
            assert_eq!(kinds(&s.topology().unwrap()), [6 + sides, 0, 0, 0, 0]);
        }
        for sides in 3..9 {
            let found = drilled_with(sides, radius).find_surfaces(None).unwrap();
            assert_eq!(found, []);
        }
    }
}

/// A solid between a point on the axis below and one above, over rings of `count` points each that
/// stand at any angles
fn wrapped(rings: &[(f64, f64)], count: usize, turns: &mut Rolls) -> Solid {
    let mut points = Vec::new();
    for &(radius, height) in rings {
        let start = turns.between(0.0, TAU / count as f64);
        for i in 0..count {
            let angle = start + TAU * (i as f64 + turns.between(0.0, 0.4)) / count as f64;
            points.push(at(radius, angle, height));
        }
    }
    let on = |ring: usize, i: usize| (ring * count + i % count) as u32;
    let (low, high) = (points.len() as u32, points.len() as u32 + 1);
    points.push(v3(0.0, 0.0, rings[0].1));
    points.push(v3(0.0, 0.0, rings[rings.len() - 1].1));
    let mut corners = Vec::new();
    for i in 0..count {
        corners.push([low, on(0, i + 1), on(0, i)]);
        for ring in 0..rings.len() - 1 {
            let (a, b) = (on(ring, i), on(ring, i + 1));
            let (c, d) = (on(ring + 1, i), on(ring + 1, i + 1));
            corners.extend([[a, b, d], [a, d, c]]);
        }
        corners.push([high, on(rings.len() - 1, i), on(rings.len() - 1, i + 1)]);
    }
    let s = Mesh::new(points, corners).unwrap().to_solid().unwrap();
    stored(&shifted(&s, 3.0, 0.0, 0.0))
}

#[test]
fn a_surface_is_found_however_its_triangles_lie() {
    for (count, seed) in [(20, 5), (40, 6), (90, 7)] {
        let mut turns = Rolls(seed);
        let heights = [0.0, 2.1, 3.7, 6.0, 8.5, 10.0];
        let wall = heights.map(|z| (5.0, z));
        let found = wrapped(&wall, count, &mut turns)
            .find_surfaces(None)
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].sureness, Sureness::Sure);
        let (axis, radius, hollow) = cylinder_of(found[0].surface);
        assert!(!hollow);
        assert_near(radius, 5.0, 1e-5);
        assert_at(axis.through, v3(3.0, 0.0, 0.0), 1e-5);
        let slant = heights.map(|z| (6.0 - 0.5 * z, z));
        let found = wrapped(&slant, count, &mut turns)
            .find_surfaces(None)
            .unwrap();
        let [f] = found.as_slice() else {
            panic!("{} surfaces of a cone", found.len());
        };
        let Surface::Cone {
            axis,
            degrees,
            hollow,
        } = f.surface
        else {
            panic!("{:?} is no cone", f.surface);
        };
        assert!(!hollow && f.sureness == Sureness::Sure);
        assert_at(axis.through, v3(3.0, 0.0, 12.0), 1e-3);
        assert_near(degrees, feruscad_kernel::trig::atan(0.5) * 180.0 / PI, 1e-3);
    }
    // a ball whose poles lean, so that no ring of facets is level
    let ball = sphere(7.0, RingOptions::default()).unwrap();
    let lean = feruscad_kernel::Affine::turn_x(33.0);
    let found = stored(&ball.moved(lean).unwrap()).find_surfaces(None);
    let found = found.unwrap();
    let Surface::Sphere {
        center,
        radius,
        hollow,
    } = found[0].surface
    else {
        panic!("{:?} is no ball", found[0].surface);
    };
    assert!(found.len() == 1 && !hollow);
    assert_near(radius, 7.0, 1e-5);
    assert_at(center, ORIGIN, 1e-5);
}

fn plate_with_hole(radius: f64) -> Solid {
    let hole = rod(radius, 20.0, v3(10.0, 10.0, 0.0), Direction::Z);
    stood(20.0, 20.0, 5.0).cut(&hole).unwrap()
}

#[test]
fn points_that_were_moved_need_to_be_told_how_far() {
    let s = plate_with_hole(4.0);
    let mut r = Rolls(11);
    let mut off = || r.between(-0.005, 0.005);
    let read = with_points(&s, |&p| p + v3(off(), off(), off())).unwrap();
    assert_eq!(read.find_surfaces(None).unwrap(), []);
    let found = read.find_surfaces(Some(0.01)).unwrap();
    assert_eq!(found.len(), 1);
    let (_, radius, hollow) = cylinder_of(found[0].surface);
    assert!(hollow && found[0].off < 0.015);
    assert_near(radius, 4.0, 0.003);
    let known = read.with_surfaces_found(Some(0.01)).unwrap();
    assert_eq!(known.face_count(), 7);
    assert_eq!(known.triangle_count(), s.triangle_count());
    assert_eq!(known.points(), read.points());
    for bad in [0.0, -1.0, 0.2, f64::NAN] {
        let kind = ShapeErrorKind::BadTolerance;
        assert_eq!(read.find_surfaces(Some(bad)).unwrap_err().kind, kind);
        assert_eq!(read.with_surfaces_found(Some(bad)).unwrap_err().kind, kind);
    }
}

#[test]
fn free_curves_give_no_false_cylinders() {
    // an egg curve and a wave, which no circle follows for long
    let mut p = Path::start(v2(20.0, 0.0)).unwrap();
    p.cubic_to(v2(20.0, 16.0), v2(-28.0, 13.0), v2(-28.0, 0.0))
        .unwrap();
    p.cubic_to(v2(-28.0, -13.0), v2(20.0, -16.0), v2(20.0, 0.0))
        .unwrap();
    let outline = p.close().unwrap();
    for (chord, degrees) in [(0.01, 6.0), (0.1, 12.0)] {
        let tolerance = Tolerance::new(chord, degrees).unwrap();
        let read = stored(&raised(outline.clone(), 7.0, tolerance));
        assert_eq!(read.find_surfaces(None).unwrap(), []);
        assert_eq!(kinds(&read.topology().unwrap()), [2, 0, 0, 0, 1]);
    }
}

#[test]
fn an_ellipse_has_no_round_ends() {
    for ratio in [1.1, 1.3, 2.0] {
        let outline = Loop::ellipse(8.0 * ratio, 8.0).unwrap();
        for (chord, degrees) in [(0.05, 10.0), (0.01, 6.0), (0.002, 4.0)] {
            let tolerance = Tolerance::new(chord, degrees).unwrap();
            for s in each_file(&raised(outline.clone(), 7.0, tolerance)) {
                let found = s.find_surfaces(None).unwrap();
                assert!(!found.iter().any(|f| f.sureness == Sureness::Sure));
            }
        }
    }
}

#[test]
fn an_egg_that_is_nearly_a_ball_holds_no_ball() {
    let options = RingOptions {
        tolerance: Tolerance::new(0.01, 6.0).unwrap(),
        ..RingOptions::default()
    };
    let ball = sphere(10.0, options).unwrap();
    for tall in [1.02, 1.1] {
        let stretch = Affine::scale(1.0, 1.0, tall, ORIGIN);
        let egg = stored(&ball.moved(stretch).unwrap());
        assert_eq!(egg.find_surfaces(None).unwrap(), []);
        assert_eq!(kinds(&egg.topology().unwrap()), [0, 0, 0, 0, 1]);
    }
}

#[test]
fn arcs_that_end_in_a_flat_wall_or_in_a_tighter_arc_stay_round() {
    let slot = Loop::soft_rectangle(30.0, 10.0, 5.0, 5.0).unwrap();
    let mut p = Path::start(v2(0.0, -8.0)).unwrap();
    p.arc_through(v2(8.0, 0.0), v2(0.0, 8.0)).unwrap();
    p.arc_through(v2(-3.0, 7.0), v2(-5.0, 5.0)).unwrap();
    let odd = p.close().unwrap();
    for (chord, degrees) in [(0.05, 10.0), (0.01, 6.0), (0.002, 4.0)] {
        let tolerance = Tolerance::new(chord, degrees).unwrap();
        for (size, outline) in [(5.0, &slot), (8.0, &odd)] {
            for s in each_file(&raised(outline.clone(), 7.0, tolerance)) {
                let found = s.find_surfaces(None).unwrap();
                let radii: Vec<f64> = found.iter().map(|f| cylinder_of(f.surface).1).collect();
                assert_eq!(radii.len(), 2);
                assert!(
                    radii.iter().any(|r| (r - size).abs() < 2e-3),
                    "{radii:?} instead of {size}"
                );
            }
        }
    }
}

#[test]
fn a_part_that_knows_its_faces_keeps_them() {
    let part = plate_with_hole(4.0);
    assert_eq!(part.find_surfaces(None).unwrap(), []);
    let same = part.with_surfaces_found(None).unwrap();
    assert_eq!(same.face_count(), 7);
    assert_eq!(
        kinds(&same.topology().unwrap()),
        kinds(&part.topology().unwrap())
    );
    assert!(
        same.topology()
            .unwrap()
            .faces()
            .iter()
            .all(|f| f.is_exact())
    );
}

#[test]
fn the_error_is_that_of_the_surface_with_whole_numbers() {
    let pin = stored(&rod(3.0005, 5.0, ORIGIN, Direction::Z));
    let found = pin.find_surfaces(Some(0.01)).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(cylinder_of(found[0].surface).1, 3.0);
    assert_near(found[0].off, 0.0005, 1e-6);
}

fn turned(outline: Loop, tolerance: Tolerance) -> Solid {
    revolve(&Profile::new(outline).unwrap(), 360.0, tolerance).unwrap()
}

/// A ring with a bulging side
fn barrel(tolerance: Tolerance) -> Solid {
    let mut side = Path::start(v2(25.0, 0.0)).unwrap();
    side.line_to(v2(30.0, 0.0)).unwrap();
    side.arc_through(v2(33.0, 15.0), v2(30.0, 30.0)).unwrap();
    side.line_to(v2(25.0, 30.0)).unwrap();
    turned(side.close().unwrap(), tolerance)
}

/// Cuts 36 grooves into the side of a ring
fn grooved(ring: Solid, size: V3, middle: V3) -> Solid {
    let tool = around(size.x, size.y, size.z, middle);
    let grooves = (0..36).map(|i| {
        let turn = feruscad_kernel::Affine::turn_z(10.0 * f64::from(i));
        tool.moved(turn).unwrap()
    });
    grooves.fold(ring, |s, g| s.cut(&g).unwrap())
}

#[test]
fn the_bands_of_a_curve_that_grooves_cut_are_no_cones() {
    let is_cone = |s: Surface| matches!(s, Surface::Cone { .. });
    // the two lowest bands stay whole, and the grooves cut those above
    let ring = grooved(
        barrel(Tolerance::default()),
        v3(4.0, 1.6, 20.0),
        v3(33.0, 0.0, 14.0),
    );
    let found = stored(&ring).find_surfaces(None).unwrap();
    assert!(!found.is_empty() && !found.iter().any(|f| is_cone(f.surface)));
    // the steps of a coarse arc are none either
    for degrees in [5.0, 8.0, 12.0] {
        let coarse = barrel(Tolerance::new(0.5, degrees).unwrap());
        let ring = grooved(coarse, v3(14.0, 1.6, 19.0), v3(33.0, 0.0, 15.0));
        let read = stored(&ring);
        let t = read.topology().unwrap();
        assert!(!t.faces().iter().any(|f| is_cone(f.surface())));
    }
    // two cones that were drawn stay
    let points = [
        v2(10.0, 0.0),
        v2(20.0, 0.0),
        v2(18.0, 4.0),
        v2(17.0, 9.0),
        v2(10.0, 9.0),
    ];
    let lead = turned(Loop::polygon(&points).unwrap(), Tolerance::default());
    let found = stored(&lead).find_surfaces(None).unwrap();
    assert_eq!(found.iter().filter(|f| is_cone(f.surface)).count(), 2);
}

#[test]
fn a_free_wall_is_one_face_however_fine_its_facets_are() {
    for (chord, degrees) in [(0.05, 6.0), (0.001, 2.0), (0.00002, 0.5)] {
        let tolerance = Tolerance::new(chord, degrees).unwrap();
        let part = raised(Loop::ellipse(20.0, 10.0).unwrap(), 7.0, tolerance);
        let read = stored(&part);
        assert_eq!(kinds(&read.topology().unwrap()), [2, 0, 0, 0, 1]);
    }
}

#[test]
fn a_low_crown_is_one_curved_face() {
    let mut p = Path::start(v2(-15.0, 0.0)).unwrap();
    p.line_to(v2(15.0, 0.0)).unwrap();
    p.line_to(v2(15.0, 10.0)).unwrap();
    p.arc_through(v2(0.0, 10.1), v2(-15.0, 10.0)).unwrap();
    let tolerance = Tolerance::new(0.001, 6.0).unwrap();
    let s = raised(p.close().unwrap(), 20.0, tolerance);
    let turn = feruscad_kernel::Affine::turn_x(90.0);
    for read in each_file(&s.moved(turn).unwrap()) {
        assert_eq!(read.topology().unwrap().faces().len(), 6);
    }
}

#[test]
fn level_lids_between_rounds_stay_flat() {
    let line = |p: &mut Path, x: f64, y: f64| {
        p.line_to(v2(x, y)).unwrap();
    };
    // a button with a round rim, and a ring whose round top is cut off
    let mut button = Path::start(v2(0.0, 0.0)).unwrap();
    line(&mut button, 10.0, 0.0);
    line(&mut button, 10.0, 5.0);
    let on_rim = v2(7.0 + 3.0 * HALF, 5.0 + 3.0 * HALF);
    button.arc_through(on_rim, v2(7.0, 8.0)).unwrap();
    line(&mut button, 0.0, 8.0);
    let (top, side) = (4.330_127_018_922_193, 0.669_872_981_077_805_9);
    let mut ring = Path::start(v2(10.0, 0.0)).unwrap();
    line(&mut ring, 20.0, 0.0);
    ring.arc_through(v2(20.0 - side, 2.5), v2(17.5, top))
        .unwrap();
    line(&mut ring, 12.5, top);
    ring.arc_through(v2(10.0 + side, 2.5), v2(10.0, 0.0))
        .unwrap();
    for (outline, z) in [(button, 8.0), (ring, top)] {
        let outline = outline.close().unwrap();
        for degrees in [5.0, 8.0, 11.0] {
            let tolerance = Tolerance::new(0.02, degrees).unwrap();
            let read = stored(&turned(outline.clone(), tolerance));
            let t = read.topology().unwrap();
            let is_lid = |s: Surface| match s {
                Surface::Flat { through, outward } => {
                    outward.vector().z > 0.999_999 && (through.z - z).abs() < 1e-4
                }
                _ => false,
            };
            assert_eq!(t.faces().iter().filter(|f| is_lid(f.surface())).count(), 1);
        }
    }
}

#[test]
fn a_crest_belongs_to_its_ring() {
    // with an odd number of facets across the tube the topmost one lies level
    for degrees in [6.0, 8.0, 9.5, 13.0] {
        let mut side = Path::start(v2(0.0, 0.0)).unwrap();
        side.line_to(v2(20.0, 0.0)).unwrap();
        side.line_to(v2(20.0, 9.0)).unwrap();
        side.arc_through(v2(19.0, 10.0), v2(18.0, 9.0)).unwrap();
        side.line_to(v2(18.0, 2.0)).unwrap();
        side.line_to(v2(0.0, 2.0)).unwrap();
        let tolerance = Tolerance::new(0.02, degrees).unwrap();
        let tray = turned(side.close().unwrap(), tolerance);
        let read = stored(&tray);
        // floor, inside floor, both walls and the round rim
        let t = read.topology().unwrap();
        let crest = Surface::Torus {
            axis: Axis {
                through: v3(0.0, 0.0, 9.0),
                direction: Direction::Z,
            },
            ring_radius: 19.0,
            tube_radius: 1.0,
            hollow: false,
        };
        let bent = t.faces().iter().map(|f| f.surface());
        let bent: Vec<_> = bent
            .filter(|s| matches!(s, Surface::Torus { .. }))
            .collect();
        assert!(bent.iter().all(|&s| s == crest), "{bent:?}");
        assert_eq!(kinds(&t), [2, 2, 0, 0, bent.len()]);
    }
}

#[test]
fn two_cones_with_a_bar_across_them_are_found() {
    let half = cone(8.0, 9.5, 4.0, RoundOptions::default()).unwrap();
    let up = cone(
        9.5,
        8.0,
        4.0,
        RoundOptions {
            at: v3(0.0, 0.0, 4.0),
            ..RoundOptions::default()
        },
    )
    .unwrap();
    let corner = BoxPosition::Corner(v3(-3.0, -20.0, 0.0));
    let bar = block(v3(6.0, 20.0, 8.0), corner).unwrap();
    let part = half.union(&up).unwrap().union(&bar).unwrap();
    let wanted = kinds(&part.topology().unwrap());
    assert_eq!(wanted[2], 2);
    assert_eq!(kinds(&stored(&part).topology().unwrap()), wanted);
}

#[test]
fn the_inner_side_of_a_ring_is_found_where_its_two_curves_run_against_each_other() {
    let options = RingOptions {
        tolerance: Tolerance::new(0.0035, 4.0).unwrap(),
        ..RingOptions::default()
    };
    let ring = torus(28.0, 10.0, options).unwrap();
    let core = cylinder(28.0, 6.6, RoundOptions::default()).unwrap();
    let mouth = stored(&ring.intersect(&core).unwrap());
    let found = mouth.find_surfaces(None).unwrap();
    let rings: Vec<_> = found
        .iter()
        .filter_map(|f| match f.surface {
            Surface::Torus {
                ring_radius,
                tube_radius,
                ..
            } => Some((f.sureness, ring_radius, tube_radius)),
            _ => None,
        })
        .collect();
    let [(sureness, ring_radius, tube_radius)] = rings.as_slice() else {
        panic!("{rings:?}");
    };
    assert_eq!(*sureness, Sureness::Sure);
    assert_near(*ring_radius, 28.0, 1e-4);
    assert_near(*tube_radius, 10.0, 1e-4);
}

#[test]
fn the_search_ends_with_the_budget() {
    let read = stored(&rod(3.0, 8.0, ORIGIN, Direction::Z));
    let over = ShapeErrorKind::OverBudget(Limit::Stopped);
    let stopped = Budget {
        stop: Some(Arc::new(AtomicBool::new(true))),
        ..Budget::default()
    };
    let mut seen = Vec::new();
    let ran = stopped.run(|| {
        seen.push(read.find_surfaces(None).unwrap_err().kind);
        seen.push(read.with_surfaces_found(None).unwrap_err().kind);
    });
    assert_eq!(ran, Err(Limit::Stopped));
    assert_eq!(seen, [over, over]);
    // a place on the rod asks for the surfaces of the file too
    let mut laid = None;
    let place = v3(3.0, 0.0, 0.0);
    let ran = stopped.run(|| laid = read.skin_at(place, Direction::Z).err());
    assert_eq!(ran, Err(Limit::Stopped));
    assert_eq!(laid.unwrap().kind, SkinErrorKind::Shape(over));
}
