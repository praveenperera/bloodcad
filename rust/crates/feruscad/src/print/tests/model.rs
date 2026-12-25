//! What the 3MF files say

use feruscad_units::Length;

use super::super::material::Material;
use super::super::mesh::Traced;
use super::super::project::Faces;
use super::{
    Body, Extras, FaultCode, MODEL, Part, Pose, Project, Result, SETTINGS, between, block, code,
    color, id, moved, of_bodies, part, paths, plate, project, said, sample, text_in, v3,
};
use crate::part::{Brim, Supports};

#[test]
fn the_same_project_gives_the_same_files() {
    let files = sample(80.0).threemf_files().unwrap();
    assert_eq!(
        paths(&files),
        ["box.3mf", "plate-1.3mf", "plate-2.3mf", "assembly.3mf"]
    );
    assert_eq!(files, sample(80.0).threemf_files().unwrap());
    assert_ne!(files[0], sample(70.0).threemf_files().unwrap()[0]);
}

/// A badge of two bodies on slots 1 and 3, a plain knob, and a cap on slot 2 whose filament has no
/// color
pub(super) fn colored() -> Project {
    let black = Material::new(1, Some("Black & matte".into()), Some(color("#112233"))).unwrap();
    let red = Material::new(3, None, Some(color("#EE2222"))).unwrap();
    let base = between(v3(-20.0, -10.0, 0.0), v3(20.0, 10.0, 5.0));
    let bar = between(v3(-15.0, -2.0, 5.0), v3(15.0, 2.0, 6.0));
    let bodies = vec![
        Body::new(id("base"), base, Some(black), None),
        Body::new(id("bar"), bar, Some(red), None),
    ];
    let badge = of_bodies("badge", bodies, moved(30.0, 0.0, 0.0), moved(0.0, 0.0, 7.0));
    let knob = part("knob", block(5.0, 5.0, 5.0), Pose::STILL);
    let first = vec![badge.unwrap(), knob.unwrap()];
    let plates = vec![plate("one", first), plate("two", vec![cap(2)])];
    project("set", (256.0, 256.0), plates).unwrap()
}

/// A cap in the filament of a slot, which has no color
fn cap(slot: u64) -> Part {
    let material = Material::new(slot, None, None).unwrap();
    let pieces = 1.try_into().ok();
    let body = Body::new(id("cap"), block(8.0, 8.0, 3.0), Some(material), pieces);
    of_bodies("cap", vec![body], Pose::STILL, Pose::STILL).unwrap()
}

fn has(text: &str, wanted: &str) {
    assert!(text.contains(wanted), "no {wanted}\nin {text}");
}

fn count(text: &str, word: &str) -> usize {
    text.matches(word).count()
}

#[test]
fn filaments_go_into_the_files_for_orcaslicer_and_for_other_programs() {
    let project = colored();
    let slots: Vec<u32> = project.filaments().iter().map(Material::slot).collect();
    assert_eq!(slots, [1, 2, 3]);
    let files = project.threemf_files().unwrap();
    let model = text_in(&files[0], MODEL);
    // only the filaments with a color are in the list of the standard, which has to have one for
    // each
    has(
        &model,
        concat!(
            "  <basematerials id=\"1\">\n",
            "   <base name=\"Black &amp; matte\" displaycolor=\"#112233\"/>\n",
            "   <base name=\"slot 3\" displaycolor=\"#EE2222\"/>\n",
            "  </basematerials>\n",
        ),
    );
    for wanted in [
        "<object id=\"2\" type=\"model\" name=\"base\" pid=\"1\" pindex=\"0\">",
        "<object id=\"3\" type=\"model\" name=\"bar\" pid=\"1\" pindex=\"1\">",
        "<object id=\"4\" type=\"model\" name=\"badge\">\n   <components>\n    <component objectid=\"2\"",
        "<object id=\"6\" type=\"model\" name=\"cap\">\n   <mesh>",
        "<metadata name=\"orca_published_material_keys\">[{&quot;slot&quot;:2}]</metadata>",
        "filament_colour = #FFFFFF;#FFFFFF;#FFFFFF\n</metadata>",
    ] {
        has(&model, wanted);
    }
    let settings = text_in(&files[0], SETTINGS);
    for wanted in [
        concat!(
            "<object id=\"4\">\n  <metadata key=\"name\" value=\"badge\"/>\n",
            "  <part id=\"2\" subtype=\"normal_part\">\n   <metadata key=\"name\" value=\"base\"/>\n",
            "   <metadata key=\"extruder\" value=\"1\"/>\n  </part>\n",
            "  <part id=\"3\" subtype=\"normal_part\">\n   <metadata key=\"name\" value=\"bar\"/>\n",
            "   <metadata key=\"extruder\" value=\"3\"/>\n",
        ),
        "value=\"cap\"/>\n  <metadata key=\"extruder\" value=\"2\"/>\n  <part id=\"6\"",
        "value=\"knob\"/>\n  <part id=\"5\"",
        // a plate instance names the whole part and not its bodies
        "<metadata key=\"object_id\" value=\"4\"/>",
    ] {
        has(&settings, wanted);
    }
    assert_eq!(count(&settings, "key=\"object_id\" value=\"2\""), 0);
    // the corners of the whole part go into both of its bodies, and a part of one body stays as it
    // is
    let ends = concat!(
        "     <vertex x=\"-20.0\" y=\"-10.0\" z=\"0.0\"/>\n",
        "     <vertex x=\"20.0\" y=\"10.0\" z=\"6.0\"/>\n    </vertices>",
    );
    assert_eq!(count(&model, ends), 2);

    let single = text_in(&files[1], MODEL);
    has(&single, "<basematerials id=\"1\">");
    assert_eq!(count(&single, "orca"), 0);
    has(&text_in(&files[1], SETTINGS), "extruder");
    let whole = text_in(&files[3], MODEL);
    has(&whole, "name=\"badge.bar\" pid=\"1\" pindex=\"1\">");
    has(
        &whole,
        "<component objectid=\"3\" transform=\"1 0 0 0 1 0 0 0 1 0 0 7\"/>",
    );
}

#[test]
fn one_filament_needs_no_further_ones_and_without_a_color_there_is_no_list() {
    let small = project("one", (100.0, 100.0), vec![plate("one", vec![cap(1)])]).unwrap();
    let text = text_in(&small.threemf_files().unwrap()[0], MODEL);
    for word in ["basematerials", "material_keys", "filament_colour"] {
        assert_eq!(count(&text, word), 0, "{word}");
    }
    has(&text, "<object id=\"1\" type=\"model\" name=\"cap\">");
}

/// What may be asked for around a part, with the settings that say it
pub(super) fn asked() -> [(Extras, &'static str); 6] {
    let extras = |supports, brim| Extras::new(supports, brim).unwrap();
    let wide = |mm| Some(Brim::Width(Length::mm(mm)));
    [
        (
            extras(Some(Supports::Everywhere), wide(4.5)),
            "enable_support=1 support_on_build_plate_only=0 brim_type=outer_only brim_width=4.5",
        ),
        (
            extras(Some(Supports::FromBed), None),
            "enable_support=1 support_on_build_plate_only=1",
        ),
        (
            extras(Some(Supports::Off), Some(Brim::Off)),
            "enable_support=0 brim_type=no_brim",
        ),
        (extras(None, Some(Brim::Auto)), "brim_type=auto_brim"),
        (Extras::default(), ""),
        (
            extras(None, wide(100.0)),
            "brim_type=outer_only brim_width=100",
        ),
    ]
}

/// Posts side by side, one for each wish, and a part of two bodies with the first one
pub(super) fn helped() -> Project {
    let still = Pose::STILL;
    let post = |(i, (extras, _)): (usize, (Extras, &str))| {
        let name = format!("post-{}", i + 1);
        let body = Body::new(id(&name), block(8.0, 8.0, 3.0), None, 1.try_into().ok());
        let there = moved(12.0 * i as f64, 0.0, 0.0);
        Part::new(id(&name), vec![body], there, still, extras).unwrap()
    };
    let mut parts: Vec<Part> = asked().into_iter().enumerate().map(post).collect();
    // the bodies of one part share what is said of it
    let high = between(v3(-4.0, -4.0, 3.0), v3(4.0, 4.0, 5.0));
    let bodies = vec![
        Body::new(id("low"), block(8.0, 8.0, 3.0), None, None),
        Body::new(id("high"), high, None, None),
    ];
    let there = moved(0.0, 20.0, 0.0);
    parts.push(Part::new(id("pair"), bodies, there, still, asked()[0].0).unwrap());
    project("helped", (256.0, 256.0), vec![plate("all", parts)]).unwrap()
}

#[test]
fn supports_and_a_brim_go_into_the_files_and_what_is_not_said_does_not() {
    let files = helped().threemf_files().unwrap();
    let mut wanted: Vec<&str> = asked().iter().map(|(_, settings)| *settings).collect();
    wanted.push(wanted[0]);
    // for OrcaSlicer, and for one plate
    for file in &files[..2] {
        let settings = text_in(file, SETTINGS);
        let found: Vec<String> = settings
            .split("<object id=")
            .skip(1)
            .map(|object| {
                let own = object.split("<part ").next().unwrap();
                let lines = own.split("<metadata key=\"").skip(2);
                let said = lines.map(|m| {
                    let line = m.replace("\" value=\"", "=");
                    line.split('"').next().unwrap().to_string()
                });
                said.collect::<Vec<_>>().join(" ")
            })
            .collect();
        assert_eq!(found, wanted);
    }
    // the finished object is to look at, and does not print
    assert_eq!(count(&text_in(&files[2], SETTINGS), "support"), 0);
}

#[test]
fn a_brim_that_no_slicer_prints_is_refused() {
    let brim = |mm| Extras::new(None, Some(Brim::Width(Length::mm(mm))));
    for mm in [0.0, 0.49, -1.0, 100.1, f64::NAN] {
        assert_eq!(
            said(brim(mm)),
            "brim: a brim is 0.5 to 100 mm wide. `Off` is for none"
        );
    }
    assert_eq!(
        [said(brim(0.5)), said(brim(100.0))],
        ["accepted", "accepted"]
    );
}

/// A dice of 10 mm in black, with a red top and a blue side
pub(super) fn dice() -> Result<Project> {
    dice_of(vec![(2, 2, 1), (6, 2, 18)], Some("#112233"))
}

/// A dice with a list of faces, each with its first triangle, their count and a slot
fn dice_of(faces: Vec<(usize, usize, u64)>, own: Option<&str>) -> Result<Project> {
    let ink = |slot, name: Option<&str>, text: Option<&str>| {
        Material::new(slot, name.map(Into::into), text.map(color)).unwrap()
    };
    let inks = |slot| match slot {
        1 => ink(1, Some("Red"), Some("#EE2222")),
        _ => ink(slot, None, Some("#2222EE")),
    };
    let faces = faces.into_iter().map(|(first, count, slot)| Faces {
        material: inks(slot),
        first,
        count,
    });
    let read = Traced::read_stl(&block(10.0, 10.0, 10.0).to_stl()).unwrap();
    let black = ink(2, Some("Black"), own);
    let pieces = 1.try_into().ok();
    let body = Body::faced(id("dice"), read, Some(black), faces.collect(), pieces)?;
    let part = of_bodies("dice", vec![body], Pose::STILL, Pose::STILL)?;
    project("game", (100.0, 100.0), vec![plate("one", vec![part])])
}

#[test]
fn the_colors_of_faces_go_into_the_files_as_filaments() {
    let project = dice().unwrap();
    let slots: Vec<u32> = project.filaments().iter().map(Material::slot).collect();
    assert_eq!(slots, [1, 2, 18]);
    let files = project.threemf_files().unwrap();
    let model = text_in(&files[0], MODEL);
    // one filament has a short code in OrcaSlicer, and one from 18 on a long one
    has(&model, "name=\"dice\" pid=\"1\" pindex=\"1\">");
    has(&model, "[{&quot;slot&quot;:17}]");
    let marked: Vec<&str> = model
        .lines()
        .filter(|line| line.contains("<triangle "))
        .map(|line| line.split_once("v3=").unwrap().1)
        .map(|end| end[1..].split_once('"').unwrap().1)
        .collect();
    let (red, blue) = (
        " pid=\"1\" p1=\"0\" paint_color=\"4\"/>",
        " pid=\"1\" p1=\"2\" paint_color=\"0FC\"/>",
    );
    // the top is the second pair of triangles, and the right side the fourth
    let mut wanted = ["/>"; 12];
    wanted[2..4].fill(red);
    wanted[6..8].fill(blue);
    assert_eq!(marked, wanted);
    for file in &files[1..] {
        let plain = text_in(file, MODEL);
        let counts = [
            "paint_color",
            " pid=\"1\" p1=\"0\"/>",
            " pid=\"1\" p1=\"2\"/>",
        ]
        .map(|word| count(&plain, word));
        assert_eq!(counts, [0, 2, 2]);
    }
}

#[test]
fn faces_that_do_not_go_with_the_mesh_are_refused() {
    let wrong = "body \"dice\": its lists of faces are empty, out of order or longer than its mesh";
    for faces in [
        vec![(11, 2, 1)],
        vec![(usize::MAX, 2, 1)],
        vec![(2, 2, 1), (3, 2, 18)],
        vec![(2, 0, 1)],
        vec![(6, 2, 18), (2, 2, 1)],
    ] {
        assert_eq!(said(dice_of(faces, Some("#112233"))), wrong);
    }
    assert_eq!(
        said(dice_of(vec![(2, 2, 1)], None)),
        "body \"dice\": a body with several filaments needs a color for each"
    );
    let taken = dice_of(vec![(2, 2, 2)], Some("#112233"));
    assert_eq!(code(taken), FaultCode::BadSlot);
}
