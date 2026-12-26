//! Many holes in one step, rough masses of full parts, and what an export changed since the last one

use std::f64::consts::PI;
use std::fs;
use std::path::Path;

use feruscad::{
    Body, Color, Design, DesignDelta, Drawing, Exceptions, Export, Fault, FaultCode, FaultPlace,
    Filament, Loop, Part, Plastic, Point3, Printer, ReportFile, Solid, Verified, diff_reports, mm,
};
use sha2::{Digest, Sha256};
use tempfile::tempdir;

fn plate(width: f64, height: f64) -> Drawing {
    Loop::rectangle(mm(width), mm(height)).unwrap().drawing()
}

fn at(drawing: &Drawing, x: f64, y: f64) -> Drawing {
    drawing.moved((mm(x), mm(y))).unwrap()
}

fn disc(radius: f64, x: f64, y: f64) -> Drawing {
    at(&Loop::circle(mm(radius)).unwrap().drawing(), x, y)
}

fn hexagon(across: f64, x: f64, y: f64) -> Drawing {
    at(&Loop::regular(6, mm(across)).unwrap().drawing(), x, y)
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[test]
fn round_and_straight_holes_leave_the_outline_less_their_area() {
    // round corners make it a drawing that is no single loop any more
    let outer = plate(60.0, 30.0).rounded(mm(4.0)).unwrap();
    let holes = [
        disc(2.0, -20.0, 5.0),
        disc(2.0, 20.0, 5.0),
        hexagon(5.5, 0.0, 0.0),
        at(&plate(12.0, 3.0), 0.0, -9.0),
    ];
    let made = outer.with_holes(&holes).unwrap();
    let taken: f64 = holes.iter().map(|hole| hole.area().in_mm2()).sum();
    let hexagon = 5.5 * 5.5 * 3.0_f64.sqrt() / 2.0;
    assert_near(taken, 8.0 * PI + hexagon + 36.0, 1e-9);
    assert_near(made.area().in_mm2(), outer.area().in_mm2() - taken, 1e-9);
    assert_eq!(
        (made.area_count(), made.bounds()),
        (1, outer.bounds()),
        "the outline stays"
    );

    let full = outer.extrude(mm(4.0)).unwrap().volume().in_mm3();
    let drills = holes.iter().map(|hole| hole.extrude(mm(4.0)).unwrap());
    let drilled: f64 = drills.map(|own| own.volume().in_mm3()).sum();
    let solid = made.extrude(mm(4.0)).unwrap();
    assert_near(solid.volume().in_mm3(), full - drilled, 1e-6);
    let part = Part::new("plate", &solid).unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    design.verify(&Exceptions::none()).unwrap();
}

#[test]
fn it_is_what_one_cut_after_the_other_leaves() {
    let outer = plate(50.0, 20.0);
    let holes: Vec<Drawing> = (0..8)
        .map(|i| disc(2.0, 5.5 * f64::from(i) - 19.25, 0.0))
        .collect();
    let mut cut = outer.clone();
    for hole in &holes {
        cut = cut.cut(hole).unwrap();
    }
    let made = outer.with_holes(&holes).unwrap();
    assert_near(made.area().in_mm2(), cut.area().in_mm2(), 1e-9);
    // nothing of either lies outside of the other one
    for (one, other) in [(&made, &cut), (&cut, &made)] {
        assert_eq!(code(one.cut(other)), FaultCode::NothingLeft);
    }
    assert_eq!(outer.with_holes(&[]).unwrap(), outer);
}

#[test]
fn holes_go_into_each_area_and_beside_the_holes_that_are_there() {
    let two = plate(20.0, 20.0)
        .join(&at(&plate(20.0, 20.0), 30.0, 0.0))
        .unwrap();
    let first = two.with_holes(&[disc(3.0, 0.0, 0.0)]).unwrap();
    // one drawing with several areas makes as many holes
    let pair = disc(1.0, 7.0, 7.0).join(&disc(1.0, 33.0, 0.0)).unwrap();
    let made = first.with_holes(&[pair]).unwrap();
    assert_eq!(made.area_count(), 2);
    assert_near(made.area().in_mm2(), 800.0 - 11.0 * PI, 1e-9);
}

fn code(made: Result<Drawing, Fault>) -> FaultCode {
    made.unwrap_err().code
}

#[test]
fn holes_that_a_cut_would_take_without_a_word_are_refused() {
    let outer = plate(40.0, 20.0);
    let holed = outer.with_holes(&[disc(3.0, 0.0, 0.0)]).unwrap();
    let meets = FaultCode::CrossesItself;
    let stray = FaultCode::StrayHole;
    for (what, drawing, holes, wanted) in [
        ("over an edge", &outer, vec![disc(3.0, 19.0, 0.0)], meets),
        ("touches an edge", &outer, vec![disc(3.0, 17.0, 0.0)], meets),
        (
            "beside the plate",
            &outer,
            vec![disc(3.0, 40.0, 0.0)],
            stray,
        ),
        (
            "around the plate",
            &outer,
            vec![disc(50.0, 0.0, 0.0)],
            stray,
        ),
        ("the plate itself", &outer, vec![outer.clone()], meets),
        (
            "two that overlap",
            &outer,
            vec![disc(3.0, 0.0, 0.0), disc(3.0, 5.0, 0.0)],
            meets,
        ),
        (
            "two that touch",
            &outer,
            vec![disc(3.0, 0.0, 0.0), disc(3.0, 6.0, 0.0)],
            meets,
        ),
        (
            "one inside another",
            &outer,
            vec![disc(3.0, 0.0, 0.0), disc(1.0, 0.0, 0.0)],
            stray,
        ),
        (
            "the same one twice",
            &outer,
            vec![disc(3.0, 0.0, 0.0), disc(3.0, 0.0, 0.0)],
            meets,
        ),
        ("in a hole", &holed, vec![disc(1.0, 0.0, 0.0)], stray),
        ("around a hole", &holed, vec![disc(5.0, 0.0, 0.0)], stray),
        ("into a hole", &holed, vec![disc(1.0, 3.0, 0.0)], meets),
    ] {
        let refused = drawing.with_holes(&holes).expect_err(what);
        assert_eq!(
            (refused.code, &*refused.subject),
            (wanted, "holes"),
            "{what}"
        );
        assert!(refused.place.is_some(), "{what}: {refused}");
    }
}

#[test]
fn a_ring_is_no_hole() {
    let ring = disc(5.0, 8.0, 0.0)
        .with_holes(&[disc(3.0, 8.0, 0.0)])
        .unwrap();
    let outer = plate(40.0, 20.0);
    let refused = outer.with_holes(std::slice::from_ref(&ring)).unwrap_err();
    assert_eq!(refused.code, FaultCode::LoosePiece);
    assert!(refused.hints[0].contains("use `cut`"), "{refused}");
    let Some(FaultPlace::Drawing(place)) = refused.place else {
        panic!("{refused}");
    };
    // on the edge of the middle that would come loose
    let from_middle = (place.x - mm(8.0)).hypot(place.y);
    assert_near(from_middle.in_mm(), 3.0, 1e-9);
    assert_eq!(outer.cut(&ring).unwrap().area_count(), 2);
}

/// A block on z = 0 in a row with the others
fn block(name: &str, size: [f64; 3], place: f64) -> Part {
    let [x, y, z] = size.map(mm);
    let solid = Solid::block(x, y, z, (mm(place), mm(0.0), z / 2.0)).unwrap();
    Part::new(name, &solid).unwrap()
}

fn filament(slot: u32, name: &str) -> Filament {
    Filament::new(slot, name, Color::rgb(200, 0, 0)).unwrap()
}

#[test]
fn a_rough_mass_is_that_of_full_parts_in_their_own_plastic() {
    let plain = block("plain", [10.0; 3], 0.0);
    let own = plain.solid_estimate();
    assert_near(own.volume.in_cm3(), 1.0, 1e-9);
    assert_near(own.rough_solid_mass.in_grams(), 1.24, 1e-9);
    assert_eq!(own.plastics, [Plastic::pla()]);
    assert!(own.is_assumed);
    assert_eq!(own.to_string(), "solid volume 1cm3, rough solid mass 1.2g");
    assert_eq!(own.basis(), "100% solid, PLA 1.24g/cm3 assumed");

    let tough = plain.with_filament(&filament(1, "White PETG")).unwrap();
    let own = tough.solid_estimate();
    assert_near(own.rough_solid_mass.in_grams(), 1.27, 1e-9);
    assert!(!own.is_assumed);
    assert_eq!(own.basis(), "100% solid, PETG 1.27g/cm3");

    let cube = |x: f64| {
        let middle = Point3::new(mm(x), mm(0.0), mm(5.0));
        Solid::block(mm(10.0), mm(10.0), mm(10.0), middle).unwrap()
    };
    let bodies = vec![
        Body::new("left", &cube(0.0), &filament(1, "PETG")).unwrap(),
        Body::new("right", &cube(10.0), &filament(2, "Black TPU 95A")).unwrap(),
    ];
    let both = Part::of_bodies("both", bodies).unwrap();
    let design = Design::new(
        &Printer::unmeasured(),
        vec![both, block("spare", [10.0; 3], 40.0)],
        vec![],
        vec![],
    );
    let own = design.unwrap().solid_estimate();
    assert_near(own.volume.in_cm3(), 3.0, 1e-9);
    assert_near(own.rough_solid_mass.in_grams(), 1.27 + 1.21 + 1.24, 1e-9);
    assert!(own.is_assumed, "nobody chose a filament for the spare one");
}

fn verified(parts: Vec<Part>) -> Verified {
    let design = Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap();
    design.verify(&Exceptions::none()).unwrap()
}

/// Exports into one folder after the other
fn delta(folder: &Path, parts: Vec<Part>) -> DesignDelta {
    verified(parts).export(folder).unwrap().delta.unwrap()
}

fn base() -> Vec<Part> {
    vec![
        block("wall-plate", [52.0, 84.0, 12.0], 0.0),
        block("lid", [20.0, 20.0, 5.0], 100.0),
    ]
}

fn text_has(delta: &DesignDelta, lines: &[&str]) {
    let text = delta.to_string();
    for line in lines {
        assert!(
            text.lines().any(|own| own.trim() == *line),
            "{line}\n{text}"
        );
    }
}

#[test]
fn an_export_tells_what_grew_came_and_went_since_the_last_one() {
    let folder = tempdir().unwrap();
    let folder = folder.path();
    let first = verified(base()).export(folder).unwrap();
    assert_eq!((first.delta, first.notes), (None, vec![]));

    let grown = vec![
        block("wall-plate", [78.0, 108.0, 14.0], 0.0),
        block("lid", [20.0, 20.0, 5.0], 100.0),
        block("pin", [10.0, 10.0, 10.0], 130.0),
        block("cover", [20.0, 10.0, 5.0], 160.0),
    ];
    let found = delta(folder, grown);
    assert_eq!((found.part_count.before, found.part_count.after), (2, 4));
    assert_near(found.volume.before.in_mm3(), 54416.0, 0.01);
    assert_near(found.volume.after.in_mm3(), 121936.0, 0.01);
    assert_near(found.rough_solid_mass.after.in_grams(), 151.2, 0.01);
    let [wall] = &found.resized[..] else {
        panic!("only one part grew: {found}");
    };
    let footprint = (78.0 * 108.0) / (52.0 * 84.0) * 100.0 - 100.0;
    assert_near(wall.footprint_percent().unwrap(), footprint, 1e-6);
    text_has(
        &found,
        &[
            "changes since the last export:",
            "parts: 2 -> 4 (+2)",
            "volume: 54.4 -> 122cm3 (+124%)",
            "rough solid mass: 67.5 -> 151g. That is 100% solid, and no sliced print mass",
            "wall-plate: 52 x 84 x 12 -> 78 x 108 x 14mm (+93% footprint area)",
            "added: pin, cover",
        ],
    );

    // a part goes, another one shrinks, and a third keeps its box around less material
    let hollow = plate(20.0, 20.0)
        .with_holes(&[plate(10.0, 10.0)])
        .unwrap()
        .extrude(mm(5.0))
        .unwrap();
    let hollow = hollow.moved(Point3::new(mm(100.0), mm(0.0), mm(0.0)));
    let less = vec![
        block("wall-plate", [78.0, 54.0, 14.0], 0.0),
        Part::new("lid", &hollow.unwrap()).unwrap(),
        block("pin", [10.0, 10.0, 8.0], 130.0),
    ];
    let found = delta(folder, less);
    assert_eq!(found.removed.len(), 1);
    text_has(
        &found,
        &[
            "parts: 4 -> 3 (-1)",
            "wall-plate: 78 x 108 x 14 -> 78 x 54 x 14mm (-50% footprint area)",
            "lid: volume 2 -> 1.5cm3 in a box of the same size (-25%)",
            "pin: 10 x 10 x 10 -> 10 x 10 x 8mm (-20% height)",
            "removed: cover",
        ],
    );
}

#[test]
fn the_same_design_again_changes_nothing_and_no_byte_of_the_report() {
    let folder = tempdir().unwrap();
    let folder = folder.path();
    verified(base()).export(folder).unwrap();
    let report = || fs::read(folder.join("report.json")).unwrap();
    let before = report();
    let again = verified(base()).export(folder).unwrap();
    assert!(again.saved.written.is_empty(), "{:?}", again.saved);
    let found = again.delta.unwrap();
    assert!(found.is_same_design && !found.has_changes());
    assert_eq!(
        found.to_string(),
        "no change since the last export. It is the same design"
    );
    assert_eq!(report(), before);
}

#[test]
fn a_change_that_no_size_shows_is_not_told_as_the_same_design() {
    let drilled = |x: f64| {
        let holed =
            plate(30.0, 20.0).with_holes(&[plate(4.0, 4.0).moved((mm(x), mm(0.0))).unwrap()]);
        vec![Part::new("plate", &holed.unwrap().extrude(mm(4.0)).unwrap()).unwrap()]
    };
    let folder = tempdir().unwrap();
    verified(drilled(-5.0)).export(folder.path()).unwrap();
    let found = delta(folder.path(), drilled(5.0));
    assert!(!found.is_same_design && !found.has_changes());
    let text = found.to_string();
    assert!(text.starts_with("no notable change in parts, sizes or volume"));
    assert!(
        text.ends_with("though something else is different"),
        "{text}"
    );
}

#[test]
fn a_folder_of_another_design_says_so() {
    let folder = tempdir().unwrap();
    let named = |name: &str| {
        let design = Design::new(&Printer::unmeasured(), base(), vec![], vec![]).unwrap();
        let design = design.with_name(name).unwrap();
        design.verify(&Exceptions::none()).unwrap()
    };
    named("shelf").export(folder.path()).unwrap();
    let found = named("hook").export(folder.path()).unwrap().delta.unwrap();
    let text = found.to_string();
    assert!(
        text.contains("which was of shelf and not of hook"),
        "{text}"
    );
}

/// Puts another report into the folder as if an export had written it, as a newer version could
fn replace_report(folder: &Path, text: &[u8]) {
    let path = folder.join("report.json");
    let hash = |bytes: &[u8]| format!("{:x}", Sha256::digest(bytes));
    let list = folder.join(".print-files.json");
    let known = fs::read_to_string(&list).unwrap();
    let old = hash(&fs::read(&path).unwrap());
    assert!(known.contains(&old), "{known}");
    fs::write(&list, known.replace(&old, &hash(text))).unwrap();
    fs::write(&path, text).unwrap();
}

fn exported() -> (tempfile::TempDir, String) {
    let folder = tempdir().unwrap();
    verified(base()).export(folder.path()).unwrap();
    let text = fs::read_to_string(folder.path().join("report.json")).unwrap();
    (folder, text)
}

#[test]
fn a_report_that_nobody_can_read_only_costs_the_comparison() {
    let (folder, good) = exported();
    for (what, text) in [
        ("nothing", String::new()),
        ("no JSON", "{\"format\": \"feruscad-rep".into()),
        ("no report", "{\"name\": \"else\"}".into()),
        ("no text", "\u{0}\u{1}\u{2}".into()),
        ("newer", good.replace("\"version\": 2,", "\"version\": 3,")),
        ("below zero", good.replace("84.0", "-84.0")),
        ("a part twice", good.replace("\"lid\"", "\"wall-plate\"")),
        ("a bad name", good.replace("\"lid\"", "\"\\u001b[2Jlid\"")),
    ] {
        assert_ne!(text, good, "{what}");
        assert_eq!(
            ReportFile::parse(text.as_bytes()).unwrap_err().code,
            FaultCode::BadFile,
            "{what}"
        );
        replace_report(folder.path(), text.as_bytes());
        let done: Export = verified(base()).export(folder.path()).unwrap();
        assert_eq!(done.delta, None, "{what}");
        let [note] = &done.notes[..] else {
            panic!("{what}: {:?}", done.notes);
        };
        assert!(
            note.contains("nobody can tell what changed since the last export"),
            "{note}"
        );
        assert!(!note.contains('\u{1b}'), "{note:?}");
    }
    // the new report is there, so the next export can tell again
    assert!(delta(folder.path(), base()).is_same_design);
}

#[test]
fn a_report_that_is_gone_is_written_anew_and_one_that_somebody_changed_stays() {
    let (folder, good) = exported();
    let path = folder.path().join("report.json");
    fs::remove_file(&path).unwrap();
    let done = verified(base()).export(folder.path()).unwrap();
    assert_eq!((done.delta, done.notes), (None, vec![]));
    assert_eq!(fs::read_to_string(&path).unwrap(), good);

    // the comparison takes nothing away from what protects the files of somebody else
    fs::write(&path, "{ broken").unwrap();
    let refused = verified(base()).export(folder.path()).unwrap_err();
    assert_eq!(refused.code, FaultCode::NotOurs);
    assert_eq!(fs::read_to_string(&path).unwrap(), "{ broken");
}

#[test]
fn an_export_that_is_ready_tells_before_it_writes() {
    let (folder, good) = exported();
    let smaller = verified(vec![block("lid", [20.0, 20.0, 5.0], 0.0)]);
    let ready = smaller
        .ready_export_with(folder.path(), feruscad::LayoutPolicy::Regenerate)
        .unwrap();
    let told = ready.delta().unwrap().clone();
    assert_eq!(told.removed[0].as_str(), "wall-plate");
    let path = folder.path().join("report.json");
    assert_eq!(fs::read_to_string(&path).unwrap(), good);
    assert_eq!(ready.write().unwrap().delta, Some(told));
}

#[test]
fn reports_of_two_folders_compare_too_and_count_what_prints() {
    let read = |folder: &Path| ReportFile::in_folder(folder).unwrap();
    let (old, new) = (tempdir().unwrap(), tempdir().unwrap());
    assert_eq!(read(old.path()), None);
    let heavy: Vec<Part> = base()
        .iter()
        .map(|part| part.with_filament(&filament(2, "Gray PETG")).unwrap())
        .collect();
    verified(base()).export(old.path()).unwrap();
    verified(heavy).export(new.path()).unwrap();
    let (old, new) = (read(old.path()).unwrap(), read(new.path()).unwrap());
    let found = diff_reports(&old, &new);
    // only the plastic is another one, so only the mass differs
    assert!(found.has_changes() && found.resized.is_empty());
    text_has(
        &found,
        &[
            "parts: 2, as before",
            "volume: 54.4cm3, as before",
            "rough solid mass: 67.5 -> 69.1g. That is 100% solid, and no sliced print mass",
        ],
    );
    let back = diff_reports(&new, &old);
    assert_eq!(back.rough_solid_mass.after, found.rough_solid_mass.before);
}

#[test]
fn a_design_with_many_parts_has_a_short_text_and_all_of_the_names() {
    let folder = tempdir().unwrap();
    verified(base()).export(folder.path()).unwrap();
    let many = (0..20).map(|i| block(&format!("pin-{i}"), [5.0; 3], 10.0 * f64::from(i)));
    // other parts in the places of the old ones need a fresh layout
    let anew = verified(many.collect()).export_anew(folder.path());
    let found = anew.unwrap().delta.unwrap();
    assert_eq!((found.added.len(), found.removed.len()), (20, 2));
    let text = found.to_string();
    assert!(text.contains("pin-11 and 8 more"), "{text}");
}

fn report_bytes(digest: &str, parts: &str) -> Vec<u8> {
    format!(
        r#"{{"format":"feruscad-report","version":2,"design":"box","digest":"{digest}",
             "filaments":[],"parts":[{parts}]}}"#
    )
    .into_bytes()
}

fn report_part(id: &str, size: [f64; 3], volumes: &[f64]) -> String {
    let bodies = volumes
        .iter()
        .map(|volume| format!(r#"{{"volume_mm3":{volume:e}}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let [x, y, z] = size;
    format!(r#"{{"id":"{id}","size_mm":[{x:e},{y:e},{z:e}],"bodies":[{bodies}]}}"#)
}

#[test]
fn a_report_path_inside_a_file_is_an_io_fault() {
    let file = tempfile::NamedTempFile::new().unwrap();
    assert_eq!(
        ReportFile::in_folder(file.path()).unwrap_err().code,
        FaultCode::File
    );
}

#[cfg(unix)]
#[test]
fn a_link_to_a_plain_report_is_refused() {
    let folder = tempdir().unwrap();
    let target = folder.path().join("real.json");
    fs::write(&target, report_bytes("old", "")).unwrap();
    std::os::unix::fs::symlink(&target, folder.path().join("report.json")).unwrap();
    let fault = ReportFile::in_folder(folder.path()).unwrap_err();
    assert_eq!(fault.code, FaultCode::File);
    assert_eq!(fault.reason, "it is not a plain file");
}

#[test]
fn a_two_percent_volume_change_is_visible_in_the_same_box() {
    let read = |digest, volume| {
        let part = report_part("lid", [10.0; 3], &[volume]);
        ReportFile::parse(&report_bytes(digest, &part)).unwrap()
    };
    let found = diff_reports(&read("old", 1000.0), &read("new", 1020.0));
    let [part] = &found.resized[..] else {
        panic!("expected one changed part: {found:?}");
    };
    assert_eq!(
        part.to_string(),
        "lid: volume 1 -> 1.02cm3 in a box of the same size (+2%)"
    );
}

#[test]
fn a_report_refuses_a_footprint_that_overflows() {
    let part = report_part("lid", [1e200, 1e200, 10.0], &[1.0]);
    let fault = ReportFile::parse(&report_bytes("old", &part)).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadFile);
    assert!(fault.reason.contains("footprint"), "{fault}");
}

#[test]
fn a_report_refuses_volume_sums_that_overflow() {
    let within_part = report_part("lid", [10.0; 3], &[1e308, 1e308]);
    let across_parts = [
        report_part("lid", [10.0; 3], &[1e308]),
        report_part("base", [10.0; 3], &[1e308]),
    ]
    .join(",");
    for parts in [&within_part, &across_parts] {
        let fault = ReportFile::parse(&report_bytes("old", parts)).unwrap_err();
        assert_eq!(fault.code, FaultCode::BadFile);
        assert!(fault.reason.contains("volume"), "{fault}");
    }
}

#[test]
fn ratios_out_of_range_have_no_percentage() {
    let read = |digest, width, volume| {
        let parts = [
            report_part("base", [width, 1.0, 1.0], &[]),
            report_part("lid", [10.0; 3], &[volume]),
        ]
        .join(",");
        ReportFile::parse(&report_bytes(digest, &parts)).unwrap()
    };
    let found = diff_reports(&read("old", 1e-308, 1e-308), &read("new", 1e10, 1e10));
    assert_eq!(found.resized[0].footprint_percent(), None);
    let text = found.to_string();
    assert!(text.contains("lid: volume"), "{text}");
    assert!(!text.contains("inf%") && !text.contains("NaN%"), "{text}");
}

#[test]
fn only_a_missing_role_defaults_to_printed() {
    let row = report_part("base", [10.0, 10.0, 4.0], &[400.0]);
    let read = |row: &str| ReportFile::parse(&report_bytes("old", row));
    let with = |role: &str| row.replacen('{', &format!(r#"{{"role":{role},"#), 1);
    let legacy = read(&row).unwrap();
    assert_eq!(read(&with(r#""printed""#)).unwrap(), legacy);
    let reference = read(&with(r#""reference""#)).unwrap();
    let delta = diff_reports(&legacy, &reference);
    assert_eq!(delta.part_count.before, 1);
    assert_eq!(delta.part_count.after, 0);
    for invalid in [r#""unknown""#, "null"] {
        assert_eq!(read(&with(invalid)).unwrap_err().code, FaultCode::BadFile);
    }
}
