//! 3MF files with components, colors, units and what a slicer adds

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use feruscad_kernel::{Affine, V3};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::super::Contents;
use super::super::damage::Damage;
use super::super::meshes::Prism;
use super::{Thing, some_place, some_things, total};
use crate::dice::Dice;

const RELS: &str = concat!(
    r#"<Relationships><Relationship Id="a" "#,
    r#"Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" "#,
    r#"Target="/3D/3dmodel.model"/></Relationships>"#
);
/// Two lists of three entries each. The first one has names, two of them for one color
const COLORS: &str = concat!(
    r##"<basematerials id="100"><base name="PLA" displaycolor="#FFFFFF"/>"##,
    r##"<base name="PETG" displaycolor="#FFFFFF"/><base name="ABS" displaycolor="#102030FF"/></basematerials>"##,
    r##"<m:colorgroup id="101"><m:color color="#FF0000"/><m:color color="#00FF0080"/><m:color color="#0000FF"/></m:colorgroup>"##
);
const HEAD: &str = concat!(
    r#"xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" "#,
    r#"xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02" "#,
    r#"xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06" requiredextensions="p""#
);

/// The attribute with a place, whose shift is in units of `unit` mm
fn transform(place: Affine, unit: f64) -> String {
    let Affine { x, y, z, origin } = place;
    let numbers = [x, y, z, origin * (1.0 / unit)].into_iter();
    let words: Vec<String> = numbers
        .flat_map(|V3 { x, y, z }| [x, y, z])
        .map(|n| n.to_string())
        .collect();
    format!("transform=\"{}\"", words.join(" "))
}

fn mesh(d: &mut Dice, p: &Prism, unit: f64) -> String {
    let mut out = "<mesh><vertices>\n".to_owned();
    for &point in &p.points {
        let V3 { x, y, z } = point * (1.0 / unit);
        writeln!(out, r#"<vertex x="{x}" y="{y}" z="{z}"/>"#).expect("a text takes everything");
    }
    out += "</vertices><triangles>\n";
    let is_painted = d.one_in(2);
    for [a, b, c] in p.triangles() {
        write!(out, r#"<triangle v1="{a}" v2="{b}" v3="{c}""#).expect("a text takes everything");
        if is_painted && d.one_in(2) {
            // the last place is one that no list has
            let (list, index) = (100 + d.pick(2), d.pick(4));
            write!(out, r#" pid="{list}" p1="{index}""#).expect("a text takes everything");
        }
        out += "/>\n";
    }
    out + "</triangles></mesh>"
}

/// Two model files, of which the second has a unit of its own and holds the meshes, or one file
/// with everything
pub(in super::super) fn threemf(d: &mut Dice, damage: &mut Damage) -> (Vec<u8>, Contents) {
    let units = [
        ("micron", 0.001),
        ("millimeter", 1.0),
        ("centimeter", 10.0),
        ("inch", 25.4),
        ("foot", 304.8),
        ("meter", 1000.0),
    ];
    let all = some_things(d);
    let is_split = d.one_in(3);
    let (main_unit, part_unit) = (d.row(6), d.row(6));
    let part_unit = if is_split { part_unit } else { main_unit };
    let mut parts = String::new();
    let mut groups = String::new();
    // meshes are in the second file when there is one
    let path = |row: usize| match &all[row] {
        Thing::Prism(_) if is_split => r#" p:path="/3D/Objects/parts.model""#,
        _ => "",
    };
    for (i, thing) in all.iter().enumerate() {
        let id = i + 1;
        let name = if d.one_in(2) {
            format!(r#" name="part {id}""#)
        } else {
            String::new()
        };
        match thing {
            Thing::Prism(p) => {
                let paint = [
                    String::new(),
                    r#" pid="100""#.into(),
                    format!(r#" pid="{}" pindex="{}""#, 100 + d.pick(2), d.pick(3)),
                ];
                let paint = &paint[d.row(3)];
                let mesh = mesh(d, p, units[part_unit].1);
                writeln!(parts, "<object id=\"{id}\"{name}{paint}>{mesh}</object>")
            }
            Thing::Group(members) => {
                let inner: String = members
                    .iter()
                    .map(|&(row, place, _)| {
                        let (path, place) = (path(row), transform(place, units[main_unit].1));
                        format!("<component objectid=\"{}\"{path} {place}/>\n", row + 1)
                    })
                    .collect();
                writeln!(
                    groups,
                    "<object id=\"{id}\"{name}><components>{inner}</components></object>"
                )
            }
        }
        .expect("a text takes everything");
    }
    let mut items = String::new();
    let (mut count, mut volume) = (0, 0.0);
    for _ in 0..1 + d.row(3) {
        let row = d.row(all.len());
        let (place, grown) = some_place(d);
        let (path, place) = (path(row), transform(place, units[main_unit].1));
        writeln!(items, "<item objectid=\"{}\"{path} {place}/>", row + 1)
            .expect("a text takes everything");
        let (meshes, own) = total(&all, row);
        count += meshes;
        volume += own * grown;
    }
    let model = |unit: usize, resources: &str, items: &str| {
        let unit = units[unit].0;
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"{unit}\" {HEAD}>\n<resources>{resources}</resources>\n<build>{items}</build>\n</model>\n"
        )
    };
    let mut files = vec![("_rels/.rels", RELS.to_owned())];
    if is_split {
        files.push(("3D/3dmodel.model", model(main_unit, &groups, &items)));
        files.push((
            "3D/Objects/parts.model",
            model(part_unit, &format!("{COLORS}{parts}"), ""),
        ));
    } else {
        files.push((
            "3D/3dmodel.model",
            model(main_unit, &format!("{COLORS}{parts}{groups}"), &items),
        ));
    }
    if d.one_in(2) {
        files.push(("Metadata/model_settings.config", slicer_names(d, all.len())));
    }
    let pieces = [
        "<components><component objectid=\"1\"/></components>",
        "<object id=\"77\">",
        "</object>",
        "<x>",
        "<triangle v1=\"0\" v2=\"1\" v3=\"2\"/>",
        "<vertex x=\"1\" y=\"2\" z=\"3\"/>",
        "<item objectid=\"1\"/>",
        "<metadata key=\"extruder\" value=\"3\"/>",
        "<!--",
        "&#0;",
        " type=\"support\" ",
    ];
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    // one time in four the archive breaks, and else the text in it
    let on_archive = damage.strikes() && damage.strikes();
    for (name, text) in files {
        let text = if !on_archive && name != "_rels/.rels" {
            damage.text(text, &pieces)
        } else {
            text
        };
        zip.start_file(name, SimpleFileOptions::default())
            .expect("the name is new");
        zip.write_all(text.as_bytes())
            .expect("memory takes everything");
    }
    let bytes = zip.finish().expect("memory takes everything").into_inner();
    let bytes = if on_archive {
        damage.bytes(bytes)
    } else {
        bytes
    };
    (bytes, Contents::Parts { count, volume })
}

/// Names and filaments for objects and the meshes in them
fn slicer_names(d: &mut Dice, count: usize) -> String {
    let mut out = "<?xml version=\"1.0\"?>\n<config>\n".to_owned();
    let metadata = |d: &mut Dice| {
        let slot = d.pick(5);
        let name = if d.one_in(2) {
            "<metadata key=\"name\" value=\"named\"/>"
        } else {
            ""
        };
        format!("{name}<metadata key=\"extruder\" value=\"{slot}\"/>")
    };
    for object in 1..=count {
        if d.one_in(3) {
            continue;
        }
        write!(out, "<object id=\"{object}\">{}", metadata(d)).expect("a text takes everything");
        for part in 1..=count {
            if d.one_in(2) {
                let inner = metadata(d);
                write!(
                    out,
                    "<part id=\"{part}\" subtype=\"normal_part\">{inner}</part>"
                )
                .expect("a text takes everything");
            }
        }
        out += "</object>\n";
    }
    out + "</config>\n"
}
