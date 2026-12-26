//! Standard hardware in a model, and the checks for how it sits

use feruscad::{
    BallBearing, Direction, DriveTool, Fastener, FastenerKind, HeatSetInsert, HexNut, HoleFit,
    HoleOptions, MetricSize, NemaFrame, NemaMotor, Point3, StandardSpring, Subject, ThreadOptions,
    ThreadSize, Verdict, Washer, WormOptions, mm,
};
use feruscad_lang::diagnostic::Code;
use feruscad_lang::source::Source;

use crate::exact::{assert_caught, assert_listed, assert_same, assert_wrong_unit, only_problem};
use crate::model::{errors, printed, run_with};

/// Each line of `dbg` ends so
#[track_caller]
fn assert_ends(lines: &[String], wanted: &[&str]) {
    assert_eq!(lines.len(), wanted.len());
    for (line, end) in lines.iter().zip(wanted) {
        assert!(line.ends_with(end), "{line} and not{end}");
    }
}

#[test]
fn screws_come_with_their_holes_and_the_room_for_a_tool() {
    use FastenerKind::{ButtonHead, Countersunk, HexBolt, SocketHeadCap};
    for (written, kind, size) in [
        (
            "screw(.SocketHeadCap, .M4, 16mm)?",
            SocketHeadCap,
            MetricSize::M4,
        ),
        ("screw(.ButtonHead, .M5, 16mm)?", ButtonHead, MetricSize::M5),
        (
            "screw(.Countersunk, .M2_5, 16mm)?",
            Countersunk,
            MetricSize::M2_5,
        ),
        ("bolt(.M6, 16mm)?", HexBolt, MetricSize::M6),
    ] {
        let own = Fastener::new(kind, size, mm(16.0)).unwrap();
        assert_same(
            &format!("let made = {written}.solid()?"),
            &own.solid().unwrap(),
        );
        assert_same(
            &format!("let made = {written}.hole()?"),
            &own.hole(&HoleOptions::default()).unwrap(),
        );
        assert_same(
            &format!("let made = {written}.tool_room(length: 30mm)?"),
            &own.tool_room(own.tool(), mm(30.0)).unwrap(),
        );
    }
    let own = Fastener::new(SocketHeadCap, MetricSize::M3, mm(20.0)).unwrap();
    let options = HoleOptions {
        fit: HoleFit::Coarse,
        is_recessed: false,
        grip: Some(mm(5.0)),
        tip: mm(2.0),
        ..HoleOptions::default()
    };
    let at = Point3::new(mm(3.0), mm(4.0), mm(5.0));
    let hole = own.hole(&options).unwrap();
    let place = own.place(at, -Direction::X).unwrap();
    assert_same(
        "let s = screw(.SocketHeadCap, .M3, 20mm)?
let hole = s.hole(fit: .Coarse, recessed: false, grip: 5mm, tip: 2mm)?
let made = hole.moved(s.place((3mm, 4mm, 5mm), into: -X)?)?",
        &hole.moved(place).unwrap(),
    );
    assert_same(
        "let made = screw(.SocketHeadCap, .M3, 20mm)?.tool_room(length: 30mm, tool: .Round(12mm))?",
        &own.tool_room(DriveTool::Round(mm(12.0)), mm(30.0)).unwrap(),
    );
    assert_ends(
        &printed(
            "let s = screw(.SocketHeadCap, .M4, 16mm)?
dbg(s.head().diameter)
dbg(s.seat_below((0mm, 0mm, 10mm), into: -Z).z)
dbg(clearance_hole(.M4))
dbg(thread_hole(.M4))",
        ),
        &[" = 7mm", " = 6mm", " = 4.5mm", " = 3.3mm"],
    );
    assert_listed("screw", &["FastenerKind", "MetricSize", "thread"]);
    assert_wrong_unit("let s = screw(.SocketHeadCap, .M4, 16)?");
    let small = only_problem("let s = screw(.ButtonHead, .M2, 16mm)?");
    assert_eq!(small.code, Code::Geometry);
}

#[test]
fn nuts_inserts_motors_bearings_and_springs_have_solids() {
    let insert = HeatSetInsert::new(MetricSize::M3).unwrap();
    let motor = NemaMotor {
        body_length: mm(34.0),
        ..NemaMotor::new(NemaFrame::Nema17)
    };
    let bearing = BallBearing::numbered("608").unwrap();
    let spring = StandardSpring::new(mm(6.0), mm(0.6), mm(30.0), 12.0).unwrap();
    let nut = HexNut(MetricSize::M4);
    for (written, solid) in [
        ("nut(.M4).solid()?", nut.solid()),
        (
            "nut(.M4).pocket(gap: 0.1mm, height: 4mm)?",
            nut.pocket(mm(0.1), mm(4.0)),
        ),
        ("washer(.M4).solid()?", Washer(MetricSize::M4).solid()),
        ("heat_set_insert(.M3)?.solid()?", insert.solid()),
        (
            "heat_set_insert(.M3)?.hole(spare: 1mm)?",
            insert.hole(mm(1.0)),
        ),
        ("nema_motor(.Nema17, body: 34mm).solid()?", motor.solid()),
        (
            "nema_motor(.Nema17).mount(plate: 4mm)?",
            motor.mount(mm(4.0), HoleFit::Medium, mm(0.2)),
        ),
        ("ball_bearing(\"608\")?.solid()?", bearing.solid()),
        (
            "standard_spring(outer: 6mm, wire: 0.6mm, length: 30mm, turns: 12)?.solid()?",
            spring.solid(),
        ),
    ] {
        assert_same(&format!("let made = {written}"), &solid.unwrap());
    }
    assert_ends(
        &printed(
            "dbg(ball_bearing(\"6001\")?.outer())
dbg(heat_set_insert(.M4)?.hole_diameter())
dbg(nema_motor(.Nema23).screw_places().len())
dbg(standard_spring(outer: 6mm, wire: 0.6mm, length: 30mm, turns: 12)?.needs_guide())",
        ),
        &[" = 28mm", " = 5.6mm", " = 4", " = true"],
    );
    assert_caught("", "ball_bearing(\"1234\")", "NotFound");
    assert_caught("", "heat_set_insert(.M10)", "OutOfRange");
    assert_caught(
        "",
        "nut(.M4).pocket(gap: -0.1mm, height: 4mm)",
        "OutOfRange",
    );
}

#[test]
fn a_thread_keeps_a_gap_between_its_flanks() {
    let size = ThreadSize {
        diameter: mm(12.0),
        pitch: mm(1.75),
        length: mm(10.0),
        clearance: mm(0.0),
    };
    let options = ThreadOptions::default();
    let size = size.with_flank_gap(mm(0.15), &options).unwrap();
    assert_same(
        "let gap = thread_flank_clearance(0.15mm)?
let made = threaded_rod(diameter: 12mm, pitch: 1.75mm, length: 10mm, clearance: gap)?",
        &feruscad::Solid::threaded_rod(size, &options).unwrap(),
    );
    assert_wrong_unit("let gap = thread_flank_clearance(0.15mm, half_angle: 3mm)?");
}

#[test]
fn a_wheel_wraps_around_its_worm() {
    let usual = WormOptions::new(24, mm(2.0), mm(0.2), [mm(16.0), mm(30.0)], mm(10.0));
    let throated = WormOptions {
        throated: true,
        ..usual
    };
    let sizes = "wheel_teeth: 24, module: 2mm, backlash: 0.2mm, worm_diameter: 16mm, worm_length: 30mm, wheel_thickness: 10mm";
    for (more, options) in [("", usual), (", throated: true", throated)] {
        assert_same(
            &format!("let made = worm_gears({sizes}{more})?.drive().first()"),
            &options.make().unwrap().drive.first,
        );
    }
}

/// A lid on a base with one screw
const LID: &str = "//! A lid on a base

/// How deep the head goes
input sink: Length = 0mm in -2mm..=2mm
/// The screw
input long: Length = 14mm in 5mm..=16mm
/// Whether something hangs over the screw
input blocked: Bool = false

fn build() -> Result<Design> {
    let s = screw(.Countersunk, .M3, long)?
    let at = (0mm, 0mm, 23mm)
    let hole = screw(.Countersunk, .M3, 16mm)?.hole(grip: 5mm - sink)?.moved(s.place(at, into: -Z)?)?
    let hole = hole.moved(Z * -sink)?
    let slab = rectangle(width: 30mm, height: 30mm)?
    let lid = part(\"lid\", slab.extrude(5mm)?.moved(Z * 18mm)?.cut(hole)?)?
    let base = part(\"base\", slab.extrude(18mm)?.cut(hole)?)?
    let held = check_fastener(s, at: at, into: -Z, under: lid, last: base, medium: .Plastic)?
    let height = if blocked { 40mm } else { 80mm }
    let roof = box(width: 30mm, depth: 30mm, height: 4mm, center: (0mm, 0mm, height))?
    design(parts: [base, lid, part(\"roof\", roof)?], requirements: [held])
}
";

/// The hardware answers that do not hold
fn open(sizes: &[&str]) -> Vec<String> {
    let outcome = run_with(&Source::new("lid.fcad", LID), sizes);
    let design = outcome.design.expect("a design");
    let report = match design.verify(&feruscad::Exceptions::none()) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report.clone(),
    };
    let about = [Subject::Fastener, Subject::ToolAccess];
    let own = report
        .answers
        .iter()
        .filter(|own| about.contains(&own.subject));
    assert_eq!(own.clone().count(), 7);
    own.filter(|own| own.verdict != Verdict::Holds)
        .map(|own| own.id())
        .collect()
}

#[test]
fn a_screw_is_checked_where_it_sits() {
    assert_eq!(open(&[]), Vec::<String>::new());
    assert_eq!(open(&["sink=-1mm"]), ["fastener:lid+base/0,0,23/-z/head"]);
    assert_eq!(open(&["long=8mm"]), ["fastener:lid+base/0,0,23/-z/thread"]);
    assert_eq!(open(&["blocked=true"]), ["tool-access:lid/0,0,23/-z"]);
}

#[test]
fn a_check_of_a_screw_that_gets_lost_is_told() {
    // two checks of one screw in the same parts, and only one goes into the design
    let other = "let other = check_fastener(s, at: (1mm, 0mm, 23mm), into: -Z, under: lid, last: base, medium: .Plastic)?
    dbg(other)
    let held =";
    let source = Source::new("lid.fcad", LID.replace("let held =", other));
    let outcome = run_with(&source, &[]);
    let codes: Vec<_> = errors(&outcome).iter().map(|own| own.code_text()).collect();
    assert_eq!(codes, ["lost_requirement"]);
    assert!(outcome.design.is_none());
}

/// Two checks at one place of one part. The first is about an earlier shape, and only the second goes into the design
fn asked_at_one_place(first: &str, second: &str) -> Vec<String> {
    let model = format!(
        "//! A base

fn build() -> Result<Design> {{
    let s = screw(.SocketHeadCap, .M3, 12mm)?
    let spring = standard_spring(outer: 8mm, wire: 0.8mm, length: 20mm, turns: 6)?
    let at = (0mm, 0mm, 20mm)
    let slab = rectangle(width: 30mm, height: 30mm)?
    let early = part(\"base\", slab.extrude(19mm)?)?
    let base = part(\"base\", slab.extrude(20mm)?)?
    let first = check_{first}?
    dbg(first)
    design(parts: [base], requirements: [check_{second}?])
}}
"
    );
    let outcome = run_with(&Source::new("base.fcad", model), &[]);
    errors(&outcome)
        .iter()
        .map(|own| own.code_text().to_string())
        .collect()
}

#[test]
fn a_check_of_other_hardware_at_the_same_place_does_not_stand_for_a_lost_one() {
    let screw = |on: &str, into: &str| {
        format!("fastener(s, at: at, into: {into}, under: {on}, last: {on}, medium: .Plastic)")
    };
    let spring = |on: &str, up: &str| format!("spring(spring, at: at, on: {on}, up: {up})");
    let none: [&str; 0] = [];
    let lost = ["lost_requirement"];
    // a search asks the same of each shape that it tries
    assert_eq!(
        asked_at_one_place(&screw("early", "-Z"), &screw("base", "-Z")),
        none
    );
    assert_eq!(
        asked_at_one_place(&spring("early", "Z"), &spring("base", "Z")),
        none
    );
    // another kind of hardware, and another way that it points
    assert_eq!(
        asked_at_one_place(&screw("early", "-Z"), &spring("base", "Z")),
        lost
    );
    assert_eq!(
        asked_at_one_place(&screw("early", "Z"), &spring("base", "Z")),
        lost
    );
    assert_eq!(
        asked_at_one_place(&screw("early", "X"), &screw("base", "-Z")),
        lost
    );
    assert_eq!(
        asked_at_one_place(&spring("early", "-Z"), &spring("base", "Z")),
        lost
    );
}

#[test]
fn a_slender_spring_is_told() {
    let model = "//! A spring

/// Of the post
input post: Length = 28mm in 4mm..=30mm

fn build() -> Result<Design> {
    let spring = standard_spring(outer: 8mm, wire: 0.8mm, length: 40mm, turns: 12)?
    let foot = rectangle(width: 24mm, height: 24mm)?.extrude(4mm)?
    let base = part(\"base\", foot.join(cylinder(radius: 2.9mm, height: post, at: (0mm, 0mm, 4mm))?)?)?
    design(parts: [base], requirements: [check_spring(spring, at: (0mm, 0mm, 4mm), on: base)?])
}
";
    let source = Source::new("spring.fcad", model);
    for (size, holds) in [("post=28mm", true), ("post=5mm", false)] {
        let design = run_with(&source, &[size]).design.expect("a design");
        let is_held = design.verify(&feruscad::Exceptions::none()).is_ok();
        assert_eq!(is_held, holds, "{size}");
    }
    // the spring as a part would be in its own way
    let made = "let base = part(\"base\", foot.join(";
    let model = model.replace(
        made,
        &format!("let own = part(\"own\", spring.solid()?.moved(Z * 4mm)?)?\n    {made}"),
    );
    let model = model.replace("parts: [base]", "parts: [base, own]");
    let with = model.replace("on: base)", "on: base, without: [own])");
    for (model, holds) in [(model, false), (with, true)] {
        let design = run_with(&Source::new("spring.fcad", model), &[]).design;
        let design = design.expect("a design");
        let report = match design.verify(&feruscad::Exceptions::none()) {
            Ok(verified) => verified.report().clone(),
            Err(refused) => refused.report.clone(),
        };
        let own = report
            .answers
            .iter()
            .find(|own| own.subject == Subject::Spring);
        assert_eq!(
            own.expect("an answer").verdict == Verdict::Holds,
            holds,
            "{report}"
        );
    }
}
