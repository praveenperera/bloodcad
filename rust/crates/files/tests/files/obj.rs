use feruscad_files::{
    FileUnit, ImportError, ImportErrorKind, MeshPart, PartName, read_obj, write_obj,
};
use feruscad_kernel::{FileError, ShapeErrorKind, Solid, v3};

use super::support::{
    PYRAMID, PYRAMID_SIDES, assert_near, assert_pyramid, on_line, plate, rod, stood,
};

fn read(text: impl AsRef<[u8]>) -> Vec<MeshPart> {
    read_obj(text.as_ref(), FileUnit::Millimeter).unwrap()
}

fn refused(text: impl AsRef<[u8]>) -> ImportError {
    read_obj(text.as_ref(), FileUnit::Millimeter).unwrap_err()
}

fn only(p: &MeshPart) -> Solid {
    let mut bodies = p.mesh.clone().to_solids().unwrap();
    assert_eq!(bodies.len(), 1);
    bodies.remove(0)
}

#[test]
fn named_solids_come_back_as_parts() {
    let rod = rod(3.0, 10.0, v3(20.0, 5.0, 0.0));
    let named = |name: &str, s: &Solid| (name.parse::<PartName>().unwrap(), s.clone());
    // the parts touch, and stay apart as objects
    let text = write_obj(&[
        named("base plate", &plate(20.0, 10.0, 2.0)),
        named("foot", &stood(5.0, 5.0, 2.0, v3(20.0, 10.0, 0.0))),
        named("rod", &rod),
    ])
    .unwrap();
    let parts = read(text);
    let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["base plate", "foot", "rod"]);
    // the corners of the boxes are whole numbers, and those of the rod have 32 bits
    let wanted = [(400.0, 1e-9), (50.0, 1e-9), (rod.volume(), 1e-3)];
    for (part, (volume, off)) in parts.iter().zip(wanted) {
        let s = only(part);
        assert_near(s.volume(), volume, off);
        assert_eq!(s.self_crossing().unwrap(), None);
    }
    assert_eq!(write_obj(&[]), Err(FileError::Empty));
}

#[test]
fn normals_are_written_once_each() {
    let text = write_obj(&[(PartName::default(), plate(1.0, 2.0, 3.0))]).unwrap();
    let count = |start: &str| text.lines().filter(|l| l.starts_with(start)).count();
    let counts = ["o ", "v ", "vn ", "f "].map(count);
    assert_eq!(counts, [1, 8, 6, 12]);
    assert!(text.starts_with("# FerusCAD, millimeters\no part\nv "));
}

/// A cube of side 2 with four-cornered faces, the way modeling programs write it
const CUBE: &str = "mtllib a.mtl
v 0 0 0
v 2 0 0
v 2 2 0
v 0 2 0
v 0 0 2
v 2 0 2
v 2 2 2
v 0 2 2 1.0
g all
s off
f 4 3 2 1
f 5/1 6/2 7/3 8/4
f 1//1 2//1 6//1 5//1
f -7 -6 -2 -3 # right
f 3 4 \\
 8 7
f 4 1 5 8
";

#[test]
fn faces_with_four_corners_counts_from_the_end_and_joined_lines_are_read() {
    let parts = read(CUBE);
    assert_eq!((parts.len(), parts[0].name.as_str()), (1, ""));
    assert_eq!(parts[0].mesh.triangles().len(), 12);
    let large = read_obj(CUBE.as_bytes(), FileUnit::Centimeter).unwrap();
    assert_near(only(&large[0]).volume(), 8000.0, 1e-9);
}

#[test]
fn a_dented_face_is_cut_into_triangles_inside_its_outline() {
    // an L with its first corner next to the dent, where a fan from that corner would fold over
    let outline = ["0 4", "0 0", "4 0", "4 1", "1 1", "1 4"];
    let ring = |z: u8| outline.map(|at| format!("v {at} {z}\n")).concat();
    let faces = "f 6 5 4 3 2 1\nf 7 8 9 10 11 12\nf 1 2 8 7\nf 2 3 9 8\nf 3 4 10 9\n\
                 f 4 5 11 10\nf 5 6 12 11\nf 6 1 7 12\n";
    let s = only(&read(format!("{}{}{faces}", ring(0), ring(3)))[0]);
    assert_near(s.volume(), 21.0, 1e-12);
    assert_near(s.area(), 2.0 * 7.0 + 16.0 * 3.0, 1e-12);
}

#[test]
fn damaged_files_are_refused_with_the_line() {
    use ImportErrorKind::{BadNumber, BadSyntax, Missing, Truncated, Unsupported};
    let out_of_reach = ImportErrorKind::Shape(ShapeErrorKind::OutOfReach.into());
    let three = "v 0 0 0\nv 1 0 0\nv 0 1 0\n";
    for (text, kind, line) in [
        (format!("{three}f 1 2 4\n"), Missing, 4),
        (format!("{three}f 1 2 0\n"), Missing, 4),
        (format!("{three}f 1 2 -4\n"), Missing, 4),
        (format!("{three}f 1 2 -9223372036854775808\n"), Missing, 4),
        ("v 0 0 0\nv 1 0 0\nf 1 2 -3\nv 0 1 0\n".into(), Missing, 3),
        (format!("{three}f 1 2 x\n"), BadNumber, 4),
        (format!("{three}f 1 2 /3\n"), BadNumber, 4),
        ("v 0 0\n".into(), BadNumber, 1),
        ("v 0 0 nan\n".into(), BadNumber, 1),
        ("v 0 0 0\nf 1 1\n".into(), BadSyntax, 2),
        ("vertex 0 0 0\n".into(), BadSyntax, 1),
        ("v 0 0 0\ncstype bezier\n".into(), Unsupported, 2),
        ("v 0 0 0\nv 1 0 \\\n".into(), Truncated, 2),
        (
            "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 1\nf 1 2 3 4\n".into(),
            Unsupported,
            5,
        ),
        ("v 0 0 2e6\n".into(), out_of_reach, 1),
    ] {
        assert_eq!(refused(&text), on_line(kind, line), "{text}");
    }
    assert_eq!(refused("# nothing\n"), ImportErrorKind::Empty.into());
    let many = format!("{three}f{}\n", " 1 2 3".repeat(3334));
    let most = 10_000;
    assert_eq!(refused(many), on_line(ImportErrorKind::TooMany { most }, 4));
}

#[test]
fn faces_with_a_doubled_corner_and_objects_without_a_surface_do_no_harm() {
    let base = "v 0 0 0\nv 10 0 0\nv 10 10 0\nv 0 10 0\nv 5 5 10\n";
    let roof = "o roof\nf 4 3 2 1\nf 1 2 5 5\nf 2 3 5 5\nf 3 4 5 5\nf 5 4 1 5\n";
    let parts = read(format!("{base}{roof}o nothing\nf 1 1 2\nf 1 2 2 1\n"));
    assert_eq!((parts.len(), parts[0].name.as_str()), (1, "roof"));
    assert_near(only(&parts[0]).volume(), 1000.0 / 3.0, 1e-9);
    let none = refused(format!("{base}f 1 1 2\n"));
    assert_eq!(none, ImportErrorKind::Empty.into());
    // a comment does not go on in the next line
    let noted = read(format!("# from C:\\parts\\\n{base}{roof}"));
    assert_eq!(noted[0].mesh.points().len(), 5);
    // some editors put a mark in front of the text
    assert_eq!(read(format!("\u{feff}{base}{roof}")), noted);
}

#[test]
fn numbers_that_no_product_can_hold_make_no_wrong_hull() {
    let points = PYRAMID.map(|at| format!("v {}\n", at.join(" "))).concat();
    let sides = PYRAMID_SIDES.map(|[a, b, c]| format!("f {} {} {}\n", a + 1, b + 1, c + 1));
    assert_pyramid(&read(points + &sides.concat())[0].mesh);
}
