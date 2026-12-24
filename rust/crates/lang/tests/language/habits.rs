//! Calls under the names of other languages and CAD programs. The answer shows what to write here, and it has to be right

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
";

fn model(line: &str) -> String {
    format!(
        "//! An example\n\n/// The font\ninput font: Font = \"some.ttf\"\n\nfn f(x: Length) -> Length {{ x }}\n\nfn build() -> Result<Design> {{\n{KNOWN}    {line}\n    Err(fault(\"no design\"))\n}}\n"
    )
}

fn errors(line: &str) -> Vec<(Code, String)> {
    let source = Source::new("example.bcad", model(line));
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
        ("c.linear_extrude(1mm)", "drawing.extrude(1mm)?"),
        ("c.lathe()", "drawing.revolve(around: Y)?"),
        ("move_to(1mm)", "path(from: (0mm, 0mm))?"),
        ("path.line_to(1mm)", "path.line((1mm, 2mm))?"),
        ("path.bezier(1mm)", "path.curve("),
        ("a.fillet(1mm)", "drawing.rounded(1mm)?"),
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
        ("a.rounded(1mm)", "drawing.rounded(1mm)?"),
        ("a.offset(1mm)", "bloodcad calls Solid"),
        ("face.normal()", "face.outward()"),
        ("a.cylinder()", "write `solid.faces(faces().cylinder(..))?`"),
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
