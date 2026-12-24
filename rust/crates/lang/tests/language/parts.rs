//! What a part is told about how it prints, all the way into its files

use bloodcad::{Exceptions, Export};
use bloodcad_check::{Limits, read_file};
use bloodcad_lang::source::Source;
use tempfile::TempDir;

use crate::model::{errors, run_with};

/// A model that builds its design from these lines, the last of which is the list of its parts
fn model(lines: &str, parts: &str) -> Source {
    let lines = lines.replace('\n', "\n    ");
    let text = format!(
        "//! Parts that print another way up

/// Along z
input high: Length = 30mm in 1mm..=90mm

fn build() -> Result<Design> {{
    {lines}
    design(parts: [{parts}])
}}
"
    );
    Source::new("example.bcad", text)
}

fn export(source: &Source, sizes: &[&str]) -> (TempDir, Export) {
    let outcome = run_with(source, sizes);
    let told: Vec<String> = errors(&outcome).iter().map(|p| p.render(source)).collect();
    assert!(told.is_empty(), "{}", told.join("\n"));
    let design = outcome.design.expect("the model is right");
    let folder = TempDir::new().unwrap();
    let made = match design.clone().verify(&Exceptions::none()) {
        Ok(verified) => verified,
        Err(refused) => panic!("{refused}"),
    };
    let made = made.export(folder.path()).unwrap();
    (folder, made)
}

/// The one error of a model: its code, the text that it points at and all that it says
fn error(source: &Source) -> (String, String, String) {
    let outcome = run_with(source, &[]);
    let problems = errors(&outcome);
    let texts: Vec<String> = problems.iter().map(|p| p.render(source)).collect();
    let text = texts.join("\n");
    let [problem] = &problems[..] else {
        panic!("{} errors: {text}", problems.len());
    };
    let at = source.slice(problem.span).to_owned();
    (problem.code_text().to_owned(), at, text)
}

const BLOCK: &str = "let solid = box(width: 10mm, depth: 20mm, height: high, center: (0mm, 0mm, 0mm))?.named(\"block\")?";

#[test]
fn a_part_stands_on_the_face_that_it_names() {
    let source = model(
        BLOCK,
        "part(\"part\", solid, bed: \"block\".side(1, of: 4))?",
    );
    for (size, long) in [("high=30mm", 30.0), ("high=50mm", 50.0)] {
        let (folder, _) = export(&source, &[size]);
        let file = folder.path().join("parts/part.stl");
        let bounds = read_file(&file, &Limits::USUAL).unwrap()[0].mesh.bounds();
        let size = [
            bounds.high.x - bounds.low.x,
            bounds.high.y - bounds.low.y,
            bounds.high.z - bounds.low.z,
        ];
        for (found, wanted) in size.iter().zip([long, 20.0, 10.0]) {
            assert!((found - wanted).abs() < 1e-4, "{size:?}");
        }
        assert!(bounds.low.z.abs() < 1e-6);
    }
}

#[test]
fn a_bed_that_cannot_be_is_refused_at_its_part() {
    for (call, code, told) in [
        (
            "part(\"part\", solid, bed: \"block\".end(), print: turn(90deg, around: X))",
            "bad_options",
            "give `print` or `bed`",
        ),
        (
            "part(\"part\", solid, bed: \"blok\".end())",
            "unknown_face_name",
            "no face for the bed: ",
        ),
    ] {
        let (found, at, text) = error(&model(BLOCK, &format!("{call}?")));
        assert_eq!((&*found, &*at), (code, call), "{text}");
        assert!(text.contains(told), "{text}");
    }
}
