//! STEP files with exact round faces

use std::time::Duration;

use bloodcad_files::{
    CurvedFaces, PartName, RoundFaces, StepChild, StepFile, StepForm, StepGroup, StepPart,
    StepWriteError, read_step, write_step,
};
use bloodcad_kernel::trig::{acos, atan2, sin_cos_degrees};
use bloodcad_kernel::{
    Affine, BoxPosition, Budget, Color, Direction, FaceNumber, Limit, Loop, ORIGIN, Painted,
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
    let mut p = bloodcad_kernel::Path::start(v2(0.0, 0.0)).unwrap();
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
