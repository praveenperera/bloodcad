//! Files of gears from 1 to 400 mm, checked by the judge that shares no code with the kernel

use bloodcad_check::{Limits, read_bytes};
use bloodcad_kernel::{
    BevelSpec, ExternalGearOptions, FileMesh, GearGeometry, GearHand, GearKind, GearSpec,
    GenevaSpec, GivesWay, InternalGearOptions, PlanetaryGearOptions, PlanetarySetSpec,
    PlanetarySpec, RackSpec, Solid, Teeth, Tolerance, ToothPlane, WormSizes, WormSpec, bevel_gears,
    external_gear, gear_rack, geneva_drive, internal_gear, planetary_gear,
    print_in_place_planetary, worm_drive,
};
use rayon::prelude::*;

/// Fails if a slicer would dislike the file of a solid, or if it does not lie on the bed
#[track_caller]
fn assert_clean(what: &str, s: &Solid) {
    assert!(s.bounds().low.z.abs() < 1e-4, "{what} is off the bed");
    let file = FileMesh::new([s]).unwrap_or_else(|e| panic!("{what}: {e}"));
    let read = read_bytes(&file.to_stl(), "gear.stl", &Limits::USUAL).unwrap();
    let report = read[0].mesh.report();
    assert!(report.is_clean(), "{what}: {report:?}");
    assert_eq!(s.shell_count(), 1, "{what}");
}

/// A module that gives a gear the outer diameter `size`
fn module_for(teeth: usize, size: f64) -> f64 {
    size / (teeth as f64 + 2.0)
}

fn helical(degrees: f64, hand: GearHand) -> Teeth {
    Teeth::Helical { degrees, hand }
}

fn arrow(degrees: f64) -> Teeth {
    Teeth::Herringbone {
        degrees,
        hand: GearHand::Right,
    }
}

fn leans() -> [Teeth; 4] {
    [
        Teeth::Straight,
        helical(15.0, GearHand::Right),
        helical(45.0, GearHand::Left),
        arrow(30.0),
    ]
}

/// Facets that suit a gear of this size
fn facets(size: f64, coarsest: f64) -> Tolerance {
    Tolerance::new((size / 2000.0).min(coarsest), 12.0).unwrap()
}

/// Facets that suit a tooth of this module
fn tooth_facets(module: f64) -> Tolerance {
    Tolerance::new((module / 100.0).min(0.05), 12.0).unwrap()
}

#[test]
fn gears_from_1_to_400_mm_make_clean_files() {
    let sizes = [(1.0, 0), (3.0, 1), (12.0, 2), (60.0, 0), (400.0, 1)];
    sizes.into_par_iter().for_each(|(size, turn)| {
        leans().into_par_iter().enumerate().for_each(|(i, lean)| {
            let teeth = [5, 17, 48][(turn + i) % 3];
            let spec = GearSpec {
                lean,
                ..GearSpec::new(teeth, module_for(teeth, size))
            };
            let options = ExternalGearOptions {
                bore: None,
                tolerance: facets(size, 0.02),
            };
            let gear = external_gear(spec, size / 5.0, options).unwrap();
            assert_clean(&format!("{size} mm, {teeth} teeth, {lean:?}"), &gear.solid);
        });
    });
}

#[test]
fn gears_and_rings_with_sizes_across_the_axis_make_clean_files() {
    let sizes = [(3.0, 0.5, 45.0), (40.0, 5.0, 60.0), (400.0, 20.0, 45.0)];
    sizes
        .into_par_iter()
        .for_each(|(size, thickness, degrees)| {
            let spec = GearSpec {
                plane: ToothPlane::Transverse,
                lean: helical(degrees, GearHand::Right),
                ..GearSpec::new(17, module_for(17, size))
            };
            let tolerance = facets(size, 0.05);
            let options = ExternalGearOptions {
                bore: None,
                tolerance,
            };
            let gear = external_gear(spec, thickness, options).unwrap();
            assert_clean(&format!("a gear of {size} mm"), &gear.solid);
            let options = InternalGearOptions {
                wall: None,
                tolerance,
            };
            let ring = internal_gear(spec, thickness, options).unwrap();
            assert_clean(&format!("a ring of {size} mm"), &ring.solid);
        });
}

#[test]
fn walls_of_0_4_mm_behind_the_teeth_make_clean_files() {
    [3.0, 30.0, 390.0].into_par_iter().for_each(|size| {
        leans().into_par_iter().enumerate().for_each(|(i, lean)| {
            let teeth = if i % 2 == 0 { 24 } else { 37 };
            let spec = GearSpec {
                lean,
                ..GearSpec::new(teeth, module_for(teeth, size))
            };
            let tolerance = facets(size, 0.05);
            let what = format!("{size} mm, {teeth} teeth, {lean:?}");
            let inside = GearGeometry::new(spec, GearKind::Internal).unwrap();
            let options = InternalGearOptions {
                wall: Some(inside.root_radius() - inside.pitch_radius() + 0.4),
                tolerance,
            };
            let ring = internal_gear(spec, size / 6.0, options).unwrap();
            assert_clean(&format!("ring, {what}"), &ring.solid);
            let outside = GearGeometry::new(spec, GearKind::External).unwrap();
            let options = ExternalGearOptions {
                bore: Some(2.0 * outside.root_radius() - 0.8),
                tolerance,
            };
            let gear = external_gear(spec, size / 6.0, options).unwrap();
            assert_clean(&format!("gear, {what}"), &gear.solid);
        });
    });
}

#[test]
fn racks_from_1_to_400_mm_make_clean_files() {
    for (teeth, module) in [(2, 0.2), (11, 1.0), (32, 4.0)] {
        for lean in leans() {
            let spec = RackSpec {
                lean,
                body: Some(0.4),
                ..RackSpec::new(teeth, module)
            };
            let rack = gear_rack(spec, 4.0 * module).unwrap();
            assert_clean(&format!("module {module}, {lean:?}"), &rack.solid);
        }
    }
}

#[test]
fn bevel_gears_make_clean_files() {
    let pairs = [
        (5, 5, 90.0),
        (17, 24, 45.0),
        (12, 40, 90.0),
        (20, 25, 130.0),
    ];
    [0.3, 2.0, 9.0].into_par_iter().for_each(|module| {
        pairs
            .into_par_iter()
            .for_each(|(teeth, mate_teeth, shaft_angle)| {
                for base in [0.0, 0.8] {
                    let face = 3.0 * module * (teeth as f64 / 10.0).min(1.0);
                    let spec = BevelSpec {
                        shaft_angle,
                        base: Some(base),
                        tolerance: tooth_facets(module),
                        ..BevelSpec::new(teeth, mate_teeth, module, face)
                    };
                    let d = bevel_gears(spec).unwrap().drive;
                    let what = format!("module {module}, {teeth} to {mate_teeth}, base {base}");
                    assert_clean(&what, &d.first);
                    assert_clean(&what, &d.second);
                }
            });
    });
}

#[test]
fn step_drives_from_24_to_400_mm_make_clean_files() {
    let sizes = [
        (3, 24.0, 2.8, None),
        (4, 30.0, 5.0, Some(6.0)),
        (5, 60.0, 8.0, None),
        (8, 120.0, 10.0, Some(40.0)),
        (12, 400.0, 30.0, None),
        (24, 400.0, 10.0, None),
    ];
    sizes
        .into_par_iter()
        .for_each(|(steps, distance, pin, arm_width)| {
            let g = geneva_drive(GenevaSpec {
                arm_width,
                wall: 1.6,
                gap: 0.2,
                wheel_bore: Some(1.2),
                ..GenevaSpec::new(steps, distance, pin)
            })
            .unwrap();
            assert_clean(&format!("crank for {steps} steps"), &g.crank);
            assert_clean(&format!("wheel for {steps} steps"), &g.wheel);
        });
}

#[test]
fn worms_from_4_to_200_mm_make_clean_files_whole_and_in_halves() {
    use ToothPlane::{Normal, Transverse};
    let (right, left) = (GearHand::Right, GearHand::Left);
    let mut all = Vec::new();
    for (module, diameter) in [(0.4, 4.0), (1.5, 20.0), (12.0, 200.0)] {
        for (starts, hand) in [(1, right), (2, left), (4, right)] {
            all.push((module, diameter, starts, hand, Normal));
        }
    }
    all.extend([
        (1.5, 20.0, 1, left, Transverse),
        (1.5, 20.0, 4, right, Transverse),
    ]);
    all.into_par_iter()
        .for_each(|(module, worm_diameter, starts, hand, plane)| {
            let sizes = WormSizes {
                worm_diameter,
                worm_length: 1.5 * worm_diameter,
                wheel_thickness: 4.0 * module,
            };
            // 0.4 mm are left between the hole and the threads
            let bore = worm_diameter - 2.5 * module - 0.8;
            let bored = |bore| {
                worm_drive(WormSpec {
                    starts,
                    hand,
                    plane,
                    worm_bore: Some(bore),
                    tolerance: tooth_facets(module),
                    ..WormSpec::new(24, module, sizes)
                })
                .unwrap()
            };
            let what = format!("module {module}, {starts} starts");
            let whole = bored(bore).drive;
            assert_clean(&format!("wheel, {what}"), &whole.first);
            assert_clean(&format!("worm, {what}"), &whole.second);
            for half in bored(0.8 * bore).worm_halves().unwrap() {
                assert_clean(&format!("half, {what}"), &half);
            }
        });
}

#[test]
fn planetary_sets_that_print_in_place_make_clean_files() {
    let sizes = [(1.0, 5.0, 0.2), (5.0, 20.0, 0.4)];
    sizes.into_par_iter().for_each(|(module, thickness, gap)| {
        for (sun, planet, planets, degrees) in [(9, 9, 3, 20.0), (12, 18, 4, 45.0)] {
            let train = PlanetarySpec {
                lean: arrow(degrees),
                ..PlanetarySpec::new(module, sun, planet, planets)
            };
            let set = print_in_place_planetary(PlanetarySetSpec {
                tolerance: tooth_facets(module),
                ..PlanetarySetSpec::new(train, thickness, gap)
            });
            let gears = set.unwrap().train;
            for gear in [&gears.sun, &gears.planet, &gears.ring] {
                assert_clean(&format!("module {module}, {sun} and {planet}"), &gear.solid);
            }
        }
    });
}

#[test]
fn trains_whose_planets_have_hollow_feet_make_clean_files() {
    let sizes = [(0.5, 3.0), (1.25, 6.0), (4.0, 12.0)];
    sizes.into_par_iter().for_each(|(module, thickness)| {
        for (sun, planet, planets, degrees) in
            [(6, 6, 2, 20.0), (18, 15, 3, 18.0), (24, 48, 3, 45.0)]
        {
            let train = PlanetarySpec {
                plane: ToothPlane::Transverse,
                lean: arrow(degrees).mirrored(),
                ..PlanetarySpec::new(module, sun, planet, planets)
            };
            let gears = planetary_gear(PlanetaryGearOptions {
                backlash: 0.1 * module,
                gives_way: GivesWay::InnerFeet,
                planet_bore: Some(2.0 * module),
                tolerance: tooth_facets(module),
                ..PlanetaryGearOptions::new(train, thickness)
            })
            .unwrap();
            assert!(gears.planet.geometry.spec().foot_relief > 0.0);
            for gear in [&gears.sun, &gears.planet, &gears.ring] {
                assert_clean(&format!("module {module}, {sun} and {planet}"), &gear.solid);
            }
        }
    });
}
