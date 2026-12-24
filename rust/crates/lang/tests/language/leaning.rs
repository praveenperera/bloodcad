//! Lofts from drawing to drawing, prisms that change on the way up, and leaning walls

use bloodcad::{
    Direction, Drawing, ExtrudeOptions, LoftCourse, LoftOptions, Loop, Plane, Point3, PunchOptions,
    Solid, degrees, faces, mm,
};

use crate::exact::{assert_caught, assert_listed, assert_same, assert_wrong_unit, at};
use crate::model::printed;

fn circle(radius: f64) -> Drawing {
    Loop::circle(mm(radius)).unwrap().drawing()
}

fn rectangle(width: f64, height: f64) -> Drawing {
    let made = Loop::rectangle(mm(width), mm(height)).unwrap();
    made.drawing()
}

fn level(height: f64) -> Plane {
    Plane::ground().moved(at(0.0, 0.0, height)).unwrap()
}

/// Planes as a model writes them
const LEVELS: &str = "let middle = plane(at: (0mm, 0mm, 20mm), facing: Z)?
let top = plane(at: (0mm, 0mm, 40mm), facing: Z)?
";

#[test]
fn a_loft_goes_from_drawing_to_drawing() {
    let sections = [
        (rectangle(20.0, 20.0), level(0.0)),
        (circle(6.0), level(20.0)),
    ];
    let straight = Solid::loft(&sections, &LoftOptions::default()).unwrap();
    for course in ["", ", course: .Ruled", ", course: LoftCourse.Ruled"] {
        assert_same(
            &format!(
                "{LEVELS}let _top = top\nlet foot = rectangle(width: 20mm, height: 20mm)?\nlet made = solid_loft([(foot, GROUND), (circle(radius: 6mm)?, middle)]{course})?"
            ),
            &straight,
        );
    }
    // an outline and a drawing in one list, the pairs from a loop, and holes
    let ring = |radius: f64| circle(radius).cut(&circle(radius - 2.0)).unwrap();
    let tube = [
        (ring(10.0), level(0.0)),
        (ring(8.0), level(20.0)),
        (ring(6.0), level(40.0)),
    ];
    assert_same(
        "let sections = for i in 0..3 {
    let radius = 10mm - 2mm * i
    let ring = circle(radius)?.drawing().cut(circle(radius: radius - 2mm)?.drawing())?
    (ring, plane(at: (0mm, 0mm, 20mm * i), facing: Z)?)
}
let made = solid_loft(sections)?",
        &Solid::loft(&tube, &LoftOptions::default()).unwrap(),
    );
}

#[test]
fn a_loft_may_end_in_tips_and_swell() {
    let foot = [(rectangle(20.0, 20.0), level(20.0))];
    let tips = LoftOptions {
        start_point: Some(at(0.0, 0.0, 0.0)),
        end_point: Some(at(0.0, 0.0, 29.0)),
        ..LoftOptions::default()
    };
    assert_same(
        &format!(
            "{LEVELS}let _top = top\nlet foot = rectangle(width: 20mm, height: 20mm)?\nlet made = solid_loft([(foot, middle)], start_point: (0mm, 0mm, 0mm), end_point: (0mm, 0mm, 29mm))?"
        ),
        &Solid::loft(&foot, &tips).unwrap(),
    );

    let vase = [
        (circle(10.0), level(0.0)),
        (circle(10.0), level(20.0)),
        (circle(5.0), level(40.0)),
    ];
    let smooth = LoftOptions {
        course: LoftCourse::Smooth { bulge: mm(2.0) },
        ..LoftOptions::default()
    };
    let before = format!("{LEVELS}let wide = circle(radius: 10mm)?");
    let call = |bulge: &str| {
        format!(
            "solid_loft([(wide, GROUND), (wide, middle), (circle(radius: 5mm)?, top)], course: .Smooth({bulge}))"
        )
    };
    assert_same(
        &format!("{before}\nlet made = {}?", call("2mm")),
        &Solid::loft(&vase, &smooth).unwrap(),
    );
    assert_caught(&before, &call("0.1mm"), "Bulges");
    let one = format!("{LEVELS}let _planes = (middle, top)");
    assert_caught(
        &one,
        "solid_loft([(circle(radius: 5mm)?, GROUND)])",
        "BadSections",
    );
    assert_caught(&one, "solid_loft([])", "EmptyList");
}

#[test]
fn a_prism_changes_on_its_way_up() {
    let bar = rectangle(10.0, 6.0);
    let shaped = |plane, options: &ExtrudeOptions| bar.extrude_shaped(plane, mm(10.0), options);
    let plain = ExtrudeOptions::default();
    let lean = ExtrudeOptions {
        taper: degrees(10.0),
        ..plain
    };
    let turned = ExtrudeOptions {
        twist: degrees(45.0),
        end_scale: 0.5,
        is_eased: true,
        back: mm(2.0),
        ..plain
    };
    let calls = [
        ("height: 10mm", level(0.0), plain),
        ("10mm, taper: 10deg", level(0.0), lean),
        (
            "height: 10mm, on: plane(at: (0mm, 0mm, 3mm), facing: Z)?, twist: 45deg, end_scale: 0.5, is_eased: true, back: 2mm",
            level(3.0),
            turned,
        ),
    ];
    for (arguments, plane, options) in calls {
        assert_same(
            &format!(
                "let bar = rectangle(width: 10mm, height: 6mm)?\nlet made = bar.extrude_shaped({arguments})?"
            ),
            &shaped(plane, &options).unwrap(),
        );
    }
    let before = "let bar = rectangle(width: 10mm, height: 6mm)?";
    assert_caught(
        before,
        "bar.extrude_shaped(10mm, taper: 45deg)",
        "InsetTooLarge",
    );
    assert_caught(before, "bar.extrude_shaped(0mm)", "BadSize");
}

#[test]
fn a_punch_and_a_draft_lean_their_walls() {
    let plate = Solid::block(mm(40.0), mm(30.0), mm(8.0), Point3::ORIGIN).unwrap();
    let hole = rectangle(10.0, 10.0);
    let before = "let plate = box(width: 40mm, depth: 30mm, height: 8mm, center: (0mm, 0mm, 0mm))?
let hole = rectangle(width: 10mm, height: 10mm)?
let top = plane(at: (0mm, 0mm, 4mm), facing: Z)?
let foot = plane(at: (0mm, 0mm, -4mm), facing: Z)?
let _planes = (top, foot, hole)";
    let punched = |options| plate.punch(&hole, level(4.0), &options).unwrap();
    assert_same(
        &format!("{before}\nlet made = plate.punch(hole, on: top)?"),
        &punched(PunchOptions::default()),
    );
    assert_same(
        &format!("{before}\nlet made = plate.punch(hole, on: top, depth: 5mm, draft: 5deg)?"),
        &punched(PunchOptions {
            depth: Some(mm(5.0)),
            draft: degrees(5.0),
        }),
    );
    assert_caught(
        before,
        "plate.punch(hole, on: top, draft: 40deg)",
        "NothingLeft",
    );

    let upright = faces().at_angle(Direction::Z, degrees(90.0));
    let sides = plate.find_faces(&upright).unwrap();
    assert_same(
        &format!(
            "{before}\nlet made = plate.draft(faces().at_angle(Z, 90deg), neutral: foot, angle: 3deg)?"
        ),
        &plate.draft(sides, level(-4.0), degrees(3.0)).unwrap(),
    );
    assert_caught(
        before,
        "plate.draft(faces().facing(Z), neutral: GROUND, angle: 3deg)",
        "BadEdge",
    );
    // no face fits, which is a fault as well and not a part without a change
    assert_caught(
        before,
        "plate.draft(faces().round(), neutral: GROUND, angle: 3deg)",
        "NotFound",
    );
}

#[test]
fn a_wrong_unit_does_not_run() {
    for lines in [
        "solid_loft([(circle(radius: 5mm)?, GROUND)], course: .Smooth(5deg))?",
        "solid_loft([(circle(radius: 5mm)?, GROUND)], end_point: 5mm)?",
        "circle(radius: 5mm)?.extrude_shaped(10mm, twist: 45mm)?",
        "circle(radius: 5mm)?.extrude_shaped(10mm, end_scale: 2mm)?",
        "circle(radius: 5mm)?.extrude_shaped(10mm, back: 5deg)?",
        "sphere(radius: 9mm, center: (0mm, 0mm, 0mm))?.punch(circle(radius: 1mm)?, on: GROUND, draft: 2mm)?",
        "sphere(radius: 9mm, center: (0mm, 0mm, 0mm))?.punch(circle(radius: 1mm)?, on: GROUND, depth: 2deg)?",
        "sphere(radius: 9mm, center: (0mm, 0mm, 0mm))?.draft(faces().flat(), neutral: GROUND, angle: 2mm)?",
    ] {
        assert_wrong_unit(&format!("let _made = {lines}"));
    }
}

#[test]
fn a_model_can_look_into_a_course() {
    let lines = "let course = LoftCourse.Smooth(bulge: 0.5mm)
let text = match course {
    .Ruled => \"straight\"
    .Smooth(bulge) => \"by {bulge}\"
}
let _text = dbg(text)";
    assert_eq!(printed(lines).len(), 1);
    assert!(
        printed(lines)[0].contains("by 0.5mm"),
        "{:?}",
        printed(lines)
    );
    assert_listed(
        "solid_loft",
        &[
            "sections: List<(Drawing, Plane)>",
            "course: Option<LoftCourse>",
        ],
    );
    assert_listed(
        "extrude_shaped",
        &["twist: Option<Angle>", "back: Option<Length>"],
    );
    assert_listed("punch", &["on: Plane", "draft: Option<Angle>"]);
    assert_listed("draft", &["neutral: Plane", "angle: Angle"]);
    assert_listed("LoftCourse", &["LoftCourse.Smooth(bulge: Length)"]);
}
