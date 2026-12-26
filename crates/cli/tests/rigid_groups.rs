//! A model with a rigid group as a caller of the command meets it

#[path = "shared/folder.rs"]
mod folder;

use folder::{Folder, assert_has};

/// A slide on a rail with a pin and a nested stop. The mate names the stop, `gap` is what it asks for,
/// and `lift` what a second mate asks of the slide itself
const SLIDE: &str = r#"//! A slide with a pin and a stop that are fixed to it

/// From the top of the rail to the slide
input gap: Length = 0.4mm in 0mm..=5mm
/// The same for the mate of the slide itself
input lift: Length = 0.4mm in 0mm..=5mm

fn build() -> Result<Design> {
    let rail = part("rail", box(width: 80mm, depth: 20mm, height: 6mm, center: (0mm, 0mm, 3mm))?)?
    let slide = part("slide", box(width: 30mm, depth: 20mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?)?
    let pin = part("pin", cylinder(radius: 5mm, height: 9mm, at: (0mm, 0mm, 0mm))?, place: (-8mm, 0mm, 5mm))?
    let stop = part("stop", box(width: 8mm, depth: 8mm, height: 4mm, center: (0mm, 0mm, 2mm))?)?
    let stops = rigid_group("stops", parts: [stop], place: (9mm, 0mm, 5mm))?
    let carriage = rigid_group("carriage", parts: [slide, pin], groups: [stops])?
    let ground = plane(at: (0mm, 0mm, 0mm), facing: Z)?
    let top = plane(at: (0mm, 0mm, 6mm), facing: Z)?.seat(of: rail)
    let mates = [
        top.distance(ground.seat(of: stop), gap: gap + 5mm)?,
        top.distance(ground.seat(of: carriage), gap: lift)?,
    ]
    let mated = assembly("all", parts: [rail], groups: [carriage])?.mated(mates, held: [rail])?
    dbg(mated.assembly().place_of(pin)?)
    mated.assembly().check_clearance(least: 0.2mm)?
    design(parts: mated.parts()?)?.with_rigid_group(mated.rigid_group(carriage)?)
}
"#;

#[test]
fn a_model_with_a_rigid_group_is_checked_as_a_whole() {
    let folder = Folder::new("rigid", &[("slide.fcad", SLIDE)]);
    let (exit, text) = folder.told(&["check", "slide.fcad"]);
    assert_eq!(exit, 0, "{text}");
    // the slide is 6.4 mm above the ground, and the pin 5 mm above that
    assert_has(&text, &["11.4", "part pin:", "part stop:", "\nok"]);

    // the group goes down to the rail as a whole, and then its lowest part touches that
    let (exit, text) = folder.told(&["check", "slide.fcad", "gap=0.1mm", "lift=0.1mm"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(&text, &["error[too_close]", "rail, slide"]);

    // the two mates pull the stop and the slide apart
    let (exit, text) = folder.told(&["check", "slide.fcad", "lift=2mm"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(&text, &["error[torn]", "rigid group carriage", "stop"]);
}

#[test]
fn an_insertion_cannot_separate_a_rigid_group() {
    let model = r#"fn build() -> Result<Design> {
    let base = part("base", box(width: 10mm, depth: 10mm, height: 4mm, center: (0mm, 0mm, 2mm))?)?
    let lid = part("lid", box(width: 10mm, depth: 10mm, height: 4mm, center: (0mm, 0mm, 8mm))?)?
    let pair = rigid_group("fixed", parts: [base, lid])?
    let order = assembly_order(base: [base], steps: [insert_step(lid, -Z, 40mm)?])?
    design(parts: [base, lid], requirements: [order])?.with_rigid_group(pair)
}
"#;
    let folder = Folder::new("rigid-order", &[("group.fcad", model)]);
    let (exit, text) = folder.told(&["check", "group.fcad", "--json"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(&text, &["torn", "rigid group fixed", "lid"]);
}
