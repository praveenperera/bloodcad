//! Parts that nobody prints, in a model

use feruscad::{Color, Exceptions, PartRole, mm};
use feruscad_lang::source::Source;

use crate::model::{around, errors, run_with};

/// A plate, and what `MADE` makes of a post on it
const MODEL: &str = "fn build() -> Result<Design> {
    let plate = part(\"plate\", box(width: 40mm, depth: 40mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?)?
    let post = cylinder(radius: 6mm, height: 20mm, at: (0mm, 0mm, 0mm))?
    let whole = box(width: 40mm, depth: 9mm, height: 9mm, center: (0mm, 0mm, 0mm))?
    let sensor = MADE
    design(parts: PARTS, fits: [FITS])
}";

fn source(made: &str, parts: &str, fits: &str) -> Source {
    let text = MODEL
        .replace("MADE", made)
        .replace("PARTS", parts)
        .replace("FITS", fits);
    Source::new("example.fcad", around(&text))
}

/// Code and text of the only error
fn refusal(made: &str, parts: &str, fits: &str) -> (String, String) {
    let source = source(made, parts, fits);
    let outcome = run_with(&source, &[]);
    let [only] = &errors(&outcome)[..] else {
        panic!("one refusal of {made}: {:?}", errors(&outcome));
    };
    (only.code_text().to_string(), only.render(&source))
}

#[test]
fn a_reference_has_a_place_and_a_color_and_joins_fits() {
    let made = "reference(\"sensor\", post, place: (3mm, 0mm, 5mm), color: rgb(200, 0, 0))?";
    for fit in [
        "sensor.seats(plate)?",
        "plate.seats(sensor)?",
        "sensor.rests_on(plate)?",
        "plate.clearance(sensor, gap: 0.3mm, pulled: Z * 0.3mm)?",
    ] {
        let outcome = run_with(&source(made, "[plate, sensor]", fit), &[]);
        assert!(errors(&outcome).is_empty(), "{:?}", errors(&outcome));
        let design = outcome.design.expect("a design");
        let [plate, sensor] = design.parts() else {
            panic!("two parts");
        };
        assert_eq!((plate.role(), plate.color()), (PartRole::Printed, None));
        assert_eq!(sensor.role(), PartRole::Reference);
        assert_eq!(sensor.color(), Some(Color::rgb(200, 0, 0)));
        let verified = design.verify(&Exceptions::none()).expect(fit);
        assert_eq!(verified.pieces().len(), 1);
        assert_eq!(verified.pieces()[0].size.z, mm(5.0));
    }
}

#[test]
fn a_reference_takes_nothing_about_printing() {
    let all = ("[plate, sensor]", "");
    for option in [
        "supports: .Everywhere",
        "brim: .Auto",
        "plate: 2",
        "bed: feature(\"x\")",
    ] {
        let made = format!("reference(\"sensor\", post, {option})?");
        let (code, text) = refusal(&made, all.0, all.1);
        assert_eq!(code, "unknown_argument", "{text}");
    }
    let reference = "reference(\"sensor\", post)?";
    let (_, text) = refusal("part(\"sensor\", post)?", all.0, "sensor.seats(plate)?");
    assert!(text.contains("both parts print"), "{text}");
    let (_, text) = refusal(reference, "[sensor]", "");
    assert!(text.contains("nothing to print"), "{text}");
}
