use bloodcad_files::{
    FilePlace, FileUnit, ImportError, ImportErrorKind, PartName, read_stl, read_stl_facets,
    write_stl_text,
};
use bloodcad_kernel::{FileError, FileMesh, Mesh, ORIGIN, ShapeErrorKind, Solid, v3};

use super::support::{assert_near, cube, on_line, plate, rod, stood};

fn binary(solids: &[Solid]) -> Vec<u8> {
    FileMesh::new(solids).unwrap().to_stl()
}

fn text(s: &Solid) -> String {
    write_stl_text(std::slice::from_ref(s), &PartName::default()).unwrap()
}

fn read(data: impl AsRef<[u8]>) -> Mesh {
    read_stl(data.as_ref(), FileUnit::Millimeter).unwrap()
}

fn refused(data: impl AsRef<[u8]>) -> ImportError {
    read_stl(data.as_ref(), FileUnit::Millimeter).unwrap_err()
}

fn only(m: Mesh) -> Solid {
    let mut bodies = m.to_solids().unwrap();
    assert_eq!(bodies.len(), 1);
    bodies.remove(0)
}

fn wrong_length(wanted: u64, found: u64) -> ImportError {
    ImportErrorKind::WrongLength { wanted, found }.into()
}

fn out_of_reach() -> ImportErrorKind {
    ImportErrorKind::Shape(ShapeErrorKind::OutOfReach.into())
}

#[test]
fn a_cylinder_comes_back_from_both_forms_with_every_corner_in_place() {
    let rod = rod(7.5, 40.0, v3(100.0, -30.0, 0.4));
    let binary = read(binary(std::slice::from_ref(&rod)));
    let name: PartName = "rod 1".parse().unwrap();
    let text = write_stl_text(std::slice::from_ref(&rod), &name).unwrap();
    assert!(text.starts_with("solid rod 1\n") && text.ends_with("endsolid rod 1\n"));
    let text = read(text);
    assert_eq!(binary, text);
    assert_eq!(binary.points().len(), rod.points().len());
    let s = only(binary);
    assert_near(s.volume(), rod.volume(), 1e-3);
    assert_near(s.bounds().low.z, 0.4, 1e-7);
}

#[test]
fn all_triangles_of_a_file_come_in_its_order_with_those_that_have_no_area() {
    let corners = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [0.0, 3.0, 0.0],
        [0.0, 0.0, 4.0],
    ];
    let listed = [[0, 2, 1], [1, 1, 2], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
    let mut data = vec![0; 80];
    data.extend(5_u32.to_le_bytes());
    for t in listed {
        data.extend([0; 12]);
        let numbers = t.iter().flat_map(|&c: &usize| corners[c]);
        data.extend(numbers.flat_map(|x: f32| x.to_le_bytes()));
        data.extend([0; 2]);
    }
    let point = |c: usize| {
        v3(
            corners[c][0].into(),
            corners[c][1].into(),
            corners[c][2].into(),
        )
    };
    let found = read_stl_facets(&data, FileUnit::Centimeter).unwrap();
    assert_eq!(found, listed.map(|t| t.map(|c| point(c) * 10.0)));
    assert_eq!(read(&data).triangles().len(), 4);
}

#[test]
fn the_unit_scales_the_solid() {
    let inches = read_stl(&binary(&[cube(2.0, 1.0, 0.0, 0.0)]), FileUnit::Inch);
    let s = only(inches.unwrap());
    assert_near(s.volume(), 8.0 * 25.4 * 25.4 * 25.4, 1e-6);
    assert_near(s.bounds().high.x, 50.8, 1e-9);
    // 2 m out, which is a large number in microns
    let corners = [
        "2000000 0 0",
        "2009000 0 0",
        "2000000 9000 0",
        "2000000 0 9000",
    ];
    let mut text = String::from("solid a\n");
    for t in [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]] {
        text.push_str("facet normal 0 0 0\nouter loop\n");
        for i in t {
            text.push_str(&format!("vertex {}\n", corners[i]));
        }
        text.push_str("endloop\nendfacet\n");
    }
    text.push_str("endsolid a\n");
    let far = only(read_stl(text.as_bytes(), FileUnit::Micron).unwrap());
    assert_near(far.volume(), 121.5, 1e-9);
    assert_near(far.bounds().high.x, 2009.0, 1e-9);
}

#[test]
fn a_wall_of_0_4_mm_and_a_part_of_400_mm_survive_the_32_bit_file() {
    let tall = stood(0.4, 60.0, 400.0, v3(128.0, 0.0, 0.0));
    let back = only(read(binary(&[tall])));
    // coordinates near 128 mm have steps of 0.000015 mm
    let size = back.bounds().high - back.bounds().low;
    assert_near(size.x, 0.4, 1.6e-5);
    assert_near(back.volume(), 9600.0, 0.4);
}

#[test]
fn damaged_binary_files_are_refused_with_the_place() {
    let good = binary(&[cube(2.0, 0.0, 0.0, 0.0)]);
    let with_count = |data: &[u8], n: u32| {
        let mut data = data.to_vec();
        data[80..84].copy_from_slice(&n.to_le_bytes());
        data
    };
    assert_eq!(refused(&good[..600]), wrong_length(684, 600));
    assert_eq!(refused(&good[..40]), wrong_length(84, 40));
    assert_eq!(refused(&good[..84]), wrong_length(684, 84));
    let huge = with_count(&good, u32::MAX);
    assert_eq!(refused(huge), wrong_length(214_748_364_834, 684));
    let none = with_count(&good[..84], 0);
    assert_eq!(refused(none), ImportErrorKind::Empty.into());
    let mut nan = good;
    // the first corner of the third triangle
    nan[196..200].copy_from_slice(&f32::NAN.to_le_bytes());
    let place = Some(FilePlace::Triangle(2));
    let kind = out_of_reach();
    assert_eq!(
        refused(nan),
        ImportError {
            kind,
            place,
            file: None
        }
    );
}

#[test]
fn a_file_with_more_triangles_than_the_limit_is_refused() {
    let most = 4_000_000;
    let mut data = vec![0; 84 + 50 * (most + 1)];
    data[80..84].copy_from_slice(&(most as u32 + 1).to_le_bytes());
    assert_eq!(refused(data), ImportErrorKind::TooMany { most }.into());
}

#[test]
fn damaged_text_files_are_refused_with_the_line() {
    let good = text(&cube(2.0, 0.0, 0.0, 0.0));
    let start: Vec<&str> = good.lines().take(20).collect();
    let cut = refused(start.join("\n"));
    assert_eq!(cut, on_line(ImportErrorKind::Truncated, 20));
    let first = good.find("vertex -1.0 -1.0 -1.0").unwrap();
    let line = good[..first].matches('\n').count() + 1;
    let short = good.replace("vertex -1.0 -1.0 -1.0", "vertex -1.0 -1.0");
    assert_eq!(refused(short), on_line(ImportErrorKind::BadNumber, line));
    let fourth = good.replace("endloop", "vertex 0 0 0");
    assert_eq!(refused(fourth), on_line(ImportErrorKind::BadSyntax, 7));
    let missing = good.replace("endloop\n", "");
    assert_eq!(refused(missing), on_line(ImportErrorKind::BadSyntax, 7));
    let far = good.replacen("vertex -1.0", "vertex 2e6", 1);
    let line = far[..far.find("2e6").unwrap()].matches('\n').count() + 1;
    assert_eq!(refused(far), on_line(out_of_reach(), line));
    let none = refused("solid part\nendsolid part\n");
    assert_eq!(none, ImportErrorKind::Empty.into());
    assert_eq!(refused("hello"), wrong_length(84, 5));
}

#[test]
fn text_meets_at_32_bit_places_however_they_are_written() {
    let good = text(&stood(10.0, 10.0, 10.0, v3(0.1, 0.0, 0.0)));
    let odd = good.replacen("vertex 0.1 ", "vertex 0.10000000149011612 ", 1);
    assert_ne!(odd, good);
    let m = read(odd);
    assert_eq!(m.points().len(), 8);
    assert_near(only(m).volume(), 1000.0, 1e-3);
}

#[test]
fn text_allows_capitals_tabs_empty_lines_and_windows_line_ends() {
    let odd = text(&cube(2.0, 0.0, 0.0, 0.0))
        .replace("vertex ", "\tVERTEX\t")
        .replace("facet normal", "Facet Normal")
        .replace('\n', "\r\n\r\n");
    assert_near(only(read(odd)).volume(), 8.0, 1e-12);
}

#[test]
fn a_file_may_hold_solids_that_overlap() {
    // a view of an assembly shows parts where they are
    let both = [cube(2.0, 0.0, 0.0, 0.0), cube(2.0, 1.0, 0.7, 0.3)];
    let bytes = binary(&both);
    assert_eq!((bytes.len(), bytes[80]), (84 + 50 * 24, 24));
    let text = write_stl_text(&both, &PartName::default()).unwrap();
    assert_eq!(text.matches("facet normal").count(), 24);
    for m in [read(bytes), read(text)] {
        let volumes: Vec<f64> = m.to_solids().unwrap().iter().map(Solid::volume).collect();
        assert_eq!(volumes.len(), 2);
        assert_near(volumes[0], 8.0, 1e-5);
        assert_near(volumes[1], 8.0, 1e-5);
    }
}

#[test]
fn text_is_refused_where_the_binary_form_is() {
    // two cubes that share an edge
    let touching = [cube(2.0, 0.0, 0.0, 0.0), cube(2.0, 2.0, 2.0, 0.0)];
    let refused = |solids: &[Solid]| {
        let text = write_stl_text(solids, &PartName::default()).unwrap_err();
        assert_eq!(FileMesh::new(solids).unwrap_err(), text);
        text
    };
    assert_eq!(refused(&touching), FileError::TouchingSurfaces);
    assert_eq!(refused(&[]), FileError::Empty);
}

#[test]
fn a_flat_triangle_in_a_file_does_no_harm() {
    let mut data = binary(&[plate(1.0, 2.0, 3.0)]);
    data.extend([0; 50]);
    data[80] += 1;
    let s = only(read(data));
    assert_eq!((s.volume(), s.bounds().low), (6.0, ORIGIN));
}
