//! Parts in 3MF files

use std::io::{Cursor, Write};

use feruscad_files::{
    FilePlace::Line, ImportError, ImportErrorKind as Kind, ThreeMf, ThreeMfPart,
    read_slicer_objects, read_threemf,
};
use feruscad_kernel::{
    Color, Id,
    ShapeErrorKind::{OutOfReach, Singular},
    Solid,
};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::support::{PYRAMID, PYRAMID_SIDES, assert_near, assert_pyramid, plate};

const MAIN: &str = "3D/3dmodel.model";
const CONFIG: &str = "Metadata/model_settings.config";
const RELS: &str = concat!(
    r#"<Relationships><Relationship Id="a" "#,
    r#"Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" "#,
    r#"Target="/3D/3dmodel.model"/></Relationships>"#
);
const PRODUCTION: &str = concat!(
    r#"xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06" "#,
    r#"requiredextensions="p""#
);

fn mesh_xml(s: &Solid) -> String {
    let points = s.points().iter();
    let points = points.map(|p| format!(r#"<vertex x="{}" y="{}" z="{}"/>"#, p.x, p.y, p.z));
    let corners: Vec<usize> = s.corners().iter().map(|c| c.row()).collect();
    let (triangles, _) = corners.as_chunks::<3>();
    let triangles = triangles
        .iter()
        .map(|[a, b, c]| format!(r#"<triangle v1="{a}" v2="{b}" v3="{c}"/>"#));
    format!(
        "<mesh><vertices>{}</vertices><triangles>{}</triangles></mesh>",
        points.collect::<String>(),
        triangles.collect::<String>()
    )
}

fn brick(x: f64, y: f64, z: f64) -> String {
    mesh_xml(&plate(x, y, z))
}

/// The content of a model file
fn model_in(resources: &str, build: &str, unit: &str, extra: &str) -> String {
    format!(
        concat!(
            "<?xml version=\"1.0\"?>\n<model unit=\"{}\" ",
            "xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\" {}>\n",
            "<resources>{}</resources><build>{}</build></model>"
        ),
        unit, extra, resources, build
    )
}

fn model(resources: &str, build: &str) -> String {
    model_in(resources, build, "millimeter", "")
}

/// An archive that names its first model
fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in [("_rels/.rels", RELS)].iter().chain(files) {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn read(model: &str) -> Result<ThreeMf, ImportError> {
    read_threemf(&archive(&[(MAIN, model)]))
}

fn with_config(model: &str, config: &str) -> Result<ThreeMf, ImportError> {
    let config = format!("<config>{config}</config>");
    read_threemf(&archive(&[(MAIN, model), (CONFIG, &config)]))
}

/// What is wrong with a model, and the line in its file
fn refused(model: &str) -> (Kind, Option<usize>) {
    let e = read(model).unwrap_err();
    if e.place.is_some() {
        assert_eq!(e.file.as_deref(), Some(MAIN));
    }
    let line = e.place.map(|place| match place {
        Line(n) => n,
        other => panic!("{other}"),
    });
    (e.kind, line)
}

fn only_solid(part: &ThreeMfPart) -> Solid {
    let all = part.mesh.mesh().clone().to_solids().unwrap();
    assert_eq!(all.len(), 1);
    all[0].clone()
}

const RED: Color = Color {
    red: 255,
    green: 0,
    blue: 0,
};
const GREEN: Color = Color {
    red: 0,
    green: 255,
    blue: 0,
};
const DARK: Color = Color {
    red: 16,
    green: 32,
    blue: 48,
};
const WHITE: Color = Color {
    red: 255,
    green: 255,
    blue: 255,
};

const ONE: &str = r#"<item objectid="1"/>"#;

#[test]
fn units_names_turns_and_nested_components_put_every_part_in_place() {
    let brick = brick(1.0, 2.0, 3.0);
    let resources = format!(
        concat!(
            r#"<object id="1" name="a &amp; b">{}</object><object id="2" name="pair"><components>"#,
            r#"<component objectid="1" transform="1 0 0 0 1 0 0 0 1 10 0 0"/>"#,
            r#"<component objectid="1" transform="-1 0 0 0 1 0 0 0 1 0 0 0"/></components></object>"#
        ),
        brick
    );
    // the item turns the pair by 90 degrees around z and lifts it
    let items = r#"<item objectid="1"/><item objectid="2" transform="0 1 0 -1 0 0 0 0 1 0 0 5"/>"#;
    let file = read(&model_in(&resources, items, "inch", "")).unwrap();
    assert_eq!((file.parts.len(), file.skipped), (3, 0));
    let first = &file.parts[0];
    assert_eq!((first.name.as_str(), first.object), ("a & b", 0));
    assert_eq!(first.mesh.mesh().triangles().len(), 12);
    assert_eq!(file.parts[2].object, 1);
    let k = 25.4;
    let first = only_solid(first);
    assert_near(first.volume(), 6.0 * k * k * k, 1e-6);
    assert_near(first.bounds().high.z, 3.0 * k, 1e-12);
    // x from 10 to 11 turns into y, y from 0 to 2 turns into -x
    let b = only_solid(&file.parts[1]).bounds();
    assert_near(b.low.x, -2.0 * k, 1e-9);
    assert_near(b.low.y, 10.0 * k, 1e-9);
    assert_near(b.high.y, 11.0 * k, 1e-9);
    assert_near(b.low.z, 5.0 * k, 1e-9);
    // the mirrored one still faces outward
    let c = only_solid(&file.parts[2]);
    assert_near(c.volume(), 6.0 * k * k * k, 1e-6);
    assert_near(c.bounds().low.y, -k, 1e-9);
}

#[test]
fn the_color_of_the_largest_area_is_the_color_of_the_part() {
    let brick = brick(1.0, 1.0, 1.0);
    let painted = brick.replace(r#"v1="0""#, r#"pid="7" p1="1" v1="0""#);
    let resources = format!(
        concat!(
            r##"<basematerials id="5"><base name="x" displaycolor="#102030"/></basematerials>"##,
            r##"<m:colorgroup id="7"><m:color color="#FF0000"/><m:color color="#00FF0080"/></m:colorgroup>"##,
            r#"<object id="1" pid="5" pindex="0">{0}</object>"#,
            r#"<object id="2" pid="7" pindex="1">{1}</object><object id="3">{1}</object>"#
        ),
        painted, brick
    );
    let space = r#"xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02""#;
    let items = r#"<item objectid="1"/><item objectid="2"/><item objectid="3"/>"#;
    let file = read(&model_in(&resources, items, "millimeter", space)).unwrap();
    let colors: Vec<_> = file.parts.iter().map(|p| p.color).collect();
    assert_eq!(colors, [Some(DARK), Some(GREEN), None]);
    // only the first list has names
    assert_eq!(file.parts[0].material.as_deref(), Some("x"));
    assert_eq!((&file.parts[1].material, file.parts[0].slot), (&None, None));
}

#[test]
fn slicer_projects_with_a_file_per_mesh_names_of_their_own_and_modifiers_are_read() {
    let objects = format!(
        r#"<object id="3" type="model">{}</object><object id="4" type="other">{}</object>"#,
        brick(4.0, 4.0, 4.0),
        brick(1.0, 1.0, 1.0)
    );
    let inner = model(&objects, "");
    let group = concat!(
        r#"<object id="9"><components>"#,
        r#"<component p:path="/3D/Objects/a.model" objectid="3" transform="1 0 0 0 1 0 0 0 1 0 0 2"/>"#,
        r#"<component p:path="/3D/Objects/a.model" objectid="4"/></components></object>"#
    );
    let outer = model_in(group, r#"<item objectid="9"/>"#, "millimeter", PRODUCTION);
    let config = concat!(
        r#"<config><object id="9"><metadata key="name" value="whole"/><part id="3" subtype="normal_part">"#,
        r#"<metadata key="name" value="body"/></part></object></config>"#
    );
    // names in packages do not tell capitals from small letters
    for name in ["3D/Objects/a.model", "3D/objects/A.model"] {
        let files = [(MAIN, &*outer), (name, &inner), (CONFIG, config)];
        let file = read_threemf(&archive(&files)).unwrap();
        assert_eq!((file.parts.len(), file.skipped), (1, 1));
        assert_eq!(file.parts[0].name, "body");
        assert_near(only_solid(&file.parts[0]).bounds().low.z, 2.0, 1e-12);
    }
    // a fault says the file that it is in
    let broken = inner.replace("<resources>", "<resources>\n<object id=\"0\"/>");
    let files = [(MAIN, &*outer), ("3D/Objects/a.model", &broken)];
    let error = read_threemf(&archive(&files)).unwrap_err();
    let words = "3D/Objects/a.model: line 4: a number is missing or malformed";
    assert_eq!(error.to_string(), words);
}

/// The slot of each part, or 0
fn slots(model: &str, config: &str) -> Vec<u8> {
    let file = with_config(model, config).unwrap();
    let slots = file.parts.iter().map(|p| p.slot.map_or(0, |s| s.get()));
    slots.collect()
}

#[test]
fn the_filament_of_a_body_comes_from_the_body_its_object_or_the_group_around_it() {
    let brick = brick(1.0, 1.0, 1.0);
    let model = model(
        &format!(
            concat!(
                r#"<object id="1">{0}</object><object id="2">{0}</object><object id="3">{0}</object>"#,
                r#"<object id="4"><components><component objectid="1"/><component objectid="2"/>"#,
                r#"<component objectid="3"/></components></object>"#
            ),
            brick
        ),
        r#"<item objectid="4"/><item objectid="3"/>"#,
    );
    let whole = r#"<metadata key="extruder" value="3"/>"#;
    // 0 is how a slicer writes that a body follows its object
    let parts = concat!(
        r#"<part id="1" subtype="normal_part"><metadata key="extruder" value="2"/>"#,
        r#"<metadata key="name" value="a"/></part>"#,
        r#"<part id="2"><metadata key="extruder" value="0"/></part>"#
    );
    let group = format!(r#"<object id="4">{whole}{parts}</object>"#);
    assert_eq!(slots(&model, &group), [2, 3, 3, 0]);
    let alone = format!(r#"<object id="4">{parts}</object><object id="3">{whole}</object>"#);
    assert_eq!(slots(&model, &alone), [2, 0, 0, 3]);
    let words = r#"<object id="4"><metadata key="extruder" value="two"/></object>"#;
    let error = with_config(&model, words).unwrap_err();
    assert_eq!((error.kind, error.place), (Kind::BadNumber, Some(Line(1))));
    assert_eq!(error.file.as_deref(), Some(CONFIG));
}

#[test]
fn a_file_without_build_items_gives_every_mesh() {
    let object = format!(
        r#"<object id="1" name="one">{}</object>"#,
        brick(1.0, 1.0, 2.0)
    );
    let file = read(&model(&object, "")).unwrap();
    assert_eq!(file.parts.len(), 1);
    assert_near(only_solid(&file.parts[0]).volume(), 2.0, 1e-12);
}

#[test]
fn damaged_and_hostile_files_are_refused() {
    let good = format!(r#"<object id="1">{}</object>"#, brick(1.0, 1.0, 1.0));
    let placed = |transform| {
        model(
            &good,
            &format!(r#"<item objectid="1" transform="{transform}"/>"#),
        )
    };
    let lattice = r#"xmlns:b="http://example.com/lattice" requiredextensions="b""#;
    let changed = |from, to| {
        assert!(good.contains(from), "{from}");
        model(&good.replace(from, to), ONE)
    };
    let whole = model(&good, ONE);
    let ring = concat!(
        r#"<object id="1"><components><component objectid="2"/></components></object>"#,
        r#"<object id="2"><components><component objectid="1"/></components></object>"#
    );
    let twice = r#"<basematerials id="5"/><basematerials id="5"/>"#;
    let both = good.replace(
        "</mesh>",
        r#"</mesh><components><component objectid="2"/></components>"#,
    );
    let singular = Kind::Shape(Singular.into());
    let deep = "<x>".repeat(200);
    for (text, kind, line) in [
        (&model_in(&good, ONE, "mile", ""), Kind::BadUnit, Some(2)),
        (
            &model(&good, r#"<item objectid="2"/>"#),
            Kind::Missing,
            Some(3),
        ),
        (&placed("1 0 0"), Kind::BadNumber, Some(3)),
        (
            &placed("1 0 0 0 1 0 0 0 1 0 0 0 0"),
            Kind::BadNumber,
            Some(3),
        ),
        (&placed("1 0 0 0 1 0 0 0 0 0 0 0"), singular, Some(3)),
        (
            &placed("1e200 0 0 0 1e200 0 0 0 1e200 0 0 0"),
            Kind::ScaleTooLarge,
            Some(3),
        ),
        (
            &changed(r#"x="0""#, r#"x="zero""#),
            Kind::BadNumber,
            Some(3),
        ),
        (&changed(r#"v1="0""#, r#"v1="8""#), Kind::Missing, Some(3)),
        (
            &changed(r#"v1="0""#, r#"v1="4294967296""#),
            Kind::Missing,
            Some(3),
        ),
        (&changed(r#"id="1""#, r#"id="0""#), Kind::BadNumber, Some(3)),
        (&changed(r#"id="1""#, ""), Kind::BadNumber, Some(3)),
        (
            &model_in(&good, ONE, "millimeter", lattice),
            Kind::Unsupported,
            Some(2),
        ),
        (&model("", ""), Kind::Empty, None),
        (&model(&good.repeat(2), ONE), Kind::BadSyntax, Some(3)),
        (&model(&both, ONE), Kind::BadSyntax, Some(3)),
        // which of two lists counts would be a guess, and so would the color of an entry without one
        (
            &model(&format!("{twice}{good}"), ONE),
            Kind::BadSyntax,
            Some(3),
        ),
        (
            &model(
                &format!(r#"<basematerials id="5"><base name="x"/></basematerials>{good}"#),
                ONE,
            ),
            Kind::BadSyntax,
            Some(3),
        ),
        (
            &whole[..whole.len() - 20].to_owned(),
            Kind::Truncated,
            Some(3),
        ),
        (&model(ring, ONE), Kind::Cycle, Some(3)),
        (
            &model(&format!("{good}{deep}"), ONE),
            Kind::TooDeep { most: 200 },
            Some(3),
        ),
        (&"<other/>".to_owned(), Kind::BadSyntax, Some(1)),
        (&"<!-- nothing -->".to_owned(), Kind::BadSyntax, Some(1)),
    ] {
        assert_eq!(
            refused(text),
            (kind, line),
            "{}",
            &text[..text.len().min(300)]
        );
    }
    // each level holds the one before ten times, so a few lines ask for a billion bricks
    let mut bomb = good.clone();
    for i in 2..12 {
        let inner = format!(r#"<component objectid="{}"/>"#, i - 1).repeat(10);
        bomb += &format!(r#"<object id="{i}"><components>{inner}</components></object>"#);
    }
    let error = refused(&model(&bomb, r#"<item objectid="11"/>"#));
    assert_eq!(error, (Kind::TooMany { most: 100_000 }, Some(3)));
    // a chain of components would fill the stack
    let mut chain = good.clone();
    for i in 2..80 {
        let inner = i - 1;
        chain += &format!(
            r#"<object id="{i}"><components><component objectid="{inner}"/></components></object>"#
        );
    }
    let error = refused(&model(&chain, r#"<item objectid="79"/>"#));
    assert_eq!(error, (Kind::TooDeep { most: 64 }, Some(3)));
}

#[test]
fn names_and_slots_have_a_limit_since_every_placed_mesh_repeats_them() {
    let brick = brick(1.0, 1.0, 1.0);
    let (most, more) = ("n".repeat(1000), "n".repeat(1001));
    let named = |material: &str, label: &str| {
        let list = format!(
            concat!(
                r##"<basematerials id="5"><base name="{}" displaycolor="#102030"/></basematerials>"##,
                r#"<object id="1" name="{}" pid="5" pindex="0">{}</object>"#
            ),
            material, label, brick
        );
        model(&list, ONE)
    };
    let file = read(&named(&most, &most)).unwrap();
    assert_eq!(file.parts[0].material.as_ref(), Some(&most));
    assert_eq!(file.parts[0].name, most);
    let long = Kind::TooLong {
        bytes: 1001,
        most: 1000,
    };
    for text in [named(&more, &most), named(&most, &more)] {
        assert_eq!(refused(&text), (long, Some(3)));
    }
    let model = model(&format!(r#"<object id="1">{brick}</object>"#), ONE);
    let mark = |key: &str, value: &str| {
        format!(r#"<object id="1"><metadata key="{key}" value="{value}"/></object>"#)
    };
    assert_eq!(slots(&model, &mark("extruder", "32")), [32]);
    let error = |key, value| with_config(&model, &mark(key, value)).unwrap_err().kind;
    assert_eq!(error("extruder", "33"), Kind::BadNumber);
    assert_eq!(error("name", &more), long);
    let files = archive(&[(MAIN, &model), (&more, "")]);
    let error = read_threemf(&files).unwrap_err();
    assert_eq!(error, Kind::BadArchive.into());
}

#[test]
fn a_long_color_list_is_read_in_one_go() {
    let brick = brick(1.0, 1.0, 1.0);
    // copying the list for each entry would take minutes
    let list: String = (0..200_000)
        .map(|i| format!(r##"<base name="m{i}" displaycolor="#102030"/>"##))
        .collect();
    let resources = format!(
        concat!(
            r#"<basematerials id="5">{0}</basematerials>"#,
            r##"<basematerials id="6"><base name="last" displaycolor="#405060"/></basematerials>"##,
            r#"<object id="1" pid="5" pindex="199999">{1}</object>"#,
            r#"<object id="2" pid="6" pindex="0">{1}</object>"#
        ),
        list, brick
    );
    let file = read(&model(
        &resources,
        r#"<item objectid="1"/><item objectid="2"/>"#,
    ))
    .unwrap();
    let materials: Vec<_> = file.parts.iter().map(|p| p.material.as_deref()).collect();
    assert_eq!(materials, [Some("m199999"), Some("last")]);
}

#[test]
fn damaged_archives_are_refused() {
    let refused = |data: &[u8]| read_threemf(data).unwrap_err();
    let bad = ImportError::from(Kind::BadArchive);
    let model = model("", "");
    let good = archive(&[(MAIN, &model)]);
    assert_eq!(refused(&good[..good.len() - 10]), bad);
    assert_eq!(refused(b"not a zip file"), bad);
    assert_eq!(refused(b""), bad);
    assert_eq!(refused(&archive(&[])), Kind::Missing.into());
    let renamed = |from: &[u8], to: &[u8]| {
        let mut data = archive(&[("aa/evil", "x"), ("bb/good", "x"), (MAIN, &model)]);
        for i in 0..data.len() - from.len() {
            if data[i..].starts_with(from) {
                data[i..i + to.len()].copy_from_slice(to);
            }
        }
        data
    };
    assert_eq!(
        refused(&renamed(b"aa/evil", b"aa/evil")),
        Kind::Empty.into()
    );
    // a name that climbs out of the folder, and one that leads to another drive
    assert_eq!(refused(&renamed(b"aa/evil", b"../evil")), bad);
    assert_eq!(refused(&renamed(b"aa/evil", b"/a/evil")), bad);
    assert_eq!(refused(&renamed(b"aa/evil", b"c:/evil")), bad);
    // two files with one name, also when they differ in capitals only
    assert_eq!(refused(&renamed(b"bb/good", b"aa/evil")), bad);
    assert_eq!(refused(&renamed(b"bb/good", b"AA/evil")), bad);
}

#[test]
fn each_file_moves_things_in_its_own_unit() {
    let part = model(
        &format!(r#"<object id="1">{}</object>"#, brick(2.0, 2.0, 2.0)),
        "",
    );
    let group = concat!(
        r#"<object id="2"><components><component p:path="/3D/part.model" objectid="1" "#,
        r#"transform="1 0 0 0 1 0 0 0 1 1 0 0"/></components></object>"#
    );
    let items = concat!(
        r#"<item objectid="2"/><item p:path="/3D/part.model" objectid="1" "#,
        r#"transform="1 0 0 0 1 0 0 0 1 0 2 0"/>"#
    );
    let main = model_in(group, items, "inch", PRODUCTION);
    let file = read_threemf(&archive(&[(MAIN, &main), ("3D/part.model", &part)])).unwrap();
    let a = only_solid(&file.parts[0]).bounds();
    let b = only_solid(&file.parts[1]).bounds();
    assert_near(a.low.x, 25.4, 1e-9);
    assert_near(a.high.x, 27.4, 1e-9);
    assert_near(b.low.y, 50.8, 1e-9);
    assert_near(b.high.y, 52.8, 1e-9);
    // a part in a file that is not there
    let error = read_threemf(&archive(&[(MAIN, &main)])).unwrap_err();
    assert_eq!((error.kind, error.place), (Kind::Missing, Some(Line(3))));
}

#[test]
fn a_triangle_without_a_color_of_its_own_has_the_one_of_its_object() {
    let brick = brick(1.0, 1.0, 1.0).replace("<triangle ", r#"<triangle pid="7" "#);
    let resources = format!(
        concat!(
            r##"<colorgroup id="7"><color color="#FF0000"/><color color="#00FF00"/></colorgroup>"##,
            r#"<object id="1" pid="7" pindex="1">{0}</object><object id="2">{0}</object>"#
        ),
        brick
    );
    let file = read(&model(
        &resources,
        r#"<item objectid="1"/><item objectid="2"/>"#,
    ))
    .unwrap();
    assert_eq!(file.parts[0].color, Some(GREEN));
    assert_eq!(file.parts[1].color, None);
}

#[test]
fn an_object_without_triangles_is_skipped_and_points_without_one_cost_nothing() {
    let brick = brick(1.0, 1.0, 1.0);
    let objects = format!(
        r#"<object id="1">{brick}</object><object id="2"><mesh><vertices/><triangles/></mesh></object>"#
    );
    let file = read(&model(
        &objects,
        r#"<item objectid="1"/><item objectid="2"/>"#,
    ))
    .unwrap();
    assert_eq!((file.parts.len(), file.skipped), (1, 1));
    // 50,000 points placed 2,000 times with 12 triangles
    let many = r#"<vertex x="0" y="0" z="0"/>"#.repeat(50_000);
    let crowded = brick.replace("</vertices>", &format!("{many}</vertices>"));
    let object = format!(r#"<object id="1">{crowded}</object>"#);
    let crowd = read(&model(&object, &ONE.repeat(2000))).unwrap();
    assert_eq!(crowd.parts.len(), 2000);
    assert_eq!(crowd.parts[1999].mesh.mesh().triangles().len(), 12);
}

#[test]
fn one_mesh_in_two_objects_has_the_filament_that_each_of_them_gives_it() {
    let brick = brick(1.0, 1.0, 1.0);
    let group = concat!(
        r#"<components><component objectid="1"/>"#,
        r#"<component objectid="2" transform="1 0 0 0 1 0 0 0 1 5 0 0"/></components>"#
    );
    let both = format!(
        r#"<object id="1">{brick}</object><object id="2">{brick}</object><object id="3">{group}</object>"#
    );
    let part = |slot| {
        format!(
            r#"<part id="1" subtype="normal_part"><metadata key="extruder" value="{slot}"/></part>"#
        )
    };
    let two = model(
        &format!(r#"{both}<object id="4">{group}</object>"#),
        r#"<item objectid="3"/><item objectid="4"/>"#,
    );
    let config = format!(
        r#"<object id="3">{}</object><object id="4">{}</object>"#,
        part(2),
        part(3)
    );
    assert_eq!(slots(&two, &config), [2, 0, 3, 0]);
    // the first mesh is also printed by itself
    let alone = model(&both, r#"<item objectid="1"/><item objectid="3"/>"#);
    let own = format!(
        r#"<object id="1"><metadata key="extruder" value="4"/>{}</object>"#,
        part(2)
    );
    let third = format!(r#"{own}<object id="3">{}</object>"#, part(3));
    assert_eq!(slots(&alone, &third), [4, 3, 0]);
    assert_eq!(slots(&alone, &own), [4, 0, 0]);
    let only_part = format!(r#"<object id="1">{}</object>"#, part(2));
    assert_eq!(slots(&alone, &only_part), [2, 0, 0]);
}

#[test]
fn the_name_of_a_material_is_that_of_the_largest_area_also_when_two_have_one_color() {
    // six sides of two triangles: five in white PLA, and the last one half in white PETG
    let brick = brick(1.0, 1.0, 1.0);
    let (before, last) = brick.rsplit_once("<triangle ").unwrap();
    let object = |index: usize| {
        format!(
            concat!(
                r##"<basematerials id="5"><base name="PLA" displaycolor="#FFFFFF"/>"##,
                r##"<base name="PETG" displaycolor="#FFFFFF"/><base name="ABS" displaycolor="#FF0000"/>"##,
                r#"</basematerials><object id="1" pid="5" pindex="0">{}<triangle pid="5" p1="{}" {}</object>"#
            ),
            before, index, last
        )
    };
    let file = read(&model(&object(1), ONE)).unwrap();
    let part = &file.parts[0];
    assert_eq!(part.material.as_deref(), Some("PLA"));
    assert_eq!(part.color, Some(WHITE));
    // both look the same, so the solid has one color as a whole
    let whole = part.mesh.to_painted().unwrap();
    assert_eq!((whole.len(), whole[0].color()), (1, Some(WHITE)));
    // in another color the last triangle keeps its own
    let file = read(&model(&object(2), ONE)).unwrap();
    let colors = file.parts[0].mesh.colors();
    assert_eq!(
        (colors.len(), colors[11], colors[10]),
        (12, Some(RED), Some(WHITE))
    );
}

#[test]
fn numbers_that_no_product_can_hold_make_no_wrong_hull() {
    let points = PYRAMID.map(|[x, y, z]| format!(r#"<vertex x="{x}" y="{y}" z="{z}"/>"#));
    let sides = PYRAMID_SIDES.map(|[a, b, c]| format!(r#"<triangle v1="{a}" v2="{b}" v3="{c}"/>"#));
    let object = format!(
        r#"<object id="1"><mesh><vertices>{}</vertices><triangles>{}</triangles></mesh></object>"#,
        points.concat(),
        sides.concat()
    );
    let file = read(&model(&object, r#"<item objectid="1"/>"#)).unwrap();
    assert_pyramid(file.parts[0].mesh.mesh());
}

#[test]
fn transforms_around_each_other_are_checked_as_one() {
    let nested = |levels: usize, transform: &str| {
        let mut all = format!(r#"<object id="1">{}</object>"#, brick(1.0, 1.0, 1.0));
        for i in 2..=levels + 1 {
            all += &format!(
                r#"<object id="{i}"><components><component objectid="{}" transform="{transform}"/></components></object>"#,
                i - 1
            );
        }
        model(&all, &format!(r#"<item objectid="{}"/>"#, levels + 1))
    };
    let singular = Kind::Shape(Singular.into());
    for (levels, transform, kind) in [
        (4, "1e-100 0 0 0 1e-100 0 0 0 1e-100 0 0 0", singular),
        (3, "1e4 0 0 0 1e4 0 0 0 1e4 0 0 0", Kind::ScaleTooLarge),
        (14, "1 0 0 1e8 1 0 0 0 1 0 0 0", singular),
    ] {
        assert_eq!(
            refused(&nested(levels, transform)),
            (kind, Some(3)),
            "{transform}"
        );
    }
    let large = read(&nested(2, "10 0 0 0 10 0 0 0 10 0 0 0")).unwrap();
    assert_near(only_solid(&large.parts[0]).volume(), 1e6, 1.0);
}

#[test]
fn a_color_outside_of_the_resources_belongs_to_no_list() {
    let good = format!(
        r##"<colorgroup id="10"><color color="#FF0000"/></colorgroup><object id="1" pid="10" pindex="1">{}</object>"##,
        brick(1.0, 1.0, 1.0)
    );
    let stray = r##"<other><colorgroup><color color="#00FF00"/></colorgroup></other>"##;
    let text = model(&good, ONE);
    let colors = |text: &str| -> Vec<Option<Color>> {
        read(text).unwrap().parts.iter().map(|p| p.color).collect()
    };
    assert_eq!(
        colors(&text.replace("<build>", &format!("{stray}<build>"))),
        [None]
    );
    // the same entry inside the list is its second one
    let second = text.replace(
        "</colorgroup>",
        r##"<color color="#00FF00"/></colorgroup>"##,
    );
    assert_eq!(colors(&second), ["#00FF00".parse().ok()]);
}

#[test]
fn what_says_nothing_has_a_limit_too() {
    let most = 100_000;
    let too_many = Kind::TooMany { most };
    let each = |count: usize, from: usize, one: fn(usize) -> String| -> String {
        (from..from + count).map(one).collect()
    };
    let empty = |i| format!(r#"<object id="{i}"/>"#);
    let list = |i| format!(r#"<colorgroup id="{i}"/>"#);
    for one in [empty, list] {
        assert_eq!(
            refused(&model(&each(most + 1, 1, one), ONE)),
            (too_many, Some(3))
        );
    }
    let good = format!(r#"<object id="1">{}</object>"#, brick(1.0, 1.0, 1.0));
    let whole = model(&format!("{good}{}", each(most - 1, 2, empty)), ONE);
    assert_eq!(read(&whole).unwrap().parts.len(), 1);
    // the files of one archive share the limit
    let main = model_in(
        &each(most / 2, 1, empty),
        r#"<item objectid="1" p:path="/3D/other.model"/>"#,
        "millimeter",
        PRODUCTION,
    );
    let other = model(&each(most / 2 + 1, 1, empty), "");
    let error = read_threemf(&archive(&[(MAIN, &main), ("3D/other.model", &other)])).unwrap_err();
    assert_eq!(error.kind, too_many);
    let labels = with_config(&model(&good, ONE), &each(most + 2, 1, empty)).unwrap_err();
    assert_eq!(labels.kind, too_many);
}

#[test]
fn a_corner_out_of_reach_is_refused_also_where_the_triangle_covers_nothing() {
    let good = brick(1.0, 1.0, 1.0);
    let with = |corners: [&str; 3]| {
        let vertices = corners.map(|p| format!(r#"<vertex x="{p}" y="{p}" z="{p}"/>"#));
        let mesh = good
            .replace("</vertices>", &format!("{}</vertices>", vertices.concat()))
            .replace(
                "</triangles>",
                r#"<triangle v1="8" v2="9" v3="10"/></triangles>"#,
            );
        // no zero in the transform, as that would make no number of the corners
        model(
            &format!(r#"<object id="1">{mesh}</object>"#),
            r#"<item objectid="1" transform="1 .1 .1 .1 1 .1 .1 .1 1 0 0 0"/>"#,
        )
    };
    for corners in [["1.6e308", "1.65e308", "1.7e308"], ["1e7", "1e7", "1"]] {
        let (kind, line) = refused(&with(corners));
        let Kind::Shape(e) = kind else {
            panic!("{kind:?}")
        };
        assert_eq!((e.kind, line), (OutOfReach, Some(3)), "{corners:?}");
    }
    // within reach such a triangle is left out, and its neighbors meet without it
    assert_eq!(read(&with(["5", "5", "1"])).unwrap().parts.len(), 1);
}

#[test]
fn what_somebody_set_for_an_object_in_a_slicer_is_read_with_its_parts() {
    let config = concat!(
        r#"<config><object id="2"><metadata key="name" value="lid"/><metadata face_count="12"/>"#,
        r#"<metadata key="wall_loops" value="5"/>"#,
        r#"<part id="1" subtype="normal_part"><metadata key="name" value="a &amp; b"/>"#,
        r#"<metadata key="note" value="x &lt; y"/></part>"#,
        r#"<part id="2" subtype="modifier_part"><metadata key="name" value="denser"/></part></object>"#,
        r#"<object id="3"/><plate><metadata key="plater_id" value="1"/></plate></config>"#
    );
    let all = read_slicer_objects(&archive(&[(CONFIG, config)])).unwrap();
    let pair = |key: &str, value: &str| (key.to_owned(), value.to_owned());
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].name, "lid");
    assert_eq!(all[0].settings, [pair("wall_loops", "5")]);
    let [a, b] = &all[0].parts[..] else {
        panic!("{:?}", all[0].parts)
    };
    assert_eq!((a.name.as_str(), a.is_solid), ("a & b", true));
    assert_eq!(a.settings, [pair("note", "x < y")]);
    assert_eq!((b.name.as_str(), b.is_solid), ("denser", false));
    // what a plate says is not about the object before it
    assert_eq!((all[1].name.as_str(), all[1].settings.len()), ("", 0));

    // a file without settings has none, and a broken one says where
    let plain = archive(&[(MAIN, &model("", ""))]);
    assert_eq!(read_slicer_objects(&plain).unwrap(), []);
    let error = read_slicer_objects(&archive(&[(CONFIG, "<config>\n<object")])).unwrap_err();
    assert_eq!(error.file.as_deref(), Some(CONFIG));
    assert!(read_slicer_objects(b"no archive").is_err());
}

#[test]
fn only_what_stands_in_an_object_of_the_list_itself_is_about_it() {
    // a plate may hold elements with the same names
    let stray = concat!(
        r#"<plate><object id="1"><metadata key="name" value="stray"/><metadata key="note" value="x"/>"#,
        r#"<metadata key="extruder" value="4"/>"#,
        r#"<part id="1"><metadata key="name" value="stray"/><metadata key="note" value="x"/>"#,
        r#"<metadata key="extruder" value="4"/></part></object></plate>"#
    );
    let own = concat!(
        r#"<object id="1"><metadata key="name" value="lid"/><metadata key="extruder" value="2"/>"#,
        r#"<part id="1"><metadata key="name" value="top"/></part></object>"#
    );
    let config = format!("<config>{own}{stray}</config>");
    let all = read_slicer_objects(&archive(&[(CONFIG, &config)])).unwrap();
    let [lid] = &all[..] else { panic!("{all:?}") };
    assert_eq!((lid.name.as_str(), lid.settings.len()), ("lid", 1));
    let [top] = &lid.parts[..] else {
        panic!("{lid:?}")
    };
    assert_eq!((top.name.as_str(), top.settings.len()), ("top", 0));

    // the same goes for the names and filaments of the parts themselves
    let main = model(
        &format!(r#"<object id="1">{}</object>"#, brick(1.0, 1.0, 1.0)),
        r#"<item objectid="1"/>"#,
    );
    let own = r#"<object id="1"><metadata key="extruder" value="2"/></object>"#;
    assert_eq!(slots(&main, &format!("{own}{stray}")), [2]);
}
