use crate::report::Basis;
mod whole;

use std::f64::consts::PI;

use feruscad_kernel::{
    self as kernel, Affine, BoxPosition, Direction, ORIGIN, Plane, RoundOptions, Tolerance, V3,
    block, cone, cylinder, v3,
};
use feruscad_units::{Area, Clearance, Length};

use crate::fault::{Fault, FaultCode, FaultPlace};
use crate::joint::{Dovetails, Joint, Pins, Seam};
use crate::part::{Brim, Part, Supports};
use crate::piece::{Piece, PieceSet};
use crate::printer::{Fit, Gap, Printer};
use crate::report::{Subject, Verdict};
use crate::require::FitRule;
use crate::solid::Solid;
use crate::{Design, mm};

fn centered(x: f64, y: f64, z: f64, at: V3) -> kernel::Solid {
    block(v3(x, y, z), BoxPosition::Center(at)).unwrap()
}

fn beam() -> kernel::Solid {
    centered(600.0, 60.0, 40.0, ORIGIN)
}

fn seam(at: V3, normal: V3, joint: Joint) -> Seam {
    let plane = Plane::facing(at, Direction::new(normal).unwrap()).unwrap();
    Seam::new(crate::Plane(plane), joint).unwrap()
}

fn toward(x: f64, y: f64, z: f64) -> crate::Direction {
    crate::Direction(Direction::new(v3(x, y, z)).unwrap())
}

const X: V3 = V3 {
    x: 1.0,
    y: 0.0,
    z: 0.0,
};

fn split_part(part: &Part) -> PieceSet {
    let design = Design::new(&Printer::unmeasured(), vec![part.clone()], vec![], vec![]).unwrap();
    design.piece_set()
}

/// Cuts a solid, and checks what every split part has to hold
fn split(name: &str, solid: kernel::Solid, seams: Vec<Seam>) -> PieceSet {
    let part = Part::split(name, &Solid::from(solid), seams).unwrap();
    let out = split_part(&part);
    assert_joined(&out);
    out
}

/// Fails with the first joint that does not hold, and with pieces that are not in the finished
/// object as the joints want them
fn assert_joined(a: &PieceSet) {
    for answer in &a.answers {
        let basis = match answer.subject {
            Subject::Clearance => Basis::Bounded,
            Subject::Fill | Subject::Slide => Basis::Exhaustive,
            subject => panic!("unexpected split answer {subject:?}"),
        };
        assert_eq!(answer.verdict, Verdict::Holds(basis), "{answer:?}");
    }
    assert_eq!(count(a, Subject::Fill), 1);
    let printer = Printer::unmeasured();
    for fit in &a.fits {
        let [first, second] = fit
            .sides()
            .map(|side| &piece(a, &side.item().to_string()).placed);
        let FitRule::Clearance {
            gap,
            pull,
            in_round_hole,
            ..
        } = fit.rule
        else {
            continue;
        };
        let allowance = if in_round_hole { 0.1 } else { 0.0 };
        let wanted = printer.gap(gap).in_mm() + allowance;
        let pulled = second.moved(Affine::shift(pull.into())).unwrap();
        let kernel::Meeting::Apart { gap } = first.meeting(&pulled).unwrap() else {
            panic!("{fit:?} overlaps");
        };
        assert!((gap - wanted).abs() < 0.02, "{fit:?} has {gap}");
    }
}

fn count(a: &PieceSet, subject: Subject) -> usize {
    a.answers.iter().filter(|x| x.subject == subject).count()
}

fn piece<'a>(a: &'a PieceSet, name: &str) -> &'a Piece {
    let found = a.pieces.iter().find(|p| p.name.as_str() == name);
    found.unwrap_or_else(|| panic!("{name} is missing"))
}

fn volume(a: &PieceSet, name: &str) -> f64 {
    piece(a, name).placed.volume()
}

fn names(a: &PieceSet) -> String {
    let all: Vec<&str> = a.pieces.iter().map(|p| p.name.as_str()).collect();
    all.join(" ")
}

/// Why a part cannot be cut
fn refusal(solid: &kernel::Solid, seams: Vec<Seam>) -> Option<Fault> {
    let name = crate::Name::new("thing").unwrap();
    let whole = super::Whole {
        name: &name,
        solid: &std::sync::Arc::new(solid.clone()),
        filament: None,
        seams: &seams,
        options: &crate::part::PartOptions::default(),
        prints: &[],
    };
    let mut out = PieceSet::default();
    whole.split_into(&Printer::unmeasured(), &mut out).err()
}

fn refused(solid: &kernel::Solid, seams: Vec<Seam>) -> String {
    refusal(solid, seams).expect("it is refused").to_string()
}

fn assert_near(found: f64, wanted: f64, within: f64) {
    assert!((found - wanted).abs() < within, "{found} for {wanted}");
}

fn pins(diameter: f64, depth: f64) -> Pins {
    Pins {
        diameter: mm(diameter),
        depth: mm(depth),
        ..Pins::default()
    }
}

#[test]
fn a_beam_comes_apart_into_pieces_with_pins_and_nothing_is_lost() {
    let printer = Printer::unmeasured();
    let flat = |length| printer.pieces_for(mm(length), &Joint::Flat).unwrap();
    assert_eq!([600.0, 246.0, 246.1, 490.0].map(flat), [3, 1, 2, 2]);
    // what sticks out of a piece needs room too
    let fixed = Joint::Pins(Pins {
        fixed: true,
        ..pins(6.0, 12.0)
    });
    assert_eq!(printer.pieces_for(mm(490.0), &fixed).unwrap(), 3);
    let tails = Joint::Dovetails(Dovetails::along(crate::Direction::Z));
    assert_eq!(printer.pieces_for(mm(246.0), &tails).unwrap(), 1);

    let joint = Joint::Pins(pins(8.0, 12.0));
    let seams = Seam::evenly(&beam().into(), crate::Direction::X, 3, joint).unwrap();
    let a = split("beam", beam(), seams);
    // a further piece comes after all of these
    assert_eq!(
        names(&a),
        "beam-1 beam-2 beam-pin-1 beam-pin-2 beam-3 beam-pin-3 beam-pin-4"
    );
    // the holes are 8.2 mm wide and 12.5 mm deep on each side
    let hole = PI * 4.1 * 4.1 * 12.5;
    let third = 200.0 * 60.0 * 40.0;
    assert_near(volume(&a, "beam-1"), third - 2.0 * hole, 10.0);
    assert_near(volume(&a, "beam-2"), third - 4.0 * hole, 20.0);
    // two pieces for each pin
    assert_eq!(a.fits.len(), 8);
    // a pin stands on its end
    let pin = piece(&a, "beam-pin-1");
    assert_near(pin.lying.bounds().size().z, 24.0, 1e-9);
    assert_eq!(pin.options.brim, Some(Brim::Auto));
    assert_eq!(pin.options.least_contact, Area::mm2(10.0));
}

#[test]
fn pins_may_belong_to_a_piece_or_press_in_or_have_the_hole_allowance() {
    let half = 200.0 * 60.0 * 40.0;
    let pin = PI * 16.0 * 10.0;
    let base = pins(8.0, 10.0);
    let fixed = Pins {
        fixed: true,
        ..base
    };
    let cases = [
        (fixed, 0.1),
        (
            Pins {
                upright_holes: true,
                ..fixed
            },
            0.2,
        ),
        (
            Pins {
                gap: Fit::Press.into(),
                ..base
            },
            0.0,
        ),
        (
            Pins {
                gap: Fit::Loose.into(),
                upright_holes: true,
                ..base
            },
            0.4,
        ),
        (
            Pins {
                gap: Gap::Exact(Clearance::new(mm(0.6)).unwrap()),
                ..base
            },
            0.6,
        ),
    ];
    for (joint, gap) in cases {
        let whole = centered(400.0, 60.0, 40.0, ORIGIN);
        let a = split("beam", whole, vec![seam(ORIGIN, X, Joint::Pins(joint))]);
        assert_eq!(a.pieces.len(), if joint.fixed { 2 } else { 4 });
        let hole = PI * (4.0 + gap) * (4.0 + gap) * (10.0 + f64::max(gap, 0.5));
        assert_near(volume(&a, "beam-2"), half - 2.0 * hole, 10.0);
        let behind = if joint.fixed {
            half + 2.0 * pin
        } else {
            half - 2.0 * hole
        };
        assert_near(volume(&a, "beam-1"), behind, 20.0);
        assert_eq!(a.fits.len(), if joint.fixed { 1 } else { 4 });
        let is_press = a
            .fits
            .iter()
            .all(|f| matches!(f.rule, FitRule::Press { .. }));
        assert_eq!(is_press, gap == 0.0);
    }
}

#[test]
fn tails_slide_in_one_way_and_keep_their_gap_and_stop_at_the_end() {
    let joint = Joint::Dovetails(Dovetails {
        count: 2,
        ..Dovetails::along(toward(0.0, 0.0, -3.0))
    });
    let seams = Seam::evenly(&beam().into(), crate::Direction::X, 3, joint).unwrap();
    let a = split("beam", beam(), seams);
    assert_eq!(names(&a), "beam-1 beam-2 beam-3");
    // a tail is 12 mm wide at the cut, 6 mm deep, and 15.215 mm wide there. It ends 2 mm and the
    // slope over the bed
    let slope = 38.0 - 0.1 * 2f64.sqrt();
    let tail = 6.0 * 13.6077 * slope - 18.0 * 12.0 - 2.0 * 72.0 * 0.26795;
    assert_near(volume(&a, "beam-3"), 200.0 * 60.0 * 40.0 + 2.0 * tail, 1.0);
    let side = |name: &str| piece(&a, name).placed.bounds();
    assert_eq!(side("beam-3").low.x, side("beam-2").high.x - 6.0);
    assert_eq!(count(&a, Subject::Slide), 4);
    // the gap of the profile, to the last digits that the report shows
    let gaps: Vec<String> = a
        .answers
        .iter()
        .filter(|x| x.subject == Subject::Clearance)
        .map(|x| x.measured.unwrap().to_string())
        .collect();
    assert_eq!(gaps, ["0.1mm"; 4]);
}

#[test]
fn seams_may_cross_and_every_pair_of_pieces_that_touch_gets_joints() {
    let seams = vec![
        seam(ORIGIN, X, Joint::Pins(Pins::default())),
        seam(
            ORIGIN,
            v3(0.0, 1.0, 0.0),
            Joint::Dovetails(Dovetails {
                depth: mm(5.0),
                ..Dovetails::along(toward(0.0, 0.0, -1.0))
            }),
        ),
    ];
    let a = split("slab", centered(400.0, 400.0, 20.0, ORIGIN), seams);
    assert_eq!(
        names(&a),
        "slab-1 slab-2 slab-3 slab-pin-1 slab-pin-2 slab-4 slab-pin-3 slab-pin-4"
    );
    assert_eq!(count(&a, Subject::Slide), 2);
    // the first piece is behind both planes
    let at = a.pieces[0].placed.bounds().center();
    assert!(at.x < 0.0 && at.y < 0.0);
}

#[test]
fn a_cut_may_leave_several_pieces_on_one_side() {
    // a U whose legs come off
    let window = centered(60.0, 160.0, 30.0, v3(0.0, 40.0, 0.0));
    let u = centered(100.0, 200.0, 20.0, ORIGIN).cut(&window).unwrap();
    let joint = Joint::Pins(Pins {
        count: 1,
        ..Pins::default()
    });
    let a = split("u", u, vec![seam(ORIGIN, v3(0.0, 1.0, 0.0), joint)]);
    // the leg on the left comes before the one on the right
    assert_eq!(names(&a), "u-1 u-2 u-pin-1 u-3 u-pin-2");
    assert_eq!(piece(&a, "u-2").placed.bounds().high.x, -30.0);
    assert_eq!(piece(&a, "u-3").placed.bounds().low.x, 30.0);
}

#[test]
fn a_cut_along_a_face_joins_what_both_sides_have_from_either_side() {
    // an arm beside the middle of a block, cut off where it begins
    let whole = centered(20.0, 100.0, 100.0, v3(-10.0, 0.0, 0.0))
        .union(&centered(41.0, 20.0, 30.0, v3(19.5, 35.0, 0.0)))
        .unwrap();
    for x in [1.0, -1.0] {
        let at = |joint| vec![seam(ORIGIN, v3(x, 0.0, 0.0), joint)];
        let a = split("arm", whole.clone(), at(Joint::Pins(Pins::default())));
        assert_eq!(names(&a), "arm-1 arm-2 arm-pin-1 arm-pin-2");
        assert_eq!(a.fits.len(), 4);

        // seen from the arm, the block is behind the cut, and the slot goes on to its edge at the
        // top
        let tails = Dovetails {
            width: mm(8.0),
            ..Dovetails::along(toward(0.0, 0.0, -1.0))
        };
        let a = split("arm", whole.clone(), at(Joint::Dovetails(tails)));
        assert_eq!(names(&a), "arm-1 arm-2");
        assert_eq!(count(&a, Subject::Slide), 1);
        // the piece with the tail reaches 6 mm across the cut
        let front = piece(&a, "arm-2").placed.bounds();
        // the arm is 30 mm high, and its tail goes on for 35 mm above it. The block is 100 mm high
        let (reach, height) = if x > 0.0 {
            (front.low.x, 65.0)
        } else {
            (front.high.x, 100.0)
        };
        assert_near(reach, -6.0 * x, 1e-6);
        assert_near(front.size().z, height, 1e-6);
    }
}

#[test]
fn tails_in_both_sides_of_a_frame_come_in_from_its_window() {
    let outer = centered(200.0, 200.0, 30.0, ORIGIN);
    let frame = outer.cut(&centered(140.0, 140.0, 40.0, ORIGIN)).unwrap();
    for slide in [toward(0.0, 1.0, 0.0), toward(0.0, 0.0, 1.0)] {
        let joint = Joint::Dovetails(Dovetails::along(slide));
        let a = split("frame", frame.clone(), vec![seam(ORIGIN, X, joint)]);
        assert_eq!(count(&a, Subject::Slide), 2);
    }
    // a window shorter than the bars leaves no way in
    let slim = outer.cut(&centered(140.0, 40.0, 40.0, ORIGIN)).unwrap();
    let joint = Joint::Dovetails(Dovetails::along(toward(0.0, 1.0, 0.0)));
    let told = refused(&slim, vec![seam(ORIGIN, X, joint)]);
    assert!(
        told.contains("the slot of the tail around (0mm, ") && told.contains("is in the way"),
        "{told}"
    );
}

#[test]
fn a_hole_beside_a_slot_is_found_wherever_it_is() {
    let tails = Joint::Dovetails(Dovetails::along(toward(0.0, 0.0, 1.0)));
    let cut = || vec![seam(ORIGIN, X, tails)];
    let thick = centered(100.0, 60.0, 40.0, ORIGIN);
    let bored = |x: f64, y: f64| {
        let options = RoundOptions {
            at: v3(x, y, 0.0),
            axis: Direction::Z,
            centered: true,
            tolerance: Tolerance::default(),
        };
        thick.cut(&cylinder(2.5, 60.0, options).unwrap()).unwrap()
    };
    // the slot is 6.1 mm deep and 15.4 mm wide there. A bore of 5 mm leaves 0.3 mm, first below it
    // and then beside it
    let holes = [(-8.9, 3.9), (-3.0, 10.4), (-8.0, 9.7)].map(|(x, y)| bored(x, y));
    // a slot as deep as the piece behind it, on a level back and on one that leans
    let shallow = centered(10.0, 60.0, 40.0, ORIGIN);
    let leaning = centered(80.0, 100.0, 100.0, v3(-47.0, 0.0, 0.0))
        .moved(Affine::turn_y(12.0))
        .unwrap();
    let wedge = thick.cut(&leaning).unwrap();
    for thin in holes.iter().chain([&shallow, &wedge]) {
        let told = refused(thin, cut());
        let wanted = "less than 2mm would be left beside the slot";
        assert!(told.contains(wanted), "{told}");
    }
    // 2.2 mm are left here
    assert_eq!(refusal(&bored(-10.8, 3.9), cut()), None);
}

#[test]
fn a_round_bar_has_room_for_two_pins_however_large_or_fine() {
    for (radius, tolerance) in [(130.0, 0.05), (30.0, 0.001), (12.0, 0.05)] {
        let options = RoundOptions {
            centered: true,
            tolerance: Tolerance::new(tolerance, 20.0).unwrap(),
            ..RoundOptions::default()
        };
        let bar = cylinder(radius, 60.0, options).unwrap();
        let joint = Joint::Pins(Pins::default());
        let found = refusal(&bar, vec![seam(ORIGIN, v3(0.0, 0.0, 1.0), joint)]);
        assert_eq!(found, None, "a radius of {radius}");
    }
}

/// A tube with a cone inside, and a side hole that ends right beside the cut
fn tube(turn: f64) -> kernel::Solid {
    let at = |at: V3, axis: Direction, centered: bool| RoundOptions {
        at,
        axis,
        centered,
        tolerance: Tolerance::default(),
    };
    let hollow = cone(
        20.0,
        30.0,
        122.0,
        at(v3(0.0, 0.0, -61.0), Direction::Z, false),
    )
    .unwrap();
    let side = cylinder(4.0, 100.0, at(v3(0.0, 0.0, 14.0), Direction::X, false)).unwrap();
    cylinder(45.0, 120.0, at(ORIGIN, Direction::Z, true))
        .and_then(|s| s.cut(&hollow)?.cut(&side)?.moved(Affine::turn_z(turn)))
        .unwrap()
}

/// Joints for its walls, with how many pieces they leave
fn tube_joints() -> [(Joint, usize); 2] {
    let tails = Joint::Dovetails(Dovetails {
        width: mm(5.0),
        depth: mm(4.0),
        wall: mm(1.2),
        ..Dovetails::along(toward(0.0, 1.0, 0.0))
    });
    let three = Joint::Pins(Pins {
        count: 3,
        depth: mm(8.0),
        gap: Fit::Sliding.into(),
        ..Pins::default()
    });
    [(tails, 2), (three, 5)]
}

fn split_a_tube(x: f64, y: f64, turn: f64) {
    for (joint, pieces) in tube_joints() {
        let cut = seam(v3(1.0, 2.0, -3.0), v3(x, y, 1.0), joint);
        let a = split("tube", tube(turn), vec![cut]);
        assert_eq!(a.pieces.len(), pieces);
    }
}

#[test]
fn a_level_cut_through_curved_walls_fills_the_whole_whatever_the_joint() {
    split_a_tube(0.0, 0.0, 0.0);
}

#[test]
fn a_tilted_cut_through_curved_walls_does_too() {
    split_a_tube(0.05, 0.1, 40.0);
}

#[test]
fn a_cut_that_leans_the_other_way_does_too() {
    split_a_tube(-0.12, 0.07, 111.0);
}

#[test]
fn a_cut_without_room_for_its_joints_is_refused_with_the_place() {
    // walls of 3 mm around a square tube
    let tube = beam().cut(&centered(700.0, 54.0, 34.0, ORIGIN)).unwrap();
    let there = v3(50.0, 0.0, 0.0);
    let tails = Joint::Dovetails(Dovetails::along(toward(0.0, 0.0, 1.0)));
    let assert_there = |solid: &kernel::Solid, joint: Joint, wanted: &str| {
        let seams = vec![seam(there, X, joint)];
        let fault = refusal(solid, seams.clone()).expect("it is refused");
        assert_eq!(fault.code, FaultCode::NoRoom);
        assert!(fault.reason.contains(wanted), "{fault}");
        let part = Part::split("thing", &Solid::from(solid.clone()), seams).unwrap();
        let made = split_part(&part);
        let [answer] = &made.answers[..] else {
            panic!("{:?}", made.answers);
        };
        assert_eq!(
            (answer.subject, answer.verdict),
            (Subject::Pieces, Verdict::Fails(Basis::Sampled))
        );
        assert!(answer.text.contains(wanted), "{answer}");
        let Some(FaultPlace::Space(at)) = fault.place else {
            panic!("{fault} has no place");
        };
        assert_near(at.x.in_mm(), 50.0, 1e-9);
        fault
    };
    let thin = "seam 1 cuts through material that is too thin for its pins";
    let fault = assert_there(&tube, Joint::Pins(pins(4.0, 10.0)), thin);
    assert_eq!(fault.required, Some(mm(3.6).into()));
    // wide enough on the plane, but a hole crosses the pins 5 mm behind it
    let slit = centered(4.0, 100.0, 100.0, v3(43.0, 0.0, 0.0));
    let drilled = beam().cut(&slit).unwrap();
    assert_there(&drilled, Joint::Pins(Pins::default()), thin);
    assert_there(&tube, tails, "seam 1 has no room for a dovetail");

    let nine = Joint::Pins(Pins {
        count: 9,
        ..Pins::default()
    });
    let told = refused(
        &centered(100.0, 30.0, 10.0, ORIGIN),
        vec![seam(ORIGIN, X, nine)],
    );
    assert!(told.contains("there is room for"), "{told}");
    let told = refused(
        &centered(100.0, 60.0, 9.0, ORIGIN),
        vec![seam(ORIGIN, X, tails)],
    );
    let wanted = "the material is 9mm long there, and the slot with its closed end needs 10.1mm";
    assert!(told.contains(wanted), "{told}");
}

#[test]
fn a_seam_dovetail_gap_hint_accounts_for_negative_material_bias() {
    let filament = crate::Filament::new(1, "PETG", crate::Color::rgb(1, 2, 3)).unwrap();
    let joint = Joint::Dovetails(Dovetails {
        gap: Fit::Sliding.into(),
        ..Dovetails::along(toward(0.0, 0.0, 1.0))
    });
    let cut = seam(ORIGIN, X, joint);
    let part = Part::split("thing", &beam().into(), vec![cut])
        .unwrap()
        .with_filament(&filament);
    for (bias, minimum, reason) in [
        (-0.19, "0.21mm", "parts that touch would pass"),
        (-0.21, "0.23mm", "clearance bias"),
    ] {
        let printer = Printer::unmeasured()
            .with_material_clearance_bias(crate::Material::Petg, mm(bias))
            .unwrap();
        let fault = part.pieces(&printer).expect_err("the seam is refused");
        assert_eq!(fault.code, FaultCode::NoGap);
        assert!(fault.reason.starts_with("in seam 1, "), "{fault}");
        assert!(fault.reason.contains(reason), "{fault}");
        assert_eq!(fault.hints, [format!("ask for more than {minimum}")]);
    }
}

#[test]
fn seams_that_cannot_work_are_refused() {
    let press = Dovetails {
        gap: Fit::Press.into(),
        ..Dovetails::along(toward(0.0, 0.0, 1.0))
    };
    let touching = Gap::Exact(Clearance::new(mm(0.02)).unwrap());
    let cases = [
        (301.0, Joint::Flat, "seam 1 does not go through it"),
        (
            0.0,
            Joint::Dovetails(Dovetails::along(toward(1.0, 0.0, 0.0))),
            "the tails of seam 1 slide along the cut, so `slide` cannot point across it",
        ),
        (
            0.0,
            Joint::Dovetails(press),
            "the gap of 0mm does not go with the dovetails of seam 1, which have to slide",
        ),
        (
            0.0,
            Joint::Dovetails(Dovetails {
                gap: touching,
                ..Dovetails::along(toward(0.0, 0.0, 1.0))
            }),
            "in seam 1, the gap of 0.02mm may be off by 0.02mm, so parts that touch would pass",
        ),
        (
            0.0,
            Joint::Pins(Pins {
                gap: touching,
                ..Pins::default()
            }),
            "in seam 1, the gap of 0.02mm may be off by 0.02mm, so parts that touch would pass",
        ),
    ];
    for (x, joint, wanted) in cases {
        let fault = refusal(&beam(), vec![seam(v3(x, 0.0, 0.0), X, joint)]).unwrap();
        assert_eq!(fault.subject, "part thing");
        let code = if wanted.contains("would pass") {
            FaultCode::NoGap
        } else {
            FaultCode::BadOptions
        };
        assert_eq!(fault.code, code);
        assert_eq!(fault.reason, wanted);
    }
    // sizes that no printer could make work are refused before there is a part
    let new = |joint| Seam::new(crate::Plane::ground(), joint).unwrap_err().code;
    let base = Pins::default();
    let bad = [
        (Pins { count: 0, ..base }, FaultCode::BadCount),
        (Pins { count: 101, ..base }, FaultCode::BadCount),
        (
            Pins {
                wall: mm(1e-9),
                ..base
            },
            FaultCode::OutOfRange,
        ),
        (pins(0.9, 10.0), FaultCode::OutOfRange),
        (pins(6.0, 1000.1), FaultCode::OutOfRange),
        (pins(0.0, 10.0), FaultCode::NotPositive),
        (pins(f64::NAN, 10.0), FaultCode::NotPositive),
    ];
    for (joint, code) in bad {
        assert_eq!(new(Joint::Pins(joint)), code, "{joint:?}");
    }
    let along_z = Dovetails::along(toward(0.0, 0.0, 1.0));
    let thin = Dovetails {
        wall: Length::mm(1e-9),
        ..along_z
    };
    assert_eq!(new(Joint::Dovetails(thin)), FaultCode::OutOfRange);
    for pieces in [0, 101] {
        let found = Seam::evenly(&beam().into(), crate::Direction::X, pieces, Joint::Flat);
        assert_eq!(found.unwrap_err().code, FaultCode::BadCount);
    }
}

#[test]
fn a_part_that_cannot_be_cut_leaves_no_pieces_and_says_why() {
    let good = Part::new("good", &centered(20.0, 20.0, 20.0, ORIGIN).into()).unwrap();
    let cuts = vec![seam(v3(301.0, 0.0, 0.0), X, Joint::Flat)];
    let bad = Part::split("bad", &beam().into(), cuts).unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![bad, good], vec![], vec![]).unwrap();
    let a = design.piece_set();
    assert_eq!(names(&a), "good");
    assert_eq!(a.answers.len(), 1);
    assert_eq!(a.answers[0].id(), "pieces:bad");
    assert_eq!(a.answers[0].verdict, Verdict::Fails(Basis::Exhaustive));
}

#[test]
fn the_pieces_print_as_the_part_says() {
    let filament = crate::Filament::new(2, "Red", crate::Color::rgb(200, 0, 0)).unwrap();
    let cuts = vec![seam(ORIGIN, X, Joint::Pins(Pins::default()))];
    let turn = crate::Move::turn(crate::degrees(90.0), crate::Direction::X);
    let part = Part::split("bar", &centered(300.0, 40.0, 20.0, ORIGIN).into(), cuts)
        .and_then(|p| p.with_filament(&filament).unwrap().with_print(turn))
        .unwrap()
        .with_supports(Supports::Off)
        .unwrap();
    let a = split_part(&part);
    assert_joined(&a);
    assert_eq!(names(&a), "bar-1 bar-2 bar-pin-1 bar-pin-2");
    for p in &a.pieces {
        assert_eq!(p.bodies[0].filament(), Some(&filament));
        assert_near(p.lying.bounds().low.z, 0.0, 1e-12);
    }
    assert_near(piece(&a, "bar-1").lying.bounds().size().z, 40.0, 1e-9);
    // the pieces turn, and the pins stand whatever the pieces do
    assert_near(piece(&a, "bar-pin-1").lying.bounds().size().z, 20.0, 1e-9);
    assert_eq!(piece(&a, "bar-1").options.supports, Some(Supports::Off));
    assert_eq!(piece(&a, "bar-pin-1").options.supports, None);
}

#[test]
fn the_filament_of_a_split_part_counts_as_that_of_a_whole_one() {
    let ink = |slot, name| crate::Filament::new(slot, name, crate::Color::rgb(200, 0, 0)).unwrap();
    let cube = |name| Part::new(name, &centered(9.0, 9.0, 9.0, ORIGIN).into()).unwrap();
    let bar = || {
        let cuts = vec![seam(ORIGIN, X, Joint::Pins(Pins::default()))];
        Part::split("bar", &centered(300.0, 40.0, 20.0, ORIGIN).into(), cuts).unwrap()
    };
    let design = |parts| crate::Design::new(&Printer::unmeasured(), parts, vec![], vec![]);
    for parts in [
        vec![
            cube("foot").with_filament(&ink(2, "Red")).unwrap(),
            bar().with_filament(&ink(2, "Rust")).unwrap(),
        ],
        vec![
            bar().with_filament(&ink(2, "Red")).unwrap(),
            cube("foot").with_filament(&ink(2, "Rust")).unwrap(),
        ],
    ] {
        let last = format!("part {}", parts[1].name());
        let refused = design(parts).unwrap_err();
        assert_eq!(refused.code, crate::FaultCode::BadSlot);
        assert_eq!(refused.subject, last);
    }
    let digest = |part| design(vec![part]).unwrap().digest();
    let red = digest(bar().with_filament(&ink(2, "Red")).unwrap());
    assert_eq!(red, digest(bar().with_filament(&ink(2, "Red")).unwrap()));
    assert_ne!(red, digest(bar()));
    assert_ne!(red, digest(bar().with_filament(&ink(3, "Red")).unwrap()));
    assert_ne!(red, digest(bar().with_filament(&ink(2, "Rust")).unwrap()));
}

#[test]
fn a_split_part_has_no_common_spot() {
    let at = (crate::mm(1.0), crate::mm(2.0));
    let bar = centered(300.0, 40.0, 20.0, ORIGIN).into();
    let cuts = vec![seam(ORIGIN, X, Joint::Flat)];
    let refused = Part::split("bar", &bar, cuts).unwrap().with_spot(1, at);
    let refused = refused.unwrap_err();
    assert_eq!(refused.code, FaultCode::BadOptions);
    assert_eq!(
        refused.reason,
        "the pieces of a split part have no common spot"
    );
    // without a seam it is a part like any other
    let whole = Part::split("bar", &bar, vec![]).unwrap();
    assert!(whole.with_spot(1, at).is_ok());
}
