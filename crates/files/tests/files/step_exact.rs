//! STEP files with exact round faces

use std::time::Duration;

use feruscad_files::{
    CurvedFaces, PartName, RoundFaces, StepChild, StepFile, StepForm, StepGroup, StepPart,
    StepWriteError, read_step, write_step,
};
use feruscad_kernel::trig::{acos, atan2, sin_cos_degrees};
use feruscad_kernel::{
    Affine, BoxPosition, Budget, Color, Direction, FaceNumber, Id, Limit, Loop, ORIGIN, Painted,
    Placement, Profile, RingOptions, RoundOptions, Solid, Surface, Table, Tolerance, Triangle, V3,
    block, cone, cylinder, extrude, sphere, torus, v2, v3,
};

use super::support::{assert_near, plate, rod, stood};

fn try_written(shape: &Painted, round: RoundFaces) -> Result<StepFile, StepWriteError> {
    let name = PartName::default();
    let part = StepPart {
        name: name.clone(),
        shape,
        places: vec![Placement::STILL],
    };
    let children = vec![StepChild::Part(part)];
    write_step(&StepGroup { name, children }, round)
}

fn written(shape: &Painted) -> StepFile {
    try_written(shape, RoundFaces::Exact).unwrap()
}

/// The solid that a file makes, with facets fine enough to compare sizes
fn read(file: &StepFile) -> Solid {
    let fine = Tolerance::new(1e-3, 1.5).unwrap();
    let model = read_step(file.text().as_bytes(), fine).unwrap();
    assert_eq!(model.bodies.len(), 1);
    model.bodies[0].solid().unwrap().clone()
}

/// The round faces with their sizes, in order
fn rounds(s: &Solid) -> Vec<String> {
    let numbers: Table<FaceNumber, ()> = Table::filled(s.face_count(), ());
    let side = |hollow: bool| if hollow { "inner" } else { "outer" };
    let mut out: Vec<String> = numbers
        .ids()
        .filter_map(|f| match s.surface(f)? {
            Surface::Cylinder { radius, hollow, .. } => {
                Some(format!("{} cylinder {radius:.6}", side(hollow)))
            }
            Surface::Cone {
                degrees, hollow, ..
            } => Some(format!("{} cone {degrees:.6}", side(hollow))),
            Surface::Sphere { radius, hollow, .. } => {
                Some(format!("{} ball {radius:.6}", side(hollow)))
            }
            Surface::Torus {
                ring_radius,
                tube_radius,
                hollow,
                ..
            } => Some(format!(
                "{} ring {ring_radius:.6} {tube_radius:.6}",
                side(hollow)
            )),
            _ => None,
        })
        .collect();
    out.sort();
    out
}

/// What a file has to hold: its round faces, all faces, and the exact volume in mm³
#[track_caller]
fn check(made: &Solid, wanted: &[&str], faces: usize, volume: f64) -> StepFile {
    let file = written(&made.painted());
    let exact = CurvedFaces {
        exact: wanted.len(),
        facets: 0,
    };
    assert_eq!((file.curved, file.faces), (exact, faces));
    assert_eq!(file.form, StepForm::Edges);
    assert!(file.off <= 1e-7, "{}", file.off);
    let back = read(&file);
    assert_eq!(rounds(&back), wanted);
    assert_near(
        back.volume_props().volume,
        volume,
        3e-4 * volume.min(2000.0),
    );
    assert_eq!(back.shell_count(), made.shell_count());
    assert_eq!(back.euler(), made.euler());
    let (new, old) = (back.bounds(), made.bounds());
    // the facets of the part lie up to 0.02 mm under its round faces
    let gap = new
        .low
        .distance_to(old.low)
        .max(new.high.distance_to(old.high));
    assert!(gap < 0.04, "{gap}");
    file
}

const PI: f64 = std::f64::consts::PI;

fn ball(radius: f64, at: V3) -> Solid {
    let options = RingOptions {
        at,
        ..RingOptions::default()
    };
    sphere(radius, options).unwrap()
}

fn funnel(low: f64, high: f64, height: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cone(low, high, height, options).unwrap()
}

fn lying(radius: f64, length: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        axis: Direction::X,
        ..RoundOptions::default()
    };
    cylinder(radius, length, options).unwrap()
}

#[test]
fn a_rod_is_one_cylinder_with_the_radius_of_the_model() {
    let file = check(
        &rod(5.0, 20.0, ORIGIN),
        &["outer cylinder 5.000000"],
        3,
        500.0 * PI,
    );
    // Open CASCADE measures 1570.796327 mm³ on this file
    for (kind, count) in [
        ("=CYLINDRICAL_SURFACE('',#", 1),
        ("=CIRCLE('',#", 2),
        ("=PLANE(", 2),
        ("=ADVANCED_FACE(", 3),
        ("=VERTEX_POINT(", 2),
        ("('solids')", 1),
        ("flat faces", 0),
    ] {
        assert_eq!(file.text().matches(kind).count(), count, "{kind}");
    }
}

#[test]
fn a_hole_with_a_counterbore_and_one_with_a_countersink() {
    let bored = plate(40.0, 30.0, 10.0)
        .cut(&rod(3.0, 20.0, v3(10.0, 10.0, -5.0)))
        .and_then(|s| s.cut(&rod(5.0, 20.0, v3(10.0, 10.0, 6.0))))
        .unwrap();
    let wanted = ["inner cylinder 3.000000", "inner cylinder 5.000000"];
    check(&bored, &wanted, 9, 12000.0 - PI * (9.0 * 6.0 + 25.0 * 4.0));
    let sunk = plate(40.0, 30.0, 10.0)
        .cut(&rod(2.0, 20.0, v3(10.0, 10.0, -5.0)))
        .and_then(|s| s.cut(&funnel(0.0, 6.0, 6.0, v3(10.0, 10.0, 5.0))))
        .unwrap();
    // the cone starts at the hole at a height of 7 mm and has a radius of 5 mm at the top
    let volume = 12000.0 - PI * (4.0 * 7.0 + (125.0 - 8.0) / 3.0);
    let wanted = ["inner cone 45.000000", "inner cylinder 2.000000"];
    check(&sunk, &wanted, 8, volume);
}

#[test]
fn cuts_leave_straight_lines_ellipses_and_hyperbolas() {
    // a flat along a shaft
    let flat = rod(5.0, 20.0, ORIGIN)
        .cut(&stood(10.0, 20.0, 30.0, v3(3.0, -10.0, 5.0)))
        .unwrap();
    // the part of a circle beyond 3 of 5 mm
    let segment = 25.0 * acos(0.6) - 12.0;
    let volume = 500.0 * PI - 15.0 * segment;
    check(&flat, &["outer cylinder 5.000000"], 5, volume);
    // a slanted end
    let turned = block(v3(40.0, 40.0, 40.0), BoxPosition::Center(ORIGIN))
        .and_then(|s| s.moved(Affine::turn_x(25.0)))
        .unwrap();
    let slant = rod(5.0, 40.0, ORIGIN).cut(&turned).unwrap();
    // its middle is where the turned top of the block crosses the axis
    let volume = 25.0 * PI * (40.0 - 20.0 / sin_cos_degrees(25.0).1);
    let file = check(&slant, &["outer cylinder 5.000000"], 3, volume);
    assert_eq!(file.text().matches("=ELLIPSE(").count(), 1);
    // the chamfer of a nut
    let hexagon = Loop::polysides(10.0, 6, 0.0)
        .and_then(Profile::new)
        .unwrap();
    let nut = extrude(&hexagon, 8.0, Tolerance::STANDARD)
        .and_then(|s| s.intersect(&funnel(18.0, 0.0, 18.0, v3(0.0, 0.0, -1.0))))
        .unwrap();
    let file = written(&nut.painted());
    let exact = CurvedFaces {
        exact: 6,
        facets: 0,
    };
    assert_eq!((file.curved, file.faces), (exact, 14));
    assert_eq!(file.text().matches("=HYPERBOLA(").count(), 12);
    // Open CASCADE measures 2074.6323 mm³
    assert_near(read(&file).volume_props().volume, 2074.6323, 0.01);
}

#[test]
fn balls_and_rings_are_whole_or_cut() {
    let whole = ball(5.0, ORIGIN);
    let file = check(&whole, &["outer ball 5.000000"], 1, 500.0 * PI / 3.0);
    assert_eq!(file.text().matches("=VERTEX_LOOP(").count(), 1);
    let ring = torus(10.0, 3.0, RingOptions::default()).unwrap();
    let volume = 180.0 * PI * PI;
    check(&ring, &["outer ring 10.000000 3.000000"], 1, volume);
    let half = ring
        .cut(&stood(40.0, 40.0, 40.0, v3(0.0, -20.0, -20.0)))
        .unwrap();
    check(&half, &["outer ring 10.000000 3.000000"], 3, volume / 2.0);
    // a hollow that nothing opens
    let bubble = plate(40.0, 30.0, 10.0)
        .cut(&ball(3.0, v3(10.0, 10.0, 5.0)))
        .unwrap();
    let file = check(&bubble, &["inner ball 3.000000"], 7, 12000.0 - 36.0 * PI);
    assert_eq!(file.text().matches("=BREP_WITH_VOIDS(").count(), 1);
    let tip = funnel(5.0, 0.0, 10.0, ORIGIN);
    let slope = format!("outer cone {:.6}", atan2(0.5, 1.0).to_degrees());
    check(&tip, &[&slope], 2, 250.0 * PI / 3.0);
}

#[test]
fn holes_that_cross_get_a_shared_curve() {
    let shaft = rod(5.0, 30.0, v3(0.0, 0.0, -15.0));
    let crossed = shaft.cut(&lying(3.0, 30.0, v3(-15.0, 0.0, 0.0))).unwrap();
    // the common volume of two cylinders of 3 and 5 mm, from the integral of their widths. Open
    // CASCADE measures 2086.8242 mm³ on this file
    let wanted = ["inner cylinder 3.000000", "outer cylinder 5.000000"];
    let file = check(&crossed, &wanted, 4, 2086.8242);
    assert_eq!(
        file.text().matches("=B_SPLINE_CURVE_WITH_KNOTS(").count(),
        2
    );
    // two of one size cross in ellipses, and touch where those meet
    let same = rod(5.0, 30.0, v3(0.0, 0.0, -15.0))
        .union(&lying(5.0, 30.0, v3(-15.0, 0.0, 0.0)))
        .unwrap();
    let file = written(&same.painted());
    assert_eq!(file.curved.facets, 0);
    assert_eq!(file.text().matches("=B_SPLINE_CURVE").count(), 0);
    // two cylinders less what they share, which is two thirds of a cube around it
    let volume = 1500.0 * PI - 16.0 * 125.0 / 3.0;
    assert_near(read(&file).volume_props().volume, volume, 0.6);
}

#[test]
fn round_faces_that_touch_along_a_circle_leave_no_gap_between_facets() {
    let capsule = rod(4.0, 10.0, ORIGIN).union(&ball(4.0, ORIGIN)).unwrap();
    let wanted = ["outer ball 4.000000", "outer cylinder 4.000000"];
    let volume = 160.0 * PI + 128.0 * PI / 3.0;
    check(&capsule, &wanted, 3, volume);
}

#[test]
fn every_corner_of_a_soft_plate_is_a_cylinder() {
    let outline = Loop::soft_rectangle(30.0, 20.0, 4.0, 4.0)
        .and_then(Profile::new)
        .unwrap();
    let soft = extrude(&outline, 5.0, Tolerance::STANDARD).unwrap();
    let volume = 5.0 * (600.0 - 16.0 * (4.0 - PI));
    check(&soft, &["outer cylinder 4.000000"; 4], 10, volume);
}

#[test]
fn a_color_stays_on_its_exact_face() {
    let red = Color {
        red: 255,
        green: 0,
        blue: 0,
    };
    let part = plate(40.0, 30.0, 10.0)
        .cut(&rod(3.0, 20.0, v3(10.0, 10.0, -5.0)))
        .unwrap();
    let in_hole = |s: Option<Surface>| matches!(s, Some(Surface::Cylinder { .. }));
    let numbers = part.face_numbers().numbered();
    let hole: Vec<Triangle> = numbers
        .filter(|(_, f)| in_hole(part.surface(**f)))
        .map(|(t, _)| t)
        .collect();
    let hole = part.choose_faces(&hole).unwrap();
    let shape = part.painted().with_face_color(&hole, red).unwrap();
    let file = written(&shape);
    assert_eq!((file.curved.exact, file.faces), (1, 7));
    // the reader gives a body one color, so this looks up the face that the style is for
    let text = file.text();
    let record = |start: &str| text.lines().find(|l| l.starts_with(start)).unwrap();
    let style = text.lines().find(|l| l.contains("=STYLED_ITEM(")).unwrap();
    let last = |line: &str| {
        let link = line.rsplit('#').next().unwrap();
        link.split([',', ')']).next().unwrap().to_owned()
    };
    let face = record(&format!("#{}=", last(style)));
    assert!(face.contains("=ADVANCED_FACE("), "{face}");
    let surface = record(&format!("#{}=", last(face)));
    assert!(surface.contains("=CYLINDRICAL_SURFACE("), "{surface}");
    assert_eq!(text.matches("=STYLED_ITEM(").count(), 1);
    assert!(text.contains("=COLOUR_RGB('',1.,0.,0.)"));
}

#[test]
fn a_face_beside_one_that_cannot_be_exact_still_is() {
    // a wall over a drawn curve has no formula in a STEP file, and the hole beside it does
    let mut p = feruscad_kernel::Path::start(v2(0.0, 0.0)).unwrap();
    p.line_to(v2(30.0, 0.0)).unwrap();
    p.line_to(v2(30.0, 20.0)).unwrap();
    p.cubic_to(v2(20.0, 30.0), v2(10.0, 10.0), v2(0.0, 20.0))
        .unwrap();
    let outline = p.close().and_then(Profile::new).unwrap();
    let part = extrude(&outline, 5.0, Tolerance::STANDARD)
        .and_then(|s| s.cut(&rod(3.0, 20.0, v3(15.0, 8.0, -5.0))))
        .unwrap();
    let file = written(&part.painted());
    let mixed = CurvedFaces {
        exact: 1,
        facets: 1,
    };
    assert_eq!(file.curved, mixed);
    assert_eq!(rounds(&read(&file)), ["inner cylinder 3.000000"]);
}

#[test]
fn a_part_without_round_faces_is_written_as_with_facets() {
    let part = plate(40.0, 30.0, 10.0)
        .cut(&stood(10.0, 10.0, 20.0, v3(5.0, 5.0, -5.0)))
        .unwrap();
    let shape = part.painted();
    let name = PartName::default;
    let children = vec![StepChild::Part(StepPart {
        name: name(),
        shape: &shape,
        places: vec![Placement::STILL],
    })];
    let group = StepGroup {
        name: name(),
        children,
    };
    let [exact, facets] =
        [RoundFaces::Exact, RoundFaces::Facets].map(|r| write_step(&group, r).unwrap());
    assert_eq!(exact.text(), facets.text());
    assert_eq!(exact.curved, CurvedFaces::default());
}

#[test]
fn an_arc_that_goes_past_the_edge_beside_it_stays_facets() {
    // a slanted side starts at a corner of the round one. Only a little inside of the way that the
    // circle takes there, it lies between the circle and its facet. The solid is fine, and exact
    // edges would cross 0.0015 mm deep
    let part = |inside: f64| {
        let top = v2(
            5.0 - 20.0 * sin_cos_degrees(inside).0,
            20.0 * sin_cos_degrees(inside).1,
        );
        let outline = [v2(-20.0, 0.0), v2(5.0, 0.0), top, v2(-20.0, 20.0)];
        Loop::polygon(&outline)
            .and_then(Profile::new)
            .and_then(|p| extrude(&p, 5.0, Tolerance::STANDARD))
            .and_then(|s| s.cut(&rod(5.0, 20.0, v3(0.0, 0.0, -5.0))))
            .unwrap()
    };
    let curved = |inside: f64| {
        let file = written(&part(inside).painted());
        assert_eq!(read(&file).shell_count(), 1);
        (file.curved.exact, file.curved.facets)
    };
    assert_eq!(curved(-1.4), (1, 0));
    assert_eq!(curved(1.4), (0, 1));
}

#[test]
fn a_file_that_runs_out_of_time_says_so_and_does_not_fall_back_to_facets() {
    let shape = rod(5.0, 10.0, ORIGIN).painted();
    for round in [RoundFaces::Exact, RoundFaces::Facets] {
        let mut found = None;
        let budget = Budget {
            time: Some(Duration::ZERO),
            ..Budget::default()
        };
        let spent = budget.run(|| {
            found = try_written(&shape, round).err();
        });
        assert_eq!(spent, Err(Limit::Time));
        assert_eq!(found, Some(StepWriteError::OverBudget(Limit::Time)));
    }
}

/// Checks smooth exact STEP export and full `read_step` round-trip for parts containing B-splines
#[track_caller]
fn check_smooth_roundtrip(made: &Solid, rel_vol_tol: f64) -> StepFile {
    let file = written(&made.painted());
    assert_eq!(file.form, StepForm::Edges);
    assert!(file.curved.exact > 0, "expected exact curved surfaces");
    assert_eq!(
        file.curved.facets, 0,
        "unexpected faceted curved faces: {:?}, outcomes: {:?}",
        file.curved, file.patch_exports
    );
    assert!(file.off <= 1e-7, "off too large: {}", file.off);
    assert!(
        file.text().contains("B_SPLINE_SURFACE_WITH_KNOTS"),
        "expected B_SPLINE_SURFACE_WITH_KNOTS in STEP output"
    );
    let back = read(&file);
    let made_vol = made.volume_props().volume;
    let back_vol = back.volume_props().volume;
    assert_near(back_vol, made_vol, rel_vol_tol * made_vol);
    assert_eq!(back.shell_count(), made.shell_count());
    assert_eq!(back.euler(), made.euler());
    let (new, old) = (back.bounds(), made.bounds());
    let gap = new
        .low
        .distance_to(old.low)
        .max(new.high.distance_to(old.high));
    assert!(gap < 0.05, "bounds gap {gap}");
    file
}

#[test]
fn compression_spring_exports_exact_bspline_surfaces_and_roundtrips() {
    use feruscad_kernel::{
        CompressionSpec, Hand, SpringEnds, SpringRise, SpringShape, SpringWire, compression_spring,
    };

    for ends in [SpringEnds::Open, SpringEnds::ClosedGround] {
        let spec = CompressionSpec {
            wire: SpringWire::Round(1.2),
            coil: 10.0,
            shape: SpringShape::Even,
            turns: 3.0,
            rise: SpringRise::Length(16.0),
            ends,
            hand: Hand::Right,
            tolerance: Tolerance::STANDARD,
        };
        let spring = compression_spring(&spec).unwrap().solid().unwrap();
        let file = check_smooth_roundtrip(&spring, 1e-2);
        assert!(
            file.text().contains("RATIONAL_B_SPLINE_SURFACE"),
            "round-wire spring should emit rational NURBS tube surfaces for {ends:?}"
        );
    }
}

#[test]
fn threaded_rod_hole_and_ridge_export_exact_cylinders_and_splines() {
    use feruscad_kernel::{
        Hand, RidgeOptions, ThreadOptions, ThreadSize, thread_cutter, thread_ridge, threaded_rod,
    };

    let size = ThreadSize {
        diameter: 8.0,
        pitch: 1.5,
        length: 8.0,
        clearance: 0.2,
    };
    let opts = ThreadOptions {
        hand: Hand::Right,
        lead_in: true,
        ..ThreadOptions::default()
    };

    let bolt = threaded_rod(size, &opts).unwrap();
    let bolt_file = check_smooth_roundtrip(&bolt, 1e-2);
    assert!(bolt_file.text().contains("=CYLINDRICAL_SURFACE("));
    assert!(bolt_file.text().contains("=CONICAL_SURFACE("));

    let cutter = thread_cutter(size, &opts).unwrap();
    let nut_block = block(v3(16.0, 16.0, 8.0), BoxPosition::Center(v3(0.0, 0.0, 4.0))).unwrap();
    let nut = nut_block.cut(&cutter).unwrap();
    let nut_file = check_smooth_roundtrip(&nut, 1e-2);
    assert!(nut_file.text().contains("=CYLINDRICAL_SURFACE("));
    assert!(nut_file.text().contains("=CONICAL_SURFACE("));

    let ridge = thread_ridge(5.0, 2.0, 4.0, &RidgeOptions::default()).unwrap();
    let ridge_file = check_smooth_roundtrip(&ridge, 1e-2);
    assert!(ridge_file.text().contains("=CYLINDRICAL_SURFACE("));
}

#[test]
fn worm_screw_exports_exact_cylinders_and_involute_splines() {
    use feruscad_kernel::{WormSizes, WormSpec, worm_drive};

    let spec = WormSpec::new(
        20,
        1.5,
        WormSizes {
            worm_diameter: 14.0,
            worm_length: 14.0,
            wheel_thickness: 8.0,
        },
    );
    let drive = worm_drive(spec).unwrap();
    let worm_file = check_smooth_roundtrip(&drive.drive.second, 1e-2);
    assert!(worm_file.text().contains("=CYLINDRICAL_SURFACE("));
    let wheel_file = check_smooth_roundtrip(&drive.drive.first, 1e-2);
    assert!(wheel_file.text().contains("=CYLINDRICAL_SURFACE("));
}

#[test]
fn spur_internal_and_helical_gears_export_exact_cylinders_and_flank_splines() {
    use feruscad_kernel::{
        ExternalGearOptions, GearHand, GearSpec, InternalGearOptions, Teeth, external_gear,
        internal_gear,
    };

    let spur_spec = GearSpec::new(12, 1.5);
    let spur = external_gear(
        spur_spec,
        6.0,
        ExternalGearOptions {
            bore: Some(5.0),
            ..ExternalGearOptions::default()
        },
    )
    .unwrap();
    let spur_file = check_smooth_roundtrip(&spur.solid, 1e-2);
    assert!(spur_file.text().contains("=CYLINDRICAL_SURFACE("));

    let ring_spec = GearSpec::new(24, 1.5);
    let ring = internal_gear(
        ring_spec,
        6.0,
        InternalGearOptions {
            wall: Some(4.0),
            ..InternalGearOptions::default()
        },
    )
    .unwrap();
    let ring_file = check_smooth_roundtrip(&ring.solid, 1e-2);
    assert!(ring_file.text().contains("=CYLINDRICAL_SURFACE("));

    let helical_spec = GearSpec {
        lean: Teeth::Helical {
            degrees: 20.0,
            hand: GearHand::Right,
        },
        ..GearSpec::new(12, 1.5)
    };
    let helical = external_gear(
        helical_spec,
        8.0,
        ExternalGearOptions {
            bore: Some(5.0),
            ..ExternalGearOptions::default()
        },
    )
    .unwrap();
    let helical_file = check_smooth_roundtrip(&helical.solid, 1e-2);
    assert!(helical_file.text().contains("=CYLINDRICAL_SURFACE("));
}

#[test]
fn ruled_24_sided_polygon_loft_stays_ruled_with_original_face_numbers() {
    use std::f64::consts::PI;

    use feruscad_kernel::trig::{sin, sin_cos};
    use feruscad_kernel::{END_FACE, FaceNumber, START_FACE, Section, Surface, loft};

    // acceptance test 1: a deliberately polygonal 24-sided ruled loft retains straight walls,
    // original section-then-edge face numbers, and zero B-spline surfaces
    let sides = 24usize;
    let spans = 6usize;
    let sections: Vec<Section> = (0..=spans)
        .map(|i| {
            let z = i as f64 * 2.0;
            let r = 8.0 + 1.5 * sin(i as f64 / spans as f64 * PI);
            let pts: Vec<_> = (0..sides)
                .map(|k| {
                    let (sa, ca) = sin_cos(2.0 * PI * k as f64 / sides as f64);
                    v2(r * ca, r * sa)
                })
                .collect();
            let profile = Profile::new(Loop::polygon(&pts).unwrap()).unwrap();
            Section::at_height(profile, z)
        })
        .collect();
    let solid = loft(&sections, Tolerance::STANDARD).unwrap();
    assert_eq!(solid.face_count(), 2 + spans * sides);
    assert!(matches!(
        solid.surface(START_FACE),
        Some(Surface::Flat { .. })
    ));
    assert!(matches!(
        solid.surface(END_FACE),
        Some(Surface::Flat { .. })
    ));
    for f in 0..solid.face_count() {
        assert!(
            solid.smooth_patch(FaceNumber::new(f)).is_none(),
            "ruled loft face {f} must not gain a spline"
        );
    }
    let file = written(&solid.painted());
    assert!(!file.text().contains("B_SPLINE_SURFACE_WITH_KNOTS"));
    let back = read(&file);
    assert_near(
        back.volume_props().volume,
        solid.volume_props().volume,
        1e-4 * solid.volume_props().volume,
    );
}

#[test]
fn smooth_loft_exports_bsplines_matching_generating_curves() {
    use std::f64::consts::PI;

    use feruscad_kernel::trig::sin;
    use feruscad_kernel::{LoftCourse, LoftOptions, Section, loft_shaped};

    // acceptance test 2: `LoftCourse::Smooth` exports smooth B-splines derived from its own cubic
    // curves, matching the generating surface within the requested tolerance
    let sections: Vec<Section> = (0..=4)
        .map(|i| {
            let z = i as f64 * 4.0;
            let r = 8.0 + 2.5 * sin(i as f64 / 4.0 * PI);
            let profile = Profile::new(Loop::circle(r).unwrap()).unwrap();
            Section::at_height(profile, z)
        })
        .collect();
    let tol = Tolerance::STANDARD;
    let solid = loft_shaped(
        &sections,
        &LoftOptions {
            course: LoftCourse::SMOOTH,
            tolerance: tol,
            ..LoftOptions::default()
        },
    )
    .unwrap();
    let file = check_smooth_roundtrip(&solid, 5e-3);
    assert!(file.patch_exports.iter().any(
        |p| matches!(p, feruscad_files::PatchExport::Smooth { max_error } if *max_error <= 0.01)
    ));
}

#[test]
fn internal_gear_retains_defining_involute_flanks_and_arcs_after_hole_reversal() {
    use feruscad_kernel::trig::tan;
    use feruscad_kernel::{GearGeometry, GearKind, GearSpec, InternalGearOptions, internal_gear};

    // acceptance test 3: internal gear after `Profile::with_holes` hole reversal retains exact
    // defining involute splines (matching the mathematical involute equation, not clearance facets)
    // and exact circular arcs + root corner cylinders
    let spec = GearSpec::new(24, 1.5);
    let geom = GearGeometry::new(spec, GearKind::Internal).unwrap();
    let ring = internal_gear(
        spec,
        6.0,
        InternalGearOptions {
            wall: Some(4.0),
            ..InternalGearOptions::default()
        },
    )
    .unwrap();
    let solid = &ring.solid;

    let inv = |a: f64| tan(a) - a;
    let pitch = geom.tooth_pitch();
    let base = geom.base_radius();
    let pressure = geom.pressure_angle();
    let half_tooth = geom.half_tooth_angle();
    let tip = geom.tip_radius();
    let root = geom.root_radius();

    let mut spline_faces = 0usize;
    let mut cylinder_faces = 0usize;
    let mut seen_splines = std::collections::HashSet::new();
    for idx in 0..solid.face_count() {
        let f = FaceNumber::new(idx);
        if let Some(patch) = solid.smooth_patch(f) {
            spline_faces += 1;
            let ptr = std::sync::Arc::as_ptr(&patch.spline) as usize;
            if seen_splines.insert(ptr) {
                assert!(
                    patch.accuracy.max_error() < 1e-4,
                    "internal gear flank spline accuracy {} exceeds 1e-4 mm",
                    patch.accuracy.max_error()
                );
                // every sampled point on the flank spline must lie on the mathematical involute
                for &c in patch.spline.corners().iter() {
                    let r = (c.x * c.x + c.y * c.y).sqrt();
                    assert!(
                        r >= tip - 1e-3 && r <= root + 1e-3,
                        "flank corner radius {r} outside [{tip}, {root}]"
                    );
                    if r > base + 1e-6 {
                        let roll = acos((base / r).clamp(-1.0, 1.0));
                        let expected_half = half_tooth + inv(pressure) - inv(roll);
                        let phi = atan2(c.y, c.x).rem_euclid(pitch);
                        let dist_from_tooth = phi.min(pitch - phi);
                        let arc_err = (dist_from_tooth - expected_half).abs() * r;
                        assert!(
                            arc_err < 1e-3,
                            "flank corner deviates {arc_err:.6} mm from mathematical involute"
                        );
                    }
                }
            }
        } else if matches!(solid.surface(f), Some(Surface::Cylinder { .. })) {
            cylinder_faces += 1;
        }
    }
    assert!(spline_faces >= 2 * spec.teeth);
    assert!(cylinder_faces > 2 * spec.teeth);
    let file = check_smooth_roundtrip(solid, 1e-2);
    assert!(file.text().contains("=CYLINDRICAL_SURFACE("));
}

#[test]
fn named_gear_faces_remain_selectable_after_smoothing_move_and_boolean() {
    use feruscad_kernel::{ExternalGearOptions, FaceName, GearSpec, external_gear};

    // acceptance test 4: named gear faces stay selectable after smoothing, movement, and Booleans
    let spec = GearSpec::new(12, 1.5);
    let gear = external_gear(
        spec,
        6.0,
        ExternalGearOptions {
            bore: Some(5.0),
            ..ExternalGearOptions::default()
        },
    )
    .unwrap();
    let named = gear.solid.named("gear").unwrap();
    let feat = FaceName::feature("gear");
    let side_count = named.face_count() - 2;
    assert!(side_count > 10);
    // every wall side must resolve cleanly without `BadSide`
    for s in 0..side_count {
        let found = named.choose_named(&feat.side(s, side_count)).unwrap();
        assert!(!found.triangles_on(&named).unwrap().is_empty());
    }
    let start_face = named.choose_named(&feat.start()).unwrap();
    assert!(!start_face.triangles_on(&named).unwrap().is_empty());

    // after rigid move and Boolean cut, named faces remain selectable and smooth splines survive
    let moved = named
        .moved(Affine::shift(v3(10.0, -5.0, 2.0)).then(Affine::turn_z(15.0)))
        .unwrap();
    let moved_side = moved.choose_named(&feat.side(0, side_count)).unwrap();
    assert!(!moved_side.triangles_on(&moved).unwrap().is_empty());
    let keyway = block(v3(2.0, 2.0, 12.0), BoxPosition::Center(v3(12.5, -5.0, 5.0))).unwrap();
    let cut = moved.cut(&keyway).unwrap();
    let cut_end = cut.choose_named(&feat.end()).unwrap();
    assert!(!cut_end.triangles_on(&cut).unwrap().is_empty());
    check_smooth_roundtrip(&cut, 1e-2);
}

#[test]
fn surface_recognition_preserves_splines_and_offset_stretch_avoid_stale_splines() {
    use feruscad_kernel::{ExternalGearOptions, GearSpec, Plane, external_gear};

    // acceptance test 5: `with_surfaces_found` preserves splines; `offset` and `stretch` either
    // accurately transform splines or explicitly clear them so no stale spline survives
    let spec = GearSpec::new(10, 1.5);
    let gear = external_gear(spec, 6.0, ExternalGearOptions::default())
        .unwrap()
        .solid;
    let count_live_splines = |s: &Solid| {
        let live: std::collections::HashSet<FaceNumber> =
            s.face_numbers().iter().copied().collect();
        live.into_iter()
            .filter(|&f| s.smooth_patch(f).is_some())
            .count()
    };
    let initial = count_live_splines(&gear);
    assert!(initial > 0);

    // surface recognition must preserve all recorded splines
    let recognized = gear.with_surfaces_found(None).unwrap();
    assert_eq!(count_live_splines(&recognized), initial);
    check_smooth_roundtrip(&recognized, 1e-2);

    // offset moves spline faces, so no live face may retain a stale spline
    let offset_gear = gear.offset(-0.1, Tolerance::STANDARD).unwrap();
    assert_eq!(
        count_live_splines(&offset_gear),
        0,
        "offset must not retain stale splines from pre-offset geometry"
    );

    // move_faces stretching the top face moves corners of spline walls -> must clear those splines
    let top_tris: Vec<Triangle> = gear
        .triangles()
        .filter(|&t| matches!(gear.surface(gear.face_numbers()[t]), Some(Surface::Flat { outward, .. }) if outward.vector().z > 0.99))
        .collect();
    let top = gear.choose_faces(&top_tris).unwrap();
    let moved_top = gear.move_faces(&top, 2.0, 0.0).unwrap();
    assert_eq!(
        count_live_splines(&moved_top),
        0,
        "move_faces extending spline walls must clear stale splines"
    );

    // stretching through the middle of the gear splits spline flanks -> must clear split splines
    let mid_plane = Plane::new(v3(0.0, 0.0, 3.0), Direction::X, Direction::Z).unwrap();
    let stretched = gear.stretched(mid_plane, 4.0).unwrap();
    assert_eq!(
        count_live_splines(&stretched),
        0,
        "stretch splitting spline faces must clear deformed splines"
    );

    // stretching a combined solid whose spline gear sits wholly in front of the stretch plane must
    // preserve and shift the splines accurately
    let base = block(v3(30.0, 30.0, 4.0), BoxPosition::Center(v3(0.0, 0.0, -2.0))).unwrap();
    let mounted = base.union(&gear).unwrap();
    let before_mount = count_live_splines(&mounted);
    assert!(before_mount > 0);
    let stem_plane = Plane::new(v3(0.0, 0.0, -2.0), Direction::X, Direction::Z).unwrap();
    let taller = mounted.stretched(stem_plane, 5.0).unwrap();
    assert_eq!(count_live_splines(&taller), before_mount);
    check_smooth_roundtrip(&taller, 1e-2);
}

#[test]
fn left_and_right_threads_preserve_pitch_diameters_and_clearance_across_tolerances() {
    use feruscad_kernel::{Hand, ThreadOptions, ThreadSize, thread_cutter, threaded_rod};

    // acceptance test 6: left- and right-handed threads across multiple tolerances
    let size = ThreadSize {
        diameter: 10.0,
        pitch: 1.5,
        length: 7.5,
        clearance: 0.2,
    };
    for hand in [Hand::Right, Hand::Left] {
        for (chord, tol) in [
            (0.01, Tolerance::STANDARD),
            (0.03, Tolerance::new(0.03, 12.0).unwrap()),
        ] {
            let opts = ThreadOptions {
                hand,
                lead_in: true,
                tolerance: tol,
                ..ThreadOptions::default()
            };
            let rod = threaded_rod(size, &opts).unwrap();
            let rod_file = check_smooth_roundtrip(&rod, 1.5e-2);
            let rod_back = read(&rod_file);
            let rb = rod_back.bounds();
            // outer diameter equals nominal diameter minus clearance (half clearance per side)
            assert_near(rb.high.x - rb.low.x, size.diameter - size.clearance, 0.02);
            assert_near(rb.high.y - rb.low.y, size.diameter - size.clearance, 0.02);
            assert_near(rb.high.z - rb.low.z, size.length, 0.02);

            let cutter = thread_cutter(size, &opts).unwrap();
            let cutter_file = check_smooth_roundtrip(&cutter, 1.5e-2);
            let cutter_back = read(&cutter_file);
            let cb = cutter_back.bounds();
            let expected_cutter = size.diameter + size.clearance;
            // lead-in mouth cone flares by `past = 0.01 * pitch` per side; `FacetSide::Around`
            // circumscribes the thread circle within ~2 * chord across mesh tolerances
            let mouth_diameter = expected_cutter + 2.0 * 0.01 * size.pitch;
            let upper = mouth_diameter.max(expected_cutter + 2.5 * chord) + 1e-3;
            let cutter_dx = cb.high.x - cb.low.x;
            let cutter_dy = cb.high.y - cb.low.y;
            assert!(
                cutter_dx >= expected_cutter - 1e-2 && cutter_dx <= upper,
                "cutter x diameter {cutter_dx} outside [{expected_cutter}, {upper}] for {hand:?}"
            );
            assert!(
                cutter_dy >= expected_cutter - 1e-2 && cutter_dy <= upper,
                "cutter y diameter {cutter_dy} outside [{expected_cutter}, {upper}] for {hand:?}"
            );
        }
    }
}

#[test]
fn ground_spring_retains_valid_closed_boundaries_at_grinding_planes() {
    use feruscad_kernel::{
        CompressionSpec, Hand, SpringEnds, SpringRise, SpringShape, SpringWire, compression_spring,
    };

    // acceptance test 7: ground springs keep flat ground end faces and valid closed trimmed
    // boundaries where the grinding planes cut the swept wire
    for ends in [SpringEnds::ClosedGround, SpringEnds::OpenGround] {
        let height = 16.0;
        let spring = compression_spring(&CompressionSpec {
            wire: SpringWire::Round(1.4),
            coil: 10.0,
            shape: SpringShape::Even,
            turns: 3.5,
            rise: SpringRise::Length(height),
            ends,
            hand: Hand::Right,
            tolerance: Tolerance::STANDARD,
        })
        .unwrap()
        .solid()
        .unwrap();

        let file = check_smooth_roundtrip(&spring, 1e-2);
        assert_eq!(file.curved.facets, 0);
        assert!(file.text().contains("=PLANE("));
        assert!(file.text().contains("RATIONAL_B_SPLINE_SURFACE"));

        let back = read(&file);
        let bounds = back.bounds();
        assert_near(bounds.low.z, 0.0, 1e-3);
        assert_near(bounds.high.z, height, 1e-3);
        assert_eq!(back.shell_count(), spring.shell_count());
        assert_eq!(back.euler(), spring.euler());
        if ends == SpringEnds::OpenGround {
            assert_eq!(back.euler(), 2);
        }

        let mut bottom_flat = false;
        let mut top_flat = false;
        for idx in 0..back.face_count() {
            if let Some(Surface::Flat { through, outward }) = back.surface(FaceNumber::new(idx)) {
                let z = through.z;
                if outward.vector().z.abs() > 0.999 {
                    if z.abs() < 1e-2 {
                        bottom_flat = true;
                    } else if (z - height).abs() < 1e-2 {
                        top_flat = true;
                    }
                }
            }
        }
        assert!(bottom_flat, "missing flat ground bottom face for {ends:?}");
        assert!(top_flat, "missing flat ground top face for {ends:?}");
    }
}

#[test]
fn assembly_above_45mb_preserves_smooth_geometry_names_groups_colors_and_placements() {
    use feruscad_kernel::{
        CompressionSpec, Hand, SpringEnds, SpringRise, SpringShape, SpringWire, compression_spring,
    };

    // acceptance test 8: real >45 MB assembly exercises the 45 MB MOST_LONG threshold directly,
    // keeping smooth B-spline & analytic shapes in ADVANCED_BREP while compacting only flat-only
    // shapes to FACETED_BREP, preserving names, nested groups, colors, and repeated placements
    let blue = Color {
        red: 40,
        green: 110,
        blue: 220,
    };
    let gold = Color {
        red: 220,
        green: 175,
        blue: 40,
    };
    let spring = compression_spring(&CompressionSpec {
        wire: SpringWire::Round(1.2),
        coil: 10.0,
        shape: SpringShape::Even,
        turns: 3.0,
        rise: SpringRise::Length(16.0),
        ends: SpringEnds::ClosedGround,
        hand: Hand::Right,
        tolerance: Tolerance::STANDARD,
    })
    .unwrap()
    .solid()
    .unwrap()
    .painted()
    .with_color(gold);
    let pin = cylinder(
        3.0,
        16.0,
        RoundOptions {
            at: ORIGIN,
            axis: Direction::Z,
            ..RoundOptions::default()
        },
    )
    .unwrap()
    .painted()
    .with_color(blue);

    // flat-only heavy mesh (~97k faces -> >45 MB in Edges form, ~14 MB in Corners form)
    let heavy_flat = sphere(
        20.0,
        RingOptions {
            at: ORIGIN,
            axis: Direction::Z,
            tolerance: Tolerance::new(0.0005, 1.15).unwrap(),
        },
    )
    .unwrap()
    .with_faces_by_angle(0.0)
    .unwrap()
    .painted();

    let sub = StepGroup {
        name: "mechanism".parse().unwrap(),
        children: vec![
            StepChild::Part(StepPart {
                name: "coil_spring".parse().unwrap(),
                shape: &spring,
                places: vec![
                    Placement::STILL,
                    Placement::shift(v3(25.0, 0.0, 0.0)).unwrap(),
                ],
            }),
            StepChild::Part(StepPart {
                name: "guide_pin".parse().unwrap(),
                shape: &pin,
                places: vec![Placement::shift(v3(0.0, 25.0, 0.0)).unwrap()],
            }),
        ],
    };
    let root = StepGroup {
        name: "large_assembly".parse().unwrap(),
        children: vec![
            StepChild::Group(sub, Placement::shift(v3(0.0, 0.0, 5.0)).unwrap()),
            StepChild::Part(StepPart {
                name: "faceted_shell".parse().unwrap(),
                shape: &heavy_flat,
                places: vec![Placement::shift(v3(80.0, 0.0, 0.0)).unwrap()],
            }),
        ],
    };

    let file = write_step(&root, RoundFaces::Exact).unwrap();
    assert_eq!(file.form, StepForm::Mixed);
    assert!(file.curved.exact > 0);
    assert_eq!(file.curved.facets, 0);
    assert!(file.off <= 1e-7, "off {}", file.off);
    let text = file.text();
    assert!(text.contains("B_SPLINE_SURFACE_WITH_KNOTS("));
    assert!(text.contains("RATIONAL_B_SPLINE_SURFACE("));
    assert!(text.contains("=CYLINDRICAL_SURFACE("));
    assert_eq!(
        text.matches("=ADVANCED_BREP_SHAPE_REPRESENTATION(").count(),
        2
    );
    assert_eq!(
        text.matches("=FACETED_BREP_SHAPE_REPRESENTATION(").count(),
        1
    );
    assert!(text.contains("'mechanism'"));
    assert!(text.contains("'coil_spring'"));
    assert!(text.contains("'guide_pin'"));
    assert!(text.contains("'faceted_shell'"));

    let back = feruscad_files::read_step(text.as_bytes(), Tolerance::STANDARD).unwrap();
    let s_body = back.body("coil_spring").unwrap();
    assert_eq!(s_body.places.len(), 2);
    assert_eq!(s_body.shape.as_ref().unwrap().painted.color(), Some(gold));
    let p_body = back.body("guide_pin").unwrap();
    assert_eq!(p_body.places.len(), 1);
    assert_eq!(p_body.shape.as_ref().unwrap().painted.color(), Some(blue));
    let f_body = back.body("faceted_shell").unwrap();
    assert_eq!(f_body.places.len(), 1);
}

fn patch_queries(solid: &Solid) -> Vec<(f64, feruscad_kernel::SplineQuery)> {
    use std::collections::HashSet;
    use std::sync::Arc;

    let mut seen = HashSet::new();
    let queries: Vec<_> = (0..solid.face_count())
        .filter_map(|i| solid.smooth_patch(FaceNumber::new(i)))
        .filter(|p| seen.insert(Arc::as_ptr(&p.spline)))
        .map(|p| (p.accuracy.max_error(), p.spline.query(p.outward)))
        .collect();
    assert!(!queries.is_empty());
    queries
}

fn nearest(queries: &[(f64, feruscad_kernel::SplineQuery)], point: V3) -> (f64, f64) {
    queries
        .iter()
        .map(|(bound, query)| (*bound, query.distance(point)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
}

#[test]
fn smooth_loft_preserves_32_sided_polygon() {
    use feruscad_kernel::trig::{sin, sin_cos};
    use feruscad_kernel::{LoftCourse, LoftOptions, Section, loft_shaped};
    use std::f64::consts::TAU;

    let sides = 32;
    let vertex = |i: usize, r: f64| {
        let (s, c) = sin_cos(TAU * i as f64 / sides as f64);
        v2(r * c, r * s)
    };
    let section = |radius, z| {
        let points: Vec<_> = (0..sides).map(|i| vertex(i, radius)).collect();
        Section::at_height(Profile::new(Loop::polygon(&points).unwrap()).unwrap(), z)
    };
    let solid = loft_shaped(
        &[section(8.0, 0.0), section(10.0, 5.0), section(8.0, 10.0)],
        &LoftOptions {
            course: LoftCourse::SMOOTH,
            ..LoftOptions::default()
        },
    )
    .unwrap();

    let patches = patch_queries(&solid);
    for i in 0..sides {
        let a = vertex(i, 10.0);
        let b = vertex((i + 1) % sides, 10.0);
        for p in [a, (a + b) * 0.5] {
            let (_, gap) = nearest(&patches, v3(p.x, p.y, 5.0));
            assert!(gap < 1e-7, "side {i} moved by {gap} mm");
        }
    }
    assert_eq!(patches.len(), sides);
    // integrating the square of the radius 10 - 2t² from t = -1 to 1, with z = 5 + 5t
    let unit_area = 0.5 * sides as f64 * sin(TAU / sides as f64);
    let volume = 10.0 * unit_area * (100.0 - 40.0 / 3.0 + 4.0 / 5.0);
    let back = read(&check_smooth_roundtrip(&solid, 5e-3));
    assert_near(back.volume_props().volume, volume, volume * 1e-3);
}

#[test]
fn spring_patch_accuracy_between_stations() {
    use feruscad_kernel::trig::sin_cos;
    use feruscad_kernel::{
        CompressionSpec, Hand, SpringEnds, SpringRise, SpringShape, SpringWire, compression_spring,
    };
    use std::f64::consts::TAU;

    let diameter = 1.2;
    let spring = compression_spring(&CompressionSpec {
        wire: SpringWire::Round(diameter),
        coil: 10.0,
        shape: SpringShape::Even,
        turns: 3.0,
        rise: SpringRise::Length(16.0),
        ends: SpringEnds::Open,
        hand: Hand::Right,
        tolerance: Tolerance::STANDARD,
    })
    .unwrap();
    let patches = patch_queries(&spring.solid().unwrap());
    let wire = spring.path();
    let mut worst = 0.0_f64;
    // sample by wire length, independently of the fitting stations and their frame
    for i in 0..197 {
        let share = (f64::from(i) + 0.5) / 197.0;
        let center = wire.at(share).unwrap();
        let tangent = wire.tangent(share).unwrap().vector();
        let x = tangent.cross(v3(0.0, 0.0, 1.0)).unit();
        let y = tangent.cross(x);
        for j in 0..12 {
            let (s, c) = sin_cos(TAU * f64::from(j) / 12.0);
            let p = center + (x * c + y * s) * (diameter / 2.0);
            let (bound, gap) = nearest(&patches, p);
            assert!(
                gap <= bound && bound <= 0.01,
                "at {share}, gap {gap}, bound {bound}"
            );
            worst = worst.max(gap);
        }
    }
    assert!(worst > 1e-6, "largest gap {worst}");
}

#[test]
fn worm_patch_accuracy_between_flank_samples() {
    use feruscad_kernel::trig::{asin, atan, cos, sin, sin_cos, tan};
    use feruscad_kernel::{WormSizes, WormSpec, worm_drive};
    use std::f64::consts::{PI, TAU};

    let module = 1.5;
    let spec = WormSpec::new(
        20,
        module,
        WormSizes {
            worm_diameter: 14.0,
            worm_length: 14.0,
            wheel_thickness: 5.0,
        },
    );
    let drive = worm_drive(spec).unwrap();
    let patches = patch_queries(&drive.drive.second);
    let radius = spec.worm_diameter / 2.0;
    let lead_angle = asin(module / (2.0 * radius));
    let pitch = PI * module / cos(lead_angle);
    let inner = radius - module * (1.0 + spec.clearance);
    let outer = radius + module;
    let angle = atan(tan(spec.pressure_angle.to_radians()) / sin(lead_angle));
    let base = radius * cos(angle);
    let inv = |a: f64| tan(a) - a;
    let half = pitch / 4.0 - spec.flank_thinning - 0.01;
    let along = radius * tan(lead_angle);
    // one full middle turn, clear of both trimming planes
    let mut worst = 0.0_f64;
    for ti in 0..17 {
        let theta = TAU * (f64::from(ti) + 0.5) / 17.0;
        let (s, c) = sin_cos(theta);
        for ri in 0..31 {
            let r = inner + (outer - inner) * (f64::from(ri) + 0.5) / 31.0;
            let thickness = half + along * (inv(angle) - inv(acos(base / r)));
            for sign in [-1.0, 1.0] {
                let z = pitch * (1.0 + theta / TAU) + sign * thickness;
                let (bound, gap) = nearest(&patches, v3(r * c, r * s, z));
                assert!(
                    gap <= bound && bound <= 0.01,
                    "at {r}, {z}, gap {gap}, bound {bound}"
                );
                worst = worst.max(gap);
            }
        }
    }
    assert!(worst > 1e-6, "largest gap {worst}");
    assert!(worst < 1e-5, "largest involute gap {worst}");
}

#[test]
fn tight_ground_coil_keeps_both_rational_halves() {
    use feruscad_kernel::{
        CompressionSpec, Hand, SpringEnds, SpringRise, SpringShape, SpringWire, compression_spring,
    };

    let coil = compression_spring(&CompressionSpec {
        wire: SpringWire::Round(0.7),
        coil: 7.3,
        shape: SpringShape::Even,
        turns: 12.0,
        rise: SpringRise::Length(21.5),
        ends: SpringEnds::ClosedGround,
        hand: Hand::Right,
        tolerance: Tolerance::STANDARD,
    })
    .unwrap()
    .solid()
    .unwrap();
    let mut tubes = 0;
    for i in 0..coil.face_count() {
        if let Some(patch) = coil.smooth_patch(FaceNumber::new(i)) {
            assert!(patch.spline.is_rational());
            assert_eq!(patch.spline.u_degree(), 3);
            tubes += 1;
        }
    }
    assert!(tubes >= 84);
    let file = check_smooth_roundtrip(&coil, 1e-2);
    assert!(file.text().matches("RATIONAL_B_SPLINE_SURFACE").count() >= 84);
    assert_eq!(file.text().matches("=PLANE(").count(), 4);
}

#[test]
fn twisted_ruled_loft_keeps_corners_and_bilinear_centers() {
    use feruscad_kernel::trig::sin_cos;
    use feruscad_kernel::{Section, loft};
    use std::f64::consts::TAU;

    let sides = 12;
    let spans = 8;
    let vertex = |i: usize, k: usize| {
        let (s, c) = sin_cos(TAU * i as f64 / sides as f64 + 0.03 * k as f64);
        let r = if i.is_multiple_of(2) { 5.0 } else { 6.0 };
        v3(r * c, r * s, k as f64)
    };
    let mut sections: Vec<_> = (0..=spans)
        .map(|k| {
            let points: Vec<_> = (0..sides)
                .map(|i| {
                    let p = vertex(i, k);
                    v2(p.x, p.y)
                })
                .collect();
            Section::at_height(
                Profile::new(Loop::polygon(&points).unwrap()).unwrap(),
                k as f64,
            )
        })
        .collect();
    for _ in 0..2 {
        let solid = loft(&sections, Tolerance::STANDARD).unwrap();
        assert_eq!(solid.face_count(), 2 + sides * spans);
        let file = check_smooth_roundtrip(&solid, 1e-2);
        assert_eq!(
            file.text().matches("B_SPLINE_SURFACE_WITH_KNOTS").count(),
            sides
        );
        for i in 0..sides {
            let patch = solid.smooth_patch(FaceNumber::new(2 + i)).unwrap();
            let query = patch.spline.query(patch.outward);
            for k in 0..spans {
                let a = vertex(i, k);
                let b = vertex(i + 1, k);
                let c = vertex(i, k + 1);
                let d = vertex(i + 1, k + 1);
                let center = (a + b + c + d) * 0.25;
                let outward = (b - a + d - c).cross(c - a + d - b).unit();
                assert!(query.gap(center).unwrap().way.dot(outward) > 1.0 - 1e-8);
                for p in [a, b, c, d, (a + b) * 0.5, (a + c) * 0.5, center] {
                    assert!(query.distance(p) < 1e-8, "side {i}, span {k}, point {p:?}");
                }
            }
        }
        sections.reverse();
    }
}
