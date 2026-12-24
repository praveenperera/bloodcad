//! The models come out right: their sizes, their checks and their files

use std::f64::consts::PI;
use std::fs;
use std::path::Path;

use bloodcad::{Bed, Exceptions, Fit, Font, Printer, Subject, Verified, mm};
use bloodcad_check::{Limits, Verdict, check_parts, read_file};
use bloodcad_models::{Calibration, Channel, Funnel, Inputs, Model, Nameplate, Screw, Starter};
use rayon::ThreadPoolBuilder;
use serde_json::Value;
use tempfile::TempDir;

/// Builds a model and holds it against every check, without any exception
fn made<M: Model>(sizes: &[&str]) -> Verified {
    made_on::<M>(sizes, &Printer::unmeasured())
}

/// The same for a printer
fn made_on<M: Model>(sizes: &[&str], printer: &Printer) -> Verified {
    let design = M::design(Inputs::parse(sizes).unwrap(), printer).unwrap();
    match design.verify(&Exceptions::none()) {
        Ok(verified) => verified,
        Err(refused) => {
            let open: Vec<String> = refused
                .report
                .open()
                .map(|a| format!("{}: {}", a.id(), a.text))
                .collect();
            panic!("{sizes:?}: {}", open.join("\n"))
        }
    }
}

/// The volumes of the bodies of the first parts, in mm³
fn volumes(made: &Verified) -> Vec<f64> {
    let parts = made.design().parts().iter();
    parts
        .flat_map(|p| p.bodies())
        .map(|b| b.solid().volume().in_mm3())
        .collect()
}

/// What `report.json` of the files says of each part, after the independent checker found every
/// surface closed and clean
fn exported(made: &Verified) -> Vec<Value> {
    let folder = TempDir::new().unwrap();
    made.export(folder.path()).unwrap();
    assert_clean(folder.path());
    let text = fs::read(folder.path().join("report.json")).unwrap();
    let list: Value = serde_json::from_slice(&text).unwrap();
    list["parts"].as_array().unwrap().clone()
}

/// Every mesh is sound, and so are the plates and the assembly
fn assert_clean(folder: &Path) {
    let mut count = 0;
    for entry in fs::read_dir(folder.join("parts")).unwrap() {
        for m in read_file(&entry.unwrap().path(), &Limits::USUAL).unwrap() {
            let verdict = m.mesh.report().verdict();
            assert!(
                matches!(verdict, Verdict::Clean(_)),
                "{}: {verdict:?}",
                m.name
            );
            count += 1;
        }
    }
    assert!(count > 0);
    let report = check_parts(folder, &Limits::USUAL).unwrap();
    assert_eq!(report.faults, Vec::<String>::new());
}

/// The area of letters of 14 mm by the font alone, in mm²
fn letters(text: &str) -> f64 {
    let bytes = include_bytes!("../../../../fonts/inter/Inter-Bold-subset.ttf");
    let font = Font::parse(bytes).unwrap();
    font.draw(text, mm(14.0)).unwrap().area().in_mm2()
}

#[test]
fn letters_stand_out_or_go_in_by_their_relief() {
    let text = "text=Øl & Vin";
    let area = letters("Øl & Vin");
    let all = [
        ["relief=0.8", "lettering=raised"],
        ["relief=1.6", "lettering=raised"],
        ["relief=0.8", "lettering=engraved"],
    ]
    .map(|[relief, look]| made::<Nameplate>(&[text, relief, look]));
    let heights = all.each_ref().map(|m| {
        m.design().parts()[0].bodies()[0]
            .solid()
            .bounds()
            .high()
            .z
            .in_mm()
    });
    assert!((heights[0] - 3.2).abs() < 1e-9, "{heights:?}");
    assert!((heights[1] - 4.0).abs() < 1e-9, "{heights:?}");
    assert!((heights[2] - 2.4).abs() < 1e-9, "{heights:?}");
    let [low, high, engraved] = all.each_ref().map(|m| volumes(m)[0]);
    assert!((high - low - 0.8 * area).abs() < 1e-3);
    assert!((low - engraved - 1.6 * area).abs() < 1e-3);
    for m in &all {
        assert_eq!(exported(m).len(), 1);
    }
}

#[test]
fn inlaid_letters_are_flush_and_have_a_filament_of_their_own() {
    let made = made::<Nameplate>(&["lettering=inlaid", "text=Øl & Vin"]);
    let bodies = made.design().parts()[0].bodies();
    let slots: Vec<u32> = bodies
        .iter()
        .map(|b| b.filament().unwrap().slot())
        .collect();
    assert_eq!(slots, [1, 2]);
    assert_eq!(bodies[1].name().as_str(), "letters");
    for b in &bodies {
        assert_eq!(b.solid().bounds().high().z, mm(2.4));
    }
    assert!((volumes(&made)[1] - 0.8 * letters("Øl & Vin")).abs() < 1e-3);
    let files = exported(&made);
    assert_eq!(files[0]["bodies"].as_array().unwrap().len(), 2);
}

#[test]
fn a_box_and_its_lid_have_exact_volumes_and_fit() {
    let made = made::<Starter>(&["width=80"]);
    let volumes = volumes(&made);
    let base = 80.0 * 40.0 * 25.0 - 76.0 * 36.0 * 23.0;
    let lid = 80.0 * 40.0 * 2.0 + 75.6 * 35.6 * 4.0;
    assert!((volumes[0] - base).abs() < 1e-6, "{volumes:?}");
    assert!((volumes[1] - lid).abs() < 1e-6, "{volumes:?}");
    assert_eq!(exported(&made).len(), 2);
}

#[test]
fn boxes_of_other_sizes_have_exact_volumes_on_a_measured_printer() {
    // files have single precision, which holds all of these sizes exactly
    let printer = Printer::unmeasured();
    let printer = printer.with_gap(Fit::Loose, mm(0.25)).unwrap();
    for (sizes, volumes) in [
        (&["width=80"][..], [17072.0, 17121.0]),
        (&["width=40", "depth=30"], [8472.0, 6021.0]),
        (&["width=120", "depth=80", "wall=2.5"], [45937.5, 58121.0]),
    ] {
        let inputs = Inputs::parse(sizes.iter().chain(&["fit=loose"])).unwrap();
        let design = Starter::design(inputs, &printer).unwrap();
        let parts = exported(&design.verify(&Exceptions::none()).unwrap());
        let found: Vec<f64> = parts
            .iter()
            .map(|p| p["volume_mm3"].as_f64().unwrap())
            .collect();
        assert_eq!(found.len(), 2);
        for (found, wanted) in found.iter().zip(volumes) {
            assert!((found - wanted).abs() < 1e-6, "{sizes:?}: {found}");
        }
    }
}

#[test]
fn a_wall_that_leaves_no_room_is_refused() {
    let inputs = Inputs::parse(["wall=9"]).unwrap();
    let fault = Starter::design(inputs, &Printer::unmeasured()).unwrap_err();
    assert_eq!(
        fault.to_string(),
        "wall: 9mm is outside of its range from 0.8mm to 5mm [out_of_range]. Found 9mm, and 5mm works"
    );
}

#[test]
fn a_channel_comes_apart_into_pieces_that_fill_it() {
    // a ring of 520 to 580 mm less one of 524 to 576 mm above the floor, and seven screw holes
    let ring = PI * 64.0 / 360.0;
    let whole = ring
        * ((580.0 * 580.0 - 520.0 * 520.0) * 35.0 - (576.0 * 576.0 - 524.0 * 524.0) * 25.0)
        - 7.0 * PI * 6.25 * 10.0;
    for (tails, count, gaps) in [("tails=off", 7, 253.0), ("tails=on", 3, 80.0)] {
        let parts = exported(&made::<Channel>(&[tails]));
        assert_eq!(parts.len(), count);
        assert_eq!(parts[count - 1]["plate"].as_u64(), Some(2));
        let mut sum = 0.0;
        for p in &parts {
            let [x, y] = [0, 1].map(|i| p["size_mm"][i].as_f64().unwrap());
            assert!(x < 256.0 && y < 256.0, "{tails}: {p}");
            sum += p["volume_mm3"].as_f64().unwrap();
        }
        // what the gaps around pins and tails take away
        let missing = whole - sum;
        assert!((missing - gaps).abs() < 12.0, "{tails}: {missing}");
    }
}

#[test]
fn a_tight_channel_lies_along_the_bed() {
    // four pieces with two pins in each cut, and four where a cut goes through a screw hole
    let made = made::<Channel>(&["radius=490", "turn=90"]);
    let folder = TempDir::new().unwrap();
    made.export(folder.path()).unwrap();
    assert_eq!(
        fs::read_dir(folder.path().join("parts")).unwrap().count(),
        12
    );
}

#[test]
fn any_number_of_threads_gives_the_same_files() {
    let files = |threads| {
        let pool = ThreadPoolBuilder::new().num_threads(threads).build();
        pool.unwrap()
            .install(|| made::<Channel>(&["tails=on"]).files().unwrap())
    };
    let one = files(1);
    assert_eq!(one.len(), 20);
    for threads in [2, 7] {
        for (a, b) in one.iter().zip(files(threads)) {
            assert_eq!(a.path(), b.path());
            assert!(
                a.bytes() == b.bytes(),
                "{} with {threads} threads",
                a.path()
            );
        }
    }
}

#[test]
fn a_lid_fits_its_box_in_every_class() {
    for (fit, gap) in [("snug", 0.1), ("sliding", 0.2), ("loose", 0.3)] {
        let made = made::<Starter>(&[&format!("fit={fit}")]);
        // the lip is narrower than the room of 56 x 36 mm by the gap on each side
        let lip = 4.0 * (56.0 - 2.0 * gap) * (36.0 - 2.0 * gap);
        let lid = volumes(&made)[1];
        assert!(
            (lid - (lip + 2.0 * 60.0 * 40.0)).abs() < 1e-3,
            "{fit}: {lid}"
        );
    }
}

#[test]
fn a_lid_can_press_into_its_box() {
    let made = made::<Starter>(&["fit=press"]);
    let answers = &made.report().answers;
    let overlap = answers.iter().find(|a| a.subject == Subject::Overlap);
    let overlap = overlap.unwrap();
    assert_eq!(overlap.verdict, bloodcad::Verdict::Holds);
    assert!(overlap.text.contains("except for pressed ones"));
    // the lip is as wide as the room, 56 x 36 mm, and the plate is 60 x 40
    let lid = volumes(&made)[1];
    assert!((lid - (4.0 * 56.0 * 36.0 + 2.0 * 60.0 * 40.0)).abs() < 1e-3);
    assert_eq!(exported(&made).len(), 2);
}

#[test]
fn every_slot_hole_and_foot_has_the_size_that_its_number_says() {
    // the smallest and the largest rod, on a bed that the gauge nearly fills
    let bed = Bed {
        width: mm(120.0),
        depth: mm(120.0),
        height: mm(100.0),
    };
    let printer = Printer::unmeasured().with_bed(bed).unwrap();
    // a hole through 5 mm that opens by 0.6 mm on each side below, for the area of a wide one
    let opened = |area: &dyn Fn(f64) -> f64, wide: f64| {
        area(wide) * 4.4 + 0.2 * (area(wide) + 4.0 * area(wide + 0.6) + area(wide + 1.2)) / 2.0
    };
    let square = |x: f64| x * x;
    let round = |x: f64| PI / 4.0 * x * x;
    for rod in [3.0, 5.0, 8.0] {
        let made = made_on::<Calibration>(&[&format!("rod={rod}")], &printer);
        let answers = &made.report().answers;
        assert!(
            answers
                .iter()
                .all(|a| a.verdict == bloodcad::Verdict::Holds)
        );
        let volumes = volumes(&made);
        assert_eq!(volumes.len(), 9);
        let slots = (0..14).map(|i| opened(&square, 7.8 + 0.1 * f64::from(i)));
        let holes = (0..14).map(|i| opened(&round, rod + 0.05 * f64::from(i)));
        // -10 -5 0 5 ... 55 and 0 5 ... 65 have 123 and 131 strokes of 1.2 x 0.6 x 0.6 mm
        let strokes = 254.0 * 0.432;
        let gauge = 88.0 * 66.0 * 5.0 - slots.sum::<f64>() - holes.sum::<f64>() - strokes;
        // facets leave a little more material around the round holes
        let more = volumes[0] - gauge;
        assert!(more > 0.0 && more < 16.0, "{rod}: {more}");
        assert!((volumes[1] - (14.0 * 14.0 * 5.0 + 8.0 * 8.0 * 13.0)).abs() < 1e-6);
        // a step of 0.2 mm, and the strokes of 0 5 10 15 20 25 30
        for (i, strokes) in [6.0, 5.0, 8.0, 7.0, 11.0, 10.0, 11.0]
            .into_iter()
            .enumerate()
        {
            let side = 8.0 - 0.1 * i as f64;
            let foot = 640.0 - 0.2 * (64.0 - side * side) - strokes * 0.432;
            assert!((volumes[i + 2] - foot).abs() < 1e-6, "{i}: {volumes:?}");
        }
    }
}

#[test]
fn a_funnel_is_open_from_its_mouth_to_its_spout() {
    let made = made::<Funnel>(&["width=80", "spout=14", "neck=25", "wall=1.6"]);
    let funnel = made.design().parts()[0].bodies()[0].solid().clone();
    let size = funnel.bounds().size();
    assert_eq!([size.x, size.y], [mm(80.0); 2]);
    assert!((size.z - mm(0.75 * 80.0 - 0.6 * 14.0 + 25.0)).abs() < mm(1e-9));
    // the spout alone is a ring, whose facets take less than a hundredth of it
    let ring = PI * (49.0 - 5.4 * 5.4) * 25.0;
    let mouth = 80.0 * 80.0 - 76.8 * 76.8;
    let volume = volumes(&made)[0];
    assert!(
        volume > ring * 0.99 && volume < ring + mouth * 51.6,
        "{volume}"
    );
    // a rod goes all the way through, and touches nothing
    let rod = bloodcad::Solid::cylinder(mm(5.0), mm(90.0), (mm(0.0), mm(0.0), mm(-5.0))).unwrap();
    let fault = funnel.common(&rod).unwrap_err();
    assert_eq!(fault.code, bloodcad::FaultCode::NothingLeft);
    assert_eq!(exported(&made).len(), 1);
}

#[test]
fn a_funnel_prints_without_supports_at_every_end_of_the_range() {
    for width in ["width=40", "width=160"] {
        for spout in ["spout=10", "spout=30"] {
            for wall in ["wall=1.2", "wall=3"] {
                let made = made::<Funnel>(&[width, spout, wall]);
                let report = made.report();
                let hangs = report
                    .answers
                    .iter()
                    .find(|own| own.id() == "overhang:funnel")
                    .expect("every part is asked for its overhang");
                assert!(!hangs.is_warning, "{width} {spout} {wall}: {}", hangs.text);
            }
        }
    }
}

#[test]
fn a_nut_turns_on_its_screw_at_every_end_of_the_range() {
    let all = ["diameter=8", "diameter=20"].iter().flat_map(|diameter| {
        ["pitch=1.5", "pitch=3"].iter().flat_map(move |pitch| {
            ["clearance=0.3", "clearance=0.8"].map(|gap| [*diameter, *pitch, gap])
        })
    });
    for sizes in all {
        let [diameter, pitch, clearance] = sizes;
        // the check of the gap is part of what holds
        let made = made::<Screw>(&[diameter, pitch, clearance, "length=25"]);
        assert_eq!(made.design().parts().len(), 2);
        assert_eq!(made.design().fits().len(), 1);
    }
    assert_eq!(exported(&made::<Screw>(&[])).len(), 2);
}
