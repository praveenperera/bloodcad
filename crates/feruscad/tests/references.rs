//! Parts that nobody prints: bought or existing hardware in the finished object

use std::fs;
use std::path::Path;

use feruscad::{
    Answer, Axis, Basis, Body, Brim, Color, Design, Direction, Exceptions, FaultCode, Filament,
    Fit, Follow, Limits, Motion, Move, Part, PartFit, PartPlay, PartRole, Plane, Point2, Point3,
    Printer, Project, Reach, Relief, Report, Requirement, Seam, Solid, StepFile, Subject, Supports,
    Verdict, Verified, degrees, mm,
};
use feruscad_check::{check_parts, read_file, read_project};
use serde_json::{Value, json};
use tempfile::TempDir;

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn block(size: [f64; 3], middle: Point3) -> Solid {
    let [x, y, z] = size.map(mm);
    Solid::block(x, y, z, middle).unwrap()
}

/// A post around z, from its low end up
fn round(radius: f64, height: f64, low: f64) -> Solid {
    Solid::cylinder(mm(radius), mm(height), at(0.0, 0.0, low)).unwrap()
}

/// A block of 60 x 60 x 30 mm on the bed, with a bore for a shaft
fn housing() -> Part {
    let solid = block([60.0, 60.0, 30.0], at(0.0, 0.0, 15.0));
    Part::new("housing", &solid.cut(&round(5.2, 32.0, -1.0)).unwrap()).unwrap()
}

/// A motor on the housing with its shaft down the bore, and nothing about it could print: cooling fins of
/// 0.2 mm that lie or stand and reach out into the air, a sharp ridge that hangs down, a thin tip to stand
/// on, and a loose washer above it all
fn motor_solid() -> Solid {
    let fin = |z| block([70.0, 70.0, 0.2], at(0.0, 0.0, z));
    let ridge = block([8.0, 8.0, 8.0], Point3::ORIGIN)
        .moved(Move::turn(degrees(45.0), Direction::Y).then(Move::shift(at(20.0, 0.0, 55.0))))
        .unwrap();
    Solid::join_all(&[
        round(20.0, 40.0, 30.0),
        round(5.0, 45.0, -10.0),
        round(1.0, 6.0, -15.0),
        block([0.2, 70.0, 10.0], at(0.0, 0.0, 65.0)),
        fin(40.0),
        fin(45.0),
        fin(50.0),
        ridge,
        round(6.0, 0.2, 80.0),
    ])
    .unwrap()
}

fn motor() -> Part {
    Part::reference("motor", &motor_solid()).unwrap()
}

fn seat() -> PartFit {
    PartFit::seats(&motor(), &housing()).unwrap()
}

fn design(parts: Vec<Part>, fits: Vec<PartFit>) -> feruscad::Result<Design> {
    Design::new(&Printer::unmeasured(), parts, fits, vec![])
}

fn report(design: Design) -> Report {
    match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report,
    }
}

/// The names of all answers that do not hold
fn open(report: &Report) -> Vec<String> {
    report.open().map(Answer::id).collect()
}

fn of(report: &Report, subject: Subject) -> Vec<&Answer> {
    let all = report.answers.iter();
    all.filter(|a| a.subject == subject).collect()
}

fn verified(parts: Vec<Part>, fits: Vec<PartFit>) -> Verified {
    let made = design(parts, fits).unwrap();
    match made.verify(&Exceptions::none()) {
        Ok(verified) => verified,
        Err(refused) => panic!("{}", refused.report),
    }
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn hardware_that_could_never_print_passes_and_the_same_part_as_a_printed_one_does_not() {
    let told = report(design(vec![housing(), motor()], vec![seat()]).unwrap());
    assert_eq!(open(&told), [""; 0], "{told}");
    // nothing about printing was even asked of it. The first overlap is between its own shells
    let about: Vec<Subject> = told
        .answers
        .iter()
        .filter(|a| a.parts.iter().any(|p| p.as_str() == "motor"))
        .map(|a| a.subject)
        .collect();
    assert_eq!(
        about,
        [
            Subject::Closed,
            Subject::Crossing,
            Subject::Overlap,
            Subject::Overlap,
            Subject::Clearance
        ],
        "{told}"
    );
    assert_eq!(told.tally().warnings, 0, "{told}");
    assert!(told.notes.iter().all(|n| {
        let named = n.part.as_ref().is_some_and(|p| p.as_str() == "motor");
        !named && !n.text.contains("motor")
    }));

    let printed = Part::new("motor", &motor_solid()).unwrap();
    let told = report(design(vec![housing(), printed], vec![]).unwrap());
    let bad: Vec<Subject> = told
        .answers
        .iter()
        .filter(|a| a.is_warning || !a.verdict.is_holds())
        .filter(|a| a.parts.iter().any(|p| p.as_str() == "motor"))
        .map(|a| a.subject)
        .collect();
    for subject in [
        Subject::Bodies,
        Subject::Contact,
        Subject::Overhang,
        Subject::Foot,
        Subject::BodyWidth,
    ] {
        assert!(bad.contains(&subject), "{subject:?}: {told}");
    }
}

#[test]
fn a_printed_part_in_the_same_place_as_hardware_fails() {
    // the wall of the housing reaches 1 mm into the body of the motor
    let tall = block([60.0, 60.0, 31.0], at(0.0, 0.0, 15.5));
    let tall = Part::new("housing", &tall.cut(&round(5.2, 33.0, -1.0)).unwrap()).unwrap();
    let told = report(design(vec![tall.clone(), motor()], vec![]).unwrap());
    assert_eq!(open(&told), ["overlap:housing+motor"]);
    // a seat is no way around it
    let fit = PartFit::seats(&motor(), &tall).unwrap();
    let told = report(design(vec![tall, motor()], vec![fit]).unwrap());
    assert!(
        open(&told).contains(&"overlap:housing+motor".into()),
        "{told}"
    );

    // two bought parts are in each other's way too
    let rail = Part::reference("rail", &block([10.0, 90.0, 10.0], at(0.0, 0.0, 60.0))).unwrap();
    let told = report(design(vec![housing(), motor(), rail], vec![seat()]).unwrap());
    assert_eq!(open(&told), ["overlap:motor+rail"]);
}

#[test]
fn a_bore_keeps_its_gap_to_a_bought_shaft() {
    let sleeve = |radius: f64| {
        let ring = round(12.0, 20.0, 0.0).cut(&round(radius, 22.0, -1.0));
        Part::new("sleeve", &ring.unwrap()).unwrap()
    };
    let shaft = Part::reference("shaft", &round(4.0, 60.0, -20.0)).unwrap();
    let ask = |radius: f64| {
        let sleeve = sleeve(radius);
        let fit = PartFit::clearance(&sleeve, &shaft, feruscad::Clearance::new(mm(0.2)).unwrap())
            .unwrap();
        let told = report(design(vec![sleeve, shaft.clone()], vec![fit]).unwrap());
        let found = of(&told, Subject::Clearance);
        assert_eq!(found.len(), 1, "{told}");
        assert_eq!(found[0].id(), "clearance:sleeve+shaft");
        (found[0].verdict, found[0].measured.unwrap().value)
    };
    let (verdict, gap) = ask(4.2);
    assert_eq!(verdict, Verdict::Holds(Basis::Bounded));
    assert!((gap - 0.2).abs() < 0.02, "{gap}");
    let (verdict, gap) = ask(4.1);
    assert_eq!(verdict, Verdict::Fails(Basis::Bounded));
    assert!((gap - 0.1).abs() < 0.02, "{gap}");
}

#[test]
fn hardware_is_pressed_in_and_lies_on_a_part_like_any_other() {
    let bearing = Part::reference("bearing", &round(11.0, 7.0, 3.0)).unwrap();
    let ring = |radius: f64| {
        let ring = round(16.0, 10.0, 0.0).cut(&round(radius, 9.0, 3.0));
        Part::new("ring", &ring.unwrap()).unwrap()
    };
    let press = |radius: f64| {
        let ring = ring(radius);
        let fit = PartFit::press_by(&ring, &bearing, mm(0.1)).unwrap();
        open(&report(
            design(vec![ring, bearing.clone()], vec![fit]).unwrap(),
        ))
    };
    assert_eq!(press(10.9), [""; 0]);
    assert_eq!(press(11.2), ["clearance:ring+bearing"]);

    let table = Part::new("table", &block([40.0, 40.0, 5.0], at(0.0, 0.0, 2.5))).unwrap();
    let rests = |low: f64| {
        let weight = Part::reference("weight", &round(10.0, 20.0, low)).unwrap();
        let fit = PartFit::rests_on(&weight, &table).unwrap();
        open(&report(
            design(vec![table.clone(), weight], vec![fit]).unwrap(),
        ))
    };
    assert_eq!(rests(5.0), [""; 0]);
    assert_eq!(rests(5.0 + 1.0), ["rests-on:weight+table"]);
}

#[test]
fn a_seat_takes_faces_that_meet_and_nothing_deeper_or_farther() {
    let plate = Part::new("plate", &block([40.0, 40.0, 5.0], at(0.0, 0.0, 2.5))).unwrap();
    let ask = |low: f64| {
        let bought = Part::reference("sensor", &round(8.0, 10.0, low)).unwrap();
        let fit = PartFit::seats(&bought, &plate).unwrap();
        let told = report(design(vec![plate.clone(), bought], vec![fit]).unwrap());
        (open(&told), told)
    };
    for off in [0.0, 0.01, -0.01] {
        let (names, told) = ask(5.0 + off);
        assert_eq!(names, [""; 0], "{off}: {told}");
    }
    let (names, told) = ask(5.1);
    assert_eq!(names, ["clearance:sensor+plate"], "{told}");
    let (names, told) = ask(4.9);
    assert!(
        names.iter().any(|id| id.starts_with("overlap:")),
        "{names:?}: {told}"
    );

    // the facets of a turned bearing are a little in those of a bore with its size
    let bore = block([40.0, 40.0, 7.0], at(0.0, 0.0, 3.5)).cut(&round(11.0, 9.0, -1.0));
    let bore = Part::new("bore", &bore.unwrap()).unwrap();
    let bearing = Part::reference("bearing", &round(11.0, 7.0, 0.0)).unwrap();
    let turned = bearing.with_place(Move::turn(degrees(1.7), Direction::Z));
    let bearing = turned.unwrap();
    let parts = || vec![bore.clone(), bearing.clone()];
    let told = report(design(parts(), vec![]).unwrap());
    assert_eq!(open(&told), ["overlap:bore+bearing"], "{told}");
    let fit = PartFit::seats(&bearing, &bore).unwrap();
    let told = report(design(parts(), vec![fit]).unwrap());
    assert_eq!(open(&told), [""; 0], "{told}");

    // whoever reads the files hears how deep the two may be, and finds nothing wrong, however they lie
    for degrees_off in [0.0, 0.3, 1.7, 2.9, 41.0] {
        let turn = Move::turn(degrees(degrees_off), Direction::Z);
        let bearing = bearing.with_place(turn).unwrap();
        let fit = PartFit::seats(&bearing, &bore).unwrap();
        let folder = TempDir::new().unwrap();
        let made = verified(vec![bore.clone(), bearing], vec![fit]);
        made.export(folder.path()).unwrap();
        let list = read_json(&folder.path().join("parts.json"));
        let told = json!([{"parts": ["bearing", "bore"], "at_most_mm": 0.02}]);
        assert_eq!(list["overlaps"], told);
        let judged = check_parts(folder.path(), &feruscad_check::Limits::USUAL).unwrap();
        assert!(judged.is_sound(), "{degrees_off}: {judged:?}");
    }

    // between two parts that print, a gap has to be asked for
    let other = Part::new("other", &round(8.0, 10.0, 5.0)).unwrap();
    let fit = PartFit::seats(&other, &plate).unwrap();
    let fault = design(vec![plate, other], vec![fit]).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadOptions);
    assert!(fault.reason.contains("both parts print"), "{fault}");
}

/// A flap of 30 mm that turns up around y, and a wall 3 mm behind its axis
fn flap_and_wall() -> [Solid; 2] {
    [
        block([30.0, 20.0, 2.0], at(15.0, 0.0, 0.0)),
        block([2.0, 20.0, 20.0], at(-4.0, 0.0, 10.0)),
    ]
}

#[test]
fn hardware_stands_still_or_moves_in_a_motion() {
    let [flap, wall] = flap_and_wall();
    let flaps = [Part::new("flap", &flap), Part::reference("flap", &flap)].map(Result::unwrap);
    let walls = [Part::reference("wall", &wall), Part::new("wall", &wall)].map(Result::unwrap);
    // the wall is bought first, and then the flap
    for (flap, wall) in flaps.into_iter().zip(walls) {
        let hinge = Follow::around(Axis {
            through: Point3::ORIGIN,
            direction: -Direction::Y,
        });
        let turn = Motion::new(degrees(0.0), degrees(90.0))
            .and_then(|m| m.with_part(&flap, &[hinge]))
            .and_then(|m| m.with_part(&wall, &[]))
            .unwrap();
        let ask = |gap: f64| {
            let rule = turn.keeps_clear(mm(gap)).unwrap();
            let parts = vec![flap.clone(), wall.clone()];
            let made = Design::new(&Printer::unmeasured(), parts, vec![], vec![rule]);
            let told = report(made.unwrap());
            let found = of(&told, Subject::Motion);
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].id(), "motion:flap+wall");
            (found[0].verdict, found[0].limits)
        };
        let least = |gap: f64| Some(Limits::AtLeast(mm(gap).into()));
        assert_eq!(ask(1.5), (Verdict::Holds(Basis::Bounded), least(1.5)));
        assert_eq!(ask(2.5), (Verdict::Fails(Basis::Bounded), least(2.5)));
    }
}

#[test]
fn hardware_stops_a_part_and_is_stopped_by_one() {
    let base = block([40.0, 20.0, 4.0], at(0.0, 0.0, 2.0));
    let wall = |x: f64| block([4.0, 20.0, 20.0], at(x, 0.0, 10.0));
    let frame = Solid::join_all(&[base, wall(-18.0), wall(18.0)]).unwrap();
    // 1 mm from either wall
    let slider = block([30.0, 10.0, 10.0], at(0.0, 0.0, 10.0));
    let both = [
        (
            Part::new("frame", &frame),
            Part::reference("slider", &slider),
        ),
        (
            Part::reference("frame", &frame),
            Part::new("slider", &slider),
        ),
    ];
    for (frame, slider) in both {
        let (frame, slider) = (frame.unwrap(), slider.unwrap());
        let play = PartPlay::along(&slider, Direction::X, Reach::AtMost(mm(1.5))).unwrap();
        let rules = vec![Requirement::from(play)];
        let made = Design::new(&Printer::unmeasured(), vec![frame, slider], vec![], rules);
        let told = report(made.unwrap());
        let found = of(&told, Subject::Play);
        assert_eq!(found.len(), 1, "{told}");
        assert_eq!(found[0].verdict, Verdict::Holds(Basis::Bounded));
        assert_eq!(found[0].measured, Some(mm(1.0).into()));
        assert_eq!(found[0].text, "toward +x, until it meets frame");
    }
}

#[test]
fn what_is_about_printing_is_refused_on_hardware_from_both_sides() {
    let bought = motor();
    let blue = Filament::new(2, "blue", Color::rgb(0, 0, 200)).unwrap();
    let turn = Move::turn(degrees(90.0), Direction::X);
    let named = block([10.0, 10.0, 5.0], Point3::ORIGIN)
        .named("rest")
        .unwrap();
    let face = feruscad::FaceName::feature("rest").end();
    let bed = Part::reference("foot", &named).unwrap().with_bed(&face);
    let refused = [
        ("supports", bought.with_supports(Supports::Everywhere)),
        ("supports", bought.with_supports(Supports::Off)),
        ("brim", bought.with_brim(Brim::Auto)),
        ("plate", bought.with_plate(1)),
        ("spot", bought.with_spot(1, Point2::ORIGIN)),
        ("print", bought.with_print(turn)),
        ("prints", bought.with_prints(vec![turn])),
        ("bed", bed),
        ("pieces", bought.with_pieces(2)),
        ("body_gap", bought.with_body_gap(Fit::Loose)),
        (
            "least_contact",
            bought.with_least_contact(feruscad::Area::mm2(1.0)),
        ),
        (
            "most_overhang",
            bought.with_most_overhang(feruscad::Area::mm2(1.0)),
        ),
        ("most_reach", bought.with_most_reach(mm(1.0))),
        ("most_mid_air", bought.with_most_mid_air(3)),
        ("least_width", bought.with_least_width(mm(0.1))),
        ("relief", bought.with_relief(Relief::ByPrinter)),
        ("filament", bought.with_filament(&blue)),
    ];
    for (option, made) in refused {
        let fault = made.unwrap_err();
        assert_eq!(fault.code, FaultCode::BadOptions, "{option}");
        assert!(
            fault.reason.contains("a reference part is not printed"),
            "{option}: {fault}"
        );
    }

    // and what has any of it does not become hardware
    let part = Part::new("motor", &round(5.0, 5.0, 0.0)).unwrap();
    let cut = Plane::facing(Point3::ORIGIN, Direction::X).unwrap();
    let seams = vec![Seam::new(cut, feruscad::Joint::Flat).unwrap()];
    let long = block([40.0, 20.0, 20.0], Point3::ORIGIN);
    let inked = Body::new("rod", &round(5.0, 5.0, 0.0), &blue).unwrap();
    let ready = [
        part.with_supports(Supports::Off),
        part.with_brim(Brim::Off),
        part.with_plate(2),
        part.with_print(turn),
        part.with_filament(&blue),
        Part::of_bodies("motor", vec![inked]),
        Part::split("motor", &long, seams),
    ];
    for part in ready {
        let fault = part.unwrap().as_reference().unwrap_err();
        assert_eq!(fault.code, FaultCode::BadOptions, "{fault}");
    }
    // a color is the filament of a printed part
    let fault = part.with_color(Color::rgb(1, 2, 3)).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadOptions);

    // its place, its bodies and its color are its own
    let bodies = ["rotor", "stator"].map(|name| {
        let x = if name == "rotor" { 0.0 } else { 20.0 };
        Body::new(name, &block([10.0, 10.0, 10.0], at(x, 0.0, 0.0)), None).unwrap()
    });
    let whole = Part::of_bodies("motor", bodies.into()).unwrap();
    assert_eq!((whole.role(), whole.color()), (PartRole::Printed, None));
    let bought = whole.as_reference().unwrap();
    let moved = bought.with_place(Move::shift(at(1.0, 2.0, 3.0))).unwrap();
    let red = Color::rgb(200, 0, 0);
    let red = (moved.with_color(red).unwrap(), Some(red));
    assert_eq!((red.0.role(), red.0.color()), (PartRole::Reference, red.1));
    assert_eq!(red.0.bodies().len(), 2);
}

#[test]
fn an_option_that_changes_nothing_is_lost_with_nothing_and_a_spot_is_told_as_one() {
    let part = Part::new("motor", &round(5.0, 5.0, 0.0)).unwrap();
    let same = part.with_pieces(1).unwrap().with_print(Move::NONE).unwrap();
    assert!(same.as_reference().is_ok());
    let named = |made: Part| made.as_reference().unwrap_err().reason.clone();
    let spot = named(part.with_spot(1, Point2::ORIGIN).unwrap());
    assert!(spot.ends_with("it takes no `spot`"), "{spot}");
    let plate = named(part.with_plate(1).unwrap());
    assert!(plate.ends_with("it takes no `plate`"), "{plate}");
}

/// A bought part of two blocks of 1000 mm³ that share half of each
fn twins() -> Part {
    let one = |name: &str, x: f64| {
        let solid = block([10.0, 10.0, 10.0], at(x, 0.0, 60.0));
        Body::new(name, &solid, None).unwrap()
    };
    let bodies = vec![one("left", 0.0), one("right", 5.0)];
    let whole = Part::of_bodies("twins", bodies).unwrap();
    whole.as_reference().unwrap()
}

#[test]
fn what_bodies_of_hardware_share_counts_once() {
    let steel = feruscad::Density::grams_per_cm3(8.0);
    let rules = |volume: f64, mass: f64| {
        let twins = twins();
        let volume = feruscad::Volume::mm3(volume);
        vec![
            Requirement::volume_at_most(&twins, volume).unwrap(),
            Requirement::mass_at_most(&twins, feruscad::Mass::grams(mass), steel).unwrap(),
        ]
    };
    let ask = |rules: Vec<Requirement>| {
        let parts = vec![housing(), twins()];
        Design::new(&Printer::unmeasured(), parts, vec![], rules).unwrap()
    };
    // 1500 mm³ of 8 g/cm³ are 12 g
    let made = ask(rules(1501.0, 12.01)).verify(&Exceptions::none());
    let made = made.unwrap_or_else(|refused| panic!("{}", refused.report));
    let told = made.report();
    for subject in [Subject::VolumeAtMost, Subject::MassAtMost] {
        let found = of(told, subject);
        assert_eq!(found.len(), 1, "{told}");
        // nothing about it prints
        let said = found[0].assumptions.join("; ");
        assert!(!said.contains("print"), "{said}");
    }
    let measured = of(told, Subject::VolumeAtMost)[0].measured.unwrap().value;
    assert!((measured - 1500.0).abs() < 1e-6, "{measured}");
    assert_eq!(open(&report(ask(rules(1499.0, 11.99)))).len(), 2);
    let least = Requirement::volume_at_least(&twins(), feruscad::Volume::mm3(1501.0)).unwrap();
    assert_eq!(open(&report(ask(vec![least]))).len(), 1);

    let folder = TempDir::new().unwrap();
    made.export(folder.path()).unwrap();
    let told = read_json(&folder.path().join("report.json"));
    let own = &told["parts"][1];
    assert_eq!(
        (&own["id"], &own["volume_mm3"]),
        (&json!("twins"), &json!(1500.0))
    );
    let bodies = [0, 1].map(|k| &own["bodies"][k]["volume_mm3"]);
    assert_eq!(bodies, [&json!(1000.0); 2]);
}

#[test]
fn hardware_size_is_checked_as_modeled() {
    let twins = twins()
        .with_place(Move::turn(degrees(90.0), Direction::Z))
        .unwrap();
    let ask = |width: f64| {
        let rule = Requirement::fits_in(&twins, at(width, 10.0, 10.0)).unwrap();
        let made = Design::new(
            &Printer::unmeasured(),
            vec![housing(), twins.clone()],
            vec![],
            vec![rule],
        );
        let told = report(made.unwrap());
        let found = of(&told, Subject::Size);
        assert_eq!(found.len(), 1, "{told}");
        (found[0].verdict, found[0].measured)
    };
    assert_eq!(ask(15.0).0, Verdict::Holds(Basis::Bounded));
    assert_eq!(
        ask(14.0),
        (Verdict::Fails(Basis::Bounded), Some(mm(15.0).into()))
    );
}

#[test]
fn the_volume_of_many_bodies_is_rounded_once() {
    // files hold this side as it is, and a report rounds 0.00000028 mm³ of such a body away
    let side = 1.0 + 1.0 / 2048.0;
    let bodies = (0..40).map(|k| {
        let solid = block([side, 1.0, 1.0], at(3.0 * f64::from(k), 0.0, 60.0));
        Body::new(&format!("bead-{k}"), &solid, None).unwrap()
    });
    let beads = Part::of_bodies("beads", bodies.collect()).unwrap();
    let made = verified(vec![housing(), beads.as_reference().unwrap()], vec![]);
    let folder = TempDir::new().unwrap();
    made.export(folder.path()).unwrap();
    let told = read_json(&folder.path().join("report.json"));
    let own = &told["parts"][1];
    assert_eq!(own["bodies"][7]["volume_mm3"], json!(1.000_488));
    let whole = own["volume_mm3"].as_f64().unwrap();
    assert!((whole - 40.0 * side).abs() < 1e-6, "{whole}");
}

#[test]
fn a_corner_of_a_seat_is_told_as_one_and_the_files_allow_what_was_proven_there() {
    // each wall is 0.019 mm deep in the other part, and the ball in the corner of two is wider than that
    let hole = block([10.0, 10.0, 12.0], at(0.0, 0.0, 10.0));
    let plate = block([30.0, 30.0, 10.0], at(0.0, 0.0, 5.0)).cut(&hole);
    let plate = Part::new("plate", &plate.unwrap()).unwrap();
    let square = block([10.038, 10.038, 12.0], at(0.0, 0.0, 10.0));
    let magnet = Part::reference("magnet", &square).unwrap();
    let fit = PartFit::seats(&magnet, &plate).unwrap();
    let made = verified(vec![plate, magnet], vec![fit]);
    let text = &of(made.report(), Subject::Clearance)[0].text;
    assert!(
        text.contains("In a corner where the walls of the seat meet"),
        "{text}"
    );
    assert!(!text.contains("pressed"), "{text}");
    let folder = TempDir::new().unwrap();
    made.export(folder.path()).unwrap();
    let list = read_json(&folder.path().join("parts.json"));
    let most = list["overlaps"][0]["at_most_mm"].as_f64().unwrap();
    assert!((0.02..0.03).contains(&most), "{most}");
    let judged = check_parts(folder.path(), &feruscad_check::Limits::USUAL).unwrap();
    assert!(judged.is_sound(), "{judged:?}");
}

#[test]
fn a_list_that_says_more_about_hardware_than_it_can_have_is_refused() {
    let folder = TempDir::new().unwrap();
    let made = verified(vec![housing(), motor()], vec![seat()]);
    made.export(folder.path()).unwrap();
    let path = folder.path().join("parts.json");
    let list = read_json(&path);
    let refused = |change: &dyn Fn(&mut Value)| {
        let mut list = list.clone();
        change(&mut list);
        fs::write(&path, list.to_string()).unwrap();
        Project::read(&path).unwrap_err()
    };
    let fault = refused(&|list| list["parts"][1]["pieces"] = json!(3));
    assert!(fault.reason.contains("how many pieces"), "{fault}");
    let fault = refused(&|list| {
        let part = list["parts"][1].as_object_mut().unwrap();
        let (mesh, sum) = (part.remove("mesh"), part.remove("sha256"));
        part.remove("assembled_mesh");
        let body = json!({"id": "rotor", "mesh": mesh, "sha256": sum, "pieces": 3});
        part.insert("bodies".into(), json!([body]));
    });
    assert!(fault.reason.contains("how many pieces"), "{fault}");

    // an overlap is between two parts that are there, once, and has a depth
    let one = |a: &str, b: &str, most: f64| json!({"parts": [a, b], "at_most_mm": most});
    for (overlaps, code) in [
        (json!([one("motor", "rail", 0.1)]), FaultCode::UnknownPart),
        (json!([one("motor", "motor", 0.1)]), FaultCode::BadOptions),
        (json!([one("motor", "housing", 0.0)]), FaultCode::OutOfRange),
        (
            json!([one("motor", "housing", 0.1), one("housing", "motor", 0.2)]),
            FaultCode::NameTaken,
        ),
    ] {
        let fault = refused(&|list| list["overlaps"] = overlaps.clone());
        assert_eq!(fault.code, code, "{fault}");
    }
}

#[test]
fn a_design_prints_something() {
    let fault = design(vec![motor()], vec![]).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadCount);
    assert!(fault.reason.contains("nothing to print"), "{fault}");
}

#[test]
fn an_export_counts_a_split_design_part_once() {
    let solid = block([80.0, 60.0, 40.0], Point3::ORIGIN);
    let pins = feruscad::Pins {
        count: 1,
        ..Default::default()
    };
    let seams = Seam::evenly(&solid, Direction::X, 2, feruscad::Joint::Pins(pins)).unwrap();
    let beam = Part::split("beam", &solid, seams).unwrap();
    let hardware = block([10.0, 10.0, 10.0], at(0.0, 50.0, 0.0));
    let bought = Part::reference("hardware", &hardware).unwrap();
    let made = verified(vec![beam, bought], vec![]);
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    made.export(out).unwrap();

    for name in ["beam-1", "beam-2", "beam-pin-1"] {
        assert!(out.join(format!("parts/{name}.stl")).is_file(), "{name}");
    }
    let list = read_json(&out.join("parts.json"));
    let told = read_json(&out.join("report.json"));
    assert_eq!(list["part_counts"], told["part_counts"]);
    assert_eq!(list["part_counts"], json!({"printed": 1, "reference": 1}));
}

#[test]
fn hardware_is_in_the_files_of_the_finished_object_and_in_none_to_print() {
    let gold = Color::rgb(212, 175, 55);
    let bought = motor().with_color(gold).unwrap();
    let made = verified(vec![bought, housing()], vec![seat()]);
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    let done = made.export(out).unwrap();
    assert_eq!(done.notes, [""; 0]);

    // the files to print do not know it
    let has = |name: &str| out.join(name).exists();
    assert!(has("parts/housing.stl") && !has("parts/motor.stl"));
    assert!(has("pictures/parts/housing.png") && !has("pictures/parts/motor.png"));
    let order = fs::read_to_string(out.join("part-order.json")).unwrap();
    assert!(
        order.contains("housing") && !order.contains("motor"),
        "{order}"
    );
    let names = |file: &str| -> Vec<String> {
        let all = read_file(&out.join(file), &feruscad_check::Limits::USUAL).unwrap();
        let mut names: Vec<String> = all.into_iter().map(|m| m.name).collect();
        names.sort();
        names
    };
    let project = fs::read_dir(out).unwrap().map(|e| e.unwrap().file_name());
    let mut to_print: Vec<String> = project
        .map(|name| name.into_string().unwrap())
        .filter(|name| name.ends_with(".3mf") && name != "assembly.3mf")
        .collect();
    to_print.sort();
    assert_eq!(to_print.len(), 2, "{to_print:?}");
    assert!(to_print.contains(&"plate-1.3mf".into()));
    for file in &to_print {
        assert_eq!(names(file), ["housing"], "{file}");
        let read = read_project(&out.join(file), &feruscad_check::Limits::USUAL).unwrap();
        assert!(!format!("{read:?}").contains("motor"), "{file}");
    }

    // the ones of the finished object do, where it goes
    assert_eq!(names("assembly.3mf"), ["housing", "motor"]);
    let of_part = read_file(
        &out.join("assembled/motor.stl"),
        &feruscad_check::Limits::USUAL,
    )
    .unwrap();
    let bounds = of_part[0].mesh.bounds();
    assert!((bounds.low.z + 15.0).abs() < 1e-3 && (bounds.high.z - 80.2).abs() < 1e-3);

    let list = read_json(&out.join("parts.json"));
    assert_eq!(list["part_counts"], json!({"printed": 1, "reference": 1}));
    let part = |name: &str| {
        let all = list["parts"].as_array().unwrap();
        all.iter().find(|p| p["id"] == name).unwrap().clone()
    };
    assert_eq!(part("housing")["role"], "printed");
    let own = part("motor");
    assert_eq!(own["role"], "reference");
    assert_eq!(own["color"].as_str().unwrap().to_lowercase(), "#d4af37");
    assert_eq!(own["mesh"], "assembled/motor.stl");
    assert!(own.get("print_transform").is_none(), "{own}");
    for plate in list["plates"].as_array().unwrap() {
        assert_eq!(plate["parts"], json!(["housing"]));
    }

    let told = read_json(&out.join("report.json"));
    assert_eq!(told["part_counts"], json!({"printed": 1, "reference": 1}));
    let parts = told["parts"].as_array().unwrap();
    assert_eq!(
        (&parts[0]["id"], &parts[0]["role"], &parts[0]["plate"]),
        (&json!("housing"), &json!("printed"), &json!(1))
    );
    assert_eq!(
        (&parts[1]["id"], &parts[1]["role"], &parts[1]["plate"]),
        (&json!("motor"), &json!("reference"), &Value::Null)
    );
    assert_eq!(parts.len(), 2);

    let html = fs::read_to_string(out.join("viewer.html")).unwrap();
    assert!(html.contains("\"name\":\"motor\",\"role\":\"reference\",\"color\":\"#d4af37\""));
    assert!(html.contains("\"name\":\"housing\",\"role\":\"printed\""));

    // another program judges the folder, and the list reads back
    let judged = check_parts(out, &feruscad_check::Limits::USUAL).unwrap();
    assert!(judged.is_sound(), "{judged:?}");
    let read = Project::read(&out.join("parts.json")).unwrap();
    let again = read.parts_files().unwrap();
    assert!(again.iter().any(|f| f.path() == "assembled/motor.stl"));
    for file in again {
        let there = fs::read(out.join(file.path())).unwrap();
        assert!(there == file.bytes(), "{}", file.path());
    }
    assert_eq!(made.pieces().len(), 1);

    // a CAD program gets it with its color
    let step = made.step_assembly().unwrap().write().unwrap();
    let step = StepFile::read(step.text().as_bytes()).unwrap();
    let colors: Vec<_> = step
        .bodies()
        .map(|b| (b.name().to_owned(), b.painted().unwrap().color()))
        .collect();
    let own = colors.iter().filter(|(name, _)| name.contains("motor"));
    assert!(own.clone().count() > 0, "{colors:?}");
    assert!(own.clone().all(|(_, color)| *color == Some(gold)));
}

#[test]
fn hardware_does_not_count_for_the_most_parts_of_a_picture() {
    let row = |printed: usize| {
        let one = |k: usize, name: &str, y: f64| {
            let solid = block([10.0, 10.0, 10.0], at(15.0 * k as f64, y, 5.0));
            (format!("{name}-{k}"), solid)
        };
        let printed = (0..printed).map(|k| {
            let (name, solid) = one(k, "block", 0.0);
            Part::new(&name, &solid).unwrap()
        });
        let bought = (0..5).map(|k| {
            let (name, solid) = one(k, "screw", 40.0);
            Part::reference(&name, &solid).unwrap()
        });
        let made = verified(bought.chain(printed).collect(), vec![]);
        made.pictures().unwrap()
    };
    let ten = row(10);
    assert_eq!(ten.notes, [""; 0]);
    let singles = ten.files.iter().map(|f| f.path());
    let singles: Vec<&str> = singles
        .filter(|p| p.starts_with("pictures/parts/"))
        .collect();
    assert_eq!(singles.len(), 10, "{singles:?}");
    assert!(!singles.iter().any(|p| p.contains("screw")));
    // 12 printed ones are the most with or without hardware
    assert_eq!(row(12).notes, [""; 0]);
    let said = "pictures/overview.png: it has only the first 12 of 13 parts. The others are in \
                pictures/parts";
    assert_eq!(row(13).notes, [said]);
}

#[test]
fn hardware_changes_no_plate_and_no_file_of_the_parts_that_print() {
    let alone = verified(vec![housing()], vec![]);
    let with = verified(vec![housing(), motor()], vec![seat()]);
    let files = |of: &Verified| -> Vec<(String, Vec<u8>)> {
        let all = of.files().unwrap().into_iter();
        all.map(|f| (f.path().to_owned(), f.bytes().to_vec()))
            .filter(|(path, _)| path.starts_with("plate-") || path.starts_with("parts/"))
            .collect()
    };
    assert!(files(&alone).len() >= 2);
    assert!(files(&alone) == files(&with));
    assert_ne!(alone.report().digest, with.report().digest);
}
