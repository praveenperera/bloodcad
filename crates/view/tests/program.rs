//! The program as somebody runs it

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use feruscad_kernel::{BoxPosition, FileMesh, RoundOptions, Solid, block, cylinder, v3};

fn cube(size: f64) -> Solid {
    let corner = BoxPosition::Corner(v3(0.0, 0.0, 0.0));
    block(v3(size, size, size), corner).unwrap()
}

fn stl(solid: Solid) -> Vec<u8> {
    FileMesh::new(&[solid]).unwrap().to_stl()
}

/// The same file without its last triangles
fn without_last(mut file: Vec<u8>, triangles: usize) -> Vec<u8> {
    file.truncate(file.len() - 50 * triangles);
    let count = (file.len() - 84) / 50;
    file[80..84].copy_from_slice(&(count as u32).to_le_bytes());
    file
}

fn run(folder: &Path, line: &str) -> Output {
    let mut program = Command::new(env!("CARGO_BIN_EXE_feruscad-view"));
    program.current_dir(folder).args(line.split(' '));
    program.output().unwrap()
}

/// What the program says when it draws a picture
fn drawn(folder: &Path, line: &str) -> String {
    let out = run(folder, line);
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success() && said.is_empty(), "{line}: {said}");
    String::from_utf8(out.stdout).unwrap()
}

/// What it says when it draws none, after its name
fn refused(folder: &Path, line: &str, code: i32) -> String {
    let out = run(folder, line);
    assert_eq!(out.status.code(), Some(code), "{line}");
    assert!(out.stdout.is_empty());
    let said = String::from_utf8(out.stderr).unwrap();
    said.trim_end()
        .trim_start_matches("feruscad-view: ")
        .to_owned()
}

fn size_of(picture: &Path) -> [u32; 2] {
    let file = std::io::BufReader::new(fs::File::open(picture).unwrap());
    let reader = png::Decoder::new(file).read_info().unwrap();
    [reader.info().width, reader.info().height]
}

#[test]
fn the_command_writes_a_picture_and_none_for_a_broken_part() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let has = |name: &str| folder.join(name).exists();
    fs::write(folder.join("good.stl"), stl(cube(10.0))).unwrap();
    let line = "good.stl -o good.png --sides front,cut --zoom 5,5,5,30 --point 5,0,5 --face 5,5,10";
    let said = drawn(folder, line);
    let [width, height] = size_of(&folder.join("good.png"));
    assert_eq!(width, 1500);
    assert_eq!(said, format!("good.png: 1500 x {height} pixels, 2 views\n"));
    // the folder of the picture may be missing
    drawn(folder, "good.stl -o new/deep/good.png --sides front");
    assert!(has("new/deep/good.png"));

    fs::write(folder.join("torn.stl"), without_last(stl(cube(10.0)), 1)).unwrap();
    let said = refused(folder, "torn.stl -o torn.png", 1);
    assert_eq!(
        said,
        "torn: it is not closed: 3 open edges. Use --flawed to see it"
    );
    assert!(!has("torn.png"));
    let said = drawn(folder, "torn.stl -o torn.png --flawed");
    assert!(said.ends_with("\nproblem: torn is not closed: 3 open edges\n"));
    // a flat piece leaves nothing to cut, which only matters if a cut is asked for
    let flat = without_last(stl(cube(10.0)), 11);
    let corners: Vec<f32> = flat[96..132]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    let is_level = corners.chunks(3).all(|p| p[1] == corners[1]);
    fs::write(folder.join("flat.stl"), flat).unwrap();
    drawn(folder, "flat.stl -o flat.png --flawed");
    let missed = "the cut does not go through the parts";
    if is_level {
        let line = "flat.stl -o cut.png --flawed --sides cut";
        assert_eq!(refused(folder, line, 1), missed);
    }
    assert_eq!(refused(folder, "good.stl -o cut.png --cut x=11", 1), missed);
    assert!(!has("cut.png"));

    let said = refused(folder, "good.stl -o x.png --see-through lid", 2);
    assert_eq!(said, "no part is named lid");
    let said = refused(folder, "good.stl good.stl -o x.png", 2);
    assert_eq!(said, "two files are named good");
    let said = refused(folder, "good.stl torn.stl -o x.png --features", 2);
    assert_eq!(said, "--features needs one STL file");
    assert_eq!(refused(folder, "new -o x.png --features", 2), said);
    let said = refused(folder, "good.stl -o x.png --plate 1", 2);
    assert_eq!(said, "--plate needs one folder with a parts.json");
    let sides = ["top"; 13].join(",");
    let said = refused(folder, &format!("good.stl -o x.png --sides {sides}"), 2);
    assert_eq!(said, "a picture has at most 12 views");
    fs::write(folder.join("empty.stl"), []).unwrap();
    for (file, name) in [
        ("empty.stl", "empty: "),
        ("lost.stl", "lost.stl: "),
        ("new", "new/"),
    ] {
        let said = refused(folder, &format!("{file} -o x.png"), 1);
        assert!(said.starts_with(name), "{said}");
    }
    assert!(!has("x.png"));
    // nothing half written is left behind
    let mut names = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name());
    assert!(names.all(|n| !n.to_string_lossy().ends_with(".new")));
}

#[test]
fn features_get_numbers_in_the_picture_and_a_line_each() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let corner = BoxPosition::Corner(v3(0.0, 0.0, 0.0));
    let plate = block(v3(20.0, 10.0, 4.0), corner).unwrap();
    let options = RoundOptions {
        at: v3(5.0, 5.0, -1.0),
        ..RoundOptions::default()
    };
    let plate = plate.cut(&cylinder(1.5, 6.0, options).unwrap()).unwrap();
    fs::write(folder.join("plate.stl"), stl(plate)).unwrap();
    fs::write(folder.join("cube.stl"), stl(cube(10.0))).unwrap();
    let plain = drawn(folder, "plate.stl -o plain.png --sides top");
    assert_eq!(plain.lines().count(), 1);
    let marked = drawn(folder, "plate.stl -o marked.png --sides top --features");
    let hole = "1: hole, 3 mm, through, 4 mm long, at (5, 5, 4) along -z";
    assert_eq!(marked.lines().nth(1), Some(hole));
    let bytes = |name: &str| fs::read(folder.join(name)).unwrap();
    assert!(bytes("plain.png") != bytes("marked.png"));
    let none = drawn(folder, "cube.stl -o cube.png --sides top --features");
    assert_eq!(none.lines().nth(1), Some("no features"));
}

#[test]
fn the_command_writes_an_offline_html_viewer_from_stls_and_folders() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    fs::write(folder.join("base.stl"), stl(cube(12.0))).unwrap();
    fs::write(folder.join("lid.stl"), stl(cube(8.0))).unwrap();

    let said = drawn(folder, "base.stl lid.stl -o viewer.html");
    assert!(said.starts_with("viewer.html: 2 parts, "), "{said}");
    let html = fs::read_to_string(folder.join("viewer.html")).unwrap();
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("\"name\":\"base\"") && html.contains("\"name\":\"lid\""));
    assert!(!html.contains("http://") && !html.contains("https://"));

    // PNG-only flags (including --size and --flawed) are refused cleanly when writing HTML
    let err = refused(folder, "base.stl -o bad.html --sides top", 2);
    assert!(
        err.contains("HTML viewer output supports only --title"),
        "{err}"
    );
    let err = refused(folder, "base.stl -o bad.html --size 1200", 2);
    assert!(
        err.contains("HTML viewer output supports only --title"),
        "{err}"
    );
    let err = refused(folder, "base.stl -o bad.html --size 1500", 2);
    assert!(
        err.contains("HTML viewer output supports only --title"),
        "{err}"
    );
    let err = refused(folder, "base.stl -o bad.html --flawed", 2);
    assert!(err.contains("PNG"), "{err}");
    assert!(!folder.join("bad.html").exists());

    // an export folder with parts.json writes both assembled and build-plate views, groups
    // multi-body parts into one logical part, and handles huge non-contiguous plate numbers
    let exported = folder.join("exported");
    fs::create_dir_all(exported.join("parts")).unwrap();
    let plate_bytes = stl(cube(12.0));
    let bar_bytes = stl(cube(6.0));
    fs::write(exported.join("parts/sign.plate.stl"), &plate_bytes).unwrap();
    fs::write(exported.join("parts/sign.bar.stl"), &bar_bytes).unwrap();
    let sha = |bytes: &[u8]| -> String {
        <sha2::Sha256 as sha2::Digest>::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    let parts_json = format!(
        r##"{{
        "format": "printable-parts",
        "version": 1,
        "unit": "mm",
        "model": "demo",
        "bed_mm": {{ "width": 220.0, "depth": 220.0 }},
        "parts": [{{
            "id": "sign",
            "bodies": [
                {{ "id": "plate", "mesh": "parts/sign.plate.stl", "sha256": "{plate_sha}", "material": {{ "slot": 1, "color": "#1478dc" }} }},
                {{ "id": "bar", "mesh": "parts/sign.bar.stl", "sha256": "{bar_sha}", "material": {{ "slot": 2, "color": "#c80000" }} }}
            ],
            "print_transform": [1, 0, 0, 0, 1, 0, 0, 0, 1, 10, 20, 0],
            "assembly_transform": [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 5]
        }}],
        "plates": [{{ "number": 1000000000, "name": "plate-far", "parts": ["sign"] }}]
    }}"##,
        plate_sha = sha(&plate_bytes),
        bar_sha = sha(&bar_bytes),
    );
    fs::write(exported.join("parts.json"), parts_json).unwrap();
    let said = drawn(folder, "exported -o folder-viewer.html");
    assert!(said.starts_with("folder-viewer.html: 1 part, "), "{said}");
    let folder_html = fs::read_to_string(folder.join("folder-viewer.html")).unwrap();
    assert!(
        folder_html.contains("\"bed\":[220.0,220.0]") || folder_html.contains("\"bed\":[220,220]")
    );
    assert!(folder_html.contains("\"plates\":[{\"number\":1000000000,"));
    assert!(folder_html.contains("\"name\":\"sign\""));
    assert!(!folder_html.contains("\"name\":\"sign.plate\""));
    assert!(folder_html.contains("#1478dc"));
    assert!(folder_html.contains("\"c\":[200,0,0]"));

    // hardware that nobody prints is tagged, and on no plate
    let list = fs::read_to_string(exported.join("parts.json")).unwrap();
    let motor = format!(
        r##""parts": [{{ "id": "motor", "role": "reference", "color": "#d4af37",
            "mesh": "parts/sign.bar.stl", "sha256": "{}",
            "assembly_transform": [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 40] }}, {{"##,
        sha(&bar_bytes),
    );
    let with_motor = list.replacen("\"parts\": [{", &motor, 1);
    fs::write(exported.join("parts.json"), &with_motor).unwrap();
    drawn(folder, "exported -o hardware.html");
    let html = fs::read_to_string(folder.join("hardware.html")).unwrap();
    assert!(html.contains("\"name\":\"motor\",\"role\":\"reference\",\"color\":\"#d4af37\""));
    assert!(html.contains("\"name\":\"sign\",\"role\":\"printed\""));
    drawn(folder, "exported -o plate.png --plate 1000000000");
    let on_plate = with_motor.replace("[\"sign\"]", "[\"sign\", \"motor\"]");
    fs::write(exported.join("parts.json"), on_plate).unwrap();
    for args in ["bad.png --plate 1000000000", "bad.html"] {
        let err = refused(folder, &format!("exported -o {args}"), 1);
        assert!(err.contains("a reference part is not printed"), "{err}");
    }
    let turned = with_motor.replacen(
        "\"color\"",
        "\"print_transform\": [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0], \"color\"",
        1,
    );
    fs::write(exported.join("parts.json"), turned).unwrap();
    let err = refused(folder, "exported -o bad.html", 1);
    assert!(err.contains("which has no print_transform"), "{err}");
    let unplaced = list.replace("\"print_transform\"", "\"was_transform\"");
    fs::write(exported.join("parts.json"), unplaced).unwrap();
    let err = refused(folder, "exported -o bad.html", 1);
    assert!(err.contains("no print_transform"), "{err}");
}
