//! How a model points at faces, edges and corners, and what it hears when they are not there

use std::time::{Duration, Instant};

use bloodcad_lang::diagnostic::Severity;
use bloodcad_lang::source::Source;
use bloodcad_lang::{calls, check_only};

use crate::model::{around, errors, printed, run_with};

/// A plate from the origin with a hole at a quarter of its width, both with a name
const PLATE: &str = "fn plate(long: Length, radius: Length) -> Result<Solid> {
    let plate = box(width: long, depth: 40mm, height: 5mm, center: (long / 2, 20mm, 2.5mm))?.named(\"plate\")?
    let bore = cylinder(radius, height: 9mm, at: (long / 4, 20mm, -1mm))?.named(\"bore\")?
    plate.cut(bore)
}
";

fn with_plate(lines: &str) -> String {
    let lines: Vec<String> = lines.lines().map(|line| format!("    {line}")).collect();
    format!(
        "{PLATE}
fn build() -> Result<Design> {{
    let part = plate(long: 80mm, radius: 3mm)?
{}
    design(parts: [part(\"plate\", part)?])
}}",
        lines.join("\n")
    )
}

/// The code of the fault that ends the model, and the whole message
fn fault_of(lines: &str) -> (String, String) {
    let source = Source::new("example.bcad", around(&with_plate(lines)));
    let outcome = run_with(&source, &[]);
    let [problem] = errors(&outcome)[..] else {
        panic!("one error for `{lines}`: {:#?}", outcome.checked.problems);
    };
    (problem.code_text().to_string(), problem.render(&source))
}

#[test]
fn a_name_leads_to_its_face_at_every_size() {
    let lines = "
for long in [50mm, 80mm, 200mm] {
    let part = plate(long, radius: 3mm)?
    dbg(part.face_names())
    match part.named_surface(\"bore\".side(0, of: 1))? {
        .Cylinder(axis: _, radius, hollow) => dbg((radius, hollow))
        _ => return Err(fault(\"the hole is not round\"))
    }
    let top = match part.named_surface(feature(\"plate\").end())? {
        .Flat(plane) => plane
        _ => return Err(fault(\"the top is not flat\"))
    }
    dbg(top.origin().z)
}
Ok(())";
    let once = [
        "part.face_names() = [bore, plate]",
        "(radius, hollow) = (3mm, true)",
        "top.origin().z = 5mm",
    ];
    let lines = with_plate(lines).replace("\nOk(())", "");
    let lines = lines.replace("    Ok(())\n", "");
    assert_eq!(printed(&lines), once.repeat(3));
}

#[test]
fn a_model_finds_faces_and_edges_by_what_they_are() {
    let lines = "let wall = part.find_face(faces().cylinder().with_radius(3mm))?
dbg(wall.outward().is_none())
dbg(wall.is_same(part.named_face(\"bore\".side(0, 1))?))
let rims = part.edges_of(wall)?
dbg(rims.len())
let kinds = for rim in rims {
    match rim.shape() {
        .Round(center: _, axis: _, radius, whole) => (rim.is_closed(), whole, radius, rim.angle())
        _ => (false, false, 0mm, 0deg)
    }
}
dbg(kinds)
dbg(part.first_edge(edges().closed(), .Farthest(Z))?.center().z)
let level = plane(at: (0mm, 0mm, 5mm), facing: Z)?
let rim = part.find_edge(edges().round().on_plane(level))?
let (one, other) = part.faces_of(rim)?
dbg(one.is_same(wall) || other.is_same(wall))
let top = part.find_face(faces().facing(Z))?
let (drawing, plane) = part.drawing_of(top)?
dbg((drawing.area() - top.area()).abs() < 0.2mm2)
dbg(plane.origin().z)
dbg(part.names_of(top)?)
dbg(part.find_corner(corners().at((80mm, 40mm, 5mm)))?.at())
let all = part.summary()?
dbg((all.bodies, all.faces, all.edges, all.corners))
dbg(all.bounds.high())
dbg(part.faces(faces().facing(Z).or(faces().facing(-Z)))?.len())
dbg(part.edges(edges().with_length(1mm))?.len())
dbg(part.corners()?.len())
dbg(part.nearest_on(top, (10mm, 10mm, 9mm))?)
dbg(part.neighbors_of(top)?.len())
let again = part.with_faces_named(\"wall\", wall)?
dbg(again.face_names())";
    assert_eq!(
        printed(&with_plate(lines)),
        [
            "wall.outward().is_none() = true",
            "wall.is_same(part.named_face(\"bore\".side(0, 1))?) = true",
            "rims.len() = 2",
            "kinds = [(true, true, 3mm, 90deg), (true, true, 3mm, 90deg)]",
            "part.first_edge(edges().closed(), .Farthest(Z))?.center().z = 5mm",
            "one.is_same(wall) || other.is_same(wall) = true",
            "(drawing.area() - top.area()).abs() < 0.2mm2 = true",
            "plane.origin().z = 5mm",
            "part.names_of(top)? = [plate end]",
            "part.find_corner(corners().at((80mm, 40mm, 5mm)))?.at() = (80mm, 40mm, 5mm)",
            "(all.bodies, all.faces, all.edges, all.corners) = (1, 7, 14, 8)",
            "all.bounds.high() = (80mm, 40mm, 5mm)",
            "part.faces(faces().facing(Z).or(faces().facing(-Z)))?.len() = 2",
            "part.edges(edges().with_length(1mm))?.len() = 0",
            "part.corners()?.len() = 8",
            "part.nearest_on(top, (10mm, 10mm, 9mm))? = (10mm, 10mm, 5mm)",
            "part.neighbors_of(top)?.len() = 5",
            "again.face_names() = [bore, plate, wall]",
        ]
    );
}

#[test]
fn every_condition_picks_what_it_says() {
    // how many of 7 faces, 14 edges and 8 corners fit
    let faces = [
        ("faces().flat()", 6),
        ("faces().round()", 1),
        ("faces().cone()", 0),
        ("faces().sphere()", 0),
        ("faces().torus()", 0),
        ("faces().along(X)", 2),
        ("faces().at_angle(Z, 90deg)", 4),
        ("faces().facing(Z, up_to: 90deg)", 5),
        ("faces().with_area(400mm2)", 2),
        ("faces().on_plane(GROUND)", 1),
        ("faces().named(\"plate\")", 6),
        ("faces().named(\"plate\").not(faces().along(Z))", 4),
        (
            "faces().along(Y).any_of([faces().facing(Y), faces().facing(X)])",
            1,
        ),
        ("faces().flat().and(faces().facing(X))", 1),
        ("faces().beside(faces().cylinder())", 2),
        ("faces().within((0mm, 0mm, 0mm), (80mm, 40mm, 0mm))", 1),
        ("faces().at_distance(0, from: (0mm, 0mm, 0mm))", 3),
        ("faces().among(part.faces(faces().along(X))?)", 2),
    ];
    let edges = [
        ("edges().straight()", 12),
        ("edges().curved()", 0),
        ("edges().convex()", 14),
        ("edges().concave()", 0),
        ("edges().along(Z)", 4),
        ("edges().at_angle(Z, 0deg)", 4),
        ("edges().straight().with_radius(3mm)", 0),
        ("edges().with_angle(from: 80deg, to: 100deg)", 14),
        ("edges().beside(faces().facing(Z))", 5),
        ("edges().between(faces().facing(Z), faces().cylinder())", 1),
    ];
    let corners = [("corners()", 8), ("corners().beside(faces().facing(X))", 4)];
    let ask = |kind: &str, asked: &[(&str, usize)]| -> (Vec<String>, Vec<String>) {
        asked
            .iter()
            .map(|(finder, count)| {
                let call = format!("part.{kind}({finder})?.len()");
                (format!("dbg({call})"), format!("{call} = {count}"))
            })
            .unzip()
    };
    let asked = [
        ask("faces", &faces),
        ask("edges", &edges),
        ask("corners", &corners),
    ];
    let (lines, answers): (Vec<_>, Vec<_>) = asked.into_iter().unzip();
    assert_eq!(
        printed(&with_plate(&lines.concat().join("\n"))),
        answers.concat()
    );
}

#[test]
fn what_a_model_finds_prints_in_words() {
    let lines = "dbg(part.named_surface(\"bore\".side(0, of: 1))?)
dbg(part.named_surface(\"plate\".end())?)
dbg(part.first_edge(edges().along(Y), .Nearest((0mm, 0mm, 0mm)))?.shape())
dbg(faces().round().with_radius(3mm).not(faces().facing(-Z)))
dbg(part.find_corner(corners().at((0mm, 0mm, 5mm)))?)
let order: Order = .Farthest(-X)
dbg((order, \"plate\".side(3, of: 4)))
dbg(direction(toward: (3mm, 0mm, 4mm))?)";
    let values: Vec<String> = printed(&with_plate(lines))
        .into_iter()
        .filter_map(|line| line.split_once(" = ").map(|(_, value)| value.to_string()))
        .collect();
    assert_eq!(
        values,
        [
            "Cylinder(axis: Axis(through: (20mm, 20mm, -1mm), along: Z), radius: 3mm, hollow: true)",
            "Flat(plane: Plane(at: (0mm, 0mm, 5mm), facing: Z))",
            "Straight(along: Y)",
            "round, round with a radius of 3 mm, other than (facing (0, 0, -1))",
            "Corner(0mm, 0mm, 5mm)",
            "(Farthest(-X), plate side 3 of 4)",
            "(0.6, 0, 0.8)",
        ]
    );
}

#[test]
fn a_shape_and_a_condition_have_the_same_name_without_mixing() {
    let source = |line: &str| Source::new("example.bcad", around(line));
    // without a dot it is the shape, which wants its sizes by name
    let told = check_only(&source("dbg(cylinder(4mm, 5mm, (0mm, 0mm, 0mm))?)"));
    assert_eq!(told.problems[0].code_text(), "unnamed_argument");
    let told = check_only(&source("dbg(cylinder(height: 5mm, at: (0mm, 0mm, 0mm))?)"));
    assert_eq!(told.problems[0].message, "`cylinder` needs `radius`");
    assert_eq!(
        printed(
            "dbg(cylinder(radius: 4mm, height: 5mm, at: (0mm, 0mm, 0mm))?.bounds().size().z)\ndbg(faces().cylinder())"
        ),
        [
            "cylinder(radius: 4mm, height: 5mm, at: (0mm, 0mm, 0mm))?.bounds().size().z = 5mm",
            "faces().cylinder() = part of a cylinder",
        ]
    );
    // with a value that it works on, it is the condition, also where another call takes more
    assert_eq!(
        printed("dbg(cylinder(faces()))\ndbg(sphere(finder: faces()))"),
        [
            "cylinder(faces()) = part of a cylinder",
            "sphere(finder: faces()) = part of a ball",
        ]
    );
    // where no call takes all values, the one that fits the first says what is wrong
    for (line, code, message) in [
        (
            "dbg(cylinder(faces(), radius: 4mm))",
            "unknown_argument",
            "`cylinder` has no `radius`",
        ),
        (
            "dbg(cylinder(faces(), radius: \"wide\"))",
            "unknown_argument",
            "`cylinder` has no `radius`",
        ),
        (
            "dbg(area(4mm))",
            "type_mismatch",
            "`area` does not work on a Length",
        ),
        (
            "dbg(area(sphere(radius: 4mm, center: (0mm, 0mm, 0mm))))",
            "ignored_failure",
            "this step can fail, so it has no value yet",
        ),
        (
            "dbg(part(true, name: \"lid\")?)",
            "type_mismatch",
            "`solid` of `part` is a Solid, and this is a Bool",
        ),
        (
            "dbg(with_radius(radius: 4mm))",
            "missing_argument",
            "`with_radius` needs a value that it works on",
        ),
        // values go in order, and one that only fits a parameter that always takes its name asks for that
        (
            "let own = box(width: 9mm, depth: 9mm, height: 9mm, center: (0mm, 0mm, 0mm))?\ndbg(blend(own, own, 2mm)?)",
            "unnamed_argument",
            "this could be `radius` or `cell` of `blend`",
        ),
        // no name helps a value that fits nowhere
        (
            "let own = box(width: 9mm, depth: 9mm, height: 9mm, center: (0mm, 0mm, 0mm))?\ndbg(blend(own, own, \"wide\")?)",
            "type_mismatch",
            "`beside` of `blend` is an Option<Faces>, and this is a Text",
        ),
    ] {
        let told = check_only(&source(line)).problems;
        let [problem] = &told[..] else {
            panic!("{line}: {told:#?}");
        };
        assert_eq!(
            (problem.code_text(), &*problem.message),
            (code, message),
            "{line}"
        );
    }
    // a surface is only an answer, and a wire can be flat as well as a joint
    assert_eq!(
        printed("let joint = Joint.Flat\ndbg(joint)"),
        ["joint = Flat"]
    );
    let told = check_only(&source("dbg(.Flat)"));
    let hint = told.problems[0].hint.as_deref();
    assert_eq!(hint, Some("write `SpringWire.Flat` or `Joint.Flat`"));
}

#[test]
fn a_search_without_a_result_says_what_is_near() {
    for (line, code, says) in [
        (
            "dbg(part.find_face(faces().cylinder().with_radius(3.2mm))?)",
            "not_found",
            "the nearest is the hollow cylinder face",
        ),
        (
            "dbg(part.find_edges(edges().closed().with_length(1mm))?)",
            "not_found",
            "round edge with a radius of 3 mm",
        ),
        (
            "dbg(part.find_edge(edges().closed())?)",
            "several",
            "2 edges are without ends",
        ),
        (
            "dbg(part.faces(faces().with_radius(-1mm))?)",
            "out_of_range",
            "radius",
        ),
        ("dbg(part.faces(faces().any_of([]))?)", "empty_list", ""),
        (
            "dbg(part.named_faces(\"boar\")?)",
            "unknown_face_name",
            "bore, plate",
        ),
        (
            "dbg(part.named_edges(\"plate\".start(), \"plate\".end())?)",
            "not_beside",
            "edge nearest to the other face",
        ),
        (
            "dbg(part.named_surface(\"bore\".side(0, of: 4))?)",
            "other_sides",
            "",
        ),
        (
            "dbg(\"bore\".side(-1, of: 1))",
            "bad_index",
            "has no side -1",
        ),
        ("dbg(part.named(\"plate\")?)", "name_taken", ""),
        ("dbg(part.named(\" \")?)", "bad_name", ""),
        ("dbg(part.named_surface(\"plate\")?)", "several", ""),
        (
            "dbg(plate(long: 80mm, radius: 4mm)?.edges_of(part.find_face(faces().cylinder())?)?)",
            "wrong_solid",
            "cylinder face with a radius of 4 mm",
        ),
        (
            "dbg(part.drawing_of(part.find_face(faces().cylinder())?)?)",
            "not_flat",
            "",
        ),
    ] {
        let (own, message) = fault_of(line);
        assert_eq!(own, code, "{line}\n{message}");
        assert!(message.contains(says), "`{says}` in\n{message}");
    }
}

#[test]
fn a_description_cannot_grow_without_an_end() {
    for (line, step) in [
        (
            "for i in 0..60 with all = faces() { all.flat().or(all) }",
            "all.flat().or(all)",
        ),
        (
            "for i in 0..60 with all = edges() { all.round().any_of([all, all]) }",
            "all.round().any_of([all, all])",
        ),
        // one inside of the other, which would use the stack up
        (
            "for i in 0..90000 with all = faces().flat() { faces().beside(all) }",
            "faces().beside(all)",
        ),
        (
            "for i in 0..60 with all = edges().round() { all.between(faces().flat(), faces().flat()) .and(all) }",
            "all.between(faces().flat(), faces().flat()) .and(all)",
        ),
    ] {
        let source = Source::new("example.bcad", around(&format!("dbg({line})")));
        let outcome = run_with(&source, &[]);
        let [problem] = errors(&outcome)[..] else {
            panic!("one error for `{line}`");
        };
        assert_eq!(problem.code_text(), "list_too_long");
        assert_eq!(source.slice(problem.span), step);
        assert_eq!(
            problem.message,
            "this description has more than 1000 conditions"
        );
    }
}

#[test]
fn the_longest_description_still_finds_its_faces() {
    for (condition, count) in [("beside", 7), ("and", 1)] {
        let lines = format!(
            "let all = for i in 0..998 with all = faces().facing(Z) {{ faces().{condition}(all) }}
dbg(part.faces(all)?.len())"
        );
        assert_eq!(
            printed(&with_plate(&lines)),
            [format!("part.faces(all)?.len() = {count}")]
        );
    }
}

#[test]
fn the_axis_of_a_hole_can_be_read_and_used() {
    let lines = "let axis = match part.named_surface(\"bore\".side(0, of: 1))? {
    .Cylinder(axis, ..) => axis
    _ => return Err(fault(\"the hole is not round\"))
}
dbg((axis.through().x, axis.through().y))
let pin = cylinder(radius: 1mm, height: 2mm, at: (axis.through().x, axis.through().y, 0mm))?
dbg(pin.moved(turn(90deg, around: axis(through: axis.through(), along: axis.direction())))?.bounds().center().x)";
    assert_eq!(
        printed(&with_plate(lines)),
        [
            "(axis.through().x, axis.through().y) = (20mm, 20mm)",
            "pin.moved(turn(90deg, around: axis(through: axis.through(), along: axis.direction())))?.bounds().center().x = 20mm",
        ]
    );
}

#[test]
fn a_case_that_the_sdk_only_answers_is_found_without_its_type() {
    let lines = "match part.find_face(faces().round().flat()) {
    Ok(_) => return Err(fault(\"no face is both\"))
    Err(f) => {
        dbg(.NotFound == f.code())
        let same = .NotFound
        dbg(f.code() == same)
    }
}";
    assert_eq!(
        printed(&with_plate(lines)),
        [".NotFound == f.code() = true", "f.code() == same = true"]
    );
}

#[test]
fn a_description_pays_before_it_copies_what_it_holds() {
    // a list holds one description many times without a copy, and `any_of` would copy each of them
    let of_faces = "let one = part.find_face(faces().facing(Z))?
let these = for _i in 0..20000 { one }
let some = faces().among(these)
let many = for _i in 0..2000 { some }
let _all = faces().any_of(many)";
    let of_conditions = "let long = for _i in 0..998 with all = faces() { all.flat() }
let many = for _i in 0..100000 { long }
let _all = faces().any_of(many)";
    // descriptions without conditions take room too
    let of_nothing = "let empty = for _i in 0..20000 { faces() }
let _all = faces().any_of(empty)";
    for (lines, at) in [
        (of_faces, "faces().any_of(many)"),
        (of_conditions, "faces().any_of(many)"),
        (of_nothing, "faces().any_of(empty)"),
    ] {
        let source = Source::new("example.bcad", around(&with_plate(lines)));
        let start = Instant::now();
        let outcome = run_with(&source, &[]);
        assert!(start.elapsed() < Duration::from_secs(5), "{at}");
        let [problem] = errors(&outcome)[..] else {
            panic!("one error for `{at}`");
        };
        assert_eq!(problem.code_text(), "list_too_long");
        assert_eq!(source.slice(problem.span), at);
    }
}

#[test]
fn a_choice_in_the_wrong_form_says_what_to_write() {
    for (line, found, hint) in [
        (
            "part.find_faces(\"post\")",
            "Text",
            "`faces().named(\"post\")`",
        ),
        (
            "part.find_faces(\"post\".end())",
            "FaceName",
            "`faces().named(\"post\")`",
        ),
        (
            "part.find_edges(faces().flat())",
            "FaceFinder",
            "`edges().beside(faces().flat())`",
        ),
        (
            "part.faces(edges().round())",
            "EdgeFinder",
            "`solid.find_edges(..)?`",
        ),
        (
            "part.find_face(.Largest)",
            "Order",
            "`solid.first_face(faces(), .Largest)?`",
        ),
        (
            "part.find_edge(.Largest)",
            "Order",
            "`solid.first_edge(edges(), .Largest)?`",
        ),
        (
            "part.edges_of(faces().round())",
            "FaceFinder",
            "`solid.find_face(faces().facing(Z))?`",
        ),
        (
            "part.edges_of(\"post\".end())",
            "FaceName",
            "`solid.named_face(\"post\".end())?`",
        ),
        (
            "part.faces_of(edges().round())",
            "EdgeFinder",
            "`solid.find_edge(edges().closed())?`",
        ),
        (
            "part.fillet(faces().flat(), radius: 1mm)?",
            "FaceFinder",
            "`edges().beside(faces().flat())`",
        ),
        (
            "part.fillet(part.edges()?, radius: 1mm)?",
            "List<Edge>",
            "`edges().among(list)`",
        ),
        (
            "part.chamfer(1mm, size: 1mm)?",
            "Length",
            "`edges().along(Z)`",
        ),
        (
            "part.fillet(radius: 1mm)?",
            "",
            "say which edges, as in `edges().along(Z)`",
        ),
        (
            "part.with_faces_named(\"a\", feature(\"b\"))",
            "FaceName",
            "`faces().named(\"post\")`",
        ),
        (
            "part.with_faces_named(\"a\", part.faces()?)",
            "List<Face>",
            "`faces().among(list)`",
        ),
        ("faces().facing((0, 0, 1))", "(Int, Int, Int)", "`-Z`"),
        (
            "faces().facing((0mm, 0mm, 1mm))",
            "Point3",
            "`direction(toward: (1mm, 0mm, 1mm))?`",
        ),
        ("faces().facing(up)", "", "`Z`"),
        (
            "part.find_face(faces())? == part.find_face(faces())?",
            "Face",
            "`a.is_same(b)`",
        ),
        ("part == part", "Solid", "compare sizes"),
        (
            "part.find_face(faces())? < part.find_face(faces())?",
            "Face",
            "compare sizes",
        ),
        ("\"a\" < \"b\"", "Text", "it has no order"),
        ("Fit.Press < Fit.Snug", "Fit", "it has no order"),
        (
            "part.faces()?.flat()",
            "List<Face>",
            "`solid.faces(faces().flat(..))?`",
        ),
        ("[1mm].flat()", "List<Length>", "leave `.flat()` out"),
        (
            "faces(finder: faces().flat())",
            "",
            "`faces(solid: Solid, finder: Option<FaceFinder>) ->",
        ),
        (
            "part.named_surface(\"post\")? == .Free",
            "Surface",
            "`match`",
        ),
        ("edges().round(3mm)", "one more value", "leave it out"),
        (
            "match part.named_surface(\"post\")? { .Flat(plane) => plane }",
            "none for .Cylinder",
            "`_ => ..` for the others",
        ),
    ] {
        let source = Source::new("example.bcad", around(&with_plate(&format!("dbg({line})"))));
        let problems = check_only(&source).problems;
        let [problem] = &problems[..] else {
            panic!("one error for `{line}`: {problems:#?}");
        };
        let told = problem.found.clone().unwrap_or_default();
        assert!(told.starts_with(found), "{line}: found {told}");
        let told = problem.hint.clone().unwrap_or_default();
        assert!(told.contains(hint), "{line}: {told}");
        // what stands in backticks for a whole step is right by itself
        for code in told.split('`').skip(1).step_by(2) {
            if !code.contains('(')
                || code.starts_with('.')
                || code.contains("..")
                || code.contains("a.")
                || code.contains("->")
            {
                continue;
            }
            let code = code.replace("solid.", "part.").replace(
                "list",
                if code.starts_with("edges") {
                    "part.edges()?"
                } else {
                    "part.faces()?"
                },
            );
            let source = Source::new("example.bcad", around(&with_plate(&format!("dbg({code})"))));
            let mut problems = check_only(&source).problems;
            problems.retain(|own| own.severity == Severity::Error);
            assert!(problems.is_empty(), "`{code}`: {problems:#?}");
        }
    }
}

#[test]
fn a_type_of_the_language_is_taken() {
    let lines = "enum Edge { Sharp, Round }\nfn size(edge: Edge) -> Length { match edge { .Sharp => 0mm, .Round => 1mm } }";
    let source = Source::new("example.bcad", around(lines));
    let told: Vec<_> = check_only(&source)
        .problems
        .into_iter()
        .map(|problem| (problem.code_text().to_string(), problem.message))
        .collect();
    assert_eq!(
        told,
        [(
            "duplicate_name".to_string(),
            "`Edge` is a type of the language".to_string()
        )]
    );
}

#[test]
fn the_list_of_calls_shows_what_an_answer_holds() {
    let of = |search: &str| -> Vec<String> {
        let all = calls(Some(search));
        all.into_iter().map(|call| call.signature).collect()
    };
    let surface = of("Surface");
    for line in [
        "surface(face: Face) -> Surface",
        "named_surface(solid: Solid, name: FaceName) -> Result<Surface>",
        "Surface.Flat(plane: Plane)",
        "Surface.Cylinder(axis: Axis, radius: Length, hollow: Bool)",
        "Surface.Free",
    ] {
        assert!(
            surface.iter().any(|own| own == line),
            "{line}: {surface:#?}"
        );
    }
    let summary = of("Summary");
    assert!(summary.contains(&"summary(solid: Solid) -> Result<Summary>".to_string()));
    assert!(summary.contains(&"Summary.bounds: Bounds3".to_string()));
}
