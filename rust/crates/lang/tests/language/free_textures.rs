//! Pictures of heights on surfaces of any shape

use bloodcad::{
    FreeSurface, HeightMap, OpenEnds, Point3, Solid, SurfaceOptions, Texture, TextureSpan,
    WallSide, degrees, mm,
};

use crate::exact::{assert_caught, assert_listed, assert_same, assert_wrong_unit, at};

/// A sheet of 30 by 20 mm that is raised in the middle, and a wall of it
const SHEET: &str =
    "let rows = for j in 0..3 { for i in 0..7 { (5mm * i, 10mm * j, 0.5mm * (i * (6 - i))) } }
let sheet = surface_through(rows)?
let wall = sheet.with_thickness(2mm, .Back)?
let map = height_map([[0, 1, 0], [1, 0.5, 1]])?
let on = sheet.skin_at(along: 0.5, up: 0.5, height: 0mm)?
let _known = (wall, map, on)
";

fn sheet() -> FreeSurface {
    let spot = |i: i32, j: i32| -> Point3 {
        at(
            5.0 * f64::from(i),
            10.0 * f64::from(j),
            0.5 * f64::from(i * (6 - i)),
        )
    };
    let row = |j| (0..7).map(|i| spot(i, j)).collect();
    let rows: Vec<Vec<Point3>> = (0..3).map(row).collect();
    FreeSurface::through(&rows, SurfaceOptions::default()).unwrap()
}

fn wall() -> Solid {
    sheet().with_thickness(mm(2.0), WallSide::Back).unwrap()
}

fn map() -> HeightMap {
    HeightMap::new(&[vec![0.0, 1.0, 0.0], vec![1.0, 0.5, 1.0]]).unwrap()
}

#[test]
fn a_texture_lies_on_a_bulging_wall() {
    let on = sheet().skin_at(0.5, 0.5, mm(0.0)).unwrap();
    let usual = Texture::new(TextureSpan::Width(mm(10.0)), mm(8.0));
    let raised = wall().raised_free_texture(&map(), &on, usual).unwrap();
    assert_same(
        &format!(
            "{SHEET}let made = wall.raised_free_texture(map, on, span: .Width(10mm), height: 8mm)?.solid"
        ),
        &raised.solid,
    );
    let other = Texture {
        relief: mm(0.9),
        cell: mm(0.5),
        fade: mm(1.0),
        most_triangles: 50_000,
        ..usual
    };
    let options = "span: .Width(10mm), height: 8mm, relief: 0.9mm, cell: 0.5mm, fade: 1mm, most_triangles: 50000";
    let raised = wall().raised_free_texture(&map(), &on, other).unwrap();
    assert_same(
        &format!("{SHEET}let made = wall.raised_free_texture(map, on, {options})?.solid"),
        &raised.solid,
    );
    // the back of the wall lies 2 mm behind the surface
    let back = sheet().whole_skin(mm(-2.0)).unwrap();
    let cut = wall().engraved_free_texture(&map(), &back, other, OpenEnds::None);
    assert_same(
        &format!(
            "{SHEET}let back = sheet.whole_skin(height: -2mm)?
let made = wall.engraved_free_texture(map, on: back, {options}, open: .None)?.solid"
        ),
        &cut.unwrap().solid,
    );
}

#[test]
fn a_place_on_a_surface_tells_its_size() {
    let on = sheet().whole_skin(mm(0.0)).unwrap();
    let texture = Texture::new(TextureSpan::Width(mm(10.0)), mm(8.0));
    let raised = wall().raised_free_texture(&map(), &on, texture).unwrap();
    let size = on.size();
    let slant = mm(1.0) + mm(1.0) * (raised.skew / degrees(1.0));
    assert_same(
        &format!(
            "{SHEET}let whole = sheet.whole_skin(height: 0mm)?
let raised = wall.raised_free_texture(map, on: whole, span: .Width(10mm), height: 8mm)?
let slant = 1mm + 1mm * (raised.skew() / 1deg)
let made = box(width: whole.size().x, depth: whole.size().y, height: slant, center: whole.spot())?"
        ),
        &Solid::block(size.x, size.y, slant, on.spot()).unwrap(),
    );
}

#[test]
fn the_skew_of_a_slanted_surface_is_told() {
    let row = |j: i32| {
        let spot = |i: i32| {
            at(
                5.0 * f64::from(i) + 3.0 * f64::from(j),
                10.0 * f64::from(j),
                0.5 * f64::from(i * (6 - i)),
            )
        };
        (0..7).map(spot).collect()
    };
    let rows: Vec<Vec<Point3>> = (0..3).map(row).collect();
    let sheet = FreeSurface::through(&rows, SurfaceOptions::default()).unwrap();
    let wall = sheet.with_thickness(mm(2.0), WallSide::Back).unwrap();
    let on = sheet.skin_at(0.5, 0.5, mm(0.0)).unwrap();
    let texture = Texture::new(TextureSpan::Width(mm(10.0)), mm(8.0));
    let raised = wall.raised_free_texture(&map(), &on, texture).unwrap();
    // the columns lean by 3 mm on 10 mm
    assert!(raised.skew > degrees(10.0), "{:?}", raised.skew);
    let slanted = SHEET.replace("5mm * i,", "5mm * i + 3mm * j,");
    assert_ne!(slanted, SHEET);
    assert_same(
        &format!(
            "{slanted}let raised = wall.raised_free_texture(map, on, span: .Width(10mm), height: 8mm)?
let made = box(width: 1mm, depth: 1mm, height: 1mm * (raised.skew() / 1deg), center: (0mm, 0mm, 0mm))?"
        ),
        &Solid::block(
            mm(1.0),
            mm(1.0),
            mm(1.0) * (raised.skew / degrees(1.0)),
            at(0.0, 0.0, 0.0),
        )
        .unwrap(),
    );
}

#[test]
fn a_texture_that_does_not_fit_is_a_fault() {
    let beyond = "sheet.skin_at(along: 1.5, up: 0.5, height: 0mm)";
    assert_caught(SHEET, beyond, "BadSize");
    // a face so far in front of the surface is no face of a part
    let far = "sheet.whole_skin(height: 1000000000mm)";
    assert_caught(SHEET, far, "BadSize");
    let high = "wall.raised_free_texture(map, on, span: .Width(10mm), height: 21mm)";
    assert_caught(SHEET, high, "OffFace");
    let around = "wall.raised_free_texture(map, on, span: .Around(3), height: 5mm)";
    assert_caught(SHEET, around, "CannotClose");
    // a wall of 2 mm has no room for a relief of 3 mm
    let deep = "wall.engraved_free_texture(map, on, span: .Width(10mm), height: 8mm, relief: 3mm)";
    assert_caught(SHEET, deep, "ThroughWall");
    // the face of the wall is not 1 mm in front of the surface
    let above = format!("{SHEET}let above = sheet.skin_at(along: 0.5, up: 0.5, height: 1mm)?");
    let lost = "wall.raised_free_texture(map, on: above, span: .Width(5mm), height: 5mm)";
    assert_caught(&above, lost, "NotFound");
    let none =
        "wall.raised_free_texture(map, on, span: .Width(5mm), height: 5mm, most_triangles: -1)";
    assert_caught(SHEET, none, "BadCount");
}

#[test]
fn a_wrong_unit_does_not_run() {
    for call in [
        "sheet.skin_at(along: 5mm, up: 0.5, height: 0mm)?",
        "sheet.skin_at(along: 0.5, up: 0.5, height: 2deg)?",
        "sheet.whole_skin(height: 1mm2)?",
        "wall.raised_free_texture(map, on, span: .Width(10deg), height: 8mm)?",
        "wall.engraved_free_texture(map, on, span: .Width(10mm), height: 8mm, relief: 1deg)?",
        // a place on a face of another kind
        "wall.raised_texture(map, on, span: .Width(10mm), height: 8mm)?",
    ] {
        assert_wrong_unit(&format!("{SHEET}let _made = {call}"));
    }
}

#[test]
fn the_lists_show_every_call() {
    for (name, words) in [
        ("skin_at", ["surface: FreeSurface", "Result<FreeSkin>"]),
        ("whole_skin", ["height: Length", "Result<FreeSkin>"]),
        ("raised_free_texture", ["on: FreeSkin", "Result<Textured>"]),
        (
            "engraved_free_texture",
            ["on: FreeSkin", "open: Option<OpenEnds>"],
        ),
        ("size", ["skin: FreeSkin", "Point2"]),
        ("spot", ["skin: FreeSkin", "Point3"]),
        ("skew", ["textured: Textured", "Angle"]),
    ] {
        assert_listed(name, &words);
    }
}
