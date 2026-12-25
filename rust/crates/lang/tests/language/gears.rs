//! Gears and what they run with

use feruscad_lang::check_only;
use feruscad_lang::diagnostic::Code;
use feruscad_lang::source::Source;

use crate::model::{around, errors, printed, run_with};

const PAIR: &str =
    "let small = gear(teeth: 20, module: 2mm, backlash: 0.2mm, thickness: 6mm, bore: 5mm)?
let large = small.mate(teeth: 40, bore: 8mm)?
";

/// What stands behind the equals signs
fn values_of(lines: &str) -> Vec<String> {
    let value = |text: String| text.split_once(" = ").map(|(_, value)| value.to_string());
    printed(lines).into_iter().filter_map(value).collect()
}

#[test]
fn two_gears_run_together_and_a_ring_runs_around_one() {
    // a gear is as many modules wide as it has teeth, and its tips stand out by one module
    let lines =
        "let _sizes = dbg([small.pitch_diameter(), small.tip_diameter(), small.root_diameter()])
let _teeth = dbg(large.teeth())
let mesh = small.mesh(large)?
let _apart = dbg(mesh.center_distance)
let _runs = dbg(mesh.contact > 1.2)
let moved = large.solid().moved(mesh.place)?
let _middle = dbg((moved.bounds().center().x / 1mm).round())
let ring = small.ring_around(teeth: 60, rim: 4mm)?
let _around = dbg(small.mesh(ring)?.center_distance)
let same = ring_gear(teeth: 60, module: 2mm, backlash: 0.2mm, thickness: 6mm, rim: 4mm)?
let _rim = dbg((same.solid().bounds().size().x / 1mm).round())
let rack = small.rack(teeth: 10, rim: 4mm)?
let _way = dbg(match rack.follow() { .Slide(along, per_turn) => per_turn, _ => 0mm })";
    let values = values_of(&format!("{PAIR}{lines}"));
    // the ring is 60 modules of 2 mm, with feet of 1.25 modules and a rim of 4 mm on both sides, and
    // a turn of the gear moves the rack by 40 pi
    assert_eq!(
        values,
        [
            "[40mm, 44mm, 35mm]",
            "40",
            "60mm",
            "true",
            "60",
            "40mm",
            "133",
            "125.663706mm"
        ]
    );
}

#[test]
fn drives_at_an_angle_turn_as_their_teeth_say() {
    let lines = "let bevels = bevel_gears(teeth: 20, mate_teeth: 20, module: 2mm, tooth_length: 8mm, backlash: 0.2mm)?
let _cones = dbg(bevels.cones())
let _both = dbg(bevels.drive().assembly(\"corner\")?.parts()?.len())
let worm = worm_gears(wheel_teeth: 24, module: 2mm, backlash: 0.2mm, worm_diameter: 20mm, worm_length: 36mm, wheel_thickness: 10mm)?
let _slow = dbg(worm.reduction())
let _lead = dbg((worm.lead_angle() / 1deg * 10).round())
let _halves = dbg(worm.halves()?.len())
let steps = step_drive(steps: 6, distance: 50mm, pin: 6mm, gap: 0.4mm)?
let _turned = dbg([steps.wheel_turn(0deg), steps.wheel_turn(180deg)])";
    // a thread that climbs by one pitch of 2 pi around 20 mm leans by asin(2 / 20)
    assert_eq!(
        values_of(lines),
        ["[45deg, 45deg]", "2", "24", "57", "2", "[0deg, -30deg]"]
    );
}

#[test]
fn planets_go_around_a_sun_in_parts_or_in_one_piece() {
    let lines = "let gears = planetary_gears(sun_teeth: 18, planet_teeth: 18, planets: 3, module: 1.5mm, backlash: 0.3mm, thickness: 10mm, rim: 4mm, torque: 100N * 1mm)?
let _ring = dbg(gears.ring().teeth())
let _slow = dbg(gears.reduction())
let _places = dbg(gears.planet_places().len())
let _apart = dbg(gears.center_distance())
let _bends = dbg(match gears.stress() { .Some(stress) => stress.sun.bending > 0MPa, .None => false })
let set = planetary_set(sun_teeth: 18, planet_teeth: 18, planets: 3, module: 1.5mm, gap: 0.3mm, thickness: 10mm, rim: 4mm, lean: .Herringbone(20deg, .Right))?
let _gap = dbg(set.gap())
let _part = dbg(set.part(\"gear\")?)";
    // the ring has the teeth of the sun and twice those of a planet, and one turn of the planets
    // takes 1 + 54 / 18 of the sun
    let values = values_of(lines);
    assert_eq!(values[..6], ["54", "4", "3", "27mm", "true", "0.3mm"]);
    assert_eq!(values[6], "Part(gear, 1 bodies, 0 seams)");
}

#[test]
fn gears_that_cannot_run_say_what_would() {
    let cases = [
        (
            "gear(teeth: 8, module: 2mm, backlash: 0.2mm, thickness: 6mm)?",
            "`undercut: .Allowed`",
        ),
        (
            "gear(teeth: -4, module: 2mm, backlash: 0.2mm, thickness: 6mm)?",
            "teeth",
        ),
        (
            "small.ring_around(teeth: 22, rim: 4mm)?",
            "give the ring 26 teeth",
        ),
    ];
    for (call, right) in cases {
        let source = Source::new("example.fcad", around(&format!("{PAIR}dbg({call})")));
        let outcome = run_with(&source, &[]);
        let told = errors(&outcome);
        let [problem] = &told[..] else {
            panic!("`{call}` gives one error: {told:?}");
        };
        let text = problem.render(&source);
        assert!(text.contains(right), "`{call}` is told {right}: {text}");
        assert!(
            call.starts_with(&source.text()[problem.span.range()]),
            "{text}"
        );
    }
}

#[test]
fn a_gear_is_no_solid_and_a_wrong_name_says_what_it_is_here() {
    let cases = [
        ("part(\"a\", small)?", Code::TypeMismatch, "`.solid()`"),
        (
            "small.cut(large.solid())?",
            Code::TypeMismatch,
            "`.solid()`",
        ),
        (
            "gear(teeth: 9, module: 2mm, backlash: 0.2mm, height: 6mm)?",
            Code::UnknownArgument,
            "`thickness:`",
        ),
        (
            "gear(teeth: 9, diameter: 9mm, backlash: 0.2mm, thickness: 6mm)?",
            Code::UnknownArgument,
            "as many modules wide",
        ),
        (
            "gear(teeth: 9, module: 1mm, clearance: 0.2mm, thickness: 6mm)?",
            Code::UnknownArgument,
            "`backlash:`",
        ),
        (
            "gear(teeth: 9, module: 1mm, backlash: 0.2mm, thickness: 6mm, helix_angle: 20deg)?",
            Code::UnknownArgument,
            "`lean: .Helical(20deg, .Right)`",
        ),
        (
            "gear(teeth: 9, module: 1mm, backlash: 0.2mm, thickness: 6mm, lean: 20deg)?",
            Code::TypeMismatch,
            "`.Helical(20deg, .Right)`",
        ),
        ("spur_gear(20)", Code::UnknownCall, "`gear(teeth: 20"),
        ("internal_gear(20)", Code::UnknownCall, "`gear.ring_around("),
        ("geneva(6)", Code::UnknownCall, "`step_drive(steps: 6"),
        ("worm(6)", Code::UnknownCall, "`worm_gears("),
        ("planetary(6)", Code::UnknownCall, "`planetary_gears("),
    ];
    for (call, code, right) in cases {
        let source = Source::new("example.fcad", around(&format!("{PAIR}dbg({call})")));
        let told = check_only(&source).problems;
        let problem = told.first().expect("a problem");
        assert_eq!(problem.code, code, "{call}: {}", problem.render(&source));
        let hint = problem.hint.as_deref().unwrap_or_default();
        assert!(hint.contains(right), "`{call}` is told {right}: {hint}");
    }
    // the calls that the hints show
    for call in [
        "gear(teeth: 20, module: 2mm, backlash: 0.2mm, thickness: 6mm, lean: .Helical(20deg, .Right))?",
        "small.ring_around(teeth: 60, rim: 4mm)?",
        "ring_gear(teeth: 60, module: 2mm, backlash: 0.2mm, thickness: 6mm, rim: 4mm)?",
        "step_drive(steps: 6, distance: 50mm, pin: 6mm, gap: 0.4mm)?",
        "worm_gears(wheel_teeth: 24, module: 2mm, backlash: 0.2mm, worm_diameter: 20mm, worm_length: 36mm, wheel_thickness: 10mm)?",
        "planetary_gears(sun_teeth: 18, planet_teeth: 18, planets: 3, module: 2mm, backlash: 0.2mm, thickness: 8mm, rim: 4mm)?",
    ] {
        let _made = printed(&format!("{PAIR}dbg({call})"));
    }
}
