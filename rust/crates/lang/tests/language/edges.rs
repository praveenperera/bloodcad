//! Rounds and chamfers, and faces that go away again

use bloodcad_lang::source::Source;

use crate::model::{around, errors, printed, run_with};

/// A plate with a post, by the names of their faces
const POST: &str =
    "let plate = box(width: 60mm, depth: 40mm, height: 6mm, center: (0mm, 0mm, 0mm))?.named(\"plate\")?
let post = cylinder(radius: 6mm, height: 20mm, at: (0mm, 0mm, 0mm))?.named(\"post\")?
let part = plate.join(post)?
";

/// What stands behind the equals signs
fn values_of(lines: &str) -> Vec<String> {
    let value = |text: String| text.split_once(" = ").map(|(_, value)| value.to_string());
    printed(&format!("{POST}{lines}"))
        .into_iter()
        .filter_map(value)
        .collect()
}

#[test]
fn rounds_and_chamfers_take_and_give_what_they_have_to() {
    // a round leaves (4 - pi) / 4 of the square on its radius, and a chamfer half of the one on its size
    let lines = "let uprights = edges().straight().along(Z).with_length(6mm)
let round = part.fillet(uprights, radius: 5mm)?
let _lost = dbg(((part.volume() - round.volume()) / 1mm3 * 10).round())
let found = part.fillet(part.find_edges(uprights)?, radius: 5mm)?
let _same = dbg(found.volume() == round.volume())
let flat = part.chamfer(uprights, size: 2mm)?
let _cut = dbg(((part.volume() - flat.volume()) / 1mm3 * 10).round())
let uneven = part.chamfer_from(uprights, faces: faces().facing(X).or(faces().facing(-X)), on: 2mm, across: .Far(4mm))?
let _uneven = dbg(((part.volume() - uneven.volume()) / 1mm3 * 10).round())
let angled = part.chamfer_from(uprights, faces: faces().facing(X).or(faces().facing(-X)), on: 2mm, across: .Angle(45deg))?
let _angled = dbg(((part.volume() - angled.volume()) / 1mm3 * 10).round())
let foot = part.fillet(edges().round().concave(), radius: 3mm)?
let _more = dbg(foot.volume() > part.volume())";
    let values = values_of(lines);
    assert_eq!(values.len(), 6, "{values:?}");
    // (1 - pi / 4) * 25 * 6 at four corners is 128.8 mm3, and facets lie up to 0.01 mm inside of the arc
    let lost: u32 = values[0].parse().expect("tenths of a mm3");
    assert!((1287..=1307).contains(&lost), "{lost}");
    assert_eq!(values[1..], ["true", "480", "960", "480", "true"]);
}

#[test]
fn radii_can_differ_along_an_edge_and_from_edge_to_edge() {
    let lines = "let left = part.find_edge(edges().at((-30mm, -20mm, 0mm)))?
let right = part.find_edge(edges().at((30mm, 20mm, 0mm)))?
let each = part.fillet_each([round_of(left, radius: 2mm), round_of(right, radius: 4mm)])?
let _each = dbg(((part.volume() - each.volume()) / 1mm3 * 10).round())
let varied = part.fillet_varying(left, stops: [radius_at(0, 1mm), radius_at(1, 4mm)])?
let between = part.volume() - varied.volume()
let _between = dbg(between > 1.2mm3 && between < 20.6mm3)
let _room = dbg(match part.fillet_room(left, most: 3mm)? { .Enough => \"enough\", .Limited(radius, ..) => \"less\" })
let _none = dbg(match part.fillet_room(edges().round().convex(), most: 50mm)? { .Enough => false, .Limited(radius, ..) => radius > 5mm && radius <= 6mm })";
    let values = values_of(lines);
    // (1 - pi / 4) * (4 + 16) * 6 is 25.8 mm3
    let lost: u32 = values[0].parse().expect("tenths of a mm3");
    assert!((257..=264).contains(&lost), "{lost}");
    assert_eq!(values[1..], ["true", "enough", "true"]);
}

#[test]
fn what_was_rounded_or_drilled_goes_away_again() {
    let lines = "let uprights = edges().straight().along(Z).with_length(6mm)
let round = part.fillet(uprights, radius: 5mm)?
let sharp = round.without_faces(faces().cylinder().with_radius(5mm))?
let _back = dbg(abs((sharp.volume() - part.volume()) / 1mm3) < 0.001)
let drilled = plate.cut(cylinder(radius: 2mm, height: 10mm, at: (9mm, 9mm, -5mm))?)?
let hole = drilled.find_feature(features().holes())?
let _closed = dbg(abs((drilled.without_faces(hole.faces())?.volume() - plate.volume()) / 1mm3) < 0.001)";
    assert_eq!(values_of(lines), ["true", "true"]);
}

#[test]
fn a_round_that_does_not_fit_says_what_fits() {
    let lines = format!(
        "{POST}let rim = part.named_edges(post_side(), feature(\"post\").end())?\nlet _big = part.fillet(rim, radius: 8mm)?"
    )
    .replace("post_side()", "feature(\"post\").side(0, 1)");
    let source = Source::new("example.bcad", around(&lines));
    let outcome = run_with(&source, &[]);
    let found = errors(&outcome);
    let shown: Vec<String> = found.iter().map(|own| own.render(&source)).collect();
    assert_eq!(found.len(), 1, "{shown:?}");
    assert_eq!(found[0].code_text(), "no_edge_room", "{shown:?}");
    assert_eq!(source.slice(found[0].span), "part.fillet(rim, radius: 8mm)");
    assert!(shown[0].contains("8mm"), "{shown:?}");
}
