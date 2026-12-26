use std::f64::consts::PI;

use super::foot::polar;
use super::*;
use crate::profile::Profile;
use crate::solid::Solid;
use crate::tolerance::Tolerance;
use crate::trig::{atan2, hypot};

const TWENTY: f64 = 20.0 * PI / 180.0;

fn geometry(spec: GearSpec, kind: GearKind) -> GearGeometry {
    GearGeometry::new(spec, kind).unwrap()
}

fn right(degrees: f64) -> Teeth {
    Teeth::Helical {
        degrees,
        hand: GearHand::Right,
    }
}

#[track_caller]
fn assert_near(a: f64, b: f64, slack: f64) {
    assert!((a - b).abs() <= slack, "{a} instead of {b}");
}

/// The area inside a gear outline by the closed formula of the involute, between two circles
fn involute_area(g: &GearGeometry, inner: f64, outer: f64) -> f64 {
    let base = g.base;
    let (end, start) = (acos(base / outer), acos((base / inner).min(1.0)));
    let whole = g.half_tooth + tan(g.angle) - g.angle;
    let at = |roll: f64| whole - (tan(roll) - roll);
    let cubes = tan(end) * tan(end) * tan(end) - tan(start) * tan(start) * tan(start);
    let tooth = at(end) * outer * outer - at(start) * inner * inner + base * base * cubes / 3.0;
    PI * inner * inner + g.spec.count() * tooth
}

/// The area of an external gear: the closed formula for the involutes, and slices of the exact root
/// curve
fn gear_area(g: &GearGeometry) -> f64 {
    let Foot::Cut(cutter) = g.foot else {
        panic!("{:?}", g.foot)
    };
    let (r, space) = (g.flank_radius(), PI / g.spec.count());
    // the part of the gear below the root curve, for half a space
    let half = space - cutter.foot();
    let (mut below, mut last) = (half * g.root * g.root / 2.0, (g.root, half));
    for k in 1..=4000 {
        let p = cutter.seen(cutter.mark(cutter.last * f64::from(k) / 4000.0).at);
        let next = (p.radius, space - p.angle);
        below += (next.1 - last.1) * (next.0 + last.0) * (next.0 + last.0) / 8.0;
        last = next;
    }
    involute_area(g, r, g.tip) - g.spec.count() * (r * r * last.1 - 2.0 * below)
}

/// The area of the hole in a ring with round corners
fn hole_area(g: &GearGeometry) -> f64 {
    let Foot::Rounded { radius, angle } = g.foot else {
        panic!("{:?}", g.foot)
    };
    let (r, end) = (g.flank_radius(), g.half_angle(g.flank_end));
    // beyond the flanks, triangles from the axis to the center of each rounding and a slice of its
    // circle
    let center = g.root - radius;
    let from = polar(r, end) - polar(center, angle);
    let slice = radius * radius * (atan2(from.y, from.x) - angle) / 2.0;
    let triangle = center * r * sin(end - angle) / 2.0;
    let corner = slice + triangle + g.root * g.root * angle / 2.0 - r * r * end / 2.0;
    involute_area(g, g.tip, r) + 2.0 * g.spec.count() * corner
}

/// How much more or less volume than the exact gear a mesh may have for its facets
fn slack(s: &Solid) -> f64 {
    0.01 * s.area()
}

#[test]
fn flanks_follow_a_string_that_unwinds_from_the_base_circle() {
    assert_near(involute(TWENTY), 0.014_904_383_867_3, 1e-12);
    for (kind, teeth) in [
        (GearKind::External, 24),
        (GearKind::External, 60),
        (GearKind::Internal, 24),
        (GearKind::Internal, 60),
    ] {
        let g = geometry(GearSpec::new(teeth, 2.0), kind);
        let flank = g.flank(Tolerance::STANDARD).unwrap();
        assert!(flank.len() >= 4);
        let (start, is_ring) = (g.flank_radius(), kind == GearKind::Internal);
        for p in &flank {
            if !is_ring && p.radius < start - 1e-9 || is_ring && p.radius > start + 1e-9 {
                continue;
            }
            // the string leaves the circle at the tangent of the pressure angle, a turn of the
            // involute behind
            let far = p.radius / g.base;
            let wound = (far * far - 1.0).max(0.0).sqrt();
            let off = (g.half_angle(0.0) - (wound - atan(wound)) - p.angle) * p.radius;
            // the corners of a ring are outside the tooth-shaped space, so that its facets do not
            // cut into it
            let allowed = if is_ring { -0.02..1e-12 } else { -1e-12..1e-12 };
            assert!(allowed.contains(&off), "{kind:?} {teeth}: {off}");
        }
        let last = flank[flank.len() - 1].radius;
        assert_near(last, g.tip.max(g.root), 1e-12);
    }
}

#[test]
fn gears_have_the_volume_of_the_involute_formula() {
    for (teeth, shift) in [
        (24, 0.0),
        (12, 0.0),
        (12, 0.3),
        (41, 0.0),
        (200, 0.0),
        (60, -0.4),
        (106, 0.0),
    ] {
        let spec = GearSpec {
            shift,
            ..GearSpec::new(teeth, 2.0)
        };
        let gear = external_gear(spec, 5.0, ExternalGearOptions::default()).unwrap();
        let (s, exact) = (&gear.solid, 5.0 * gear_area(&gear.geometry));
        // the facets only take material away
        assert!(s.volume() < exact && s.volume() > exact - slack(s));
        assert!(s.self_crossing().unwrap().is_none() && s.euler() == 2);
        assert_near(s.bounds().high.x, spec.count() + 2.0 + 2.0 * shift, 0.01);
    }
}

#[test]
fn a_finer_tolerance_comes_closer_to_the_involute() {
    let spec = GearSpec {
        shift: 0.3,
        ..GearSpec::new(12, 2.0)
    };
    let options = ExternalGearOptions {
        bore: Some(6.0),
        tolerance: Tolerance::new(0.0002, 1.0).unwrap(),
    };
    let fine = external_gear(spec, 5.0, options).unwrap();
    let exact = 5.0 * (gear_area(&fine.geometry) - 9.0 * PI);
    assert_near(fine.solid.volume() / exact, 1.0, 5e-5);
    assert_eq!(fine.solid.euler(), 0);
}

#[test]
fn rings_have_the_volume_of_the_involute_formula() {
    for (teeth, shift) in [(39, 0.0), (40, 0.2), (60, 0.0)] {
        let spec = GearSpec {
            shift,
            ..GearSpec::new(teeth, 2.0)
        };
        let options = InternalGearOptions {
            wall: Some(5.0),
            ..InternalGearOptions::default()
        };
        let ring = internal_gear(spec, 4.0, options).unwrap();
        let (s, outside) = (&ring.solid, spec.count() + 5.0);
        let exact = 4.0 * (PI * outside * outside - hole_area(&ring.geometry));
        assert_near(s.volume(), exact, slack(s));
        assert!(s.self_crossing().unwrap().is_none() && s.euler() == 0);
    }
}

#[test]
fn leaning_teeth_keep_their_volume_and_wind_by_the_lead() {
    let tolerance = Tolerance::new(0.002, 4.0).unwrap();
    for (lean, height) in [
        (right(25.0), 12.0),
        (right(25.0).mirrored(), 12.0),
        (
            Teeth::Herringbone {
                degrees: 35.0,
                hand: GearHand::Right,
            },
            6.0,
        ),
    ] {
        let spec = GearSpec {
            lean,
            ..GearSpec::new(18, 1.5)
        };
        let options = ExternalGearOptions {
            bore: Some(6.0),
            tolerance,
        };
        let gear = external_gear(spec, 12.0, options).unwrap();
        let (g, s) = (&gear.geometry, &gear.solid);
        let area = gear_area(g) - 9.0 * PI;
        assert_near(s.volume(), 12.0 * area, 0.002 * s.area());
        assert!(s.self_crossing().unwrap().is_none() && s.euler() == 0);
        // on the way up, the tooth on the x axis moves along a helix that is tan(lean) steep at the
        // pitch circle
        let turn = tan(g.helix) * height / g.pitch;
        assert_eq!(g.helix > 0.0, turn > 0.0);
        let nearest = s
            .points()
            .iter()
            .filter(|p| (p.z - height).abs() < 1e-9 && (hypot(p.x, p.y) - g.tip).abs() < 1e-6)
            .map(|p| (atan2(p.y, p.x) - turn).abs())
            .fold(9.0, f64::min);
        assert!(nearest <= g.half_angle(g.flank_end) + 1e-6, "{nearest}");
    }
}

#[test]
fn both_ways_to_measure_a_leaning_tooth_describe_the_same_gear() {
    let (slant, lean) = (cos(radians(30.0)), right(30.0));
    let square = GearSpec {
        lean,
        ..GearSpec::new(20, 2.0)
    };
    // the same teeth are lower and less deep in the larger module across the axis
    let across = GearSpec {
        plane: ToothPlane::Transverse,
        module: 2.0 / slant,
        pressure_angle: atan(tan(TWENTY) / slant) * 180.0 / PI,
        tip_cut: 1.0 - slant,
        clearance: 1.25 * slant - 1.0,
        ..square
    };
    let (a, b) = (
        geometry(square, GearKind::External),
        geometry(across, GearKind::External),
    );
    for (x, y) in [
        (a.pitch, b.pitch),
        (a.base, b.base),
        (a.tip, b.tip),
        (a.root, b.root),
        // they lean over the same number of teeth
        (a.overlap(6.0), b.overlap(6.0)),
        (a.overlap(6.0), 6.0 * 0.5 / (2.0 * PI)),
    ] {
        assert_near(x, y, 1e-9);
    }
    assert_near(a.half_tooth, b.half_tooth, 1e-12);
    assert_near(a.angle, b.angle, 1e-12);
    // with all sizes in one module, the teeth across the axis are taller, which `tip_cut` cannot ask
    // for
    let tall = GearSpec {
        tip_cut: 0.0,
        clearance: 0.25,
        ..across
    };
    let tall = external_gear(tall, 6.0, ExternalGearOptions::default()).unwrap();
    let g = &tall.geometry;
    assert_near(g.tip - g.root, 2.25 * 2.0 / slant, 1e-9);
    assert_near(tall.solid.bounds().high.x, g.tip, 0.01);
    assert!(tall.solid.self_crossing().unwrap().is_none() && tall.solid.euler() == 2);
}

/// The outline as facets, or why there is no such gear, if that is one of the reasons that shapes of
/// teeth have
fn outline_of(
    spec: GearSpec,
    kind: GearKind,
    tolerance: Tolerance,
) -> Option<(GearGeometry, Vec<crate::vector::V2>)> {
    let g = match GearGeometry::new(spec, kind) {
        Ok(g) => g,
        Err(
            GearError::NoFlank
            | GearError::PointedTooth
            | GearError::ClosedRoot
            | GearError::CutOffTooth,
        ) => return None,
        Err(e) => panic!("{spec:?}: {e}"),
    };
    let profile = Profile::new(g.outline(tolerance).unwrap()).unwrap();
    let region = profile.region(tolerance).unwrap();
    Some((g, region.loops()[0].clone()))
}

#[test]
fn every_accepted_gear_has_an_outline_between_its_two_circles() {
    let coarse = Tolerance::new(0.05, 20.0).unwrap();
    let mut made = 0;
    for kind in [GearKind::External, GearKind::Internal] {
        for teeth in [5, 9, 24, 70] {
            for pressure_angle in [14.5, 20.0, 22.5, 25.0, 28.0] {
                for clearance in [0.0, 1e-6, 0.1, 0.25, 0.4] {
                    for tip_cut in [0.0, 0.5, 1.2, 1.6, 1.9] {
                        for shift in [-0.4, 0.0, 0.3] {
                            let spec = GearSpec {
                                pressure_angle,
                                clearance,
                                tip_cut,
                                shift,
                                ..GearSpec::new(teeth, 2.0)
                            };
                            let Some((g, points)) = outline_of(spec, kind, coarse) else {
                                continue;
                            };
                            let (inner, outer) = (g.tip.min(g.root), g.tip.max(g.root));
                            let mut last = points[points.len() - 1];
                            for p in points {
                                assert!((p - last).len() > SPECK / 2.0, "{spec:?}");
                                let far = p.len();
                                assert!(far > inner - 1e-6 && far < outer / cos(0.2), "{spec:?}");
                                last = p;
                            }
                            made += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(made > 1000, "{made}");
}

#[test]
fn gears_with_hollow_feet_have_an_outline_between_their_circles() {
    let mut made = 0;
    for teeth in [5, 9, 17, 40, 150] {
        for pressure_angle in [14.5, 20.0, 25.0] {
            for clearance in [0.0, 0.1, 0.25] {
                for shift in [-0.3, 0.0, 0.3] {
                    for foot_relief in [1e-6, 0.02, 0.1, 0.3, 0.5, 0.8] {
                        let spec = GearSpec {
                            pressure_angle,
                            clearance,
                            shift,
                            foot_relief,
                            ..GearSpec::new(teeth, 2.0)
                        };
                        let kind = GearKind::External;
                        let Some((g, points)) = outline_of(spec, kind, Tolerance::STANDARD) else {
                            continue;
                        };
                        let plain = GearSpec {
                            foot_relief: 0.0,
                            ..spec
                        };
                        assert_eq!(g.undercut(), geometry(plain, kind).undercut());
                        assert!(g.flank_radius() > g.root - 1e-9);
                        for p in points {
                            let far = p.len();
                            assert!(far > g.root - 0.011 && far < g.tip + 1e-6, "{spec:?}");
                        }
                        made += 1;
                    }
                }
            }
        }
    }
    assert!(made > 400, "{made}");
}

#[test]
fn the_hollow_of_a_foot_ends_at_the_root_circle() {
    let spec = GearSpec {
        foot_relief: 0.3,
        ..GearSpec::new(15, 1.25)
    };
    let (g, points) = outline_of(spec, GearKind::External, Tolerance::STANDARD).unwrap();
    let least = points.iter().map(|p| p.len()).fold(f64::INFINITY, f64::min);
    // 15 x 1.25 / 2 less 1.25 modules, and a facet of the root
    assert_near(g.root, 7.8125, 1e-12);
    assert!(least > 7.8 && least <= 7.8125 + 1e-9);
    // a rack that goes far below the root of a large gear leaves the involute down to the root
    // circle
    let deep = GearSpec {
        clearance: 0.0,
        foot_relief: 0.6,
        ..GearSpec::new(80, 1.0)
    };
    let made = external_gear(deep, 2.0, ExternalGearOptions::default()).unwrap();
    assert_near(made.geometry.flank_radius(), 39.0, 1e-9);
    assert_eq!(made.solid.euler(), 2);
}

#[test]
fn both_halves_of_a_herringbone_tooth_touch_at_the_same_time() {
    let mesh = |lean: Teeth, thickness: f64| {
        let spec = GearSpec {
            lean,
            ..GearSpec::new(20, 1.5)
        };
        let other = GearSpec {
            teeth: 31,
            lean: lean.mirrored(),
            ..spec
        };
        let [a, b] = [spec, other].map(|s| geometry(s, GearKind::External));
        mesh_gears(&a, &b, thickness).unwrap().contact
    };
    let arrow = Teeth::Herringbone {
        degrees: 30.0,
        hand: GearHand::Right,
    };
    // one half of 6 mm adds 6 sin 30 / (1.5 pi) to the contact of a thin gear
    assert_near(mesh(arrow, 12.0), mesh(arrow, 1e-9) + 2.0 / PI, 1e-6);
    assert_near(mesh(arrow, 12.0), 1.96616, 1e-5);
    assert_near(mesh(right(30.0), 12.0), 2.60278, 1e-5);
    // the contact with the ring follows the same rule
    let train = |lean, thickness| {
        let train = PlanetarySpec {
            lean,
            ..PlanetarySpec::new(1.5, 15, 12, 3)
        };
        let made = planetary_gear(PlanetaryGearOptions::new(train, thickness)).unwrap();
        [made.sun_contact, made.ring_contact]
    };
    let (whole, half) = (train(arrow, 12.0), train(right(30.0), 6.0));
    assert_near(whole[0], half[0], 1e-12);
    assert_near(whole[1], half[1], 1e-12);
}
