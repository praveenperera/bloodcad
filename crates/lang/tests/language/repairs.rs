//! Broken and dense meshes of other programs

use feruscad::{Point3, Solid, mm, write_stl_text};

use crate::shapes::told_with;

/// A block of 20 mm on the ground
fn block() -> Solid {
    let center = Point3::new(mm(0.0), mm(0.0), mm(10.0));
    Solid::block(mm(20.0), mm(20.0), mm(20.0), center).expect("a block")
}

/// The file of a solid without the facets that are to go
fn file_without(solid: Solid, goes: impl Fn(&str) -> bool) -> Vec<u8> {
    let text = write_stl_text(&[solid], "scan").expect("a file");
    let (head, facets) = text.split_once("facet normal").expect("a facet");
    let (facets, end) = facets.rsplit_once("endsolid").expect("an end");
    let left = facets.split("facet normal").filter(|facet| !goes(facet));
    // each piece but the last ends with the first half of the word that ends a facet
    let left: String = left.map(|facet| format!("facet normal{facet}")).collect();
    format!("{head}{left}endsolid{end}").into_bytes()
}

/// The block without its upper face
fn open_block() -> Vec<u8> {
    file_without(block(), |facet| {
        let corners = facet.lines().filter(|line| line.contains("vertex"));
        let mut heights = corners.filter_map(|line| line.split_whitespace().last());
        heights.all(|height| height.parse() == Ok(20.0))
    })
}

fn told(file: &[u8], lines: &str) -> Vec<String> {
    told_with(file, lines).unwrap_or_else(|error| panic!("{error}"))
}

const SCAN: &str = "let scan = file.read_stl(unit: .Millimeter)?.parts()[0]\n";

#[test]
fn a_mesh_with_a_hole_is_repaired_and_the_report_says_what_was_done() {
    let open = open_block();
    let lines = format!(
        "{SCAN}let _open = dbg(scan.faults().open_edges)
let fixed = scan.repaired(close_holes: 30mm)?
let _volume = dbg((fixed.solid.volume() / 1mm3).round())
let _hole = dbg(for hole in fixed.report.holes {{ (hole.area / 1mm2).round() }})
let _told = dbg(fixed.report.told)
let _same = dbg(fixed.report.unchanged)
let cut = scan.repaired(cut_at: plane(at: (0mm, 0mm, 15mm), facing: -Z)?)?
let _cut = dbg((cut.solid.bounds().size().z, cut.report.cut.is_some(), cut.report.holes.len()))"
    );
    assert_eq!(
        told(&open, &lines),
        [
            "4",
            "8000",
            "[400]",
            "a hole of 28.284mm near (0mm, 0mm, 20mm) was closed, which leaves 0mm3 open",
            "false",
            "(15mm, true, 0)",
        ]
    );
}

#[test]
fn a_mesh_that_is_open_says_how_to_repair_it_here() {
    let open = open_block();
    let refused = told_with(
        &open,
        "let _one = file.read_stl(unit: .Millimeter)?.solid()?",
    )
    .unwrap_err();
    assert!(
        refused.contains("take `repaired()?` of one of its `parts()`"),
        "{refused}"
    );
    let wide = told_with(&open, &format!("{SCAN}let _one = scan.repaired()?")).unwrap_err();
    assert!(
        wide.contains("a hole is wider than `close_holes` allows")
            && wide.contains("28.284")
            && wide.contains("`cut_at`"),
        "{wide}"
    );
    // the file has parts, and one of them is repaired
    let whole = told_with(
        &open,
        "let _one = file.read_stl(unit: .Millimeter)?.repaired()?",
    )
    .unwrap_err();
    assert!(
        whole.contains("`parts()` gives its parts") && whole.contains("expected: ScannedPart"),
        "{whole}"
    );
}

#[test]
fn cells_build_a_mesh_anew_and_say_how_far_it_is_off() {
    let lines = format!(
        "{SCAN}let anew = scan.voxel_repaired(cell: 0.5mm)?
let _size = dbg((anew.volume() - 8000mm3).abs() < 100mm3)
let _error = dbg(anew.grid_error() > 0mm)
let _thin = dbg(scan.voxel_repaired(cell: 1mm, thin: .LeaveOut)?.summary()?.bodies)"
    );
    assert_eq!(told(&open_block(), &lines), ["true", "true", "1"]);
}

#[test]
fn a_dense_ball_gets_fewer_triangles_within_a_distance() {
    let ball = Solid::sphere(mm(10.0), Point3::ORIGIN).expect("a ball");
    let lines = format!(
        "{SCAN}let ball = scan.solid()?
let light = ball.with_fewer_triangles(within: 0.05mm)?
let _off = dbg(light.farthest <= 0.05mm)
let _half = dbg(light.removed > ball.summary()?.triangles / 2)
let _knows = dbg(light.solid.grid_error() > 0mm)
let _plain = dbg(ball.simplified()?.grid_error())"
    );
    let file = file_without(ball, |_| false);
    assert_eq!(told(&file, &lines), ["true", "true", "true", "0mm"]);
    let far = told_with(
        &file,
        &format!("{SCAN}let _far = scan.solid()?.with_fewer_triangles(within: 20mm)?"),
    )
    .unwrap_err();
    assert!(far.contains("`simplified`"), "{far}");
}
