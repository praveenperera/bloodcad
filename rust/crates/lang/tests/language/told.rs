//! What directions, fonts and parts of files tell about themselves

use bloodcad::{
    Body, Color, Design, Exceptions, Filament, Font, MeshFile, Part, Point3, Printer, Solid, mm,
    write_stl_text,
};
use bloodcad_lang::source::Source;
use bloodcad_lang::{Job, Limits, run};

use crate::exact::{assert_caught, assert_listed, assert_same, assert_wrong_unit, at};
use crate::model::{around, errors, printed};
use crate::shapes::told_with;

#[test]
fn a_direction_has_three_shares() {
    let way = bloodcad::Direction::toward(at(1.0, -2.0, 0.5)).unwrap();
    let [x, y, z] = [way.x(), way.y(), way.z()].map(|share| 5.0 * share.abs());
    assert_same(
        "let way = direction(toward: (1mm, -2mm, 0.5mm))?
let made = box(width: 5mm * way.x.abs(), depth: 5mm * way.y().abs(), height: 5mm * way.z().abs(), center: (0mm, 0mm, 0mm))?",
        &Solid::block(mm(x), mm(y), mm(z), Point3::ORIGIN).unwrap(),
    );
    let found = printed("let way = -Y\nlet _all = dbg((way.x(), way.y(), way.z()))");
    assert!(found[0].ends_with("(0, -1, 0)"), "{found:?}");
    // a share has no unit
    assert_wrong_unit("let _made = sphere(radius: X.x(), center: (0mm, 0mm, 0mm))?");
    for name in ["x", "y", "z"] {
        assert_listed(name, &["direction: Direction", "Number"]);
    }
    assert_caught("", "direction(toward: (0mm, 0mm, 0mm))", "Degenerate");
}

/// What `dbg` prints in lines that have a font, or the code of the first error
fn with_font(lines: &str) -> Vec<String> {
    let text = around(&format!(
        "/// Letters\ninput font: Font = \"any.ttf\"\nfn all() -> Result<Bool> {{\n{lines}\ntrue\n}}\nlet _all = all()"
    ));
    let source = Source::new("example.bcad", text);
    let outcome = run(&Job {
        source: &source,
        sizes: &[],
        printer: Printer::unmeasured(),
        limits: Limits::default(),
        read: &|_| Ok(include_bytes!("../../../../../fonts/inter/Inter-Bold-subset.ttf").to_vec()),
    });
    if let Some(error) = errors(&outcome).first() {
        return vec![error.code_text().to_string()];
    }
    outcome.log.into_iter().map(|(_, text)| text).collect()
}

#[test]
fn a_font_knows_its_letters() {
    let bytes = include_bytes!("../../../../../fonts/inter/Inter-Bold-subset.ttf");
    let font = Font::parse(bytes).unwrap();
    let caught = |text: &str| {
        format!("match font.has(\"{text}\") {{ Ok(_) => \"one\", Err(own) => \"{{own.code}}\" }}")
    };
    let found = with_font(&format!(
        "let _own = dbg(font.has(\"A\")?)
let _other = dbg(font.has(\"\u{6f22}\")?)
let _many = dbg({})
let _none = dbg({})",
        caught("AB"),
        caught("")
    ));
    let wanted = [
        font.has('A').unwrap().to_string(),
        font.has('\u{6f22}').unwrap().to_string(),
        // a text of another length is no character, and gets no yes
        "BadCount".into(),
        "BadCount".into(),
    ];
    assert_eq!([&*wanted[0], &*wanted[1]], ["true", "false"]);
    assert_eq!(found.len(), wanted.len(), "{found:?}");
    for (found, wanted) in found.iter().zip(wanted) {
        assert!(found.ends_with(&wanted), "{found} and not {wanted}");
    }
    assert_eq!(with_font("let _own = font.has(2mm)?"), ["type_mismatch"]);
    assert_listed("has", &["character: Text", "Result<Bool>"]);
}

#[test]
fn a_part_of_a_file_tells_what_the_file_says() {
    let ink = Filament::new(3, "red", Color::rgb(200, 0, 10)).unwrap();
    let block = Solid::block(mm(10.0), mm(20.0), mm(30.0), at(0.0, 0.0, 15.0)).unwrap();
    let body = Body::new("block", &block, &ink).unwrap();
    let parts = vec![Part::of_bodies("block", vec![body]).unwrap()];
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap();
    let verified = design.verify(&Exceptions::none()).unwrap();
    let files = verified.files().unwrap();
    let file = files.iter().find(|own| own.path().ends_with("design.3mf"));
    let bytes = file.expect("the project of the design").bytes();

    let lines = "let own = file.read_3mf()?.parts()[0]
let _color = dbg(own.color())
let _triangles = dbg(own.triangle_count())
let _ink = dbg(filament(slot: 3, name: \"red\", color: own.color().or(rgb(0, 0, 0)))?)";
    let part = MeshFile::threemf(bytes).unwrap().parts()[0].clone();
    assert_eq!(part.color(), Some(Color::rgb(200, 0, 10)));
    let found = told_with(bytes, lines).expect("the file is right");
    assert_eq!(
        found[..2],
        ["Some(rgb(200, 0, 10))", &part.triangle_count().to_string()]
    );
    assert_eq!(found.len(), 3);
    let material = told_with(
        bytes,
        "let _own = dbg(file.read_3mf()?.parts()[0].material())",
    );
    let wanted = part
        .material()
        .map_or("None".into(), |own| format!("Some({own})"));
    assert_eq!(material.expect("the file is right"), [wanted]);

    // an STL file knows none of it, and a model has to say what goes in its place
    let stl = write_stl_text(&[block], "block").unwrap();
    let lines = "let own = file.read_stl(unit: .Millimeter)?.parts()[0]
let _all = dbg((own.color(), own.material(), own.triangle_count()))";
    assert_eq!(
        told_with(stl.as_bytes(), lines).expect("the file is right"),
        ["(None, None, 12)"]
    );
    let ink = "let own = file.read_stl(unit: .Millimeter)?.parts()[0]\nlet _ink = filament(slot: 1, name: \"red\", color: own.color())?";
    let refused = told_with(stl.as_bytes(), ink).unwrap_err();
    assert!(refused.contains("error[type_mismatch]"), "{refused}");
    for (name, gives) in [
        ("color", "Option<Color>"),
        ("material", "Option<Text>"),
        ("triangle_count", "Int"),
    ] {
        assert_listed(name, &["part: ScannedPart", gives]);
    }
}
