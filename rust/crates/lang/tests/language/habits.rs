//! Calls under the names of other languages and CAD programs. The answer shows what to write here, and it has to be right

use crate::model::{around, printed};
use bloodcad_lang::check_only;
use bloodcad_lang::diagnostic::{Code, Severity};
use bloodcad_lang::source::Source;

/// What the examples of the answers use, under the names that they use
const KNOWN: &str = "    let a = box(width: 1mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?
    let b = sphere(radius: 1mm, center: (0mm, 0mm, 0mm))?
    let face = a.find_face(faces().facing(Z))?
    let c = font.draw(\"c\", size: 5mm)?
    let drawing = c
    let path = path(from: (0mm, 0mm))?
    let plane = GROUND
    let condition = true
    let x = 2.5
    let xs = [1mm, 2mm]
    let list = xs
    let value = xs.first()
    let other = 3mm
    let place = (0mm, 0mm, 0.5mm)
    let outline = circle(radius: 1mm)?
    let side = loft([outline.on(GROUND), wire_circle(radius: 1mm, around: axis(through: place, along: Z))?])?
    let beam = bar(from: (0mm, 0mm, 0mm), to: place, radius: 1mm)
";

fn model(line: &str) -> String {
    format!(
        "//! An example\n\n/// The font\ninput font: Font = \"some.ttf\"\n/// Of another program\ninput file: File = \"some.svg\"\n/// The same\ninput scan: File = \"scan.stl\"\n\nfn f(x: Length) -> Length {{ x }}\n\nfn build() -> Result<Design> {{\n{KNOWN}    {line}\n    Err(fault(\"no design\"))\n}}\n"
    )
}

fn errors(line: &str) -> Vec<(Code, String)> {
    errors_of(model(line))
}

fn errors_of(text: String) -> Vec<(Code, String)> {
    let source = Source::new("example.bcad", text);
    check_only(&source)
        .problems
        .into_iter()
        .filter(|problem| problem.severity == Severity::Error)
        .map(|problem| {
            let text = problem.render(&source);
            (problem.code, problem.hint.unwrap_or(text))
        })
        .collect()
}

/// The code in a sentence, which stands between backticks
fn shown(hint: &str) -> impl Iterator<Item = &str> {
    hint.split('`').skip(1).step_by(2)
}

#[test]
fn a_known_name_from_elsewhere_gets_code_that_works_here() {
    let calls = [
        ("a.union(b)", "a.join(b)?"),
        ("a.subtract(b)", "a.cut(b)?"),
        ("a.intersect(b)", "a.common(b)?"),
        ("a.translate(1mm)", "a.moved((0mm, 0mm, 5mm))?"),
        ("a.rotate(1mm)", "drawing.turned(30deg)?"),
        ("a.rotated(1mm)", "a.moved(turn(30deg, around: Z))?"),
        ("a.scale(2)", "drawing.scaled(2)?"),
        ("a.flip()", "drawing.mirrored()?"),
        ("cube(1mm)", "box("),
        ("ball(1mm)", "sphere("),
        ("square(1mm)", "rectangle("),
        ("hexagon(4mm)", "`regular(sides: 6, across: 7mm)?`"),
        ("c.linear_extrude(1mm)", "drawing.extrude(1mm)?"),
        ("c.lathe()", "drawing.revolve(around: Z, on: FRONT)?"),
        ("move_to(1mm)", "path(from: (0mm, 0mm))?"),
        ("path.line_to(1mm)", "path.line((1mm, 2mm))?"),
        ("path.bezier(1mm)", "path.curve("),
        ("a.bevel(1mm)", "drawing.beveled(1mm)?"),
        ("side.thickened(1mm)", "side.with_thickness(2mm, .Back)?"),
        (
            "edges().of(faces().flat())",
            "edges().beside(faces().flat())",
        ),
        ("a.fillet_edges(1mm)", "drawing.rounded(1mm)?"),
        ("a.delete_face(1mm)", "a.without_faces("),
        (
            "a.emboss(1mm)",
            "a.raised(drawing, on: a.skin_at(at: place, up: Z)?, height: 1mm)?",
        ),
        (
            "a.knurl()",
            "a.gripped(on: a.skin_at(at: place, up: Z)?, length: 10mm)?",
        ),
        (
            "a.hollowed(1mm)",
            "a.shell(open: faces().facing(Z), wall: 2mm)?",
        ),
        ("load_stl(1)", "scan.read_stl(unit: .Millimeter)?.solid()?"),
        (
            "a.fill_holes()",
            "scan.read_stl(unit: .Millimeter)?.parts()[0].repaired()?.solid",
        ),
        (
            "a.decimate(0.5)",
            "a.with_fewer_triangles(within: 0.05mm)?.solid",
        ),
        ("a.select(1)", "a.find_face(faces().facing(Z))?"),
        ("a.select_edges()", "a.find_edges(edges().convex())?"),
        ("a.topology()", "a.edges_of(face)?"),
        ("text(\"a\")", "font.draw(\"text\", size: 5mm)?"),
        ("a.bbox()", "a.bounds()"),
        ("println(x)", "dbg(value)"),
        ("x.to_int()", "x.round()"),
        ("x.powi(2)", "x.pow(2)"),
        ("vec2(1mm, 2mm)", "(1mm, 2mm)"),
        ("vec3(1mm, 2mm, 3mm)", "(1mm, 2mm, 3mm)"),
        ("mm(2)", "x * 1mm"),
        ("inch(2)", "x * 1in"),
        ("degrees(2)", "x * 1deg"),
        ("assert(condition)", "ensure(condition, \"reason\")?"),
        ("panic(\"a\")", "return Err(fault(\"reason\"))"),
        ("value.unwrap()", "value.or(other)"),
        ("xs.map(1)", "for x in list if x > 0mm { x * 2 }"),
        ("xs.fold(1)", "for x in list with sum = 0mm { sum + x }"),
        ("xs.push(1mm)", "for x in xs { f(x) }"),
        ("xs.length()", "list.len()"),
        ("xs.get(0)", "list[0]"),
        ("xs.reverse()", "list.reversed()"),
        ("xs.max()", "for x in list with most = 0mm { max(most, x) }"),
    ];
    for (call, right) in calls {
        let told = errors(&format!("dbg({call})"));
        let [(Code::UnknownCall, hint)] = &told[..] else {
            panic!("`{call}` gives one unknown call: {told:?}");
        };
        assert!(hint.contains(right), "`{call}` is told `{right}`: {hint}");
        for code in shown(hint) {
            // a lone name or sign is no code of its own
            let whole = code.contains(['(', '*', '{', '[']);
            let code = match code {
                "a.concat(b)" => "xs.concat(xs)",
                own => own,
            };
            let line = match code {
                _ if !whole => continue,
                own if own.starts_with("return") => format!("if condition {{ {own} }}"),
                own if own.starts_with("ensure") => own.to_string(),
                own => format!("dbg({own})"),
            };
            let told = errors(&line);
            assert!(
                told.is_empty(),
                "the answer to `{call}` shows `{code}`: {told:?}"
            );
        }
    }
}

#[test]
fn a_call_on_the_wrong_kind_of_shape_says_what_works_on_it() {
    let calls = [
        ("a.turned(30deg)", "a.moved(turn(30deg, around: Z))?"),
        ("a.scaled(2)", "a.moved(stretch("),
        ("a.mirrored()", "a.moved(mirror(through: plane))?"),
        ("a.mirror(X)", "`a.moved(mirror(through: plane))?`"),
        ("a.split(plane)", "seams: [seam(plane, .Flat)?])?`"),
        (
            "edges().on(faces().flat())",
            "`edges().beside(faces().flat())`",
        ),
        ("faces().flat().edges()", "`edges().beside(faces().flat())`"),
        ("a.rounded(1mm)", "drawing.rounded(1mm)?"),
        (
            "side.thicken(faces().flat(), thickness: 1mm)",
            "`.with_thickness(2mm, .Back)?`",
        ),
        ("face.normal()", "face.outward()"),
        ("a.cylinder()", "write `solid.faces(faces().cylinder(..))?`"),
        ("drawing.cut_all([outline])", "`outline.with_holes(loops)?`"),
        (
            "direction(toward: (1, 0, 0.5))",
            "`direction(toward: (1mm, 0mm, 1mm))?`",
        ),
        ("drawing.with_holes([outline])", "`drawing.cut(hole)?`"),
        ("side.join(a)", "`.filled()?`"),
        ("beam.moved((0mm, 0mm, 1mm))", "`frame(bars)?`"),
        ("part(\"side\", side)", "`.with_thickness(2mm, .Back)?`"),
        ("loft([outline, outline])", "`outline.on(GROUND)`"),
        (
            "part(\"scan\", scan.read_stl(unit: .Millimeter)?)",
            "`.solid()?`",
        ),
        (
            "part(\"ball\", implicit_sphere(radius: 5mm)?)",
            "`.to_solid()?`",
        ),
        ("patch(path)", "`path.on(GROUND)?`"),
        ("drawing.join_all([outline])", "{ all.join(other)? }`"),
        ("outline.filled()", "leave `.filled()` out"),
        ("a.convex()", "write `solid.edges(edges().convex(..))?`"),
        (
            "a.edges()?.round()",
            "write `solid.edges(edges().round(..))?`",
        ),
        (
            "a.faces().facing(Z)",
            "write `solid.faces(faces().facing(..))?`",
        ),
    ];
    for (call, right) in calls {
        let told = errors(&format!("dbg({call})"));
        let [(Code::TypeMismatch, hint)] = &told[..] else {
            panic!("`{call}` gives one mismatch: {told:?}");
        };
        assert!(hint.contains(right), "`{call}` is told `{right}`: {hint}");
    }
}

#[test]
fn an_argument_of_another_program_says_what_it_is_here() {
    let calls = [
        (
            "cylinder(radius: 1mm, height: 2mm, at: place, axis: X)",
            "`cylinder_along(from:",
        ),
        (
            "cone(bottom: 1mm, top: 2mm, height: 2mm, at: place, along: X)",
            "`.moved(turn(90deg, around: Y))?`",
        ),
        (
            "a.shell(open: faces().facing(Z), thickness: 0.1mm)",
            "`wall:`",
        ),
        ("a.shell(faces: faces().facing(Z), wall: 0.1mm)", "`open:`"),
        ("plane(at: place, facing: -Y, right: X)", "?.with_x(X)?`"),
        ("circle(diameter: 2mm)", "`radius:`"),
        (
            "polygon(sides: 6, radius: 4mm)",
            "`regular(sides: 6, across: 7mm)?`",
        ),
        (
            "part(\"a\", a, facing: -Z)",
            "`print: turn(180deg, around: X)`",
        ),
        (
            "ellipse(width: 4mm, radius_y: 2mm)",
            "with half of the width",
        ),
        ("slot(length: 9mm, width: 2mm)", "radius: 1.5mm)?`"),
        (
            "box(width: 1mm, depth: 1mm, height: 1mm, at: place)",
            "`center:`",
        ),
        ("cylinder(radius: 1mm, height: 1mm, center: place)", "`at:`"),
        ("circle(radius: 1mm, center: (1mm, 2mm))", "`at:`"),
    ];
    for (call, right) in calls {
        let told = errors(&format!("dbg({call})"));
        let (code, hint) = &told[0];
        assert_eq!(*code, Code::UnknownArgument, "{told:?}");
        assert!(hint.contains(right), "`{call}` is told `{right}`: {hint}");
    }
    // what the hints show works
    for line in [
        "dbg(cylinder_along(from: (0mm, 0mm, 0mm), to: (9mm, 0mm, 0mm), radius: 1mm)?)",
        "dbg(cone(bottom: 1mm, top: 2mm, height: 2mm, at: place)?.moved(turn(90deg, around: Y))?)",
        "dbg(plane(at: (0mm, 0mm, 0mm), facing: -Y)?.with_x(X)?)",
        "dbg(rounded_rectangle(width: 10mm, height: 3mm, radius: 1.5mm)?)",
        "dbg(part(\"a\", a, print: turn(180deg, around: X))?)",
    ] {
        assert_eq!(errors(line), [], "{line}");
    }
}

#[test]
fn arms_on_one_line_without_a_comma_are_told_to_take_one() {
    let arms = [
        (".Some(v) => v .None => 0mm", "."),
        (".Some(v) => v.abs() .None => 0mm", "."),
        (".Some(v) => 7mm .None | .None => 0mm", "."),
        (".None => 0mm .Some(v) => v", "."),
        (".None => (0mm) .Some(at: v) => v", "."),
        (".None => 0mm Option.Some(v) => v", "Option"),
        (".None => 0mm _ => 1mm", "_"),
        (".None => 0mm other => 1mm", "other"),
    ];
    for (arms, found) in arms {
        let source = Source::new(
            "example.bcad",
            model(&format!("dbg(match value {{ {arms} }})")),
        );
        let told = check_only(&source).problems;
        let [problem] = &told[..] else {
            panic!("`{arms}` gives one problem: {told:?}");
        };
        let text = problem.render(&source);
        assert_eq!(problem.code, Code::UnexpectedToken, "{text}");
        assert!(
            text.contains("expected a comma or a new line between two arms")
                && text.contains("write `,` behind the value of each arm"),
            "{text}"
        );
        assert_eq!(&source.text()[problem.span.range()], found, "{text}");
    }
    // a line each, commas, and a case behind its type in the value are all fine
    for arms in [
        ".Some(v) => v, .None => 0mm",
        ".Some(v) => v\n .None => 0mm",
        ".Some(v) => v, .None => { dbg(FaultCode.NotFound)\n 0mm }",
    ] {
        assert_eq!(
            errors(&format!("dbg(match value {{ {arms} }})")),
            [],
            "{arms}"
        );
    }
}

#[test]
fn a_unit_as_a_call_says_which_way_it_goes() {
    let calls = [
        ("(30deg).degrees()", "`x / 1deg`"),
        ("(30deg).to_radians()", "`x / 1rad`"),
        ("(3mm).mm()", "`x / 1mm`"),
        ("(3mm).in_inches()", "`x / 1in`"),
        ("(3N).newtons()", "`x / 1N`"),
        ("(2.5).deg()", "`x * 1deg`"),
        ("millimeters(2)", "`x * 1mm`"),
        // an angle has no length, whichever way
        ("(30deg).mm()", "`bloodcad calls Angle`"),
        ("a.mm()", "`bloodcad calls Solid`"),
    ];
    for (call, right) in calls {
        let told = errors(&format!("dbg({call})"));
        let [(Code::UnknownCall, hint)] = &told[..] else {
            panic!("`{call}` gives one unknown call: {told:?}");
        };
        assert!(hint.contains(right), "`{call}` is told `{right}`: {hint}");
    }
}

#[test]
fn a_number_beside_a_length_is_told_once_and_both_ways() {
    let cases = [
        ("(1, 0mm)", "(Int, Length)"),
        ("(0mm, 2.5)", "(Length, Number)"),
        ("(1mm, 2mm, 3)", "(Length, Length, Int)"),
    ];
    for (value, ty) in cases {
        let names = if ty.matches(',').count() == 1 {
            "(p, q)"
        } else {
            "(p, q, r)"
        };
        let line = format!(
            "dbg(for i in 0..4 with both = {value} {{ let {names} = both\n dbg(q + 1mm)\n both }})"
        );
        let told = errors(&line);
        let [(Code::MissingUnit, hint)] = &told[..] else {
            panic!("`{value}` gives one missing unit: {told:?}");
        };
        assert!(
            hint.contains("write `1mm`") && hint.contains(&format!("`let both: {ty} = ..`")),
            "{hint}"
        );
    }
    let cure = "let start: (Int, Length) = (1, 0mm)
    dbg(for i in 0..4 with both = start { let (p, q) = both\n (p + 1, q + 1mm) })";
    assert_eq!(errors(cure), []);
}

#[test]
fn a_mistake_in_a_block_on_one_line_is_told_alone() {
    for line in [
        "dbg(for i in 0..4 with s = (0mm, 1mm) { (s.0 + 1mm, s.1) })",
        "let _v = for i in 0..4 with s = (0mm, 1mm) { (s.0 + 1mm, s.1) }",
        "if condition { let a = xs.0 } else { let b = 1 }",
        "let _v = if condition { xs.0 } else { 1mm }",
        "let _v = for i in 0..4 {\n        if condition { xs.0 } else { 1mm } }",
    ] {
        let told = errors(line);
        assert!(
            matches!(&told[..], [(Code::ForeignSyntax, _)]),
            "`{line}` gives one problem: {told:?}"
        );
    }
}

#[test]
fn a_loop_with_two_values_says_to_take_them_apart_inside() {
    let told = errors("dbg(for i in 0..4 with (s, k) = (0mm, 1mm) { (s, k) })");
    let [(Code::UnexpectedToken, hint)] = &told[..] else {
        panic!("one unexpected token: {told:?}");
    };
    assert!(
        hint.contains("`for i in 0..10 with both = start { let (a, b) = both .. }`"),
        "{hint}"
    );
}

#[test]
fn the_sign_for_micro_is_a_unit_behind_a_number_too() {
    for unit in ["um", "µm", "μm"] {
        assert_eq!(errors(&format!("let _size = 5{unit} + 1mm")), [], "{unit}");
    }
}

#[test]
fn the_start_of_a_comment_is_not_its_end() {
    assert_eq!(errors("/*/ anything */ dbg(1)"), []);
    let told = errors("/*/ dbg(1)");
    assert!(
        told.iter().any(|(code, _)| *code == Code::Unclosed),
        "{told:?}"
    );
}

#[test]
fn a_name_that_could_never_be_used_is_refused_where_it_is_declared() {
    let cases = [
        (
            "fn dbg(x: Length) -> Length { x }",
            Code::DuplicateName,
            "another name",
        ),
        (
            "fn Some(x: Length) -> Length { x }",
            Code::DuplicateName,
            "another name",
        ),
        (
            "struct Sides { Left: Length }",
            Code::CapitalLetter,
            "write `left`",
        ),
        (
            "enum Side { Left(Depth: Length), Right }",
            Code::CapitalLetter,
            "write `depth`",
        ),
    ];
    for (item, code, hint) in cases {
        let source = Source::new("example.bcad", format!("{item}\n\n{}", model("")));
        let problems = check_only(&source).problems;
        let found: Vec<_> = problems
            .iter()
            .filter(|own| own.severity == Severity::Error)
            .collect();
        let [problem] = &found[..] else {
            panic!("`{item}` gives one error: {found:?}");
        };
        assert_eq!(problem.code, code, "{item}");
        assert!(
            problem
                .hint
                .as_deref()
                .is_some_and(|own| own.contains(hint)),
            "{problem:?}"
        );
    }
}

#[test]
fn two_values_of_one_type_need_their_names() {
    let items = "fn area_of(w: Length, h: Length) -> Area { w * h }\n\nfn labelled(w: Length, h: Length, text: Text) -> Text { \"{w}{h}{text}\" }\n\n\
        struct Pair { w: Length, h: Length }\n\nenum Shape { Rect(w: Length, h: Length), Dot }\n\nfn joined(base: Solid, tool: Solid, by: Length) -> Length { by }\n\n";
    let told = |line: &str| {
        let source = Source::new("example.bcad", format!("{items}{}", model(line)));
        let problems = check_only(&source).problems;
        let errors = problems
            .into_iter()
            .filter(|own| own.severity == Severity::Error);
        errors
            .map(|own| (own.code, own.hint.unwrap_or_default()))
            .collect::<Vec<_>>()
    };
    for (line, hint) in [
        ("dbg(area_of(3mm, 4mm))", "write `w: 3mm, h: 4mm`"),
        ("dbg(labelled(3mm, 4mm, \"x\"))", "write `w: 3mm, h: 4mm`"),
        ("dbg(Pair(3mm, 4mm))", "write `w: 3mm, h: 4mm`"),
        ("let _s: Shape = .Rect(3mm, 4mm)", "write `w: 3mm, h: 4mm`"),
        ("dbg(joined(a, b, 1mm))", "write `base: a, tool: b`"),
    ] {
        assert_eq!(
            told(line),
            [(Code::UnnamedArgument, hint.to_string())],
            "{line}"
        );
    }
    for line in [
        "dbg(area_of(3mm, h: 4mm))",
        "dbg((3mm).area_of(4mm))",
        "let h = 4mm\n    dbg(area_of(3mm, h))",
        "dbg(a.joined(b, 1mm))",
    ] {
        assert_eq!(told(line), [], "{line}");
    }
}

#[test]
fn a_printed_failure_is_still_one_that_nobody_looked_at() {
    let [(Code::IgnoredFailure, hint)] = &errors("dbg(circle(radius: 1mm))")[..] else {
        panic!("the result is ignored");
    };
    assert!(hint.contains("`dbg(step()?)`"), "{hint}");
    for line in [
        "dbg(circle(radius: 1mm)?)",
        "match dbg(circle(radius: 1mm)) { .Ok(_) => dbg(1), .Err(_) => dbg(2) }",
        "let _loop = dbg(circle(radius: 1mm))?",
    ] {
        assert_eq!(errors(line), [], "{line}");
    }
}

#[test]
fn a_name_twice_points_at_the_first_one() {
    for (item, first, second) in [
        ("fn f(x: Int, x: Int) -> Int { x }", 5, 13),
        ("struct S { x: Int, x: Int }", 11, 19),
        ("enum E { Big, Big }", 9, 14),
    ] {
        let source = Source::new("example.bcad", format!("{item}\n\n{}", model("")));
        let problems = check_only(&source).problems;
        let twice = problems
            .iter()
            .find(|own| own.code == Code::DuplicateName)
            .expect("it is told");
        assert_eq!(
            (twice.span.start, twice.notes[0].span.start),
            (second, first),
            "{item}"
        );
    }
}

#[test]
fn a_stray_semicolon_does_not_part_a_size_from_its_text() {
    let item = "/// Along the plate\n;input width: Length = 20mm in 10mm..=30mm";
    let source = Source::new("example.bcad", format!("{item}\n\n{}", model("")));
    let checked = check_only(&source);
    assert!(!checked.is_refused(), "{:?}", checked.problems);
    assert_eq!(checked.inputs[0].doc, "Along the plate");
}

#[test]
fn a_flat_shape_lies_around_a_point() {
    for (shape, low, high) in [
        (
            "circle(radius: 2mm, at: (10mm, 5mm))",
            "(8mm, 3mm)",
            "(12mm, 7mm)",
        ),
        (
            "rectangle(width: 4mm, height: 2mm, at: (10mm, 5mm))",
            "(8mm, 4mm)",
            "(12mm, 6mm)",
        ),
        (
            "rounded_rectangle(width: 4mm, height: 2mm, radius: 1mm, at: (10mm, 5mm))",
            "(8mm, 4mm)",
            "(12mm, 6mm)",
        ),
        (
            "ellipse(radius_x: 2mm, radius_y: 1mm, at: (10mm, 5mm))",
            "(8mm, 4mm)",
            "(12mm, 6mm)",
        ),
        ("circle(radius: 2mm)", "(-2mm, -2mm)", "(2mm, 2mm)"),
    ] {
        let line = format!("let shape = {shape}?.bounds()\ndbg((shape.low(), shape.high()))");
        let printed = printed(&line);
        let [text] = &printed[..] else {
            panic!("{printed:?}")
        };
        assert!(
            text.ends_with(&format!(" = ({low}, {high})")),
            "{shape}: {text}"
        );
    }
}

#[test]
fn from_is_a_name_like_any_other() {
    let own =
        "fn way(from: Length, to: Length) -> Length {\n    let all = to - from\n    all * 2\n}\n";
    assert_eq!(errors_of(around(own)), []);
    // and still no word of this language
    let told = errors_of(around("from bloodcad import *"));
    assert!(
        told[0].1.contains("All calls are there without it"),
        "{told:?}"
    );
}

#[test]
fn a_closure_with_a_name_becomes_a_function() {
    // its calls say nothing on top
    let told = errors("let at = |x| x * 2\ndbg(at(2mm))\ndbg(at(3mm) + 1mm)");
    let [(Code::ForeignSyntax, hint)] = &told[..] else {
        panic!("{told:?}")
    };
    assert!(
        hint.contains("`fn at(x: Length) -> Length { x * 2 }`"),
        "{hint}"
    );
    let told = errors("dbg(lengths.sum(|x| x * 2))");
    assert!(told[0].1.contains("write a loop"), "{told:?}");
}

#[test]
fn a_power_behind_a_unit_names_the_unit() {
    let told = errors("dbg(200mm^2)");
    assert_eq!(told, [(Code::ForeignSyntax, "write `200mm2`".to_string())]);
    assert_eq!(errors("dbg(200mm2)"), []);
    let told = errors("dbg(width^2)");
    assert!(told[0].1.contains("`x.squared()`"), "{told:?}");
}

#[test]
fn a_list_of_loops_is_one_of_drawings() {
    let own = "fn two() -> Result<List<Drawing>> {
    let both = for i in 0..2 { circle(radius: 1mm, at: (5mm * i, 0mm))? }
    Ok(both)
}
fn half(counts: List<Number>) -> Number { counts.sum() / 2 }
fn use_them() -> Result<()> {
    dbg(two()?.len())
    dbg(half([1, 2].reversed()))
    Ok(())
}
";
    assert_eq!(errors_of(around(own)), []);
}

#[test]
fn a_whole_number_from_a_division_is_told_div() {
    for line in [
        "let half: Int = 7 / 2\ndbg(half)",
        "let digits: List<Int> = [7 / 2, 7 % 2]\ndbg(digits)",
    ] {
        let told = errors(line);
        let [(Code::TypeMismatch, hint)] = &told[..] else {
            panic!("{line}: {told:?}")
        };
        assert!(hint.contains("`a.div(b)`"), "{line}: {hint}");
    }
    // one branch of whole numbers and one of others are both numbers
    let line = "let digits = if condition { [7] } else { [17 / 10, 17 % 10] }\ndbg(digits)";
    assert_eq!(errors(line), []);
}

#[test]
fn a_name_whose_value_cannot_be_read_says_nothing_more() {
    // calls of the SDK have some of these names too, and must not be meant
    for lines in [
        "let on = |r| r * 2\n    dbg(on(5mm))",
        "let on = |r: Length| {\n        r * 2\n    }\n    dbg([on(5mm), on(6mm)])",
        "let turned = r => r * 2\n    dbg(turned(5mm).mm())",
        "let area = 5mm as Float\n    dbg(area * 2 + 1mm)",
    ] {
        let told = errors(lines);
        assert_eq!(told.len(), 1, "{lines}: {told:?}");
        assert_eq!(told[0].0, Code::ForeignSyntax, "{lines}: {told:?}");
    }
}

#[test]
fn a_short_name_is_not_taken_for_another_word() {
    // each is two letters away from a call, and none of them was meant
    for call in ["husk(1mm)", "knob(1mm)", "a.husk()"] {
        let told = errors(&format!("dbg({call})"));
        let [(Code::UnknownCall, hint)] = &told[..] else {
            panic!("`{call}` gives one unknown call: {told:?}");
        };
        assert!(hint.contains("bloodcad calls"), "`{call}`: {hint}");
    }
    // a slip of the pen still is
    let told = errors("dbg(shpere(radius: 1mm, center: place))");
    assert_eq!(told[0].1, "write `sphere`");
    let told = errors("dbg(a.jion(b))");
    assert_eq!(told[0].1, "write `join`");
}

#[test]
fn faces_that_are_kept_together_say_how_to_get_a_list() {
    let block = "let block = box(width: 9mm, depth: 9mm, height: 9mm, center: (0mm, 0mm, 0mm))?
let flat = block.find_faces(faces().flat())?
let sharp = block.find_edges(edges().convex())?
";
    let list = "`part.faces(faces().flat())?` gives a list";
    for (line, right) in [
        ("dbg(flat.len())", list),
        ("dbg(flat.count())", list),
        ("dbg(flat[0])", list),
        ("dbg(for face in flat { face.area() })", list),
        (
            "dbg(sharp.first())",
            "`part.edges(edges().convex())?` gives a list",
        ),
    ] {
        let told = errors(&format!("{block}{line}"));
        let [(_, hint)] = &told[..] else {
            panic!("`{line}` gives one error: {told:?}");
        };
        assert!(hint.contains(right), "`{line}`: {hint}");
    }
}

#[test]
fn a_list_in_a_list_a_way_in_numbers_and_a_corner_say_what_to_write() {
    let sizes = "width: 9mm, height: 9mm";
    for (line, right) in [
        ("dbg([1mm, ..[2mm, 3mm]])", "`[a, b].concat(list)`"),
        ("dbg([...[2mm, 3mm], 1mm])", "`[a, b].concat(list)`"),
        (
            "dbg(direction(1, 1, 0)?)",
            "`direction(toward: (1mm, 0mm, 1mm))?`",
        ),
        (
            &format!("dbg(rectangle({sizes}, corner: (0mm, 0mm))?)"),
            "write `at:` with its middle",
        ),
        (
            "dbg(box(width: 9mm, depth: 9mm, height: 9mm, corner: (0mm, 0mm, 0mm))?)",
            "write `center:`",
        ),
        (
            "let disks = for x in [0mm, 9mm] { circle(radius: 2mm, at: (x, 0mm))? }
    dbg(join_all(disks)?.area())",
            "for other in list with all = list[0].drawing()",
        ),
        (
            "let one = circle(radius: 2mm)?
    dbg(for x in [1mm, 2mm] with all = one { all.join(circle(radius: x)?)? })",
            "start with `one.drawing()`",
        ),
    ] {
        let told = errors(line);
        let [(_, hint)] = &told[..] else {
            panic!("`{line}` gives one error: {told:?}");
        };
        assert!(hint.contains(right), "`{line}`: {hint}");
    }
}

#[test]
fn a_case_behind_an_unknown_value_says_nothing_of_its_own() {
    // two enums have this case, and the call that would say which one is meant is not known
    let told = errors("dbg(square(2mm)?.fit(.Diamond, true))");
    let codes: Vec<Code> = told.iter().map(|(code, _)| *code).collect();
    assert_eq!(codes, [Code::UnknownCall], "{told:?}");
}

#[test]
fn a_function_that_hides_a_call_of_the_language_is_told_as_the_cause() {
    let told = |function: &str, line: &str| {
        let text =
            model(line).replace("fn f(x: Length)", &format!("{function}\n\nfn f(x: Length)"));
        let source = Source::new("example.bcad", text);
        let checked = check_only(&source);
        let mut errors = checked.problems.iter();
        let error = errors
            .find(|own| own.severity == Severity::Error)
            .expect("the call is refused");
        assert!(errors.all(|own| own.severity != Severity::Error), "{line}");
        assert_eq!(source.slice(error.notes[0].span), "size", "{line}");
        assert_eq!(
            error.hint.as_deref(),
            Some("for the `size` of the language, give the function of the model another name"),
            "{line}"
        );
        (error.code.text(), source.slice(error.span).to_string())
    };
    for (function, line) in [
        (
            "fn size() -> Length { 1mm }",
            "dbg((a.bounds().size(), size()))",
        ),
        (
            "fn size(x: Length) -> Length { x }",
            "dbg((a.bounds().size(), size(1mm)))",
        ),
        (
            "fn size() -> Length { 1mm }",
            "dbg((a.bounds().size, size()))",
        ),
    ] {
        assert_eq!(told(function, line), ("type_mismatch", "a.bounds()".into()));
    }

    // without a dot, the names tell which one was meant
    let text = model("dbg(sphere(radius: 1mm, center: place)?)").replace(
        "fn f(x: Length)",
        "fn sphere(wide: Length) -> Result<Text> { \"{wide}\" }\n\nfn f(x: Length)",
    );
    let found = errors_of(text);
    assert_eq!(found.len(), 2, "one for each call of `sphere`: {found:?}");
    for (code, hint) in found {
        assert_eq!(code.text(), "unknown_argument");
        assert!(hint.contains("another name"), "{hint}");
    }
}
