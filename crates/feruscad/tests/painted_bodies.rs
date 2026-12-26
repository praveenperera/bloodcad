//! Bodies with faces in several filaments, from the model into the files

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use feruscad::{
    Body, Color, Design, Direction, Exceptions, FaceName, Fault, FaultCode, Filament, Move,
    Painted, Part, Point3, Printer, Relief, Solid, Verified, degrees, mm,
};
use feruscad_check::{Limits, Verdict, read_file, read_project};
use serde_json::Value;
use tempfile::TempDir;

const WHITE: Color = Color::rgb(255, 255, 255);
const RED: Color = Color::rgb(200, 20, 20);
const BLUE: Color = Color::rgb(20, 20, 200);

fn white() -> Filament {
    Filament::new(1, "PLA white", WHITE).unwrap()
}

fn red() -> Filament {
    Filament::new(2, "PLA red", RED).unwrap()
}

fn blue() -> Filament {
    Filament::new(3, "PLA blue", BLUE).unwrap()
}

/// A plate of 40 x 20 x 3 mm on z = 0
fn plate() -> Solid {
    let at = Point3::new(mm(0.0), mm(0.0), mm(1.5));
    let plate = Solid::block(mm(40.0), mm(20.0), mm(3.0), at).unwrap();
    plate.named("plate").unwrap()
}

fn face(name: &str) -> FaceName {
    let plate = FaceName::feature("plate");
    match name {
        "top" => plate.end(),
        "bottom" => plate.start(),
        "front" => plate.side(0, 4),
        "right" => plate.side(1, 4),
        "back" => plate.side(2, 4),
        "left" => plate.side(3, 4),
        other => panic!("{other}"),
    }
}

/// The shape with one more color on some faces of the plate
fn with_faces(shape: &Painted, names: &[&str], color: Color) -> Painted {
    let solid = shape.solid();
    let paint = |shape: Painted, name: &&str| {
        let faces = solid.named_faces(&face(name)).unwrap();
        shape.with_face_color(faces, color).unwrap()
    };
    names.iter().fold(shape.clone(), paint)
}

/// A white plate with a red top
fn tile() -> Painted {
    with_faces(&plate().painted().with_color(WHITE), &["top"], RED)
}

fn verified(part: Part) -> Verified {
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    let design = design.with_name("tile").unwrap();
    design.verify(&Exceptions::none()).unwrap()
}

fn part(body: Body) -> Part {
    Part::of_bodies("tile", vec![body]).unwrap()
}

fn refused(shape: &Painted, filaments: &[Filament]) -> Fault {
    Body::painted("tile", shape, filaments).unwrap_err()
}

/// The material of the body in a file, and the area of its faces with another one by name
type Shown = (String, BTreeMap<String, f64>);

fn shown(file: &Path) -> Vec<Shown> {
    let project = read_project(file, &Limits::USUAL).unwrap();
    let bodies = project.items.iter().flat_map(|item| &item.bodies);
    bodies
        .map(|b| {
            let areas = b.colored.iter().map(|(m, area)| (m.name.clone(), *area));
            (b.material.as_ref().unwrap().name.clone(), areas.collect())
        })
        .collect()
}

fn assert_shown(found: &[Shown], main: &str, areas: &[(&str, f64)]) {
    let [(material, colored)] = found else {
        panic!("{found:?}");
    };
    assert_eq!(material, main);
    let others: Vec<(&str, f64)> = colored.iter().map(|(n, area)| (&**n, *area)).collect();
    assert_eq!(others.len(), areas.len(), "{found:?}");
    for ((name, area), (wanted, own)) in others.iter().zip(areas) {
        assert_eq!(name, wanted);
        assert!((area - own).abs() < 1e-3, "{found:?}");
    }
}

/// The heights of the triangles of an STL file that the manifest gives to a slot
fn heights_of_slot(folder: &Path, slot: u64) -> Vec<f64> {
    let manifest = fs::read(folder.join("parts.json")).unwrap();
    let manifest: Value = serde_json::from_slice(&manifest).unwrap();
    let faces = manifest["parts"][0]["faces"].as_array().unwrap();
    let own = faces.iter().find(|f| f["material"]["slot"] == slot);
    let number = |key: &str| own.unwrap()[key].as_u64().unwrap() as usize;
    let mesh = &read_file(&folder.join("parts/tile.stl"), &Limits::USUAL).unwrap()[0].mesh;
    let own = mesh.faces().skip(number("first")).take(number("count"));
    own.flatten().map(|p| p.z).collect()
}

#[test]
fn a_painted_face_has_its_filament_in_every_project_file() {
    // the filaments may come in any order, and the part may lie on any side
    for filaments in [[white(), red()], [red(), white()]] {
        let body = Body::painted("tile", &tile(), &filaments).unwrap();
        assert_eq!(body.filament(), Some(&white()));
        let all: Vec<&Filament> = filaments.iter().collect();
        assert_eq!(body.filaments(), all);
        let over = Move::turn(degrees(180.0), Direction::X);
        let turned = part(body.clone()).with_print(over).unwrap();
        for (part, height) in [(part(body), 3.0), (turned, 0.0)] {
            let folder = TempDir::new().unwrap();
            verified(part).export(folder.path()).unwrap();
            for file in ["tile.3mf", "plate-1.3mf", "assembly.3mf"] {
                let file = folder.path().join(file);
                assert_shown(&shown(&file), "PLA white", &[("PLA red", 800.0)]);
            }
            // the strokes by which OrcaSlicer knows the second filament
            let file = folder.path().join("tile.3mf");
            let project = read_project(&file, &Limits::USUAL).unwrap();
            let strokes: Vec<_> = project.items[0].bodies[0].painted.iter().collect();
            assert_eq!(strokes, [(&"8".to_owned(), &800.0)]);
            // and it is the top that is red, wherever that is now
            assert_eq!(heights_of_slot(folder.path(), 2), [height; 6]);
        }
    }
}

#[test]
fn the_report_names_all_slots_of_a_painted_body() {
    let folder = TempDir::new().unwrap();
    let body = Body::painted("tile", &tile(), &[white(), red()]).unwrap();
    verified(part(body)).export(folder.path()).unwrap();
    let report = fs::read(folder.path().join("report.json")).unwrap();
    let report: Value = serde_json::from_slice(&report).unwrap();
    let body = &report["parts"][0]["bodies"][0];
    assert_eq!(
        (&body["slot"], &body["face_slots"]),
        (&1.into(), &vec![2].into())
    );
    assert_eq!(report["filaments"].as_array().unwrap().len(), 2);
}

#[test]
fn the_inside_keeps_its_filament_when_all_faces_have_another_one() {
    let sides = ["top", "bottom", "front", "right", "back", "left"];
    let shape = with_faces(&plate().painted().with_color(WHITE), &sides, RED);
    let body = Body::painted("tile", &shape, &[red(), white()]).unwrap();
    assert_eq!(body.filament(), Some(&white()));
    let folder = TempDir::new().unwrap();
    verified(part(body)).export(folder.path()).unwrap();
    let area = 2.0 * (800.0 + 120.0 + 60.0);
    let file = folder.path().join("tile.3mf");
    assert_shown(&shown(&file), "PLA white", &[("PLA red", area)]);

    let refused = refused(&shape, &[red()]);
    let told = "it shows #FFFFFF, and none of its filaments has that color";
    assert_eq!(refused.reason, told);
}

#[test]
fn without_a_color_for_the_whole_the_widest_area_gives_the_filament() {
    let shape = with_faces(&plate().painted(), &["top"], RED);
    let shape = with_faces(&shape, &["bottom", "right", "back", "left"], WHITE);
    let shape = with_faces(&shape, &["front"], BLUE);
    for filaments in [
        [blue(), red(), white()],
        [white(), red(), blue()],
        [red(), blue(), white()],
    ] {
        let body = Body::painted("tile", &shape, &filaments).unwrap();
        assert_eq!(body.filament(), Some(&white()));
        let folder = TempDir::new().unwrap();
        verified(part(body)).export(folder.path()).unwrap();
        let file = folder.path().join("tile.3mf");
        let areas = [("PLA blue", 120.0), ("PLA red", 800.0)];
        assert_shown(&shown(&file), "PLA white", &areas);
    }
}

#[test]
fn a_body_that_shows_one_color_is_one_in_a_single_filament() {
    let shape = plate().painted().with_color(RED);
    let painted = Body::painted("tile", &shape, &[red()]).unwrap();
    let plain = Body::new("tile", &plate(), &red()).unwrap();
    let digest = |body| verified(part(body)).design().digest();
    assert_eq!(digest(painted), digest(plain));
}

#[test]
fn colors_and_filaments_that_do_not_go_together_are_refused() {
    let twin = Filament::new(3, "PETG white", WHITE).unwrap();
    let bare = with_faces(&plate().painted(), &["top"], RED);
    let whole = plate().painted().with_color(WHITE);
    for (shape, filaments, reason) in [
        (
            &whole,
            vec![white(), twin],
            "it has two filaments in #FFFFFF, so its faces could have either",
        ),
        (
            &tile(),
            vec![white()],
            "it shows #C81414, and none of its filaments has that color",
        ),
        (
            &whole,
            vec![],
            "it shows #FFFFFF, and none of its filaments has that color",
        ),
        (&bare, vec![red()], "it has faces without a color"),
        (&plate().painted(), vec![], "it has faces without a color"),
        // whatever its place in the list
        (
            &whole,
            vec![white(), red()],
            "it has a filament \"PLA red\" in #C81414, and no face shows that color",
        ),
        (
            &whole,
            vec![red(), white()],
            "it has a filament \"PLA red\" in #C81414, and no face shows that color",
        ),
    ] {
        let refused = refused(shape, &filaments);
        assert_eq!(refused.code, FaultCode::BadOptions);
        assert_eq!(refused.subject, "body tile");
        assert_eq!(refused.reason, reason);
    }
}

#[test]
fn a_slot_of_a_face_stands_for_one_filament_in_the_design() {
    let body = Body::painted("tile", &tile(), &[white(), red()]).unwrap();
    let other = Solid::block(
        mm(10.0),
        mm(10.0),
        mm(5.0),
        Point3::new(mm(50.0), mm(0.0), mm(2.5)),
    );
    let other = Part::new("other", &other.unwrap()).unwrap();
    let ink = Filament::new(2, "PETG blue", BLUE).unwrap();
    let parts = vec![part(body), other.with_filament(&ink).unwrap()];
    let refused = Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap_err();
    assert_eq!(refused.code, FaultCode::BadSlot);
    assert_eq!(refused.subject, "part other");
}

#[test]
fn a_painted_body_goes_beside_others_in_one_part() {
    let post = Solid::block(
        mm(10.0),
        mm(10.0),
        mm(5.0),
        Point3::new(mm(0.0), mm(0.0), mm(5.5)),
    );
    // a body without a filament does not take the color of its neighbor
    let bodies = vec![
        Body::painted("plate", &tile(), &[white(), red()]).unwrap(),
        Body::new("post", &post.unwrap(), None).unwrap(),
    ];
    let folder = TempDir::new().unwrap();
    let part = Part::of_bodies("tile", bodies).unwrap();
    verified(part.with_filament(&blue()).unwrap())
        .export(folder.path())
        .unwrap();
    let mut found = shown(&folder.path().join("tile.3mf"));
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_shown(&found[..1], "PLA blue", &[]);
    assert_shown(&found[1..], "PLA white", &[("PLA red", 800.0)]);
}

#[test]
fn a_step_file_and_the_pictures_show_the_colors_of_the_faces() {
    let body = Body::painted("tile", &tile(), &[white(), red()]).unwrap();
    let painted = verified(part(body));
    let plain = verified(part(Body::new("tile", &plate(), &white()).unwrap()));
    // a reader of the SDK takes one color for each body, so the face is looked up in the text
    let has_red_face = |v: &Verified| {
        let written = v.step_assembly().unwrap().write().unwrap();
        let red = "COLOUR_RGB('',0.784314,0.078431,0.078431)";
        written.text().contains(red) && written.text().contains("OVER_RIDING_STYLED_ITEM")
    };
    assert!(has_red_face(&painted) && !has_red_face(&plain));

    let picture = |v: &Verified| {
        let folder = TempDir::new().unwrap();
        v.export(folder.path()).unwrap();
        fs::read(folder.path().join("pictures/parts/tile.png")).unwrap()
    };
    assert!(picture(&painted) != picture(&plain));
}

#[test]
fn the_step_around_the_first_layer_has_the_filament_of_most_faces() {
    let shape = with_faces(&plate().painted(), &["top"], RED);
    let shape = with_faces(&shape, &["front"], BLUE);
    let shape = with_faces(&shape, &["bottom", "right", "back", "left"], WHITE);
    for filaments in [
        [blue(), red(), white()],
        [white(), red(), blue()],
        [red(), blue(), white()],
    ] {
        let body = Body::painted("tile", &shape, &filaments).unwrap();
        let part = part(body).with_relief(Relief::By(mm(0.3))).unwrap();
        let folder = TempDir::new().unwrap();
        verified(part).export(folder.path()).unwrap();
        // the front loses its lowest 0.2 mm, and neither the new wall there nor the ledge is blue
        let areas = [("PLA blue", 40.0 * 2.8), ("PLA red", 800.0)];
        assert_shown(&shown(&folder.path().join("tile.3mf")), "PLA white", &areas);
        let blue = heights_of_slot(folder.path(), 3);
        assert!(blue.iter().all(|z| *z > 0.19), "{blue:?}");
        let file = folder.path().join("parts/tile.stl");
        let mesh = &read_file(&file, &Limits::USUAL).unwrap()[0].mesh;
        let Verdict::Clean(sound) = mesh.report().verdict() else {
            panic!("the file has a fault");
        };
        let volume = sound.volume();
        let step = 0.2 * (800.0 - 39.4 * 19.4);
        assert!((volume - (2400.0 - step)).abs() < 0.01, "{volume}");
    }
}

#[test]
fn a_filament_whose_faces_the_relief_takes_away_is_in_no_file() {
    // a lip that reaches out 0.2 mm at one end, lower than the first layer
    let at = Point3::new(mm(10.1), mm(0.0), mm(0.05));
    let lip = Solid::block(mm(20.2), mm(10.0), mm(0.1), at).unwrap();
    let solid = plate().join(&lip.named("lip").unwrap()).unwrap();
    let end = solid.named_faces(&FaceName::feature("lip").side(1, 4));
    let shape = solid.painted().with_color(WHITE);
    let shape = shape.with_face_color(end.unwrap(), RED).unwrap();
    let body = Body::painted("tile", &shape, &[red(), white()]).unwrap();
    for (relief, areas) in [(0.0, &[("PLA red", 1.0)][..]), (0.3, &[])] {
        let part = part(body.clone()).with_relief(Relief::By(mm(relief)));
        let folder = TempDir::new().unwrap();
        verified(part.unwrap()).export(folder.path()).unwrap();
        assert_shown(&shown(&folder.path().join("tile.3mf")), "PLA white", areas);
    }
}

#[test]
fn a_color_ends_at_its_border_where_a_step_is_too_thin_to_stay() {
    let between = |low: [f64; 3], high: [f64; 3], color: Color| {
        let size = [0, 1, 2].map(|i| mm(high[i] - low[i]));
        let [x, y, z] = [0, 1, 2].map(|i| mm(f64::midpoint(low[i], high[i])));
        let made = Solid::block(size[0], size[1], size[2], Point3::new(x, y, z)).unwrap();
        made.painted().with_color(color)
    };
    // the blue foot stands under the red post and beside the white wall, and flush with both but for
    // less than 0.00002 mm
    let post = between(
        [2.999_997, 1.0, 2.000_001],
        [3.999_998, 3.000_004, 3.999_998],
        RED,
    );
    let wall = between(
        [0.0, 2.999_999, 0.000_001],
        [2.999_999, 4.000_004, 4.000_002],
        WHITE,
    );
    let foot = between(
        [2.000_004, 2.000_001, 1.0],
        [3.999_999, 3.000_001, 2.000_001],
        BLUE,
    );
    let all = post.join(&wall).unwrap().join(&foot).unwrap();
    assert!((all.solid().volume().in_mm3() - 18.0).abs() < 1e-3);
    assert_eq!(all.unsure_area().in_mm2(), 0.0);
}
