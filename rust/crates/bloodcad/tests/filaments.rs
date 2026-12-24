//! Which filament a part prints with when a model chooses more than once

use bloodcad::{
    Body, Color, Design, Direction, Exceptions, Filament, Joint, Part, Plane, Point3, Printer,
    Seam, Solid, mm,
};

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
        let twice = part.with_filament(&a).with_filament(&b);
        assert_eq!(slots(&part), [None]);
        assert_eq!(slots(&twice), [Some(2)]);
        let twice = printed(twice);
        assert!(twice == printed(part.with_filament(&b)));
        let other = printed(part.with_filament(&a));
        assert!(twice.0 != other.0 && twice.1 != other.1);
    }
}

#[test]
fn a_body_keeps_the_filament_of_its_own() {
    let (a, b) = (ink(1, "Red"), ink(2, "Blue"));
    let bodies = [("left", 0.0, &a), ("right", 40.0, &b)]
        .map(|(name, x, ink)| Body::new(name, &block(x), ink).unwrap());
    let sign = Part::of_bodies("sign", bodies.to_vec()).unwrap();
    let chosen = sign.with_filament(&ink(3, "Green"));
    assert_eq!(slots(&chosen), [Some(1), Some(2)]);
    // a filament that nothing prints with is not in the design
    assert!(printed(chosen) == printed(sign));
}
