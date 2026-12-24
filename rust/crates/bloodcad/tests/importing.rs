//! What a model gets from the files of other programs, and what it hears about bad ones

use std::fs;

use bloodcad::{
    Body, Color, Design, Direction, DrawingFile, DxfOptions, Exceptions, Face, Fault, FaultCode,
    FaultPlace, Filament, FilePlace, FileUnit, HeightPicture, Length, MeshFile, Move, Part,
    PictureChannel, Plane, Point3, Printer, Result, ScaleSource, Solid, StepAssembly, StepFile,
    degrees, faces, features, mm, write_obj, write_step, write_stl_text,
};
use tempfile::TempDir;

const RED: Color = Color::rgb(200, 0, 0);
const WHITE: Color = Color::rgb(255, 255, 255);

fn block(size: [f64; 3], center: [f64; 3]) -> Solid {
    let [x, y, z] = center.map(mm);
    Solid::block(mm(size[0]), mm(size[1]), mm(size[2]), (x, y, z)).unwrap()
}

#[track_caller]
fn fault<T: std::fmt::Debug>(made: Result<T>, code: FaultCode) -> Fault {
    let fault = made.unwrap_err();
    assert_eq!(fault.code, code, "{fault}");
    assert!(!fault.hints.is_empty(), "{fault}");
    fault
}

fn near(found: Length, wanted: f64) -> bool {
    (found.in_mm() - wanted).abs() < 1e-4
}

#[test]
fn a_solid_comes_back_from_text_files_and_goes_on_as_a_solid() {
    let plate = block([20.0, 10.0, 4.0], [10.0, 5.0, 2.0]);
    let hole = Solid::cylinder(mm(2.0), mm(6.0), (mm(5.0), mm(5.0), mm(-1.0))).unwrap();
    let part = plate.cut(&hole).unwrap();
    let text = write_stl_text(std::slice::from_ref(&part), "plate").unwrap();
    let back = MeshFile::stl(text.as_bytes(), FileUnit::Millimeter).unwrap();
    let back = back.solid().unwrap();
    assert!((back.volume().in_mm3() - part.volume().in_mm3()).abs() < 1e-3);
    let more = back
        .cut(&block([2.0, 2.0, 10.0], [15.0, 5.0, 2.0]))
        .unwrap();
    assert!((back.volume().in_mm3() - more.volume().in_mm3() - 16.0).abs() < 1e-3);

    // the numbers of the file as inches
    let large = MeshFile::stl(text.as_bytes(), FileUnit::Inch).unwrap();
    assert!(near(large.parts()[0].bounds().unwrap().size().x, 508.0));

    let far = block([3.0, 3.0, 3.0], [40.0, 0.0, 0.0]);
    let text = write_obj(&[("left", part), ("right", far)]).unwrap();
    let file = MeshFile::obj(text.as_bytes(), FileUnit::Millimeter).unwrap();
    let names: Vec<&str> = file.parts().iter().map(|p| p.name()).collect();
    assert_eq!(names, ["left", "right"]);
    assert!((file.parts()[1].solid().unwrap().volume().in_mm3() - 27.0).abs() < 1e-3);
    let two = fault(file.solid(), FaultCode::Several);
    assert!(two.reason.contains("2 bodies"), "{two}");
}

#[test]
fn an_exported_design_reads_back_with_its_names_colors_and_slots() {
    let ink = |slot, name, color| Filament::new(slot, name, color).unwrap();
    let bar = block([30.0, 4.0, 1.0], [0.0, 0.0, 3.5]);
    let plate = block([50.0, 20.0, 4.0], [0.0, 0.0, 2.0]);
    let bodies = vec![
        Body::new("plate", &plate.cut(&bar).unwrap(), &ink(1, "white", WHITE)).unwrap(),
        Body::new("bar", &bar, &ink(3, "red", RED)).unwrap(),
    ];
    let parts = vec![Part::of_bodies("sign", bodies).unwrap()];
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap();
    let design = design.with_name("sign").unwrap();
    let verified = match design.clone().verify(&Exceptions::none()) {
        Ok(verified) => verified,
        Err(refused) => {
            let open: Vec<_> = refused.report.open().map(|a| a.id()).collect();
            design.verify(&Exceptions::named(open)).unwrap()
        }
    };
    let folder = TempDir::new().unwrap();
    let made = verified.export(&folder.path().join("out")).unwrap();
    let path = made.files.iter().find(|f| f.ends_with("sign.3mf")).unwrap();
    let file = MeshFile::threemf(&fs::read(path).unwrap()).unwrap();
    assert_eq!(file.skipped(), 0);
    let mut found: Vec<_> = file
        .parts()
        .iter()
        .map(|p| {
            let volume = p.solid().unwrap().volume().in_mm3().round();
            (p.name(), p.color(), p.slot(), volume)
        })
        .collect();
    found.sort_by_key(|p| p.2);
    let wanted = [
        ("plate", Some(WHITE), Some(1), 3880.0),
        ("bar", Some(RED), Some(3), 120.0),
    ];
    assert_eq!(found, wanted);
}

#[test]
fn damaged_meshes_are_refused_with_the_place() {
    let cube = write_stl_text(&[block([10.0; 3], [0.0; 3])], "cube").unwrap();
    let mut lines: Vec<&str> = cube.lines().collect();
    // a facet takes seven lines
    lines.drain(1..8);
    let open = lines.join("\n");
    // the file is fine, but its surface has a hole
    let file = MeshFile::stl(open.as_bytes(), FileUnit::Millimeter).unwrap();
    assert_eq!(file.parts()[0].triangle_count(), 11);
    fault(file.solid(), FaultCode::OpenSurface);

    let bad = cube.replacen("vertex", "vortex", 1);
    let bad = fault(
        MeshFile::stl(bad.as_bytes(), FileUnit::Millimeter),
        FaultCode::BadFile,
    );
    assert_eq!(bad.in_file, Some(FilePlace::Line(4)));
    assert!(bad.reason.starts_with("line 4: "), "{bad}");
    fault(MeshFile::threemf(b"PK"), FaultCode::BadFile);
    fault(MeshFile::glb(b"glTF"), FaultCode::BadFile);
    fault(
        MeshFile::obj(b"v 0 0 0\n", FileUnit::Inch),
        FaultCode::EmptyFile,
    );
}

#[test]
fn a_drawing_file_gives_drawings_open_paths_and_what_it_left_out() {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="20mm" viewBox="0 0 80 40">
        <rect id="plate" width="80" height="40"/>
        <circle id="hole" cx="20" cy="20" r="10"/>
        <text x="5" y="5">M8</text>
    </svg>"##;
    let file = DrawingFile::svg(svg).unwrap();
    assert_eq!(file.scale_source(), ScaleSource::File);
    assert_eq!(file.skipped(), [("text".to_owned(), 1)]);
    let area = |d: bloodcad::Drawing| d.area().in_mm2();
    let hole = 25.0 * std::f64::consts::PI;
    assert!((area(file.drawing().unwrap()) - (800.0 - hole)).abs() < 1e-3);
    let found: Vec<_> = file
        .outlines()
        .iter()
        .map(|o| (o.name(), area(o.drawing().unwrap()).round()))
        .collect();
    assert_eq!(found, [("plate", 800.0), ("hole", 79.0)]);
    let plate = file.drawing().unwrap().extrude(mm(3.0)).unwrap();
    assert!(near(plate.bounds().size().x, 40.0));

    // half a circle and a loose line on two layers, without a unit
    let dxf = "0\nSECTION\n2\nENTITIES\n\
        0\nARC\n8\ncut\n10\n0\n20\n0\n40\n5\n50\n0\n51\n180\n\
        0\nLINE\n8\nfold\n10\n0\n20\n9\n11\n4\n21\n9\n0\nENDSEC\n0\nEOF\n";
    let file = DrawingFile::dxf(dxf.as_bytes(), &DxfOptions::default()).unwrap();
    assert_eq!(file.scale_source(), ScaleSource::Assumed);
    fault(file.drawing(), FaultCode::OpenOutline);
    let half = file.outlines()[0].open_paths()[0].close().unwrap();
    assert!((half.area().in_mm2() - 12.5 * std::f64::consts::PI).abs() < 1e-3);
    let options = DxfOptions {
        layer: Some("fold".into()),
        unit: Some(FileUnit::Inch),
    };
    let fold = DrawingFile::dxf(dxf.as_bytes(), &options).unwrap();
    assert_eq!(fold.scale_source(), ScaleSource::Caller);
    let path = &fold.outlines()[0].open_paths()[0];
    assert!(fold.outlines().len() == 1 && near(path.end().y, 228.6));

    // a web icon, whose holes come from the direction of its outlines
    let icon = DrawingFile::svg_path("M0 0h24v24h-24zM8 8v8h8v-8z", mm(0.5)).unwrap();
    assert!((area(icon.outlines()[0].drawing().unwrap()) - 128.0).abs() < 1e-9);
    // a unit below zero would turn it around
    let square = "M0 0h24v24h-24z";
    fault(
        DrawingFile::svg_path(square, mm(-0.5)),
        FaultCode::OutOfReach,
    );
    fault(DrawingFile::svg_in(svg, mm(-0.5)), FaultCode::OutOfReach);
    // what the numbers of a file do wrong has something that helps too
    fault(
        DrawingFile::svg_path("M0 0h9e9v24z", mm(1.0)),
        FaultCode::OutOfReach,
    );
    let flat = format!(r#"<svg><path transform="scale(0)" d="{square}"/></svg>"#);
    fault(
        DrawingFile::svg_in(flat.as_bytes(), mm(1.0)),
        FaultCode::Flattened,
    );
    let bad = fault(
        DrawingFile::svg(b"<svg>\n<rect\n</svg>"),
        FaultCode::BadFile,
    );
    assert_eq!(bad.in_file, Some(FilePlace::Line(2)));
}

#[test]
fn a_picture_gives_heights_or_says_why_not() {
    let png = |color, bytes: &[u8]| {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 2, 2);
        encoder.set_color(color);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(bytes).unwrap();
        writer.finish().unwrap();
        out
    };
    let gray = png(png::ColorType::Grayscale, &[0, 255, 51, 102]);
    let heights = HeightPicture::png(&gray, PictureChannel::Gray).unwrap();
    let rows: Vec<&[f64]> = heights.rows().collect();
    assert_eq!(rows, [[0.0, 1.0], [0.2, 0.4]]);
    let color = png(png::ColorType::Rgb, &[0, 0, 0, 9, 9, 9, 1, 2, 3, 0, 255, 0]);
    let bad = fault(
        HeightPicture::png(&color, PictureChannel::Gray),
        FaultCode::UnreadContent,
    );
    assert!(bad.reason.contains("column 0, row 1"), "{bad}");
    let green = HeightPicture::png(&color, PictureChannel::Green).unwrap();
    assert_eq!(green.rows().last().unwrap()[1], 1.0);
}

#[test]
fn colors_and_tags_follow_the_faces_through_joins_and_moves() {
    let base = block([20.0, 20.0, 5.0], [0.0, 0.0, 2.5]);
    let top = base.find_face(&faces().facing(Direction::Z)).unwrap();
    let base = base.painted().with_color(WHITE);
    let base = base.with_face_color(&top, RED).unwrap();
    let base = base.with_tag(&top, "grip").unwrap();
    assert_eq!(base.face_color(&top).unwrap(), Some(RED));
    assert_eq!(base.face_tags(&top).unwrap(), ["grip"]);

    let post = Solid::cylinder(mm(4.0), mm(12.0), Point3::ORIGIN).unwrap();
    // a little less than that of a circle
    let section = post.volume().in_mm3() / 12.0;
    let post = post.painted().with_color(Color::rgb(0, 0, 255));
    let both = base.join(&post).unwrap();
    let both = both.moved((mm(0.0), mm(0.0), mm(10.0))).unwrap();
    let solid = both.solid();
    let all = solid.topology().unwrap().faces();
    let area = |fits: &dyn Fn(&Face) -> bool| -> f64 {
        let own = all.iter().filter(|&f| fits(f));
        own.map(|f| f.area().in_mm2()).sum()
    };
    let left = 400.0 - section;
    assert!((area(&|f| both.face_color(f).unwrap() == Some(RED)) - left).abs() < 1e-3);
    assert!((area(&|f| both.face_tags(f).unwrap() == ["grip"]) - left).abs() < 1e-3);
    // what a color or a tag finds is good for the next step
    let rough = both.faces_tagged("grip").unwrap();
    assert_eq!(rough, both.faces_colored(RED).unwrap());
    let again = both.with_face_color(rough, WHITE).unwrap();
    fault(again.faces_colored(RED), FaultCode::NotFound);
    fault(both.faces_tagged("wall"), FaultCode::NotFound);
    // a face of the solid before the join
    fault(both.with_face_color(&top, WHITE), FaultCode::WrongSolid);
}

#[test]
fn parts_go_into_a_step_file_with_their_names_colors_places_and_hollows() {
    let bolt = Solid::cylinder(mm(2.0), mm(12.0), Point3::ORIGIN).unwrap();
    let case = block([20.0; 3], [0.0; 3]);
    let case = case.cut(&block([16.0; 3], [0.0; 3])).unwrap();
    let left = Move::turn(degrees(90.0), Direction::Y).then((mm(-30.0), mm(0.0), mm(0.0)));
    let right = Move::shift((mm(30.0), mm(0.0), mm(0.0)));
    let lid = StepAssembly::new("lid").unwrap();
    let lid = lid.with("plate", &block([20.0, 20.0, 2.0], [0.0; 3]));
    let whole = StepAssembly::new("Case with bolts").unwrap();
    let whole = whole.with("case", case.painted().with_color(RED)).unwrap();
    let whole = whole.with_copies("bolt", &bolt, [left, right]).unwrap();
    let whole = whole.with_group(lid.unwrap(), (mm(0.0), mm(0.0), mm(11.0)));
    let file = whole.unwrap().write().unwrap();
    // two boxes, a plate, and a bolt with an exact side between two circles
    assert_eq!(file.body_count(), 3);
    assert_eq!(file.face_count(), 12 + 6 + 3);
    let curved = (file.exact_curve_count(), file.faceted_curve_count());
    assert_eq!(curved, (1, 0));
    assert!(file.off() <= mm(1e-7) && !file.is_short());
    let text = file.text();
    for (word, count) in [
        ("=PRODUCT('Case with bolts'", 1),
        ("=PRODUCT('case'", 1),
        ("=PRODUCT('bolt'", 1),
        ("=PRODUCT('lid'", 1),
        ("=PRODUCT('plate'", 1),
        ("=BREP_WITH_VOIDS(", 1),
        ("=MANIFOLD_SOLID_BREP(", 2),
        ("=NEXT_ASSEMBLY_USAGE_OCCURRENCE(", 5),
    ] {
        assert_eq!(text.matches(word).count(), count, "{word}");
    }
    // alone, a part needs no assembly
    let alone = write_step("bolt", &bolt).unwrap().into_text();
    assert!(alone.contains("'bolt'") && !alone.contains("NEXT_ASSEMBLY"));
}

#[test]
fn a_part_goes_through_a_step_file_with_the_sizes_of_its_holes() {
    let hole = Solid::cylinder(mm(1.7), mm(30.0), (mm(0.0), mm(0.0), mm(-15.0))).unwrap();
    let plate = block([40.0, 20.0, 6.0], [0.0; 3]).cut(&hole).unwrap();
    let written = write_step("plate", &plate).unwrap();
    let curved = (written.exact_curve_count(), written.faceted_curve_count());
    assert_eq!((written.face_count(), curved), (7, (1, 0)));
    assert!(written.off() <= mm(1e-7));
    let file = StepFile::read(written.text().as_bytes()).unwrap();
    let listing = file.listing("plate.step");
    let told = "hole 3.4 wide and 6 deep, through, along z, from (0, 0, -3) to (0, 0, 3)";
    assert!(listing.contains(told), "{listing}");
    let back = file.body("plate").unwrap().solid().unwrap();
    let found = back.find_features(&features().holes().with_radius(mm(1.7)));
    assert_eq!(found.unwrap().len(), 1);
}

#[test]
fn a_step_file_refuses_a_place_that_changes_the_part_and_a_wall_without_thickness() {
    let cube = block([10.0; 3], [0.0; 3]);
    let empty = || StepAssembly::new("all").unwrap();
    let none = fault(empty().write(), FaultCode::File);
    assert!(none.subject.contains("all"), "{none}");
    let wide = Move::stretch(2.0, 1.0, 1.0, Point3::ORIGIN);
    let bent = fault(
        empty().with_copies("cube", &cube, [wide]),
        FaultCode::BadPlace,
    );
    assert_eq!(bent.subject, "place of cube");
    let mirrored = Move::mirror(Plane::ground());
    fault(empty().with_group(empty(), mirrored), FaultCode::BadPlace);
    fault(empty().with("two\nlines", &cube), FaultCode::BadName);
    // no thicker than the numbers of the file tell
    let foil = Move::stretch(1.0, 1e-8, 1.0, Point3::ORIGIN);
    let foil = cube.moved(foil).unwrap();
    let thin = fault(write_step("foil", &foil), FaultCode::BadMesh);
    let words = thin.to_string();
    assert_eq!(words.matches("near").count(), 1, "{words}");
    assert!(!words.contains("V3"), "{words}");
    let Some(FaultPlace::Space(at)) = thin.place else {
        panic!("{thin}")
    };
    assert!(near(at.y, 0.0) && at.x.in_mm().abs() <= 5.0, "{thin}");
}

/// A motor made up for this project, as Open CASCADE writes it
const MOTOR: &[u8] = include_bytes!("samples/motor.step");

#[test]
fn a_bought_motor_gives_its_sizes_and_a_cap_that_fits_it() {
    let file = StepFile::read(MOTOR).unwrap();
    assert_eq!(file.unit(), Some(mm(1.0)));
    let names: Vec<String> = file.bodies().map(|b| b.name().to_owned()).collect();
    assert_eq!(names, ["motor", "plug"]);
    let listing = file.listing("motor.step");
    let lines: Vec<&str> = listing.lines().take(5).collect();
    assert_eq!(
        lines,
        [
            "motor.step: 2 bodies. Lengths in mm, places as (x, y, z)",
            "whole: 48.3 x 42.3 x 60, from (-21.15, -21.15, 0) to (27.15, 21.15, 60)",
            "body 1 \"motor\": 42.3 x 42.3 x 60, from (-21.15, -21.15, 0) to (21.15, 21.15, 60), \
             about 71300 mm3",
            "  shaft 5 wide and 18 long, then 22 wide and 2 long, along z, from (0, 0, 60) to \
             (0, 0, 40), with a flat 2 from its middle toward +x from (0, 0, 45) to (0, 0, 60)",
            "  4 holes, each 2.5 wide and 4.5 deep, open toward +z, 31 x 31 apart around \
             (0, 0, 40): (-15.5, -15.5, 40), (-15.5, 15.5, 40), (15.5, -15.5, 40), (15.5, 15.5, 40)",
        ]
    );
    let plug = file.listing_of("motor.step", "plug").unwrap();
    assert!(
        plug.contains("6 x 16 x 10") && !plug.contains("shaft"),
        "{plug}"
    );

    let motor = file.body("motor").unwrap();
    assert!(motor.off().unwrap() < mm(1e-6));
    assert!(near(motor.span().unwrap().size().z, 60.0));
    let motor = motor.solid().unwrap();
    // its holes keep the exact size, so a model finds them by it
    let holes = motor.find_features(&features().holes().with_radius(mm(1.25)));
    assert_eq!(holes.unwrap().len(), 4);
    let every = file.solids().unwrap();
    assert_eq!(every.len(), 2);
    assert!(near(every[1].bounds().low().x, 21.15));
}

#[test]
fn bodies_come_back_from_a_step_file_at_their_places_with_their_colors() {
    let bolt = Solid::cylinder(mm(2.0), mm(12.0), Point3::ORIGIN).unwrap();
    let turned = Move::turn(degrees(90.0), Direction::Y).then((mm(-30.0), mm(0.0), mm(0.0)));
    let written = StepAssembly::new("pair")
        .and_then(|s| s.with_copies("bolt", bolt.painted().with_color(RED), [Move::NONE, turned]))
        .and_then(|s| s.with("Bolt box", &block([20.0; 3], [0.0, 0.0, 40.0])))
        .and_then(|s| s.write())
        .unwrap();
    let file = StepFile::read(written.text().as_bytes()).unwrap();
    let read = file.body("bolt").unwrap();
    assert_eq!(read.painted().unwrap().color(), Some(RED));
    assert_eq!(read.places().len(), 2);
    let [first, second] = &read.placed().unwrap()[..] else {
        panic!("{:?}", read.places())
    };
    assert_eq!(first.volume(), read.solid().unwrap().volume());
    // the file has the exact side, and each solid its own facets under it, 0.01 mm deep at most
    assert!((first.volume().in_mm3() - bolt.volume().in_mm3()).abs() < 1.5);
    let b = second.bounds();
    assert!(near(b.low().x, -30.0) && near(b.high().x, -18.0));
    assert!((1.98..=2.0 + 1e-9).contains(&b.high().z.in_mm()));
    assert_eq!(file.solids().unwrap().len(), 3);
    // by its number and by a part of its name
    assert_eq!(file.body("2").unwrap().name(), "Bolt box");
    assert_eq!(file.body("OX").unwrap().name(), "Bolt box");
    let two = fault(file.body("b"), FaultCode::Several);
    assert!(two.reason.contains("1 \"bolt\", 2 \"Bolt box\""), "{two}");
    let none = fault(file.listing_of("pair.step", "nut"), FaultCode::NotFound);
    assert!(none.reason.contains("\"nut\""), "{none}");
}

#[test]
fn a_body_that_cannot_be_read_says_why_and_does_not_stop_the_others() {
    let text = String::from_utf8(MOTOR.to_vec()).unwrap();
    let cut = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        StepFile::read(text.replacen(from, to, 1).as_bytes())
    };
    // the first body has an unknown face now
    let odd = cut("CYLINDRICAL_SURFACE", "OFFSET_SURFACE").unwrap();
    assert_eq!(odd.bodies().len(), 2);
    let unread = fault(odd.body("motor").unwrap().solid(), FaultCode::UnreadContent);
    assert_eq!(unread.subject, "body motor of the STEP file");
    assert!(odd.body("motor").unwrap().span().is_some());
    assert!(odd.body("plug").unwrap().solid().is_ok());
    fault(odd.solids(), FaultCode::UnreadContent);
    assert!(
        odd.listing("motor.step")
            .contains("NOT READ: body 1 \"motor\"")
    );

    let damaged = fault(cut("ISO-10303-21;", "SOLID;"), FaultCode::BadFile);
    assert_eq!(damaged.subject, "STEP file");
    fault(StepFile::read(&MOTOR[..40_000]), FaultCode::BadFile);
}
