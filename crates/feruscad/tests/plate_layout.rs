//! Where parts lie on the plates: off the margins of the bed, and the same parts to OrcaSlicer after a
//! new layout

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use feruscad::{
    Answer, Basis, BedEdges, BedMargin, Brim, Design, Exceptions, Export, Fault, FaultCode,
    LayoutPolicy, Part, Point3, Printer, Solid, Subject, Verdict, Verified, mm,
};
use feruscad_check::{Limits, read_file};
use serde_json::Value;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use LayoutPolicy::{Preserve, Regenerate, RepackKeepingIdentity};

/// A flat square part around the origin
fn square(name: &str, side: f64) -> Part {
    let up = Point3::new(mm(0.0), mm(0.0), mm(2.0));
    let solid = Solid::block(mm(side), mm(side), mm(4.0), up).unwrap();
    Part::new(name, &solid).unwrap()
}

/// The parts in a row in the finished object, so that none is in another one
fn design(printer: &Printer, parts: Vec<Part>) -> Design {
    let place = |(i, part): (usize, Part)| {
        let at = Point3::new(mm(300.0 * i as f64), mm(0.0), mm(0.0));
        part.with_place(at).unwrap()
    };
    let parts = parts.into_iter().enumerate().map(place).collect();
    Design::new(printer, parts, vec![], vec![]).unwrap()
}

fn verified(printer: &Printer, parts: Vec<Part>) -> Verified {
    let design = design(printer, parts);
    design
        .verify(&Exceptions::none())
        .unwrap_or_else(|refused| panic!("{refused}"))
}

fn three(printer: &Printer, first: f64) -> Verified {
    let parts = vec![
        square("one", first),
        square("two", 112.0),
        square("three", 112.0),
    ];
    verified(printer, parts)
}

fn margin(by: f64) -> Printer {
    let margin = BedMargin::uniform(mm(by)).unwrap();
    Printer::unmeasured().with_bed_margin(margin).unwrap()
}

fn json(folder: &Path, file: &str) -> Value {
    serde_json::from_str(&fs::read_to_string(folder.join(file)).unwrap()).unwrap()
}

/// The id of each part in the order file, with its plate
fn listed(folder: &Path) -> Vec<(String, u64)> {
    let order = json(folder, "part-order.json");
    let parts = order["parts"].as_array().unwrap().iter();
    let known = parts.map(|p| {
        let id = p["id"].as_str().unwrap().to_owned();
        (id, p["plate"].as_u64().unwrap())
    });
    known.collect()
}

fn ids(folder: &Path) -> Vec<String> {
    listed(folder).into_iter().map(|(id, _)| id).collect()
}

/// The files of an archive by their names
fn unzipped(bytes: &[u8]) -> Vec<(String, String)> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let read = |i| {
        let mut file = zip.by_index(i).unwrap();
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        (file.name().unwrap().to_string(), text)
    };
    (0..4).map(read).collect()
}

const CONFIG: &str = "Metadata/model_settings.config";

fn config(file: &Path) -> String {
    let files = unzipped(&fs::read(file).unwrap());
    files
        .into_iter()
        .find(|(name, _)| name == CONFIG)
        .unwrap()
        .1
}

/// The lines of the settings of an object in a slicer file, without its number
fn object(config: &str, id: &str) -> String {
    let name = format!("\n  <metadata key=\"name\" value=\"{id}\"/>\n");
    let own = config.split("<object id=").find(|o| o.contains(&name));
    let own = own.unwrap_or_else(|| panic!("no object {id} in {config}"));
    own.split("</object>").next().unwrap().to_owned()
}

/// The names of the objects in the order of the file
fn objects(config: &str) -> Vec<String> {
    let mark = "\n  <metadata key=\"name\" value=\"";
    let names = config.split(" <object id=").skip(1).map(|own| {
        let start = own.find(mark).unwrap() + mark.len();
        own[start..].split('"').next().unwrap().to_owned()
    });
    names.collect()
}

/// Does what OrcaSlicer does when somebody sets something for an object and saves the project
fn tune(file: &Path, change: impl Fn(String) -> String) -> Vec<u8> {
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in unzipped(&fs::read(file).unwrap()) {
        out.start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        let text = if name == CONFIG { change(text) } else { text };
        out.write_all(text.as_bytes()).unwrap();
    }
    let bytes = out.finish().unwrap().into_inner();
    fs::write(file, &bytes).unwrap();
    bytes
}

/// Adds a line behind the name of an object
fn set(config: &str, id: &str, lines: &str) -> String {
    let name = format!("\n  <metadata key=\"name\" value=\"{id}\"/>\n");
    assert_eq!(config.matches(&name).count(), 1);
    config.replace(&name, &format!("{name}{lines}"))
}

fn setting(key: &str, value: &str) -> String {
    format!("  <metadata key=\"{key}\" value=\"{value}\"/>\n")
}

/// The box of each part on its plate, by its name, where the corner of the bed is at zero
fn on_plate(folder: &Path, plate: usize) -> Vec<(String, [f64; 4])> {
    let file = folder.join(format!("plate-{plate}.3mf"));
    let all = read_file(&file, &Limits::USUAL).unwrap();
    let boxes = all.iter().map(|m| {
        let b = m.mesh.report().bounds;
        (m.name.clone(), [b.low.x, b.low.y, b.high.x, b.high.y])
    });
    boxes.collect()
}

fn bed_answer(printer: &Printer, x: f64) -> Answer {
    // the left side of the part is at x
    let part = square("a", 20.0);
    let part = part.with_spot(1, (mm(x + 10.0), mm(0.0))).unwrap();
    let design = design(printer, vec![part]);
    let report = match design.verify(&Exceptions::none()) {
        Ok(good) => good.report().clone(),
        Err(refused) => refused.report.clone(),
    };
    let mut all = report.answers.iter();
    all.find(|a| a.subject == Subject::Bed).unwrap().clone()
}

#[test]
fn a_part_that_reaches_into_a_margin_fails_by_how_far_it_does() {
    let p = margin(15.0);
    let told = bed_answer(&p, -120.0);
    assert_eq!(told.verdict, Verdict::Fails(Basis::Bounded));
    let by = told.measured.unwrap();
    assert!((by.value - mm(7.0).in_mm()).abs() < 1e-9, "{by:?}");
    assert!(
        told.text
            .starts_with("into the margin of 15 mm along the left edge of the bed"),
        "{}",
        told.text
    );
    assert_eq!(
        bed_answer(&p, -113.0).verdict,
        Verdict::Holds(Basis::Bounded)
    );
    assert_eq!(
        bed_answer(&Printer::unmeasured(), -120.0).verdict,
        Verdict::Holds(Basis::Bounded)
    );
    // beyond the edge itself it says so
    let over = bed_answer(&p, -130.0);
    assert!(over.text.starts_with("over the edge"), "{}", over.text);
}

#[test]
fn the_files_have_every_part_inside_of_the_margins() {
    let edges = BedEdges {
        left: mm(20.0),
        right: mm(10.0),
        front: mm(25.0),
        back: mm(10.0),
    };
    let uneven = Printer::unmeasured();
    let uneven = uneven.with_bed_margin(BedMargin::edges(edges).unwrap());
    for (printer, room) in [
        (margin(15.0), [15.0, 15.0, 241.0, 241.0]),
        (uneven.unwrap(), [20.0, 25.0, 246.0, 246.0]),
    ] {
        let folder = TempDir::new().unwrap();
        let brim = square("one", 90.0).with_brim(Brim::Width(mm(6.0))).unwrap();
        let mut parts = vec![brim];
        parts.extend(["two", "three", "four", "five"].map(|name| square(name, 100.0)));
        verified(&printer, parts).export(folder.path()).unwrap();
        let plates = listed(folder.path()).last().unwrap().1 as usize;
        let mut count = 0;
        for plate in 1..=plates {
            for (name, b) in on_plate(folder.path(), plate) {
                let more = if name == "one" { 6.0 } else { 0.0 } - 1e-4;
                assert!(
                    b[0] - more >= room[0] && b[1] - more >= room[1],
                    "{name} {b:?}"
                );
                assert!(
                    b[2] + more <= room[2] && b[3] + more <= room[3],
                    "{name} {b:?}"
                );
                count += 1;
            }
        }
        assert_eq!(count, 5);
    }
}

fn refusal(made: Result<Export, Fault>) -> Fault {
    match made {
        Ok(done) => panic!("it was written: {:?}", done.saved),
        Err(fault) => fault,
    }
}

#[test]
fn a_new_margin_is_refused_or_packs_again_with_every_part_in_its_place_of_the_list() {
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    let wide = three(&Printer::unmeasured(), 112.0);
    wide.export(out).unwrap();
    let names = ["one", "two", "three"];
    assert_eq!(listed(out), names.map(|id| (id.to_owned(), 1)));
    let first = fs::read(out.join("part-order.json")).unwrap();

    // two of them and 5 mm between are 229 mm, and the margins leave 226
    let close = three(&margin(15.0), 112.0);
    for made in [close.export(out), close.export_with(out, Preserve)] {
        let refused = refusal(made);
        assert_eq!(refused.code, FaultCode::OrderChanged);
        assert!(refused.hints[0].contains("export anew"), "{refused:?}");
        assert!(refused.hints[1].contains("layout repack"), "{refused:?}");
    }
    assert_eq!(fs::read(out.join("part-order.json")).unwrap(), first);

    let made = close.export_with(out, RepackKeepingIdentity).unwrap();
    assert_eq!(made.layout, RepackKeepingIdentity);
    let plates: Vec<_> = (1..).zip(names).map(|(n, id)| (id.to_owned(), n)).collect();
    assert_eq!(listed(out), plates);
    for (plate, name) in (1..).zip(names) {
        let there = on_plate(out, plate);
        assert_eq!(there.len(), 1);
        assert_eq!(there[0].0, name);
        assert!(there[0].1[0] >= 15.0 && there[0].1[3] <= 241.0);
    }
    assert_eq!(objects(&config(&out.join("design.3mf"))), names);

    // the report and the export both tell which parts went where
    let moved: Vec<_> = made
        .moved
        .iter()
        .map(|m| (m.part.as_str(), m.slot, m.from.plate, m.to.plate))
        .collect();
    assert_eq!(
        moved,
        [("one", 1, 1, 1), ("two", 2, 1, 2), ("three", 3, 1, 3)]
    );
    let told = json(out, "report.json");
    let told = told["moved"].as_array().unwrap();
    assert_eq!(told.len(), 3);
    assert_eq!(
        (&told[2]["id"], &told[2]["slot"]),
        (&"three".into(), &3.into())
    );
    assert_eq!(told[2]["from"]["plate"], 1);
    assert_eq!(told[2]["to"]["plate"], 3);
    assert_eq!(told[2]["to"]["spot_mm"], serde_json::json!([0.0, 0.0]));

    // from here on the plain export goes on with the new places
    let again = close.export(out).unwrap();
    assert!(again.moved.is_empty());
    assert_eq!(again.saved.written, ["report.json"]);
    assert_eq!(json(out, "report.json").get("moved"), None);
    // and back on one plate, where the files of the others go away
    let back = wide.export_with(out, RepackKeepingIdentity).unwrap();
    assert_eq!(listed(out), names.map(|id| (id.to_owned(), 1)));
    let gone = &back.saved.removed;
    for file in ["plate-2.3mf", "plate-3.3mf", "pictures/plate-2.png"] {
        assert!(gone.iter().any(|own| own == file), "{gone:?}");
        assert!(!out.join(file).exists());
    }
}

#[test]
fn a_part_that_grows_keeps_the_places_of_the_others_or_all_are_packed_again() {
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    let usual = Printer::unmeasured();
    three(&usual, 60.0).export(out).unwrap();
    let before = json(out, "part-order.json");
    // it still has room where it was, so nobody moves
    let made = three(&usual, 55.0).export(out).unwrap();
    assert!(made.moved.is_empty(), "{:?}", made.moved);
    assert_eq!(json(out, "part-order.json"), before);
    // now it needs a plate of its own
    let large = three(&usual, 240.0);
    assert_eq!(refusal(large.export(out)).code, FaultCode::OrderChanged);
    let made = large.export_with(out, RepackKeepingIdentity).unwrap();
    let wanted = [("one", 1), ("two", 2), ("three", 2)];
    assert_eq!(
        listed(out),
        wanted.map(|(id, plate)| (id.to_owned(), plate))
    );
    assert_eq!(made.moved.len(), 3);
}

#[test]
fn settings_of_single_parts_stay_with_them_when_the_layout_changes() {
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    let project = out.join("design.3mf");
    let wide = three(&Printer::unmeasured(), 112.0);
    wide.export(out).unwrap();
    let mine = tune(&project, |config| {
        let lines = setting("wall_loops", "5") + &setting("sparse_infill_density", "40%");
        let config = set(&config, "one", &lines);
        let lines = setting("brim_type", "outer_only") + &setting("wall_loops", "2");
        let config = set(&config, "three", &lines);
        // what the slicer notes for itself says nothing about the new file
        let part = "subtype=\"normal_part\">\n";
        config.replacen(
            part,
            &format!(
                "{part}   <metadata key=\"matrix\" value=\"1 0 0\"/>\n   <metadata key=\"source_file\" value=\"old.3mf\"/>\n   <metadata key=\"speed_note\" value=\"a &lt; b&#10;c\"/>\n"
            ),
            1,
        )
    });

    // the plain export never replaces it, and tells how to go on
    let close = three(&margin(15.0), 112.0);
    let same = refusal(wide.export(out));
    assert_eq!(same.code, FaultCode::NotOurs);
    assert!(
        same.hints.iter().any(|h| h.contains("layout repack")),
        "{same:?}"
    );
    assert_eq!(fs::read(&project).unwrap(), mine);

    let made = close.export_with(out, RepackKeepingIdentity).unwrap();
    let check = || {
        let all = config(&project);
        assert_eq!(objects(&all), ["one", "two", "three"]);
        let [one, two, three] = ["one", "two", "three"].map(|id| object(&all, id));
        assert!(one.contains(&setting("wall_loops", "5")), "{one}");
        assert!(one.contains(&setting("sparse_infill_density", "40%")));
        assert!(
            one.contains("key=\"speed_note\" value=\"a &lt; b&#10;c\""),
            "{one}"
        );
        assert!(!one.contains("source_file") && !one.contains("matrix"));
        assert!(
            !two.contains("wall_loops") && !two.contains("brim"),
            "{two}"
        );
        assert!(three.contains(&setting("wall_loops", "2")), "{three}");
        assert!(three.contains(&setting("brim_type", "outer_only")));
    };
    check();
    // every plate has them too
    let last = config(&out.join("plate-3.3mf"));
    assert!(object(&last, "three").contains(&setting("wall_loops", "2")));
    let order = json(out, "part-order.json");
    assert_eq!(order["parts"][0]["settings"]["wall_loops"], "5");
    assert_eq!(order["parts"][1].get("settings"), None);

    // the project of the person is still there, as it was
    let copies: Vec<_> = fs::read_dir(out)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with("design-tuned-"))
        .collect();
    assert_eq!(copies.len(), 1);
    assert_eq!(fs::read(out.join(&copies[0])).unwrap(), mine);
    assert!(
        made.notes.iter().any(|n| n.contains(&copies[0])),
        "{:?}",
        made.notes
    );

    // later exports still know the settings, without a word about the copy
    let again = close.export(out).unwrap();
    assert_eq!(again.saved.leftover, [""; 0]);
    check();
    wide.export_with(out, RepackKeepingIdentity).unwrap();
    check();

    // a fresh start forgets them, and takes no copy away
    wide.export_with(out, Regenerate).unwrap();
    assert!(!config(&project).contains("wall_loops"));
    assert_eq!(fs::read(out.join(&copies[0])).unwrap(), mine);
}

#[test]
fn a_tuned_project_is_protected_when_its_part_order_is_missing() {
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    let project = out.join("design.3mf");
    let manifest = out.join(".print-files.json");
    let design = verified(&Printer::unmeasured(), vec![square("a", 50.0)]);
    design.export(out).unwrap();
    let mine = tune(&project, |config| {
        set(&config, "a", &setting("wall_loops", "4"))
    });
    let recorded = fs::read(&manifest).unwrap();
    for name in ["part-order.json", "parts.json"] {
        fs::remove_file(out.join(name)).unwrap();
    }

    for layout in [RepackKeepingIdentity, Preserve, Regenerate] {
        let refused = refusal(design.export_with(out, layout));
        assert_eq!(refused.code, FaultCode::NotOurs);
        assert_eq!(refused.subject, project.display().to_string());
        assert!(refused.hints.iter().all(|h| !h.contains("layout repack")));
        assert_eq!(fs::read(&project).unwrap(), mine);
        assert_eq!(fs::read(&manifest).unwrap(), recorded);
    }
}

#[test]
fn what_the_design_asks_for_wins_over_the_slicer_and_what_cannot_come_along_is_told() {
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    let usual = Printer::unmeasured();
    let brimmed = |wide: f64| square("a", 50.0).with_brim(Brim::Width(mm(wide))).unwrap();
    let parts = |first: Part| vec![first, square("b", 50.0)];
    verified(&usual, parts(brimmed(4.0))).export(out).unwrap();
    tune(&out.join("design.3mf"), |config| {
        let config = set(&config, "b", &setting("extruder", "3"));
        let other = " <object id=\"90\">\n  <metadata key=\"name\" value=\"mine\"/>\n </object>\n";
        let modifier = "  <part id=\"91\" subtype=\"modifier_part\">\n   <metadata key=\"name\" value=\"denser\"/>\n  </part>\n </object>\n";
        let config = config.replacen(" </object>\n", modifier, 1);
        config.replace("</config>", &format!("{other}</config>"))
    });
    let next = verified(&usual, parts(brimmed(7.0)));
    let made = next.export_with(out, RepackKeepingIdentity).unwrap();
    let a = object(&config(&out.join("design.3mf")), "a");
    assert!(
        a.contains(&setting("brim_width", "7")) && !a.contains("\"4\""),
        "{a}"
    );
    for wanted in ["\"mine\"", "\"denser\" is a modifier", "filament 3"] {
        assert!(
            made.notes.iter().any(|n| n.contains(wanted)),
            "{:?}",
            made.notes
        );
    }

    // a brim that only the design wanted goes with the wish
    tune(&out.join("design.3mf"), |config| {
        set(&config, "a", &setting("wall_loops", "4"))
    });
    let plain = verified(&usual, parts(square("a", 50.0)));
    plain.export_with(out, RepackKeepingIdentity).unwrap();
    let a = object(&config(&out.join("design.3mf")), "a");
    assert!(
        !a.contains("brim") && a.contains(&setting("wall_loops", "4")),
        "{a}"
    );
}

#[test]
fn a_file_that_is_no_project_is_never_replaced_by_a_new_layout() {
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    let wide = three(&Printer::unmeasured(), 112.0);
    wide.export(out).unwrap();
    fs::write(out.join("design.3mf"), "mine").unwrap();
    let refused = refusal(wide.export_with(out, RepackKeepingIdentity));
    assert_eq!(refused.code, FaultCode::NotOurs);
    assert_eq!(fs::read(out.join("design.3mf")).unwrap(), b"mine");
    // neither is any other file that somebody changed
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    wide.export(out).unwrap();
    fs::write(out.join("plate-1.3mf"), "mine").unwrap();
    let close = three(&margin(15.0), 112.0);
    let refused = refusal(close.export_with(out, RepackKeepingIdentity));
    assert_eq!(refused.code, FaultCode::NotOurs);
    assert_eq!(ids(out), ["one", "two", "three"]);
}

#[test]
fn a_new_order_in_the_design_changes_no_place_in_the_list() {
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    let usual = Printer::unmeasured();
    let made = |names: &[&str]| {
        let parts = names.iter().map(|name| square(name, 40.0)).collect();
        verified(&usual, parts)
    };
    made(&["a", "b", "c"]).export(out).unwrap();
    let swapped = made(&["c", "a", "d", "b"]);
    assert_eq!(refusal(swapped.export(out)).code, FaultCode::OrderChanged);
    swapped.export_with(out, RepackKeepingIdentity).unwrap();
    assert_eq!(ids(out), ["a", "b", "c", "d"]);
    assert_eq!(
        objects(&config(&out.join("design.3mf"))),
        ["a", "b", "c", "d"]
    );
    // the plain export knows from then on that the design has another order
    let again = swapped.export(out).unwrap();
    assert!(again.moved.is_empty());
    assert_eq!(ids(out), ["a", "b", "c", "d"]);

    // no part gets the place of one that is gone
    let refused = refusal(made(&["a", "c", "d"]).export_with(out, RepackKeepingIdentity));
    assert_eq!(refused.code, FaultCode::OrderChanged);
    assert!(refused.hints.iter().all(|h| !h.contains("layout repack")));
    // the last one may go and come back
    made(&["c", "a", "b"])
        .export_with(out, RepackKeepingIdentity)
        .unwrap();
    assert_eq!(ids(out), ["a", "b", "c", "d"]);
    swapped.export(out).unwrap();
    assert_eq!(ids(out), ["a", "b", "c", "d"]);
}

#[test]
fn a_fresh_layout_takes_the_files_of_parts_that_are_gone_away() {
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    let usual = Printer::unmeasured();
    three(&usual, 112.0).export(out).unwrap();
    let two = || verified(&usual, vec![square("three", 112.0), square("one", 112.0)]);
    let old = out.join("parts/two.stl");
    assert_eq!(refusal(two().export(out)).code, FaultCode::OrderChanged);
    assert!(old.exists());
    let made = two().export_with(out, Regenerate).unwrap();
    assert_eq!((made.layout, made.moved.len()), (Regenerate, 0));
    assert!(!old.exists());
    assert!(made.saved.removed.contains(&"parts/two.stl".to_owned()));
    assert_eq!(ids(out), ["three", "one"]);

    // the old name does the same
    let folder = TempDir::new().unwrap();
    let anew = folder.path();
    three(&usual, 112.0).export(anew).unwrap();
    two().export_anew(anew).unwrap();
    let all = |folder: &Path| -> BTreeMap<String, Vec<u8>> {
        let files = ["design.3mf", "part-order.json", "parts.json", "report.json"];
        let read = |name: &str| (name.to_owned(), fs::read(folder.join(name)).unwrap());
        files.into_iter().map(read).collect()
    };
    assert!(all(out) == all(anew));
}

#[test]
fn every_policy_does_the_same_in_an_empty_folder() {
    let on_one = three(&margin(5.0), 60.0);
    // the small ones share the first plate, so the files list them in another order than the design
    let sides = [("a", 100.0), ("b", 200.0), ("c", 100.0)];
    let parts = sides.map(|(name, side)| square(name, side)).to_vec();
    let on_two = verified(&Printer::unmeasured(), parts);
    let places = [("a", 1), ("c", 1), ("b", 2)];
    for (v, wanted) in [
        (on_one, [("one", 1), ("two", 1), ("three", 1)]),
        (on_two, places),
    ] {
        let made = LayoutPolicy::ALL.map(|policy| {
            let folder = TempDir::new().unwrap();
            let ready = v.ready_export_with(folder.path(), policy).unwrap();
            assert!(ready.moved().is_empty());
            let files: Vec<_> = ready.files().to_vec();
            ready.write().unwrap();
            let wanted = wanted.map(|(id, plate)| (id.to_owned(), plate));
            assert_eq!(listed(folder.path()), wanted, "{policy}");
            let order = json(folder.path(), "part-order.json");
            assert_eq!(order.get("is_repacked"), None, "{policy}");
            files
        });
        assert!(made[0] == made[1] && made[1] == made[2]);
        assert!(made[0] == v.files().unwrap());
    }
}

#[test]
fn an_order_file_has_only_settings_that_somebody_can_choose() {
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    let wide = three(&Printer::unmeasured(), 60.0);
    wide.export(out).unwrap();
    let path = out.join("part-order.json");
    let before = json(out, "part-order.json");
    // each of these would be twice in the project, or is about an older file
    for key in ["name", "extruder", "matrix", "module", "source_file"] {
        for field in ["settings", "body_settings"] {
            let mut order = before.clone();
            let own = serde_json::json!({ key: "2" });
            order["parts"][0][field] = match field {
                "settings" => own,
                _ => serde_json::json!({ "one": own }),
            };
            fs::write(&path, order.to_string()).unwrap();
            let refused = refusal(wide.export(out));
            assert_eq!(refused.code, FaultCode::NotOurs);
            let is_told = refused.reason.starts_with("it is not a list of parts");
            assert!(is_told, "{key} in {field}: {refused}");
        }
    }
}

#[test]
fn the_first_of_two_bodies_with_one_name_counts_and_the_other_is_told() {
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    let usual = Printer::unmeasured();
    three(&usual, 60.0).export(out).unwrap();
    let twin = |loops: &str| {
        let own = setting("wall_loops", loops);
        format!(
            "  <part id=\"90\" subtype=\"normal_part\">\n   <metadata key=\"name\" value=\"one\"/>\n{own}  </part>\n"
        )
    };
    tune(&out.join("design.3mf"), |config| {
        let own = "  <part id=";
        let twins = twin("5") + &twin("9");
        config.replacen(own, &format!("{twins}{own}"), 1)
    });
    let made = three(&margin(5.0), 60.0)
        .export_with(out, RepackKeepingIdentity)
        .unwrap();
    let order = json(out, "part-order.json");
    let own = &order["parts"][0]["body_settings"]["one"]["wall_loops"];
    assert_eq!(own, "5", "{order}");
    let told = "part one, body one is there more than once, and the first one counted";
    let count = made.notes.iter().filter(|n| n.contains(told)).count();
    assert_eq!(count, 2, "{:?}", made.notes);
}

#[test]
fn a_report_has_a_number_for_every_value_of_the_printer_and_says_what_was_assumed() {
    let folder = TempDir::new().unwrap();
    let out = folder.path();
    let values = |printer: &Printer| {
        let v = verified(printer, vec![square("a", 40.0)]);
        v.export_with(out, Regenerate).unwrap();
        let report = json(out, "report.json");
        let all = report["printer"]["values"].as_array().unwrap().clone();
        for own in &all {
            let fields: Vec<&str> = own
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            let unit = if own["name"] == "max_overhang_deg" {
                "deg"
            } else {
                "mm"
            };
            assert!(own[unit].is_number(), "{own}");
            assert_eq!(fields.len(), 3, "{own}");
        }
        move |name: &str| {
            let own = all.iter().find(|own| own["name"] == name).unwrap();
            (own["mm"].as_f64(), own["from"].as_str().unwrap().to_owned())
        }
    };
    let usual = Printer::unmeasured();
    let told = values(&usual);
    assert_eq!(told("max_bridge_mm"), (Some(20.0), "default".into()));
    let told = values(&usual.with_max_bridge(mm(12.0)).unwrap());
    assert_eq!(told("max_bridge_mm"), (Some(12.0), "profile".into()));
}
