//! What lies on the bed, and what cannot

use bloodcad_kernel::{self as kernel, FaceName, Surface};
use bloodcad_units::Angle;

use crate::fault::{FaultCode, FaultPlace};
use crate::finder::faces;
use crate::joint::{Joint, Seam};
use crate::part::{Body, Part};
use crate::piece::PieceSet;
use crate::place::{Direction, Move, Plane};
use crate::printer::Printer;
use crate::relief::Relief;
use crate::report::Verdict;
use crate::solid::Solid;
use crate::{Color, Design, Filament, Point3, mm};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A named box around a point
fn block(name: &str, size: [f64; 3], center: Point3) -> Solid {
    let [x, y, z] = size.map(mm);
    let solid = Solid::block(x, y, z, center).unwrap();
    solid.named(name).unwrap()
}

fn face(name: &str) -> FaceName {
    FaceName::feature(name)
}

fn pieces(part: Part) -> PieceSet {
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    design.piece_set()
}

/// A foot with a round bar through it that reaches 4 mm below
fn foot() -> Solid {
    let bar = Solid::cylinder(mm(3.0), mm(8.0), at(0.0, 0.0, -4.0)).unwrap();
    let foot = block("foot", [10.0, 10.0, 5.0], at(0.0, 0.0, 2.5));
    foot.join(&bar.named("bar").unwrap()).unwrap()
}

#[test]
fn a_named_face_goes_to_the_bed_whichever_way_it_looks() {
    let slot = block("slot", [4.0, 40.0, 2.0], at(0.0, 0.0, 15.0));
    let whole = block("block", [10.0, 20.0, 30.0], Point3::ORIGIN);
    let whole = whole.cut(&slot).unwrap();
    let name = face("block");
    // the face on the bed is as large as it was, less its slot, and the part stands on the side
    // across
    for (face, area, height) in [
        (name.start(), 200.0, 30.0),
        (name.end(), 120.0, 30.0),
        (name.side(0, 4), 296.0, 20.0),
        (name.side(1, 4), 600.0, 10.0),
        (name.side(2, 4), 296.0, 20.0),
        (name.side(3, 4), 600.0, 10.0),
    ] {
        // the start of the part may lean, and the place where it was modeled does not matter
        for lean in [0.0, 37.0, 180.0] {
            let turn = |angle, axis| Move::turn(Angle::degrees(angle), axis);
            let mut s = whole.clone();
            for by in [
                turn(lean, Direction::Y),
                turn(lean / 3.0, Direction::X),
                Move::shift(at(5.0, -7.0, 40.0)),
            ] {
                s = s.moved(by).unwrap();
            }
            let made = pieces(Part::new("part", &s).unwrap().with_bed(&face).unwrap());
            let down = &made.pieces[0].lying;
            let bounds = down.bounds();
            assert!(bounds.low.z.abs() < 1e-9, "{face} {lean}");
            assert!((bounds.high.z - height).abs() < 1e-9, "{face} {lean}");
            assert!((down.bed_contact() - area).abs() < 1e-6, "{face} {lean}");
            let lying = made.pieces[0].bodies[0].solid();
            let Surface::Flat { through, outward } = lying.0.named_surface(&face).unwrap() else {
                panic!("{face} is not flat");
            };
            assert!(through.z.abs() < 1e-9);
            assert!((outward.vector().z + 1.0).abs() < 1e-12);
            // the finished object stays where it was modeled
            assert_eq!(made.pieces[0].placed.bounds(), s.0.bounds());
        }
    }
}

#[test]
fn a_bed_that_cannot_be_is_refused() {
    let part = Part::new("part", &foot()).unwrap();
    let refused = |name: FaceName| part.with_bed(&name).unwrap_err();
    let below = refused(face("foot").start());
    assert_eq!(below.code, FaultCode::BadPlace);
    assert_eq!(
        below.reason,
        "the part reaches 4 mm below the face for the bed, foot start"
    );
    assert_eq!(below.subject, "part part, bed");
    let Some(FaultPlace::Space(lowest)) = below.place else {
        panic!("{below:?}");
    };
    assert_eq!(lowest.z, mm(-4.0));

    let round = refused(face("bar").side(0, 1));
    assert_eq!(round.code, FaultCode::NotFlat);
    assert_eq!(
        round.reason,
        "the face for the bed, bar side 0 of 1, is not flat"
    );

    let unknown = refused(face("feet"));
    assert_eq!(unknown.code, FaultCode::UnknownFaceName);
    assert!(
        unknown.reason.starts_with("no face for the bed: "),
        "{unknown}"
    );
    assert!(unknown.to_string().contains("foot"), "{unknown}");

    // all faces of a feature lie in more than one plane
    let several = refused(face("foot"));
    assert!(
        several.reason.starts_with("no face for the bed: "),
        "{several}"
    );
    assert!(part.with_bed(&face("bar").start()).is_ok());
}

#[test]
fn a_part_is_told_only_once_how_to_lie() {
    let part = Part::new("part", &foot()).unwrap();
    let bar = face("bar").start();
    let turn = Move::turn(Angle::degrees(90.0), Direction::X);
    let both = [
        part.with_print(turn).unwrap().with_bed(&bar),
        part.with_bed(&bar).unwrap().with_print(turn),
    ];
    for refused in both {
        let refused = refused.unwrap_err();
        assert_eq!(refused.code, FaultCode::BadOptions);
        assert!(
            refused.reason.starts_with("give `print` or `bed`"),
            "{refused}"
        );
    }
    // a turn that leaves everything where it is says nothing
    let part = part.with_print(Move::NONE).unwrap().with_bed(&bar).unwrap();
    let part = part.with_print(Move::NONE).unwrap();
    assert_eq!(pieces(part).pieces[0].lying.bounds().high.z, 9.0);
}

#[test]
fn the_last_bed_counts() {
    let block = block("block", [10.0, 20.0, 30.0], Point3::ORIGIN);
    let part = Part::new("part", &block).unwrap();
    let part = part.with_bed(&face("block").side(0, 4)).unwrap();
    let part = part.with_bed(&face("block").side(1, 4)).unwrap();
    let height = pieces(part).pieces[0].lying.bounds().high.z;
    assert!((height - 10.0).abs() < 1e-9, "{height}");
}

fn ink(slot: u32, name: &str) -> Filament {
    let grey = u8::try_from(slot * 40).unwrap();
    Filament::new(slot, name, Color::rgb(grey, grey, grey)).unwrap()
}

/// A plate with letters that end flush with its top
fn sign() -> Vec<Body> {
    let plate = block("plate", [40.0, 20.0, 3.0], at(0.0, 0.0, 1.5));
    let letters = |high: f64| block("letters", [20.0, 4.0, high], at(0.0, 0.0, 2.2 + high / 2.0));
    let plate = plate.cut(&letters(1.0)).unwrap();
    vec![
        Body::new("plate", &plate, &ink(1, "white")).unwrap(),
        Body::new("letters", &letters(0.8), &ink(2, "blue")).unwrap(),
    ]
}

#[test]
fn a_face_of_one_body_lays_all_bodies_on_the_bed() {
    let sign = Part::of_bodies("sign", sign()).unwrap();
    for name in ["plate", "letters"] {
        let made = pieces(sign.with_bed(&face(name).end()).unwrap());
        let piece = &made.pieces[0];
        assert!((piece.lying.bounds().high.z - 3.0).abs() < 1e-9);
        // the letters looked up, and are in the first layers now
        let letters = piece.bodies[1].solid().0.bounds();
        assert!(letters.low.z.abs() < 1e-9);
        assert!((letters.high.z - 0.8).abs() < 1e-9);
        assert!((piece.placed.bounds().high.z - 3.0).abs() < 1e-9);
    }
}

#[test]
fn bodies_without_the_face_or_below_it_are_refused() {
    let sign = Part::of_bodies("sign", sign()).unwrap();
    let unknown = sign.with_bed(&face("stand").end()).unwrap_err();
    assert_eq!(unknown.code, FaultCode::UnknownFaceName);
    assert_eq!(
        unknown.reason,
        "no face for the bed: stand end: its bodies have no such name, only letters, plate"
    );
    // the pocket for the letters has their name too, and its floor looks the other way
    let pocket = sign.with_bed(&face("letters").start()).unwrap_err();
    assert_eq!(pocket.code, FaultCode::Several);
    // the plate reaches below the letters
    let solids = [
        block("plate", [40.0, 20.0, 3.0], at(0.0, 0.0, 1.5)),
        block("letters", [20.0, 4.0, 1.0], at(0.0, 0.0, 3.5)),
    ];
    let bodies = solids.iter().zip(["plate", "letters"]);
    let bodies = bodies.map(|(solid, name)| Body::new(name, solid, &ink(1, "white")).unwrap());
    let raised = Part::of_bodies("sign", bodies.collect()).unwrap();
    let below = raised.with_bed(&face("letters").start()).unwrap_err();
    assert_eq!(below.code, FaultCode::BadPlace);
    assert_eq!(
        below.reason,
        "the part reaches 3 mm below the face for the bed, letters start"
    );
    // two bodies with one name that lie at different heights
    let step = |name, z| {
        let solid = block("step", [5.0, 5.0, 5.0], at(z, 0.0, z));
        Body::new(name, &solid, &ink(1, "white")).unwrap()
    };
    let stairs = Part::of_bodies("stairs", vec![step("one", 0.0), step("two", 9.0)]).unwrap();
    let several = stairs.with_bed(&face("step").start()).unwrap_err();
    assert_eq!(several.code, FaultCode::Several);
    assert_eq!(
        several.reason,
        "no face for the bed: step start is 2 different faces of its bodies"
    );
}

#[test]
fn a_body_whose_feature_has_no_parts_keeps_that_fault_in_either_order() {
    let plate = block("plate", [20.0, 20.0, 3.0], at(0.0, 0.0, 1.5));
    let rest = Solid::block(mm(10.0), mm(10.0), mm(3.0), at(25.0, 0.0, 1.5)).unwrap();
    let side = rest.find_faces(&faces().facing(Direction::X)).unwrap();
    let rest = rest.with_faces_named("rest", &side).unwrap();
    let plate_body = Body::new("plate", &plate, &ink(1, "white")).unwrap();
    let rest_body = Body::new("rest", &rest, &ink(2, "blue")).unwrap();

    for bodies in [
        vec![plate_body.clone(), rest_body.clone()],
        vec![rest_body, plate_body],
    ] {
        let part = Part::of_bodies("assembly", bodies).unwrap();
        let refused = part.with_bed(&face("rest").end()).unwrap_err();
        assert_eq!(refused.code, FaultCode::UnknownFaceName, "{refused}");
        assert_eq!(
            refused.reason, "no face for the bed: rest end: the feature has no such part",
            "{refused}"
        );
        assert!(
            !refused.reason.contains("its bodies have no such name"),
            "{refused}"
        );
        assert!(
            refused
                .hints
                .iter()
                .any(|h| h.contains("ask for the whole feature")),
            "{refused:?}"
        );
    }
}

/// A beam along x that a flat seam cuts in the middle
fn beam(solid: &Solid) -> Part {
    let cut = Plane::facing(Point3::ORIGIN, Direction::X).unwrap();
    let seams = vec![Seam::new(cut, Joint::Flat).unwrap()];
    Part::split("beam", solid, seams).unwrap()
}

#[test]
fn every_piece_of_a_split_part_lies_on_its_own_piece_of_the_face() {
    let solid = block("beam", [80.0, 20.0, 10.0], Point3::ORIGIN);
    let made = pieces(beam(&solid).with_bed(&face("beam").side(0, 4)).unwrap());
    assert_eq!(made.pieces.len(), 2);
    for piece in &made.pieces {
        let bounds = piece.lying.bounds();
        assert!(bounds.low.z.abs() < 1e-9 && (bounds.high.z - 20.0).abs() < 1e-9);
    }
}

#[test]
fn a_piece_that_cannot_lie_on_the_face_fails_the_split() {
    // the end of the beam is only on one of its pieces
    let solid = block("beam", [80.0, 20.0, 10.0], Point3::ORIGIN);
    let made = pieces(beam(&solid).with_bed(&face("beam").side(1, 4)).unwrap());
    assert!(made.pieces.is_empty());
    assert!(!made.answers.iter().all(|a| a.verdict == Verdict::Holds));
    let told = format!("{:?}", made.answers);
    assert!(told.contains("no face for the bed: "), "{told}");

    // a foot below one of them
    let foot = block("foot", [5.0, 5.0, 5.0], at(30.0, 0.0, -6.0));
    let made = pieces(
        beam(&solid.join(&foot).unwrap())
            .with_bed(&face("beam").start())
            .unwrap(),
    );
    assert!(made.pieces.is_empty());
    let told = format!("{:?}", made.answers);
    assert!(
        told.contains("the part reaches 3.5 mm below the face for the bed, beam start"),
        "{told}"
    );
}

#[test]
fn turns_are_the_shortest() {
    let down = |x, y, z| super::turned_down(kernel::v3(x, y, z)).unwrap();
    assert_eq!(down(0.0, 0.0, -1.0), Move::NONE);
    let over = Move::turn(Angle::degrees(180.0), Direction::X);
    assert_eq!(down(0.0, 0.0, 1.0), over);
    // +x goes down around y, and y stays
    let turn = down(1.0, 0.0, 0.0).0;
    let near = |a: kernel::V3, b: kernel::V3| (a - b).len() < 1e-12;
    assert!(near(
        turn.point(kernel::v3(1.0, 0.0, 0.0)),
        kernel::v3(0.0, 0.0, -1.0)
    ));
    assert!(near(
        turn.point(kernel::v3(0.0, 1.0, 0.0)),
        kernel::v3(0.0, 1.0, 0.0)
    ));
}

#[test]
fn a_relief_narrows_the_first_layer_on_the_face_for_the_bed() {
    let plate = block("plate", [40.0, 20.0, 3.0], at(0.0, 0.0, 1.5));
    let letters = block("letters", [20.0, 4.0, 0.8], at(0.0, 0.0, 2.6));
    let bodies = vec![
        Body::new("plate", &plate.cut(&letters).unwrap(), None).unwrap(),
        Body::new("letters", &letters, None).unwrap(),
    ];
    let sign = Part::of_bodies("sign", bodies).unwrap();
    let sign = sign.with_bed(&face("plate").end()).unwrap();
    let sign = sign.with_relief(Relief::By(mm(0.3))).unwrap();
    let made = pieces(sign);
    let piece = &made.pieces[0];
    let step = 0.2 * (800.0 - 39.4 * 19.4);
    assert!((piece.lying.volume() - (2400.0 - step)).abs() < 1e-6);
    // the letters looked up, and are in the first layers now
    let low = piece.bodies[1].solid().kernel().bounds();
    assert!(low.low.z.abs() < 1e-9 && (low.high.z - 0.8).abs() < 1e-9);
    // the narrow layer is on top where it was modeled
    let area = piece.placed.section_area(2.9).unwrap();
    assert!((area - 39.4 * 19.4).abs() < 1e-6, "{area}");
}
