//! What a part is told about how it prints, all the way into its files

use bloodcad::{Exceptions, Export};
use bloodcad_check::{Limits, Verdict, read_file, read_project};
use bloodcad_lang::calls;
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
fn a_face_with_a_name_of_its_own_goes_to_the_bed() {
    let lines =
        format!("{BLOCK}\nlet solid = solid.with_faces_named(\"rest\", faces().facing(X))?");
    let source = model(&lines, "part(\"part\", solid, bed: feature(\"rest\"))?");
    let (folder, _) = export(&source, &[]);
    let file = folder.path().join("parts/part.stl");
    let bounds = read_file(&file, &Limits::USUAL).unwrap()[0].mesh.bounds();
    assert!((bounds.high.z - 10.0).abs() < 1e-4, "{bounds:?}");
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

#[test]
fn a_body_without_a_filament_prints_with_the_one_of_its_part() {
    let lines = "let white = filament(slot: 1, name: \"white\", color: rgb(250, 250, 250))?
let blue = filament(slot: 2, name: \"blue\", color: rgb(20, 40, 200))?
let low = box(width: 20mm, depth: 20mm, height: high, center: (0mm, 0mm, 0mm))?
let far = low.moved((20mm, 0mm, 0mm))?
let bodies = [body(\"low\", low)?, body(\"far\", far, blue)?]";
    let source = model(lines, "part_of_bodies(\"part\", bodies, filament: white)?");
    let (_folder, made) = export(&source, &[]);
    // the first file of an export is the project with all plates
    let project = read_project(&made.files[0], &Limits::USUAL).unwrap();
    let mut found: Vec<_> = project.items[0]
        .bodies
        .iter()
        .map(|b| (&*b.name, &*b.material.as_ref().unwrap().name))
        .collect();
    found.sort_unstable();
    assert_eq!(found, [("far", "blue"), ("low", "white")]);
}

const TILE: &str = "let white = rgb(255, 255, 255)
let red = rgb(200, 20, 20)
let plate = box(width: 40mm, depth: 20mm, height: high, center: (0mm, 0mm, 0mm))?.named(\"plate\")?
let shape = plate.painted().with_color(white)?.with_face_color(faces().facing(Z), red)?
let white = filament(slot: 1, name: \"white\", color: white)?
let red = filament(slot: 2, name: \"red\", color: red)?";

#[test]
fn a_painted_face_prints_in_a_filament_of_its_own() {
    let part = "part_of_bodies(\"tile\", [painted_body(\"tile\", shape, [white, red])?])?";
    let (_folder, made) = export(&model(TILE, part), &["high=3mm"]);
    let project = read_project(&made.files[0], &Limits::USUAL).unwrap();
    let body = &project.items[0].bodies[0];
    assert_eq!(body.material.as_ref().unwrap().name, "white");
    let colored: Vec<(&str, f64)> = body.colored.iter().map(|(m, a)| (&*m.name, *a)).collect();
    assert_eq!(colored, [("red", 800.0)]);
    assert_eq!(body.painted.values().copied().collect::<Vec<_>>(), [800.0]);
}

#[test]
fn colors_without_a_filament_are_refused_at_their_body() {
    for (call, code, told) in [
        (
            "painted_body(\"tile\", shape, [white])",
            "bad_options",
            "it shows #C81414, and none of its filaments has that color",
        ),
        (
            "painted_body(\"tile\", plate.painted(), [white])",
            "bad_options",
            "it has faces without a color",
        ),
        (
            "painted_body(\"tile\", shape, [white, red, white])",
            "bad_options",
            "it has two filaments in #FFFFFF",
        ),
        (
            "shape.with_face_color(faces().facing(X), rgb(300, 0, 0))",
            "out_of_range",
            "each part goes from 0 to 255",
        ),
    ] {
        let lines = format!("{TILE}\nlet _body = {call}?");
        let (found, at, text) = error(&model(&lines, "part(\"part\", plate)?"));
        assert_eq!((&*found, &*at), (code, call), "{text}");
        assert!(text.contains(told), "{text}");
    }
}

const BAR: &str = "let bar = box(width: 100mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 0mm))?.named(\"bar\")?
let middle = seam(plane(at: (0mm, 0mm, 0mm), facing: X)?, .Flat)?
let turned = turn(90deg, around: X)
let as_modeled = turn(0deg, around: X)";

#[test]
fn a_piece_of_a_split_part_prints_with_a_turn_of_its_own() {
    let part = "split(\"bar\", bar, seams: [middle], bed: \"bar\".side(0, of: 4), prints: PRINTS)?";
    for (prints, wanted) in [
        ("[turned, as_modeled]", [20.0, 10.0]),
        ("[as_modeled]", [10.0, 20.0]),
    ] {
        let source = model(BAR, &part.replace("PRINTS", prints));
        let (folder, _) = export(&source, &[]);
        for (number, height) in [1, 2].into_iter().zip(wanted) {
            let file = folder.path().join(format!("parts/bar-{number}.stl"));
            let bounds = read_file(&file, &Limits::USUAL).unwrap()[0].mesh.bounds();
            let found = bounds.high.z - bounds.low.z;
            assert!((found - height).abs() < 1e-4, "{prints} {number}: {found}");
        }
    }
}

#[test]
fn turns_for_pieces_that_there_are_not_are_refused() {
    let call = "split(\"bar\", bar, seams: [], prints: [turned])";
    let (found, at, text) = error(&model(BAR, &format!("{call}?")));
    assert_eq!((&*found, &*at), ("bad_options", call), "{text}");
    let told = "only the pieces of a split part have turns of their own";
    assert!(text.contains(told), "{text}");

    // only the design knows how many pieces there are
    let call = "split(\"bar\", bar, seams: [middle], prints: [turned, turned, turned])?";
    let design = run_with(&model(BAR, call), &[]).design.unwrap();
    let refused = design.verify(&Exceptions::none()).unwrap_err().to_string();
    let told = "it has turns for 3 pieces, and its seams give 2";
    assert!(refused.contains(told), "{refused}");
}

#[test]
fn values_without_a_name_go_where_they_went_before_there_was_a_bed() {
    for call in [
        "split(\"bar\", bar, [middle])?",
        "split(\"bar\", bar, [])?",
        "split(print: turned, \"bar\", bar, [middle])?",
        "part(print: turned, \"bar\", bar)?",
    ] {
        let source = model(BAR, call);
        let outcome = run_with(&source, &[]);
        let told = errors(&outcome).into_iter().map(|p| p.render(&source));
        let told: Vec<String> = told.collect();
        assert!(told.is_empty(), "{}", told.join("\n"));
    }
}

#[test]
fn bed_and_prints_take_lists_widened_points_and_option_values() {
    for (extra, part_call, heights) in [
        (
            "",
            "split(\"bar\", bar, seams: [middle], prints: [])?",
            [10.0, 10.0],
        ),
        (
            "",
            "split(\"bar\", bar, seams: [middle], prints: [(10mm, 0mm, 0mm)])?",
            [10.0, 10.0],
        ),
        (
            "",
            "split(\"bar\", bar, seams: [middle], prints: [(0, 0, 0)])?",
            [10.0, 10.0],
        ),
        (
            "let turns: Option<List<Move>> = Some([turned])\nlet bed_face: Option<FaceName> = Some(\"bar\".side(0, of: 4))",
            "split(\"bar\", bar, seams: [middle], bed: bed_face, prints: turns)?",
            [20.0, 20.0],
        ),
        (
            "let bed_face: Option<FaceName> = Some(\"bar\".side(1, of: 4))",
            "part(\"bar\", bar, bed: bed_face)?",
            [100.0, 0.0],
        ),
    ] {
        let lines = if extra.is_empty() {
            BAR.to_string()
        } else {
            format!("{BAR}\n{extra}")
        };
        let source = model(&lines, part_call);
        let (folder, _) = export(&source, &[]);
        if heights[1] == 0.0 {
            let file = folder.path().join("parts/bar.stl");
            let bounds = read_file(&file, &Limits::USUAL).unwrap()[0].mesh.bounds();
            let found = bounds.high.z - bounds.low.z;
            assert!((found - heights[0]).abs() < 1e-4, "{part_call}: {found}");
        } else {
            for (number, height) in [1, 2].into_iter().zip(heights) {
                let file = folder.path().join(format!("parts/bar-{number}.stl"));
                let bounds = read_file(&file, &Limits::USUAL).unwrap()[0].mesh.bounds();
                let found = bounds.high.z - bounds.low.z;
                assert!(
                    (found - height).abs() < 1e-4,
                    "{part_call} piece {number}: {found}"
                );
            }
        }
    }

    // Option<List<Move>> with None also works on split
    let lines = format!(
        "{BAR}\nlet turns: Option<List<Move>> = None\nlet bed_face: Option<FaceName> = None"
    );
    let source = model(
        &lines,
        "split(\"bar\", bar, seams: [middle], bed: bed_face, prints: turns)?",
    );
    let (folder, _) = export(&source, &[]);
    for number in [1, 2] {
        let file = folder.path().join(format!("parts/bar-{number}.stl"));
        let bounds = read_file(&file, &Limits::USUAL).unwrap()[0].mesh.bounds();
        let found = bounds.high.z - bounds.low.z;
        assert!((found - 10.0).abs() < 1e-4, "piece {number}: {found}");
    }
}

#[test]
fn calls_show_face_name_and_list_of_moves_for_part_and_split() {
    let find = |name: &str, prefix: &str| -> String {
        calls(Some(name))
            .into_iter()
            .find(|call| call.signature.starts_with(prefix))
            .map(|call| call.signature)
            .unwrap_or_else(|| panic!("no call starting with {prefix}"))
    };
    let part_sig = find("part", "part(name: Text, solid: Solid,");
    assert!(part_sig.contains("bed: Option<FaceName>"), "{part_sig}");
    assert!(!part_sig.contains("BedFace"), "{part_sig}");

    let bodies_sig = find(
        "part_of_bodies",
        "part_of_bodies(name: Text, bodies: List<Body>,",
    );
    assert!(bodies_sig.contains("bed: Option<FaceName>"), "{bodies_sig}");
    assert!(!bodies_sig.contains("BedFace"), "{bodies_sig}");

    let split_sig = find("split", "split(name: Text, whole: Solid,");
    assert!(split_sig.contains("bed: Option<FaceName>"), "{split_sig}");
    assert!(
        split_sig.contains("prints: Option<List<Move>>"),
        "{split_sig}"
    );
    assert!(!split_sig.contains("BedFace"), "{split_sig}");
    assert!(!split_sig.contains("PieceTurns"), "{split_sig}");

    assert!(calls(Some("BedFace")).is_empty());
    assert!(calls(Some("PieceTurns")).is_empty());
}

#[test]
fn a_relief_goes_with_a_bed_with_turns_and_with_painted_faces() {
    let bar = "split(\"bar\", bar, seams: [middle], bed: \"bar\".side(0, of: 4), prints: [as_modeled], relief: .By(0.5mm))?";
    let (folder, _) = export(&model(BAR, bar), &[]);
    // the first piece stands on 50 x 20 mm, and the other one on 50 x 10 mm
    for (number, deep) in [(1, 20.0), (2, 10.0)] {
        let file = folder.path().join(format!("parts/bar-{number}.stl"));
        let mesh = &read_file(&file, &Limits::USUAL).unwrap()[0].mesh;
        let Verdict::Clean(sound) = mesh.report().verdict() else {
            panic!("bar-{number} has a fault");
        };
        let wanted = 10_000.0 - 0.2 * (50.0 * deep - 49.0 * (deep - 1.0));
        assert!((sound.volume() - wanted).abs() < 0.01, "{number}");
    }

    let tile = "part_of_bodies(\"tile\", [painted_body(\"tile\", shape, [white, red])?], relief: .By(0.3mm))?";
    let (_folder, made) = export(&model(TILE, tile), &[]);
    let project = read_project(&made.files[0], &Limits::USUAL).unwrap();
    let body = &project.items[0].bodies[0];
    assert_eq!(body.material.as_ref().unwrap().name, "white");
    let colored: Vec<(&str, f64)> = body.colored.iter().map(|(m, a)| (&*m.name, *a)).collect();
    assert_eq!(colored, [("red", 800.0)]);
}
