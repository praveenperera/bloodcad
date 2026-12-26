//! Which filament a part prints with when a model chooses more than once

use std::path::Path;

use feruscad::{
    Body, Color, Design, Direction, Exceptions, FaultCode, Filament, Joint, Part, Plane, Point3,
    Printer, Seam, Solid, mm,
};
use feruscad_check::{Limits, read_project};
use tempfile::TempDir;

fn ink(slot: u32, name: &str) -> Filament {
    Filament::new(slot, name, Color::rgb(10, 20, 30)).unwrap()
}

fn block(x: f64) -> Solid {
    let at = Point3::new(mm(x), mm(0.0), mm(10.0));
    Solid::block(mm(40.0), mm(20.0), mm(20.0), at).unwrap()
}

fn slots(part: &Part) -> Vec<Option<u32>> {
    let slot = |b: &Body| b.filament().map(Filament::slot);
    part.bodies().iter().map(slot).collect()
}

/// The digest and the files of a design with nothing but this part
fn printed(part: Part) -> (String, Vec<(String, Vec<u8>)>) {
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    let digest = design.digest().to_string();
    let verified = design.verify(&Exceptions::none()).unwrap();
    let files = verified.files().unwrap();
    let files = files
        .iter()
        .map(|f| (f.path().to_string(), f.bytes().to_vec()));
    (digest, files.collect())
}

#[test]
fn the_last_filament_counts_for_a_part_of_one_body_and_for_a_split_one() {
    let (a, b) = (ink(1, "Red"), ink(2, "Blue"));
    let cut = Plane::facing(Point3::ORIGIN, Direction::X).unwrap();
    let seams = vec![Seam::new(cut, Joint::Flat).unwrap()];
    let whole = Part::new("bar", &block(0.0)).unwrap();
    let split = Part::split("bar", &block(0.0), seams).unwrap();
    for part in [whole, split] {
        let twice = part.with_filament(&a).unwrap().with_filament(&b).unwrap();
        assert_eq!(slots(&part), [None]);
        assert_eq!(slots(&twice), [Some(2)]);
        let twice = printed(twice);
        assert!(twice == printed(part.with_filament(&b).unwrap()));
        let other = printed(part.with_filament(&a).unwrap());
        assert!(twice.0 != other.0 && twice.1 != other.1);
    }
}

#[test]
fn a_body_keeps_the_filament_of_its_own() {
    let (a, b) = (ink(1, "Red"), ink(2, "Blue"));
    let bodies = [("left", 0.0, &a), ("right", 40.0, &b)]
        .map(|(name, x, ink)| Body::new(name, &block(x), ink).unwrap());
    let sign = Part::of_bodies("sign", bodies.to_vec()).unwrap();
    let chosen = sign.with_filament(&ink(3, "Green")).unwrap();
    assert_eq!(slots(&chosen), [Some(1), Some(2)]);
    // a filament that nothing prints with is not in the design
    assert!(printed(chosen) == printed(sign));
}

/// A design of one part, written into a folder
fn export(part: Part, folder: &Path) {
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    let design = design.with_name("sign").unwrap();
    let verified = design.verify(&Exceptions::none()).unwrap();
    verified.export(folder).unwrap();
}

#[test]
fn a_body_without_a_filament_takes_the_one_of_its_part() {
    let color = |blue| Color::rgb(10, 20, blue);
    let red = Filament::new(1, "Red", color(1)).unwrap();
    let blue = Filament::new(2, "Blue", color(2)).unwrap();
    let left = Body::new("left", &block(0.0), None).unwrap();
    let right = Body::new("right", &block(40.0), &blue).unwrap();
    let sign = Part::of_bodies("sign", vec![left, right.clone()]).unwrap();
    assert_eq!(slots(&sign), [None, Some(2)]);
    let chosen = sign.with_filament(&red).unwrap();
    assert_eq!(slots(&chosen), [Some(1), Some(2)]);
    // it is the same as if the body had said so
    let own = Body::new("left", &block(0.0), &red).unwrap();
    let own = Part::of_bodies("sign", vec![own, right]).unwrap();
    assert!(printed(chosen.clone()) == printed(own));
    assert!(printed(chosen.clone()) != printed(sign.clone()));

    // what the files say of each body: its name and its material
    let read = |part: Part| {
        let folder = TempDir::new().unwrap();
        export(part, folder.path());
        let file = folder.path().join("sign.3mf");
        let project = read_project(&file, &Limits::USUAL).unwrap();
        assert_eq!(project.items.len(), 1);
        let mut told: Vec<_> = project.items[0]
            .bodies
            .iter()
            .map(|b| {
                let material = b.material.as_ref();
                let slot = b.settings.get("extruder").cloned();
                (b.name.clone(), material.map(|m| m.name.clone()), slot)
            })
            .collect();
        told.sort();
        told
    };
    let body = |name: &str, own: Option<(&str, &str)>| {
        let own = own.map(|(material, slot)| (material.to_owned(), slot.to_owned()));
        let (material, slot) = own.unzip();
        (name.to_owned(), material, slot)
    };
    let right = body("right", Some(("Blue", "2")));
    let left = body("left", Some(("Red", "1")));
    assert_eq!(read(chosen), [left, right.clone()]);
    // nobody chose one, and the file does not make one up
    assert_eq!(read(sign), [body("left", None), right]);
}

#[test]
fn the_filament_of_a_part_needs_a_slot_that_its_bodies_leave_free() {
    let left = Body::new("left", &block(0.0), None).unwrap();
    let right = Body::new("right", &block(40.0), &ink(2, "Blue")).unwrap();
    let sign = Part::of_bodies("sign", vec![left, right]).unwrap();
    let clash = sign.with_filament(&ink(2, "Red")).unwrap();
    let refused = Design::new(&Printer::unmeasured(), vec![clash], vec![], vec![]).unwrap_err();
    assert_eq!(refused.code, FaultCode::BadSlot);
    assert_eq!(refused.subject, "part sign");
    assert!(
        refused
            .reason
            .starts_with("slot 2 has another name or color")
    );
}
