//! Lines and outlines that are laid on faces

use feruscad::{Direction, Loop, Path, Point2, Skin, Solid, SweepOptions, mm};

use crate::exact::{assert_caught, assert_listed, assert_same, assert_wrong_unit, at};
use crate::model::printed;

/// A cylinder and a cone, each with the place in front of its side
const FACES: &str = "let rod = cylinder(radius: 10mm, height: 20mm, at: (0mm, 0mm, 0mm))?
let side = rod.skin_at(at: (0mm, -10mm, 10mm), up: Z)?
let hat = cone(bottom: 20mm, top: 0mm, height: 20mm, at: (0mm, 0mm, 0mm))?
let slope = hat.skin_at(at: (0mm, -10mm, 10mm), up: Z)?
let _known = (rod, side, hat, slope)
";

fn side() -> Skin {
    let rod = Solid::cylinder(mm(10.0), mm(20.0), at(0.0, 0.0, 0.0)).unwrap();
    rod.skin_at(at(0.0, -10.0, 10.0), Direction::Z).unwrap()
}

fn slope() -> Skin {
    let hat = Solid::cone(mm(20.0), mm(0.0), mm(20.0), at(0.0, 0.0, 0.0)).unwrap();
    hat.skin_at(at(0.0, -10.0, 10.0), Direction::Z).unwrap()
}

#[test]
fn a_line_on_a_cylinder_becomes_a_screw_line() {
    let climb = Path::start(Point2::ORIGIN).unwrap();
    let climb = climb.line((mm(130.0), mm(8.0))).unwrap();
    let wire = climb.on_skin(&side()).unwrap();
    let bar = |radius| Loop::circle(mm(radius)).unwrap().drawing();
    assert_same(
        &format!(
            "{FACES}let climb = path((0mm, 0mm))?.line((130mm, 8mm))?
let made = circle(radius: 1mm)?.sweep(climb.on_skin(side)?)?"
        ),
        &bar(1.0).sweep(&wire, &SweepOptions::default()).unwrap(),
    );

    let label = Loop::rounded_rectangle(mm(12.0), mm(8.0), mm(3.0)).unwrap();
    let ring = label.on_skin(&side()).unwrap();
    assert!(ring.is_closed());
    assert_same(
        &format!(
            "{FACES}let label = rounded_rectangle(width: 12mm, height: 8mm, radius: 3mm)?
let made = circle(radius: 0.5mm)?.sweep(label.on_skin(side)?)?"
        ),
        &bar(0.5).sweep(&ring, &SweepOptions::default()).unwrap(),
    );
}

#[test]
fn a_line_keeps_off_the_tip_of_a_cone() {
    // the tip lies 14.1 mm up the side
    let behind = "path((-5mm, 17mm))?.line((5mm, 17mm))?.on_skin(slope)";
    assert_caught(FACES, behind, "OverlapsItself");
    let into = "path((0mm, 0mm))?.line((0mm, 200.sqrt() * 1mm))?.on_skin(slope)";
    assert_caught(FACES, into, "DetailTooDeep");
    let around = "rectangle(width: 10mm, height: 4mm, at: (0mm, 15mm))?.on_skin(slope)";
    assert_caught(FACES, around, "OverlapsItself");
}

#[test]
fn a_cone_tells_how_a_text_bends() {
    let bend = slope().bend().unwrap();
    // a text on the outside of a cone that narrows upward hangs from its circle
    assert!(bend < mm(0.0));
    assert_same(
        &format!(
            "{FACES}let bend = slope.bend().ok_or(\"a cone has one\")?
let made = sphere(radius: -bend, center: (0mm, 0mm, 0mm))?"
        ),
        &Solid::sphere(-bend, at(0.0, 0.0, 0.0)).unwrap(),
    );
    // a cylinder has none, which no program can take for a length
    assert_eq!(side().bend(), None);
    let found = printed(&format!("{FACES}let _none = dbg(side.bend())"));
    assert!(found[0].ends_with("= None"), "{found:?}");
    assert_wrong_unit(&format!("{FACES}let _bend: Length = slope.bend()"));
}

#[test]
fn a_wrong_unit_does_not_run() {
    let climb = "path((0mm, 0mm))?.line((130mm, 8mm))?";
    for call in [
        format!("{climb}.on_skin(5mm)?"),
        format!("{climb}.on_skin(GROUND)?"),
        "circle(radius: 1mm)?.on_skin(5deg)?".into(),
        "slope.bend().or(5deg)".into(),
    ] {
        assert_wrong_unit(&format!("{FACES}let _made = {call}"));
    }
}

#[test]
fn the_lists_show_every_call() {
    assert_listed("on_skin", &["path: Path, skin: Skin", "Result<Wire>"]);
    assert_listed("on_skin", &["outline: Loop, skin: Skin", "Result<Wire>"]);
    assert_listed("bend", &["skin: Skin", "Option<Length>"]);
}
