//! A verified design becomes a folder of files, which `feruscad-check` reads as any other program
//! would and judges without the code that wrote them

use std::fmt::Debug;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use feruscad::{
    Area, Body, Bounds3, Brim, Color, Density, Design, Direction, Dovetails, Exceptions, Export,
    FaceName, Fault, FaultCode, Filament, FilesIn, Fit, Input, InputFile, InputValue, Joint,
    Length, Loop, Mass, Move, Part, Plane, Point2, Point3, Printer, Project, Relief, Requirement,
    Seam, Solid, StepFile, Supports, Verified, degrees, mm, write_obj, write_stl_text,
};
use feruscad_check::{
    Bounds, Limits, NamedMesh, Point, Sound, Verdict, check_parts, overlapping, read_file,
    read_project,
};
use serde_json::{Value, json};
use tempfile::TempDir;

/// A block with the lowest corner of its box at a place
fn block(size: [f64; 3], corner: [f64; 3]) -> Solid {
    let [x, y, z] = [0, 1, 2].map(|i| mm(corner[i] + size[i] / 2.0));
    Solid::block(mm(size[0]), mm(size[1]), mm(size[2]), (x, y, z)).unwrap()
}

fn width(x: f64) -> InputValue {
    InputValue::Quantity(mm(x).into())
}

fn design(parts: Vec<Part>) -> Design {
    Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap()
}

/// Goes on without everything that does not hold, as these tests are about files
fn verified(design: Design) -> Verified {
    let open = match design.clone().verify(&Exceptions::none()) {
        Ok(verified) => return verified,
        Err(refused) => refused.report.open().map(|a| a.id()).collect::<Vec<_>>(),
    };
    design.verify(&Exceptions::named(open)).unwrap()
}

fn export(parts: Vec<Part>, folder: &Path) -> Result<Export, Fault> {
    verified(design(parts)).export(folder)
}

/// A cube of a size, whose place in the finished object goes by its name
fn cube(name: &str, size: f64) -> Part {
    let names = ["one", "two", "spare", "other"];
    let place = names.iter().position(|&n| n == name).unwrap();
    let solid = block([size, 10.0, 10.0], [70.0 * place as f64, 0.0, 0.0]);
    Part::new(name, &solid).unwrap()
}

fn on_second(name: &str) -> Part {
    cube(name, 10.0).with_plate(2).unwrap()
}

/// The bodies of a file by name
fn read(path: &Path) -> Vec<NamedMesh> {
    let mut all = read_file(path, &Limits::USUAL).unwrap();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

fn sound(m: &NamedMesh) -> Sound {
    match m.mesh.report().verdict() {
        Verdict::Clean(sound) => sound,
        bad => panic!("{}: {bad:?}", m.name),
    }
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x)
        .abs()
        .max((a.y - b.y).abs())
        .max((a.z - b.z).abs())
        < 1e-4
}

fn point(p: [f64; 3]) -> Point {
    Point::new(p[0], p[1], p[2])
}

fn json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// Every file of a folder and of those inside of it, with its bytes
fn all_files(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut all = Vec::new();
    let mut left = vec![folder.to_path_buf()];
    while let Some(next) = left.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                left.push(path);
            } else {
                let name = path.strip_prefix(folder).unwrap().display().to_string();
                all.push((name, fs::read(path).unwrap()));
            }
        }
    }
    all.sort();
    all
}

/// A box with a hole, a peg that prints upside down, and a sign in two filaments, on two plates
fn mixed() -> Design {
    let hole = Solid::cylinder(mm(8.0), mm(60.0), Point3::ORIGIN).unwrap();
    let base = block([60.0, 40.0, 20.0], [-30.0, -20.0, 0.0]).cut(&hole);
    let base = Part::new("base", &base.unwrap()).unwrap();
    let peg = Solid::cylinder(mm(7.5), mm(30.0), (mm(0.0), mm(0.0), mm(20.0))).unwrap();
    let peg = Part::new("peg", &peg).unwrap();
    let peg = peg
        .with_print(Move::turn(degrees(180.0), Direction::X))
        .unwrap();
    let ink = |slot, name, color| Filament::new(slot, name, color).unwrap();
    let (white, red) = (
        ink(1, "white", Color::rgb(255, 255, 255)),
        ink(3, "red", Color::rgb(200, 0, 0)),
    );
    let bar = block([30.0, 4.0, 1.0], [-15.0, 58.0, 3.0]);
    let plate = block([50.0, 20.0, 4.0], [-25.0, 50.0, 0.0])
        .cut(&bar)
        .unwrap();
    let bodies = vec![
        Body::new("plate", &plate, &white).unwrap(),
        Body::new("bar", &bar, &red).unwrap(),
    ];
    let sign = Part::of_bodies("sign", bodies)
        .unwrap()
        .with_plate(2)
        .unwrap();
    let base = base
        .with_brim(Brim::Width(mm(4.0)))
        .unwrap()
        .with_supports(Supports::Off)
        .unwrap();
    design(vec![base, peg, sign]).with_name("holder").unwrap()
}

#[test]
fn every_file_reads_back_clean_and_with_its_parts_where_they_belong() {
    let base = TempDir::new().unwrap();
    let out = base.path().join("out");
    let made = verified(mixed()).export(&out).unwrap();
    let names: Vec<_> = made
        .files
        .iter()
        .map(|f| f.strip_prefix(&out).unwrap())
        .collect();
    let wanted = [
        "holder.3mf",
        "plate-1.3mf",
        "plate-2.3mf",
        "assembly.3mf",
        "parts/base.stl",
        "parts/peg.stl",
        "parts/sign.plate.stl",
        "parts/sign.bar.stl",
        "assembled/base.stl",
        "assembled/peg.stl",
        "assembled/sign.plate.stl",
        "assembled/sign.bar.stl",
        "parts.json",
        "part-order.json",
        "report.json",
        "pictures/assembled.png",
        "pictures/plate-1.png",
        "pictures/plate-2.png",
        "pictures/parts/base.png",
        "pictures/parts/peg.png",
        "pictures/parts/sign.png",
        "pictures/overview.png",
        "viewer.html",
    ];
    assert_eq!(names, wanted.map(Path::new));
    assert_eq!(made.saved.written, wanted);

    // the volumes of the model, whatever the file
    let volume = |name: &str| {
        let solid = |part: usize, body: usize| {
            let parts = mixed().parts()[part].bodies();
            parts[body].solid().volume().in_mm3()
        };
        match name.trim_start_matches("sign.").trim_end_matches(".stl") {
            "base" => solid(0, 0),
            "peg" => solid(1, 0),
            "plate" => solid(2, 0),
            "bar" => solid(2, 1),
            other => panic!("{other}"),
        }
    };
    let checked = |file: &str| {
        let bodies = read(&out.join(file));
        for b in &bodies {
            assert!((sound(b).volume() - volume(&b.name)).abs() < 0.01, "{file}");
        }
        assert_eq!(overlapping(&bodies), [], "{file}");
        bodies
    };
    for file in wanted.iter().filter(|f| f.ends_with(".stl")) {
        assert_eq!(checked(file).len(), 1);
    }
    assert_eq!(
        ["holder.3mf", "plate-1.3mf", "plate-2.3mf", "assembly.3mf"].map(|f| checked(f).len()),
        [4, 2, 2, 4]
    );

    // all lie on the bed, which goes from 0 to 256 mm in a file with one plate, and there is 5 mm
    // and the brim between them
    let bounds =
        |file: &str| -> Vec<Bounds> { checked(file).iter().map(|m| m.mesh.bounds()).collect() };
    let first = bounds("plate-1.3mf");
    for b in first.iter().chain(&bounds("plate-2.3mf")) {
        assert!(b.low.x.min(b.low.y) >= 0.0 && b.high.x.max(b.high.y) <= 256.0);
    }
    assert!(first.iter().all(|b| b.low.z.abs() < 1e-6));
    let gap = |a: &Bounds, b: &Bounds| (b.low.x - a.high.x).max(b.low.y - a.high.y);
    let gap = gap(&first[0], &first[1]).max(gap(&first[1], &first[0]));
    assert!((9.0 - 1e-4..9.1).contains(&gap), "{gap}");
    // the bar is in the plate as in the model, on z = 3
    let inlay = bounds("plate-2.3mf");
    assert!((inlay[0].low.z - 3.0).abs() < 1e-6 && inlay[1].low.z.abs() < 1e-6);
    assert!((inlay[0].low.x - inlay[1].low.x - 10.0).abs() < 1e-4);
    // the second plate stands beside the first one, with a fifth of a bed between
    let all = bounds("holder.3mf");
    let bar = all
        .iter()
        .min_by(|a, b| a.size().z.total_cmp(&b.size().z))
        .unwrap();
    assert!(near(
        bar.low,
        inlay[0].low + Point::new(1.2 * 256.0, 0.0, 0.0)
    ));

    // the finished object is the model
    for (part, body, file) in [
        (0, 0, "base"),
        (1, 0, "peg"),
        (2, 0, "sign.plate"),
        (2, 1, "sign.bar"),
    ] {
        let modeled: Bounds3 = mixed().parts()[part].bodies()[body].solid().bounds();
        let found = read(&out.join(format!("assembled/{file}.stl")))[0]
            .mesh
            .bounds();
        let point = |p: Point3| Point::new(p.x.in_mm(), p.y.in_mm(), p.z.in_mm());
        assert!(near(found.low, point(modeled.low())) && near(found.high, point(modeled.high())));
    }

    let report = check_parts(&out, &Limits::USUAL).unwrap();
    assert!(report.is_sound(), "{:?}", report.faults);
    let project = Project::read(&out.join("parts.json")).unwrap();
    assert_eq!(project.name(), "holder");
}

/// A board on legs that print lying down
fn bench(legs: usize) -> Vec<Part> {
    let board = Part::new("board", &block([60.0, 20.0, 3.0], [0.0, 0.0, 50.0]));
    let leg = |i: usize| {
        let leg = block([4.0, 20.0, 50.0], [0.0; 3]);
        let leg = Part::new(&format!("leg-{}", i + 1), &leg)?;
        let there = (mm(56.0 * i as f64), mm(0.0), mm(0.0));
        leg.with_print(Move::turn(degrees(90.0), Direction::Y))?
            .with_place(there)
    };
    let parts = std::iter::once(board).chain((0..legs).map(leg));
    parts.collect::<Result<_, _>>().unwrap()
}

#[test]
fn the_folder_has_each_part_the_way_it_prints_and_where_it_goes() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    export(bench(2), out).unwrap();
    for (path, low, size) in [
        // on the bed around its own origin, with 4 mm of the leg going up
        ("parts/board", [0.0; 3], [60.0, 20.0, 3.0]),
        ("parts/leg-1", [0.0; 3], [50.0, 20.0, 4.0]),
        ("parts/leg-2", [0.0; 3], [50.0, 20.0, 4.0]),
        ("assembled/board", [0.0, 0.0, 50.0], [60.0, 20.0, 3.0]),
        ("assembled/leg-1", [0.0; 3], [4.0, 20.0, 50.0]),
        ("assembled/leg-2", [56.0, 0.0, 0.0], [4.0, 20.0, 50.0]),
    ] {
        let part = sound(&read(&out.join(format!("{path}.stl")))[0]);
        let bounds = part.bounds();
        assert!(near(bounds.low, point(low)) && near(bounds.size(), point(size)));
        assert!((part.volume() - size.iter().product::<f64>()).abs() < 1e-3);
    }

    // without the second leg, its files stay and are named, and the list has only the other parts
    let fewer = export(bench(1), out).unwrap().saved;
    assert_eq!(
        fewer.leftover,
        [
            "parts/leg-2.stl",
            "assembled/leg-2.stl",
            "pictures/parts/leg-2.png"
        ]
    );
    assert!(fewer.unchanged.contains(&"assembled/leg-1.stl".into()));
    let list = fs::read_to_string(out.join("parts.json")).unwrap();
    assert!(list.contains("assembled/leg-1.stl") && !list.contains("leg-2"));

    // somebody's own file in that folder stays too
    fs::write(out.join("assembled/leg-1.stl"), [1, 2, 3]).unwrap();
    let refused = export(bench(2), out).unwrap_err();
    assert_eq!(refused.code, FaultCode::NotOurs);
    assert_eq!(
        fs::read(out.join("assembled/leg-1.stl")).unwrap(),
        [1, 2, 3]
    );
    assert_eq!(fs::read_to_string(out.join("parts.json")).unwrap(), list);
}

#[test]
fn a_part_that_prints_linked_passes_the_check_and_one_that_fell_apart_does_not() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    // a bar through a frame, 0.5 mm from it all around, and a hollow block
    let frame = block([10.0, 20.0, 20.0], [0.0; 3]);
    let frame = frame
        .cut(&block([30.0, 11.0, 11.0], [-10.0, 4.5, -0.5]))
        .unwrap();
    let bar = block([40.0, 10.0, 10.0], [-15.0, 5.0, 0.0]);
    let hinge = Part::new("hinge", &frame.join(&bar).unwrap()).unwrap();
    let hollow = block([2.0; 3], [54.0, 4.0, 4.0]);
    let hollow = block([10.0; 3], [50.0, 0.0, 0.0]).cut(&hollow).unwrap();
    let parts = vec![
        hinge.with_pieces(2).unwrap(),
        Part::new("block", &hollow).unwrap(),
    ];
    export(parts, out).unwrap();
    let good = check_parts(out, &Limits::USUAL).unwrap();
    assert!(good.is_sound(), "{:?}", good.faults);
    let block = sound(&read(&out.join("parts/block.stl"))[0]);
    assert_eq!((block.pieces(), block.hollows()), (1, 1));

    let list = fs::read_to_string(out.join("parts.json")).unwrap();
    assert_eq!(list.matches("\"pieces\"").count(), 1);
    let list = list.replace("\"pieces\": 2,", "");
    fs::write(out.join("parts.json"), list).unwrap();
    let bad = check_parts(out, &Limits::USUAL).unwrap();
    assert!(
        bad.faults
            .iter()
            .any(|f| f.contains("hinge has 2 separate pieces"))
    );
}

#[test]
fn the_same_input_gives_the_same_bytes_here_and_in_another_folder() {
    let base = TempDir::new().unwrap();
    let [here, there] = ["here", "there"].map(|name| base.path().join(name));
    let first = verified(mixed()).export(&here).unwrap();
    let files = all_files(&here);
    // those of the export, and the record of what it wrote
    assert_eq!(files.len(), first.files.len() + 1);
    let again = verified(mixed()).export(&here).unwrap();
    assert_eq!(again.saved.written, [""; 0]);
    assert_eq!(again.saved.unchanged.len(), first.files.len());
    verified(mixed()).export(&there).unwrap();
    assert!(all_files(&here) == files && all_files(&there) == files);
    // the files that a caller gets without a folder are the same ones
    for file in verified(mixed()).files().unwrap() {
        let bytes = fs::read(here.join(file.path())).unwrap();
        assert!(bytes == file.bytes(), "{}", file.path());
    }
}

/// A second export looks at the layout anew, and its report lists the answers where they were
#[test]
fn a_second_export_of_a_design_with_a_requirement_changes_no_file() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    let parts = vec![cube("one", 10.0), cube("two", 10.0)];
    let limit = Requirement::fits_in(&parts[1], (mm(20.0), mm(20.0), mm(20.0))).unwrap();
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![limit]).unwrap();
    let made = verified(design);
    let first = made.export(out).unwrap();
    let files = all_files(out);
    let again = made.export(out).unwrap().saved;
    assert_eq!(again.written, [""; 0]);
    assert_eq!(again.unchanged.len(), first.files.len());
    // without the list of what it wrote, an export takes only files that it would write the same way
    fs::remove_file(out.join(".print-files.json")).unwrap();
    assert_eq!(made.export(out).unwrap().saved.written, [""; 0]);
    assert!(all_files(out) == files);
}

#[test]
fn a_new_size_keeps_names_and_places_and_a_file_that_somebody_changed_stays() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    let both = |size| vec![cube("one", size), cube("two", size)];
    export(both(10.0), out).unwrap();
    let first = all_files(out);
    export(both(20.0), out).unwrap();
    let second = all_files(out);
    assert!(first.iter().map(|f| &f.0).eq(second.iter().map(|f| &f.0)));
    let volume = |name| sound(&read(&out.join(name))[0]).volume();
    assert!((volume("parts/one.stl") - 2000.0).abs() < 1e-3);
    assert!((volume("design.3mf") - 2000.0).abs() < 1e-3);

    fs::write(out.join("plate-1.3mf"), [1, 2, 3]).unwrap();
    let before = all_files(out);
    let refused = export(both(25.0), out).unwrap_err();
    assert_eq!(refused.code, FaultCode::NotOurs);
    assert!(
        refused
            .reason
            .starts_with("it changed since it was written")
    );
    assert!(all_files(out) == before);
}

#[test]
fn an_export_into_a_folder_that_another_one_writes_into_changes_nothing() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    export(vec![cube("one", 10.0)], out).unwrap();
    let before = all_files(out);
    // the lock of another export is on the folder itself
    let other = fs::File::open(out).unwrap();
    other.try_lock().unwrap();
    let busy = export(vec![cube("one", 25.0)], out).unwrap_err();
    assert_eq!(busy.code, FaultCode::Busy);
    assert!(all_files(out) == before);
    drop(other);
    export(vec![cube("one", 25.0)], out).unwrap();
}

#[test]
fn parts_come_and_go_only_at_the_end() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    let (one, two) = (cube("one", 10.0), cube("two", 10.0));
    let with = |more: &[Part]| [&[one.clone(), two.clone()], more].concat();
    let (spare, other) = (on_second("spare"), on_second("other"));
    let told = |parts| {
        let before = all_files(out);
        let refused = export(parts, out).unwrap_err();
        assert_eq!(refused.code, FaultCode::OrderChanged);
        assert!(all_files(out) == before);
        refused.reason.clone()
    };
    export(with(&[]), out).unwrap();
    let swapped = vec![two.clone(), one.clone()];
    assert!(told(swapped.clone()).starts_with(
        "its files have or had one (plate 1), two (plate 1), and this version lists two (plate 1), one (plate 1). "
    ));
    export(with(std::slice::from_ref(&spare)), out).unwrap();
    export(with(&[]), out).unwrap();
    // a project from the time of the spare block still has its settings in that place
    assert!(told(with(std::slice::from_ref(&other))).starts_with(
        "its files have or had one (plate 1), two (plate 1), spare (plate 2), and this version lists one (plate 1), two (plate 1), other (plate 2). "
    ));
    export(with(&[spare, other]), out).unwrap();
    // a folder from before that list was kept has only parts.json
    fs::remove_file(out.join("part-order.json")).unwrap();
    told(swapped);
}

#[test]
fn a_fresh_export_forgets_the_parts_from_before_and_keeps_what_somebody_changed() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    let first = verified(design(vec![cube("one", 10.0), on_second("spare")]));
    let second = verified(design(vec![cube("two", 10.0), on_second("other")]));
    first.export(out).unwrap();
    let refused = second.export(out).unwrap_err();
    assert_eq!(refused.code, FaultCode::OrderChanged);
    assert!(
        refused.hints[0]
            .contains("export anew, which replaces all of them that nobody changed by hand")
    );
    fs::write(out.join("parts/spare.stl"), [1, 2, 3]).unwrap();
    let saved = second.export_anew(out).unwrap().saved;
    assert_eq!(
        saved.removed,
        [
            "parts/one.stl",
            "assembled/one.stl",
            "assembled/spare.stl",
            "pictures/parts/one.png",
            "pictures/parts/spare.png"
        ]
    );
    assert_eq!(saved.leftover, ["parts/spare.stl"]);
    assert_eq!(fs::read(out.join("parts/spare.stl")).unwrap(), [1, 2, 3]);
    // the new order counts from now on
    second.export(out).unwrap();
    assert_eq!(first.export(out).unwrap_err().code, FaultCode::OrderChanged);
    // a file of its own that somebody tuned still stops everything
    fs::write(out.join("design.3mf"), [4]).unwrap();
    let refused = first.export_anew(out).unwrap_err();
    assert_eq!(refused.code, FaultCode::NotOurs);
    assert_eq!(fs::read(out.join("design.3mf")).unwrap(), [4]);
}

#[test]
fn the_report_goes_with_the_files_and_names_the_design_by_its_digest() {
    let base = TempDir::new().unwrap();
    let out = base.path();
    let printer = Printer::unmeasured()
        .with_gap(Fit::Loose, mm(0.35))
        .unwrap();
    let made = |sign: Part| {
        let density = Density::grams_per_cm3(1.24);
        let rules = vec![
            Requirement::mass_at_most(&sign, Mass::grams(5.0), density).unwrap(),
            Requirement::fits_in(&sign, (mm(50.0), mm(19.0), mm(4.0))).unwrap(),
        ];
        let made = Design::new(&printer, vec![sign], vec![], rules).unwrap();
        let made = made.with_name("holder").unwrap();
        made.with_inputs(vec![Input::new("width", width(50.0))])
    };
    // it asks for the second plate, and the first one is empty
    let sign = mixed().parts()[2].clone();
    let refused = verified(made(sign.clone())).export(out).unwrap_err();
    assert_eq!(refused.code, FaultCode::BadCount);
    assert_eq!(all_files(out), []);

    let made = made(Part::of_bodies("sign", sign.bodies()).unwrap());
    let digest = made.digest().to_string();
    let done = verified(made);
    done.export(out).unwrap();
    let report = json(&out.join("report.json"));
    for (at, wanted) in [
        ("/format", Value::from("feruscad-report")),
        ("/version", 2.into()),
        ("/design", "holder".into()),
        ("/digest", digest.into()),
        ("/inputs/0/name", "width".into()),
        ("/inputs/0/value", "50mm".into()),
        ("/printer/values/6/name", "fits_mm.loose".into()),
        ("/printer/values/6/mm", 0.35.into()),
        ("/printer/values/6/from", "profile".into()),
        ("/printer/values/5/from", "default".into()),
        ("/filaments/1/slot", 3.into()),
        ("/filaments/1/color", "#C80000".into()),
        ("/parts/0/id", "sign".into()),
        ("/parts/0/plate", 1.into()),
        ("/parts/0/size_mm", vec![50.0, 20.0, 4.0].into()),
        ("/parts/0/volume_mm3", 4000.0.into()),
        ("/parts/0/bodies/1/volume_mm3", 120.0.into()),
        ("/parts/0/bodies/1/triangles", 12.into()),
    ] {
        assert_eq!(report.pointer(at), Some(&wanted), "{at}");
    }
    let answer = |id: &str| {
        let all = report["answers"].as_array().unwrap();
        all.iter().find(|a| a["id"] == id).unwrap().clone()
    };
    let mass = answer("mass-at-most:sign");
    assert_eq!(
        (&mass["verdict"], &mass["is_excepted"], &mass["at_most"]),
        (
            &"holds".into(),
            &false.into(),
            &serde_json::json!({ "value": 5.0, "unit": "g" })
        )
    );
    assert_eq!(mass["evidence"], "bounded");
    assert_eq!(report["parts"][0]["walls"]["evidence"], "exhaustive");
    let size = answer("size:sign");
    assert_eq!(size["evidence"], "bounded");
    assert_eq!(
        (
            &size["verdict"],
            &size["is_excepted"],
            &size["measured"]["value"]
        ),
        (&"fails".into(), &true.into(), &20.0.into())
    );
    let exceptions = report["exceptions"].as_array().unwrap();
    assert!(exceptions.contains(&"size:sign".into()));
}

#[test]
fn the_report_says_how_each_part_prints_and_how_thin_it_is() {
    let base = TempDir::new().unwrap();
    let sign = mixed().parts()[2].clone();
    let sign = Part::of_bodies("sign", sign.bodies()).unwrap();
    let sign = sign
        .with_supports(Supports::FromBed)
        .unwrap()
        .with_brim(Brim::Width(mm(4.0)))
        .unwrap()
        .with_relief(Relief::By(mm(0.25)))
        .unwrap();
    let auto = cube("two", 10.0).with_supports(Supports::Off).unwrap();
    let auto = auto.with_brim(Brim::Auto).unwrap();
    let made = verified(design(vec![sign, cube("one", 10.0), auto]));
    made.export(base.path()).unwrap();
    let report = json(&base.path().join("report.json"));
    let part = |id: &str| {
        let all = report["parts"].as_array().unwrap();
        all.iter().find(|p| p["id"] == id).unwrap().clone()
    };
    let asked = |id: &str| {
        let own = part(id);
        let keys = [
            "slots",
            "first_layer_relief_mm",
            "supports",
            "brim",
            "brim_mm",
        ];
        Value::from(keys.map(|key| own[key].clone()).to_vec())
    };
    assert_eq!(
        asked("sign"),
        serde_json::json!([[1, 3], 0.25, "from-bed", "width", 4.0])
    );
    assert_eq!(
        asked("one"),
        serde_json::json!([[1], null, null, null, null])
    );
    assert_eq!(
        asked("two"),
        serde_json::json!([[1], null, "off", "auto", null])
    );

    // the bar lies in the plate, and nothing of that counts as a wall
    let walls = &part("sign")["walls"];
    assert_eq!(walls["is_known"], true);
    assert_eq!(walls["thinnest"]["size_mm"], 4.0);
    assert_eq!(walls["thinnest"]["at_mm"][2], 2.0);
    for coord in walls["thinnest"]["at_mm"].as_array().unwrap() {
        let value = coord.as_f64().unwrap();
        assert!(
            value != 0.0 || !value.is_sign_negative(),
            "negative zero in at_mm: {walls}"
        );
    }
    assert_eq!(
        (&walls["reason"], &walls["sharp_edge_at_mm"]),
        (&Value::Null, &Value::Null)
    );

    let told = made.pieces()[0].to_string();
    let words = "sign: 50 x 20 x 4 mm, 3993.1 mm3, plate 1, filament 1 and 3, first layer 0.25 mm \
                 narrower on each side, supports from the bed, brim 4 mm wide, without the narrower \
                 first layer, thinnest wall 4 mm at (";
    assert!(told.starts_with(words), "{told}");
}

#[test]
fn the_report_has_each_input_with_its_unit_and_the_hash_of_each_file() {
    let base = TempDir::new().unwrap();
    let list = |held: &[u8]| InputValue::File(InputFile::new("data/list.txt", held));
    let inputs = |held: &[u8]| {
        vec![
            Input::new("width", width(80.0)),
            Input::new("lean", InputValue::Quantity(degrees(12.5).into())).as_default(),
            Input::new("holes", InputValue::Count(3)),
            Input::new("big", InputValue::Count(9_007_199_254_740_993)),
            Input::new("lid", InputValue::Switch(false)),
            Input::new("fit", InputValue::Choice("loose".into())),
            Input::new("name", InputValue::Text("80 mm".into())),
            Input::new("list", list(held)),
        ]
    };
    let report = |held: &[u8]| {
        let made = design(vec![cube("one", 10.0)]).with_inputs(inputs(held));
        verified(made).export(base.path()).unwrap();
        json(&base.path().join("report.json"))
    };
    let of = |name: &str, kind: &str, value: &str| {
        serde_json::json!({
            "name": name, "kind": kind, "value": value, "number": null, "file": null, "is_default": false
        })
    };
    let with = |mut own: Value, key: &str, value: Value| {
        own[key] = value;
        own
    };
    let mut lean = of("lean", "quantity", "12.5deg");
    lean["number"] = serde_json::json!({ "value": 12.5, "unit": "deg" });
    let first = report(b"a\nb\n");
    let wanted = [
        with(
            of("width", "quantity", "80mm"),
            "number",
            serde_json::json!({ "value": 80.0, "unit": "mm" }),
        ),
        with(lean, "is_default", true.into()),
        with(
            of("holes", "count", "3"),
            "number",
            serde_json::json!({ "value": 3, "unit": "1" }),
        ),
        // whole numbers above 2^53 stay exact in JSON instead of rounding through f64
        with(
            of("big", "count", "9007199254740993"),
            "number",
            serde_json::json!({ "value": 9_007_199_254_740_993_i64, "unit": "1" }),
        ),
        of("lid", "switch", "false"),
        of("fit", "choice", "loose"),
        // letters that look like a size are no size
        of("name", "text", "80 mm"),
        with(
            of("list", "file", "data/list.txt"),
            "file",
            serde_json::json!({
                "sha256": "911169ddaaf146aff539f58c26c489af3b892dff0fe283c1c264c65ae5aa59a2",
                "bytes": 4
            }),
        ),
    ];
    assert_eq!(first["inputs"], Value::from(wanted.to_vec()));

    // other letters give the same shape, but not the same report
    let second = report(b"a\nc\n");
    assert_eq!(second["parts"], first["parts"]);
    assert_ne!(
        second["inputs"][7]["file"]["sha256"],
        first["inputs"][7]["file"]["sha256"]
    );
    assert_ne!(second["digest"], first["digest"]);
}

#[test]
fn a_design_without_one_of_its_parts_gives_no_files() {
    let base = TempDir::new().unwrap();
    let cut = Plane::facing(Point3::ORIGIN, Direction::X).unwrap();
    // tails that are far wider than the bar
    let tails = Joint::Dovetails(Dovetails {
        depth: mm(400.0),
        ..Dovetails::along(-Direction::Z)
    });
    let bar = block([80.0, 10.0, 10.0], [-40.0, 0.0, 0.0]);
    let split = Part::split("bar", &bar, vec![Seam::new(cut, tails).unwrap()]).unwrap();
    let made = verified(design(vec![split, cube("one", 10.0)]));
    let refusals = [
        made.export(base.path()).unwrap_err(),
        made.step_assembly().unwrap_err(),
    ];
    for refused in refusals {
        assert_eq!(refused.code, FaultCode::NotVerified);
        assert!(
            refused
                .reason
                .starts_with("a part is missing, and files without it")
        );
    }
    assert_eq!(all_files(base.path()), []);
}

/// Each body of a file by its name, with its color and the solids at its places
fn cad_bodies(file: &StepFile) -> Vec<(String, Option<Color>, Vec<Solid>)> {
    let all = file.bodies().map(|b| {
        let color = b.painted().unwrap().color();
        (b.name().to_owned(), color, b.placed().unwrap())
    });
    all.collect()
}

#[test]
fn a_cad_program_gets_every_part_in_its_place_and_copies_once() {
    let ink = |slot, name, color| Filament::new(slot, name, color).unwrap();
    let (white, red) = (Color::rgb(255, 255, 255), Color::rgb(200, 0, 0));
    let (paper, paint) = (ink(1, "white", white), ink(3, "red", red));
    let hole = Solid::cylinder(mm(4.0), mm(60.0), Point3::ORIGIN).unwrap();
    let base = block([60.0, 40.0, 20.0], [-30.0, -20.0, 0.0])
        .cut(&hole)
        .unwrap();
    // each leg is made anew, lies down to print and stands turned in the finished object
    let leg = || {
        let post = Solid::cylinder(mm(5.0), mm(30.0), (mm(0.0), mm(0.0), mm(15.0))).unwrap();
        post.cut(&block([4.0, 10.0, 6.0], [2.0, -5.0, 24.0]))
            .unwrap()
    };
    let turned = Move::turn(degrees(30.0), Direction::Z);
    let shift = |x: f64, y: f64, z: f64| Move::shift((mm(x), mm(y), mm(z)));
    let to = [
        shift(-20.0, 0.0, -30.0),
        turned.then(shift(20.0, 0.0, -30.0)),
    ];
    let legs = ["left-leg", "right-leg"].iter().zip(to).map(|(name, to)| {
        let part = Part::new(name, &leg())
            .unwrap()
            .with_filament(&paint)
            .unwrap();
        let part = part.with_print(Move::turn(degrees(90.0), Direction::Y));
        part.unwrap().with_place(to).unwrap()
    });
    // two signs of two bodies, in the same colors
    let bar = block([30.0, 4.0, 1.0], [-15.0, 8.0, 3.0]);
    let plate = block([50.0, 20.0, 4.0], [-25.0, 0.0, 0.0])
        .cut(&bar)
        .unwrap();
    let away = [shift(0.0, 100.0, 0.0), turned.then(shift(0.0, 200.0, 7.0))];
    let signs = ["front", "back"].iter().zip(away).map(|(name, to)| {
        let bodies = vec![
            Body::new("plate", &plate, &paper).unwrap(),
            Body::new("bar", &bar, &paint).unwrap(),
        ];
        let sign = Part::of_bodies(name, bodies).unwrap();
        sign.with_place(to).unwrap()
    });
    let long = block([80.0, 20.0, 20.0], [-40.0, -10.0, 0.0]);
    let cut = Plane::facing(Point3::ORIGIN, Direction::X).unwrap();
    let tails = Joint::Dovetails(Dovetails::along(-Direction::Z));
    let rail = Part::split("rail", &long, vec![Seam::new(cut, tails).unwrap()]).unwrap();
    let rail = rail.with_place(shift(0.0, -80.0, 0.0)).unwrap();

    let mut parts = vec![Part::new("base", &base).unwrap()];
    parts.extend(legs.chain(signs).chain([rail]));
    let made = verified(design(parts).with_name("stand").unwrap());
    let written = made.step_assembly().unwrap().write().unwrap();
    // the base, one leg, both bodies of one sign and the halves of the rail
    assert_eq!(written.body_count(), 6);
    assert!(written.exact_curve_count() >= 2);
    for name in ["stand", "left-leg", "right-leg", "front", "back"] {
        assert!(written.text().contains(&format!("'{name}'")), "{name}");
    }

    let file = StepFile::read(written.text().as_bytes()).unwrap();
    let bodies = cad_bodies(&file);
    let names: Vec<&str> = bodies.iter().map(|(name, ..)| name.as_str()).collect();
    assert_eq!(
        names,
        ["base", "left-leg", "plate", "bar", "rail-1", "rail-2"]
    );
    let at = |s: &Solid, places: &[Move]| -> Vec<Solid> {
        places.iter().map(|&to| s.moved(to).unwrap()).collect()
    };
    let wanted = [
        (None, at(&base, &[Move::NONE])),
        (Some(red), at(&leg(), &to)),
        (Some(white), at(&plate, &away)),
        (Some(red), at(&bar, &away)),
    ];
    for ((name, color, found), (own, solids)) in bodies.iter().zip(wanted) {
        assert_eq!(*color, own, "{name}");
        assert_eq!(found.len(), solids.len(), "{name}");
        for (s, w) in found.iter().zip(&solids) {
            let share = s.volume().in_mm3() / w.volume().in_mm3();
            assert!((share - 1.0).abs() < 2e-3, "{name}: {share}");
            // facets of a round wall may lie elsewhere, 0.01 mm deep at most
            for (p, q) in [
                (s.bounds().low(), w.bounds().low()),
                (s.bounds().high(), w.bounds().high()),
            ] {
                let off = p - q;
                let most = [off.x, off.y, off.z].map(|x| x.in_mm().abs());
                assert!(most.iter().all(|&x| x < 0.03), "{name}: {most:?}");
            }
        }
    }
    let halves: f64 = bodies[4..]
        .iter()
        .flat_map(|(_, _, s)| s)
        .map(|s| {
            let (low, high) = (s.bounds().low(), s.bounds().high());
            assert!((low.y.in_mm() + 90.0).abs() < 0.01 && (high.y.in_mm() + 70.0).abs() < 0.01);
            s.volume().in_mm3()
        })
        .sum();
    // the joint has a gap
    assert!(halves < 32_000.0 && halves > 31_000.0, "{halves}");
}

#[test]
fn supports_that_are_only_switched_off_settle_nothing() {
    let part = on_second("two");
    let off = part.with_supports(Supports::Off).unwrap();
    for (part, settles) in [
        (part.clone(), false),
        (part.with_most_reach(mm(2.0)).unwrap(), false),
        (off.clone(), false),
        (off.with_most_reach(mm(2.0)).unwrap(), true),
        (off.with_most_overhang(Area::mm2(5.0)).unwrap(), true),
        (part.with_supports(Supports::Everywhere).unwrap(), true),
        (part.with_supports(Supports::FromBed).unwrap(), true),
    ] {
        let made = verified(design(vec![part.clone()]));
        let pieces = made.pieces();
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].settles_supports, settles, "{part:?}");
    }
}

#[test]
fn the_pieces_that_print_are_listed_with_their_plates() {
    let cut = Plane::facing(Point3::ORIGIN, Direction::X).unwrap();
    let bar = block([90.0, 10.0, 8.0], [-50.0, 0.0, 0.0]);
    let split = Part::split("bar", &bar, vec![Seam::new(cut, Joint::Flat).unwrap()]).unwrap();
    let parts = vec![split, on_second("two")];
    let made = verified(design(parts.clone()));
    let listed: Vec<_> = made
        .pieces()
        .iter()
        .map(|p| {
            let size = [p.size.x, p.size.y, p.size.z].map(Length::in_mm);
            (p.name.to_string(), p.plate, size, p.volume.in_mm3())
        })
        .collect();
    let piece = |name: &str, plate, size: [f64; 3]| {
        let volume = size.iter().product::<f64>();
        (name.to_string(), Some(plate), size, volume)
    };
    let wanted = [
        piece("bar-1", 1, [50.0, 10.0, 8.0]),
        piece("bar-2", 1, [40.0, 10.0, 8.0]),
        piece("two", 2, [10.0, 10.0, 10.0]),
    ];
    assert_eq!(listed, wanted);

    // a design that is refused has them too
    let limit = Requirement::fits_in(&parts[1], (mm(5.0), mm(5.0), mm(5.0))).unwrap();
    let small = Design::new(&Printer::unmeasured(), parts, vec![], vec![limit]).unwrap();
    let refused = small.verify(&Exceptions::none()).unwrap_err();
    assert_eq!(refused.pieces(), made.pieces());
}

#[test]
fn a_design_has_a_free_name_and_brims_that_print() {
    let named = |name| design(vec![cube("one", 10.0)]).with_name(name);
    let first = named("design").unwrap().digest();
    assert_eq!(design(vec![cube("one", 10.0)]).digest(), first);
    assert_ne!(named("shelf").unwrap().digest(), first);
    for name in ["plate-1", "assembly", "Shelf", ""] {
        assert_eq!(named(name).unwrap_err().code, FaultCode::BadName, "{name}");
    }
    let brim = |wide: Length| cube("one", 10.0).with_brim(Brim::Width(wide));
    assert!(brim(mm(0.5)).is_ok() && brim(mm(100.0)).is_ok());
    let none = mm(f64::NAN);
    for wide in [mm(0.49), mm(100.1), Length::ZERO, mm(-5.0), none, -none] {
        let refused = brim(wide).unwrap_err();
        assert_eq!(
            (refused.code, refused.subject.as_str()),
            (FaultCode::OutOfRange, "part one, brim")
        );
    }
}

#[test]
fn the_files_carry_the_supports_and_the_brim_that_the_parts_ask_for() {
    // a plate with a post, and a larger plate on top
    let top = block([30.0, 20.0, 5.0], [-10.0, -10.0, 0.0])
        .join(&block([10.0, 10.0, 26.0], [-5.0, -5.0, 4.0]))
        .and_then(|s| s.join(&block([60.0, 20.0, 5.0], [-40.0, -10.0, 30.0])))
        .unwrap();
    let table = Part::new("table", &top).unwrap();
    let table = table.with_supports(Supports::Everywhere).unwrap();
    let table = table.with_brim(Brim::Width(mm(3.0))).unwrap();
    let plain = Part::new("plain", &block([20.0, 20.0, 5.0], [100.0, 0.0, 0.0])).unwrap();
    let ink = Filament::new(1, "white", Color::rgb(255, 255, 255)).unwrap();
    let half = |name, z| Body::new(name, &block([20.0, 20.0, 5.0], [200.0, 0.0, z]), &ink).unwrap();
    let pair = Part::of_bodies("pair", vec![half("low", 0.0), half("high", 5.0)]).unwrap();
    let pair = pair.with_supports(Supports::Off).unwrap();
    let folder = TempDir::new().unwrap();
    export(vec![table, plain, pair], folder.path()).unwrap();

    let wanted = [
        (
            "table",
            json!({"supports": "everywhere", "brim": "width", "brim_mm": 3.0}),
            vec![
                ("brim_type", "outer_only"),
                ("brim_width", "3"),
                ("enable_support", "1"),
                ("support_on_build_plate_only", "0"),
            ],
        ),
        ("plain", json!({}), vec![]),
        (
            "pair",
            json!({"supports": "off"}),
            vec![("enable_support", "0")],
        ),
    ];
    let listed = json(&folder.path().join("parts.json"));
    for (part, (name, asked, _)) in listed["parts"].as_array().unwrap().iter().zip(&wanted) {
        assert_eq!(part["id"], *name);
        for key in ["supports", "brim", "brim_mm"] {
            assert_eq!(part.get(key), asked.get(key), "{name}: {key}");
        }
    }
    for file in ["design.3mf", "plate-1.3mf"] {
        let project = read_project(&folder.path().join(file), &Limits::USUAL).unwrap();
        assert_eq!(project.items.len(), wanted.len());
        for (item, (name, _, settings)) in project.items.iter().zip(&wanted) {
            assert_eq!(item.name, *name);
            let own = item.settings.iter().filter(|(key, _)| *key != "name");
            let own: Vec<_> = own.map(|(k, v)| (k.as_str(), v.as_str())).collect();
            assert_eq!(own, *settings, "{file}: {name}");
        }
    }
}

/// The files that the report counts, so all but the spare files (pictures and viewer)
fn counted(files: Vec<PathBuf>) -> Vec<PathBuf> {
    let is_spare = |f: &PathBuf| f.extension().is_some_and(|e| e == "png" || e == "html");
    files.into_iter().filter(|f| !is_spare(f)).collect()
}

/// A folder with an export of one cube, the design, and the files that its report counts
fn cube_in_a_folder() -> (TempDir, Design, Vec<PathBuf>) {
    let out = TempDir::new().unwrap();
    let ten = design(vec![cube("one", 10.0)]);
    let files = counted(verified(ten.clone()).export(out.path()).unwrap().files);
    assert_eq!(files.len(), 8);
    (out, ten, files)
}

fn add_a_space(file: &Path) {
    let before = fs::read(file).unwrap();
    fs::write(file, [&before[..], b" "].concat()).unwrap();
}

#[test]
fn a_folder_that_is_not_of_this_design_is_stale() {
    let (out, ten, files) = cube_in_a_folder();
    let out = out.path();
    let stale = |files: &[PathBuf]| FilesIn::Stale {
        files: files.to_vec(),
        changed: vec![],
    };
    assert_eq!(ten.files_in(out).unwrap(), FilesIn::OfThis(files.clone()));
    let larger = design(vec![cube("one", 10.5)]);
    assert_eq!(larger.files_in(out).unwrap(), stale(&files));
    let inputs = vec![Input::new("width", width(10.0))];
    let with_inputs = ten.clone().with_inputs(inputs);
    assert_eq!(with_inputs.files_in(out).unwrap(), stale(&files));

    // an export of the next version makes the files of the first one stale, and old files that it
    // leaves there do not count
    let two = design(vec![cube("one", 10.0), cube("two", 10.0)]);
    let more = counted(verified(two.clone()).export(out).unwrap().files);
    assert_eq!(ten.files_in(out).unwrap(), stale(&more));
    assert_eq!(two.files_in(out).unwrap(), FilesIn::OfThis(more));
    verified(ten.clone()).export(out).unwrap();
    fs::write(out.join("parts/two.stl"), "mine").unwrap();
    // nor does a picture, whatever somebody did with it
    add_a_space(&out.join("pictures/overview.png"));
    fs::remove_file(out.join("pictures/assembled.png")).unwrap();
    assert_eq!(ten.files_in(out).unwrap(), FilesIn::OfThis(files));
}

#[test]
fn a_file_that_somebody_changed_is_not_one_that_is_old_or_gone() {
    let (out, ten, files) = cube_in_a_folder();
    let out = out.path();
    let other = design(vec![cube("one", 10.5)]);
    let (last, others) = files.split_last().unwrap();
    assert!(last.ends_with("report.json"));
    for file in &files {
        let before = fs::read(file).unwrap();
        add_a_space(file);
        let changed = vec![file.clone()];
        let found = FilesIn::Changed {
            files: changed.clone(),
        };
        assert_eq!(ten.files_in(out).unwrap(), found);
        // both at once
        let rest = files.iter().filter(|&f| f != file).cloned().collect();
        let found = FilesIn::Stale {
            files: rest,
            changed,
        };
        assert_eq!(other.files_in(out).unwrap(), found);
        fs::remove_file(file).unwrap();
        if file != last {
            let found = FilesIn::Stale {
                files: vec![file.clone()],
                changed: vec![],
            };
            assert_eq!(ten.files_in(out).unwrap(), found);
        }
        fs::write(file, before).unwrap();
    }

    // all of them are named, in the order of the files
    fs::remove_file(&files[1]).unwrap();
    fs::remove_file(&files[4]).unwrap();
    add_a_space(&files[0]);
    // a folder is no file of an export either
    fs::remove_file(&files[5]).unwrap();
    fs::create_dir(&files[5]).unwrap();
    let found = FilesIn::Stale {
        files: vec![files[1].clone(), files[4].clone()],
        changed: vec![files[0].clone(), files[5].clone()],
    };
    assert_eq!(ten.files_in(out).unwrap(), found);

    // a copy without the hidden list has the report alone to go by
    let copy = TempDir::new().unwrap();
    let copied = counted(verified(ten.clone()).export(copy.path()).unwrap().files);
    fs::remove_file(copy.path().join(".print-files.json")).unwrap();
    assert_eq!(others.len() + 1, copied.len());
    let found = FilesIn::OfThis(copied.clone());
    assert_eq!(ten.files_in(copy.path()).unwrap(), found);
    add_a_space(&copied[2]);
    let found = FilesIn::Changed {
        files: vec![copied[2].clone()],
    };
    assert_eq!(ten.files_in(copy.path()).unwrap(), found);
}

#[test]
fn a_folder_that_nobody_can_judge_is_refused_with_a_hint() {
    let (out, ten, files) = cube_in_a_folder();
    let out = out.path();
    let refused = |hint: &str| {
        let fault = ten.files_in(out).unwrap_err();
        assert!(fault.hints.iter().any(|h| h.contains(hint)), "{fault}");
        fault.code
    };
    let report = out.join("report.json");
    let text = fs::read_to_string(&report).unwrap();
    let changed = [
        ("\"parts/one.stl\"", "\"../one.stl\""),
        ("\"version\": 2", "\"version\": 3"),
        ("feruscad-report", "another-report"),
        ("{", ""),
    ];
    for (from, to) in changed {
        assert!(text.contains(from), "{from}");
        fs::write(&report, text.replacen(from, to, 1)).unwrap();
        assert_eq!(refused("move the report away"), FaultCode::BadFile, "{to}");
    }
    // Old export folders can still be compared.
    fs::write(
        &report,
        text.replacen("\"version\": 2", "\"version\": 1", 1),
    )
    .unwrap();
    assert!(ten.files_in(out).is_ok());
    fs::write(&report, &text).unwrap();
    let list = out.join(".print-files.json");
    let listed = fs::read(&list).unwrap();
    fs::write(&list, "[]").unwrap();
    assert_eq!(refused("another folder"), FaultCode::NotOurs);
    fs::write(&list, listed).unwrap();
    let writer = fs::File::open(out).unwrap();
    writer.try_lock().unwrap();
    assert_eq!(refused("when that is done"), FaultCode::Busy);
    drop(writer);

    // files without a report, and then none at all, but the folders and the list
    fs::remove_file(&report).unwrap();
    assert_eq!(refused("export the design"), FaultCode::File);
    for file in files.iter().filter(|&f| *f != report) {
        fs::remove_file(file).unwrap();
    }
    assert_eq!(refused("export the design"), FaultCode::File);
    fs::remove_dir_all(out.join("pictures")).unwrap();
    fs::remove_file(out.join("viewer.html")).unwrap();
    assert!(list.exists() && out.join("parts").exists());
    assert_eq!(ten.files_in(out).unwrap(), FilesIn::Nothing);

    // a question about a folder never makes one
    let none = out.join("none");
    assert_eq!(ten.files_in(&none).unwrap(), FilesIn::Nothing);
    assert!(!none.exists());
    fs::write(&none, "a file").unwrap();
    assert_eq!(ten.files_in(&none).unwrap_err().code, FaultCode::File);
}

#[test]
fn a_part_lies_on_its_named_face_in_the_file() {
    let folder = TempDir::new().unwrap();
    let block = block([10.0, 20.0, 30.0], [5.0, 6.0, 7.0]);
    let block = block.named("block").unwrap();
    let part = Part::new("part", &block).unwrap();
    let part = part.with_bed(&FaceName::feature("block").side(1, 4));
    let made = export(vec![part.unwrap()], folder.path()).unwrap();
    assert!(made.files.iter().any(|f| f.ends_with("parts/part.stl")));
    // the wall towards +x is down, and the finished object stands as it was modeled
    for (file, size, low) in [
        ("parts/part.stl", [30.0, 20.0, 10.0], 0.0),
        ("assembled/part.stl", [10.0, 20.0, 30.0], 7.0),
    ] {
        let bodies = read(&folder.path().join(file));
        let bounds = bodies[0].mesh.bounds();
        let far = point(size);
        let high = Point::new(
            bounds.low.x + far.x,
            bounds.low.y + far.y,
            bounds.low.z + far.z,
        );
        assert!((bounds.low.z - low).abs() < 1e-4, "{file}: {bounds:?}");
        assert!(near(high, bounds.high), "{file}: {bounds:?}");
        assert!((sound(&bodies[0]).volume() - 6000.0).abs() < 0.01);
    }
}

#[test]
fn a_piece_of_a_split_part_has_its_own_turn_in_the_file() {
    let folder = TempDir::new().unwrap();
    let solid = block([100.0, 20.0, 10.0], [0.0, 0.0, 0.0]);
    let middle = Plane::facing((mm(50.0), mm(0.0), mm(0.0)), Direction::X).unwrap();
    let seams = vec![Seam::new(middle, Joint::Flat).unwrap()];
    let bar = Part::split("bar", &solid, seams).unwrap();
    let turn = Move::turn(degrees(90.0), Direction::X);
    let bar = bar.with_print(turn).unwrap();
    let bar = bar.with_prints(vec![Move::NONE]).unwrap();
    export(vec![bar], folder.path()).unwrap();
    for (file, size) in [
        ("parts/bar-1.stl", [50.0, 20.0, 10.0]),
        ("parts/bar-2.stl", [50.0, 10.0, 20.0]),
        ("assembled/bar-1.stl", [50.0, 20.0, 10.0]),
        ("assembled/bar-2.stl", [50.0, 20.0, 10.0]),
    ] {
        let body = &read(&folder.path().join(file))[0];
        let Bounds { low, high } = body.mesh.bounds();
        let found = Point::new(high.x - low.x, high.y - low.y, high.z - low.z);
        assert!(near(found, point(size)), "{file}: {found:?}");
        assert!(low.z.abs() < 1e-4, "{file}: {low:?}");
        assert!((sound(body).volume() - 10_000.0).abs() < 0.01);
    }
}

/// The triangles of a file by the bits of their corners, each from its lowest corner on
fn by_bits(all: Vec<[[f32; 3]; 3]>) -> Vec<[[u32; 3]; 3]> {
    let from_lowest = |t: [[f32; 3]; 3]| {
        let mut t = t.map(|p| p.map(f32::to_bits));
        let low = (0..3).min_by_key(|&i| t[i]).unwrap();
        t.rotate_left(low);
        t
    };
    let mut all: Vec<_> = all.into_iter().map(from_lowest).collect();
    all.sort_unstable();
    all
}

/// The numbers behind a word at the start of each line that has it
fn numbers<T: FromStr<Err: Debug>>(text: &str, word: &str) -> Vec<[T; 3]> {
    let line = |l: &str| {
        let mut words = l.strip_prefix(word)?.split_whitespace();
        Some([(); 3].map(|()| {
            let number = words.next().unwrap().split('/').next().unwrap();
            number.parse().unwrap()
        }))
    };
    text.lines().filter_map(line).collect()
}

#[test]
fn a_triangle_that_rounding_takes_away_is_missing_in_every_file() {
    // two corners are 0.00002 mm apart, around a number that a file has
    let small = 7.2e-6;
    let corners = [
        [160.0, 160.0],
        [200.0, 160.0],
        [200.0 + small, 200.0 - small],
        [200.0 - small, 200.0 + small],
        [160.0, 200.0],
    ];
    let outline = Loop::polygon(&corners.map(|[x, y]| Point2::new(mm(x), mm(y)))).unwrap();
    let solid = outline.extrude(mm(5.0)).unwrap();
    assert_eq!(solid.triangle_count(), 16);

    let folder = TempDir::new().unwrap();
    export(vec![Part::new("plate", &solid).unwrap()], folder.path()).unwrap();
    let exported = &read(&folder.path().join("assembled/plate.stl"))[0];
    sound(exported);
    let faces = exported.mesh.faces();
    let exported = by_bits(
        faces
            .map(|t| t.map(|p| [p.x as f32, p.y as f32, p.z as f32]))
            .collect(),
    );
    assert_eq!(exported.len(), 12);

    let stl = write_stl_text(std::slice::from_ref(&solid), "plate").unwrap();
    let corners: Vec<[f32; 3]> = numbers(&stl, "vertex");
    assert_eq!(by_bits(corners.as_chunks().0.to_vec()), exported);

    let obj = write_obj(&[("plate", solid)]).unwrap();
    let (points, triangles) = (numbers::<f32>(&obj, "v "), numbers::<usize>(&obj, "f "));
    assert_eq!(points.len(), 8);
    let triangles = triangles.iter().map(|t| t.map(|p| points[p - 1]));
    assert_eq!(by_bits(triangles.collect()), exported);
}

#[test]
fn a_pre_rename_bloodcad_export_folder_is_recognized_as_current() {
    use sha2::{Digest as _, Sha256};

    let (out, ten, files) = cube_in_a_folder();
    let out = out.path();
    let report = out.join("report.json");
    let current = fs::read_to_string(&report).unwrap();
    assert!(current.contains("\"format\": \"feruscad-report\""));
    let legacy = current
        .replacen(
            "\"format\": \"feruscad-report\"",
            "\"format\": \"bloodcad-report\"",
            1,
        )
        .replacen("\"version\": 2", "\"version\": 1", 1);
    fs::write(&report, &legacy).unwrap();

    // update the hidden export record to match the pre-rename report bytes as BloodCAD wrote them
    let list_path = out.join(".print-files.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&list_path).unwrap()).unwrap();
    let hash = format!("{:x}", Sha256::digest(legacy.as_bytes()));
    let entries = record["files"].as_array_mut().unwrap();
    let entry = entries
        .iter_mut()
        .find(|e| e["path"] == "report.json")
        .unwrap();
    entry["sha256"] = serde_json::json!([hash]);
    fs::write(&list_path, serde_json::to_vec_pretty(&record).unwrap()).unwrap();

    assert_eq!(ten.files_in(out).unwrap(), FilesIn::OfThis(files.clone()));

    // also recognized when copied without the hidden record
    fs::remove_file(&list_path).unwrap();
    assert_eq!(ten.files_in(out).unwrap(), FilesIn::OfThis(files));
}

#[test]
fn the_viewer_is_written_self_contained_deterministic_and_spare() {
    let design_obj = mixed();
    let ready = verified(design_obj.clone());

    let first_dir = TempDir::new().unwrap();
    let second_dir = TempDir::new().unwrap();
    let first = ready.export(first_dir.path()).unwrap();
    let second = ready.export(second_dir.path()).unwrap();
    assert!(second.notes.is_empty(), "{:?}", second.notes);

    let viewer_path = first_dir.path().join("viewer.html");
    assert!(first.files.contains(&viewer_path));
    assert!(first.notes.is_empty(), "{:?}", first.notes);

    let html = fs::read_to_string(&viewer_path).unwrap();
    let html_second = fs::read_to_string(second_dir.path().join("viewer.html")).unwrap();
    assert_eq!(html, html_second);

    // matches Verified::viewer() and the spare entry in Verified::files()
    let standalone = ready.viewer().unwrap();
    assert_eq!(standalone.path(), "viewer.html");
    assert!(standalone.is_spare());
    assert_eq!(standalone.bytes(), html.as_bytes());
    let in_files = ready.files().unwrap();
    let from_files = in_files.iter().find(|f| f.path() == "viewer.html").unwrap();
    assert!(from_files.is_spare());
    assert_eq!(from_files.bytes(), html.as_bytes());

    // valid self-contained HTML with zero external references
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("</html>"));
    for forbidden in ["http://", "https://", "//cdn", "unpkg.com", "jsdelivr"] {
        assert!(
            !html.contains(forbidden),
            "unexpected external ref: {forbidden}"
        );
    }

    // carries the expected part names, filament colors, plates, and bed dimensions
    assert!(html.contains("\"title\":\"holder\""));
    assert!(html.contains("\"name\":\"base\""));
    assert!(html.contains("\"name\":\"peg\""));
    assert!(html.contains("\"name\":\"sign\""));
    assert!(html.contains("#ffffff"));
    // the red bar body inside `sign` is emitted as its own RGB chunk
    assert!(html.contains("\"c\":[200,0,0]"));
    assert!(html.contains("\"plates\":[{\"number\":1,") && html.contains("{\"number\":2,"));
    assert!(html.contains("\"bed\":[256,256]") || html.contains("\"bed\":[256.0,256.0]"));

    // report.json hashes do not include viewer.html, so editing or deleting it does not stale the export
    let report = json(&first_dir.path().join("report.json"));
    let report_files = report["files"].as_array().unwrap();
    assert!(report_files.iter().all(|f| f["path"] != "viewer.html"));
    let expected_counted = counted(first.files.clone());
    add_a_space(&viewer_path);
    assert_eq!(
        design_obj.files_in(first_dir.path()).unwrap(),
        FilesIn::OfThis(expected_counted.clone())
    );

    // re-export preserves a user-modified viewer.html with a note
    fs::write(&viewer_path, "<!-- custom viewer -->").unwrap();
    let reexported = ready.export(first_dir.path()).unwrap();
    assert_eq!(
        fs::read_to_string(&viewer_path).unwrap(),
        "<!-- custom viewer -->"
    );
    assert!(!reexported.files.contains(&viewer_path));
    assert!(
        reexported
            .saved
            .skipped
            .iter()
            .any(|s| s.path == "viewer.html")
    );
    assert!(
        reexported
            .notes
            .iter()
            .any(|n| n.starts_with("viewer.html: it was not written")),
        "{:?}",
        reexported.notes
    );

    // export_anew (Leftovers::Remove) cleans up cleanly on an unmodified folder
    let smaller = verified(design(vec![cube("one", 10.0)]).with_name("holder").unwrap());
    let anew = smaller.export_anew(second_dir.path()).unwrap();
    assert!(anew.notes.is_empty(), "{:?}", anew.notes);
    assert!(anew.saved.leftover.is_empty(), "{:?}", anew.saved.leftover);
    let updated_html = fs::read_to_string(second_dir.path().join("viewer.html")).unwrap();
    assert!(updated_html.contains("\"name\":\"one\""));
    assert!(!updated_html.contains("\"name\":\"peg\""));
}
