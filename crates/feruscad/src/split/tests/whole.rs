//! Every check of a whole design, on parts that seams cut

use super::*;
use crate::{Exceptions, Verified};

/// A design of one split part, for which every check has to hold without a warning
#[track_caller]
fn sound(printer: &Printer, part: Part) -> Verified {
    let design = Design::new(printer, vec![part], vec![], vec![]).unwrap();
    let verified = design
        .verify(&Exceptions::none())
        .unwrap_or_else(|refused| panic!("{refused}"));
    for a in &verified.report().answers {
        assert!(a.verdict.is_holds() && !a.is_warning, "{a}");
    }
    assert_eq!(told(&verified, Subject::Fill), 1);
    verified
}

/// How many answers there are of this kind
fn told(verified: &Verified, subject: Subject) -> usize {
    let all = &verified.report().answers;
    all.iter().filter(|a| a.subject == subject).count()
}

/// A part whose pieces may have so much overhang, as pin holes that print on their side have a
/// small roof
fn lying(name: &str, solid: &kernel::Solid, seams: Vec<Seam>, overhang: f64) -> Part {
    let part = Part::split(name, &Solid::from(solid.clone()), seams).unwrap();
    part.with_most_overhang(Area::mm2(overhang)).unwrap()
}

#[test]
fn the_pieces_of_a_beam_pass_every_check() {
    let printer = Printer::unmeasured();
    let evenly = |joint| Seam::evenly(&beam().into(), crate::Direction::X, 3, joint).unwrap();
    let with_pins = evenly(Joint::Pins(pins(8.0, 12.0)));
    let a = sound(&printer, lying("beam", &beam(), with_pins, 600.0));
    assert_eq!((a.pieces().len(), told(&a, Subject::Clearance)), (7, 8));
    let fill = a.report().answers.iter();
    let mut fill = fill.filter(|a| a.subject == Subject::Fill);
    assert!(fill.next().unwrap().measured.unwrap().value > 0.0);

    let tails = Dovetails {
        count: 2,
        ..Dovetails::along(toward(0.0, 0.0, -3.0))
    };
    let tails = Part::split("beam", &beam().into(), evenly(Joint::Dovetails(tails))).unwrap();
    let a = sound(&printer, tails);
    assert_eq!((a.pieces().len(), told(&a, Subject::Slide)), (3, 2));
    assert_eq!(told(&a, Subject::Clearance), 2);
}

#[test]
fn every_kind_of_pin_passes_every_check() {
    let plain = Printer::unmeasured();
    let tight = plain.clone().with_gap(Fit::Press, mm(-0.05)).unwrap();
    let base = pins(8.0, 10.0);
    let fixed = Pins {
        fixed: true,
        ..base
    };
    let upright = |pins| Pins {
        upright_holes: true,
        ..pins
    };
    let with = |gap: Gap| Pins { gap, ..base };
    let wide = Clearance::new(mm(0.6)).unwrap();
    for (printer, joint, gap) in [
        (&plain, fixed, 0.1),
        (&plain, upright(fixed), 0.2),
        (&plain, with(Fit::Press.into()), 0.0),
        (&tight, with(Fit::Press.into()), -0.05),
        // an overlap of 0.05 mm, and half of the 0.2 mm that a hole shrinks
        (&tight, upright(with(Fit::Press.into())), 0.05),
        (&plain, upright(with(Fit::Loose.into())), 0.4),
        (&plain, with(Gap::Exact(wide)), 0.6),
    ] {
        let whole = centered(400.0, 60.0, 40.0, ORIGIN);
        let cut = vec![seam(ORIGIN, X, Joint::Pins(joint))];
        // fixed pins stick out sideways when a beam lies on the bed
        let overhang = if joint.fixed { 1000.0 } else { 600.0 };
        let a = sound(printer, lying("beam", &whole, cut, overhang));
        let fits = if joint.fixed { 1 } else { 4 };
        assert_eq!(told(&a, Subject::Clearance), fits, "{joint:?}");
        let pieces = a.pieces();
        assert_eq!(pieces.len(), if joint.fixed { 2 } else { 4 });
        let hole = PI * (4.0 + gap) * (4.0 + gap) * (10.0 + f64::max(gap, 0.5));
        let front = pieces.iter().find(|p| p.name.as_str() == "beam-2").unwrap();
        let wanted = 200.0 * 60.0 * 40.0 - 2.0 * hole;
        assert_near(front.volume.in_mm3(), wanted, 10.0);
    }
}

#[test]
fn a_pinned_seam_and_explicit_press_share_one_export_allowance() {
    let printer = Printer::unmeasured()
        .with_gap(Fit::Press, mm(-0.05))
        .unwrap();
    let joint = Joint::Pins(Pins {
        fixed: true,
        gap: Fit::Press.into(),
        ..pins(8.0, 10.0)
    });
    let whole = centered(400.0, 60.0, 40.0, ORIGIN);
    let beam = lying("beam", &whole, vec![seam(ORIGIN, X, joint)], 1000.0);
    let [back, front] = [1, 2].map(|number| beam.piece(number).unwrap());
    // The explicit fit names the pieces in reverse and allows a wider overlap.
    let explicit = crate::PartFit::press_by(&front, &back, mm(0.055)).unwrap();
    let design = Design::new(&printer, vec![beam], vec![explicit], vec![]).unwrap();
    let verified = design
        .verify(&Exceptions::none())
        .unwrap_or_else(|refused| panic!("{refused}"));
    let folder = tempfile::tempdir().unwrap();
    verified.export(folder.path()).unwrap();
    let list = std::fs::read_to_string(folder.path().join("parts.json")).unwrap();
    let list: serde_json::Value = serde_json::from_str(&list).unwrap();
    let overlaps = list["overlaps"].as_array().unwrap();
    assert_eq!(overlaps.len(), 1, "{overlaps:?}");
    assert_eq!(overlaps[0]["at_most_mm"], serde_json::json!(0.07));
}

#[test]
fn quarters_of_a_slab_lie_on_a_plate_each_with_their_pins_beside() {
    let tails = Dovetails {
        depth: mm(5.0),
        ..Dovetails::along(toward(0.0, 0.0, -1.0))
    };
    let seams = vec![
        seam(ORIGIN, X, Joint::Pins(Pins::default())),
        seam(ORIGIN, v3(0.0, 1.0, 0.0), Joint::Dovetails(tails)),
    ];
    let slab = centered(400.0, 400.0, 20.0, ORIGIN);
    let a = sound(&Printer::unmeasured(), lying("slab", &slab, seams, 600.0));
    assert_eq!((a.pieces().len(), told(&a, Subject::Slide)), (8, 2));
    let mut plates: Vec<_> = a.pieces().iter().map(|p| p.plate).collect();
    plates.sort();
    plates.dedup();
    assert_eq!(plates, [Some(1), Some(2), Some(3), Some(4)]);
}

#[test]
fn pieces_with_corners_and_windows_pass_every_check() {
    let printer = Printer::unmeasured();
    // a U whose legs come off
    let window = centered(60.0, 160.0, 30.0, v3(0.0, 40.0, 0.0));
    let u = centered(100.0, 200.0, 20.0, ORIGIN).cut(&window).unwrap();
    let one = Joint::Pins(Pins {
        count: 1,
        ..Pins::default()
    });
    let cut = vec![seam(ORIGIN, v3(0.0, 1.0, 0.0), one)];
    let a = sound(&printer, lying("u", &u, cut, 600.0));
    assert_eq!((a.pieces().len(), told(&a, Subject::Clearance)), (5, 4));

    // an arm beside the middle of a block, cut off where it begins, from either side
    let arm = centered(20.0, 100.0, 100.0, v3(-10.0, 0.0, 0.0))
        .union(&centered(41.0, 20.0, 30.0, v3(19.5, 35.0, 0.0)))
        .unwrap();
    for x in [1.0, -1.0] {
        let at = |joint| vec![seam(ORIGIN, v3(x, 0.0, 0.0), joint)];
        let with_pins = lying("arm", &arm, at(Joint::Pins(Pins::default())), 600.0);
        assert_eq!(told(&sound(&printer, with_pins), Subject::Clearance), 4);
        let tails = Joint::Dovetails(Dovetails {
            width: mm(8.0),
            ..Dovetails::along(toward(0.0, 0.0, -1.0))
        });
        let with_tail = Part::split("arm", &arm.clone().into(), at(tails)).unwrap();
        assert_eq!(told(&sound(&printer, with_tail), Subject::Slide), 1);
    }

    // tails that come in from the window of a frame
    let frame = centered(200.0, 200.0, 30.0, ORIGIN)
        .cut(&centered(140.0, 140.0, 40.0, ORIGIN))
        .unwrap();
    for slide in [toward(0.0, 1.0, 0.0), toward(0.0, 0.0, 1.0)] {
        let cut = vec![seam(ORIGIN, X, Joint::Dovetails(Dovetails::along(slide)))];
        let a = sound(&printer, lying("frame", &frame, cut, 500.0));
        assert_eq!(told(&a, Subject::Slide), 1);
    }
}

#[test]
fn the_pieces_of_tubes_pass_every_check_however_the_cut_leans() {
    for (x, y, turn) in [(0.0, 0.0, 0.0), (0.05, 0.1, 40.0), (-0.12, 0.07, 111.0)] {
        for (joint, pieces) in tube_joints() {
            let cut = vec![seam(v3(1.0, 2.0, -3.0), v3(x, y, 1.0), joint)];
            let part = lying("tube", &tube(turn), cut, 5000.0)
                .with_least_contact(Area::ZERO)
                .unwrap()
                .with_supports(Supports::Everywhere)
                .unwrap()
                .with_brim(Brim::Auto)
                .unwrap();
            assert_eq!(sound(&Printer::unmeasured(), part).pieces().len(), pieces);
        }
    }
}

#[test]
fn the_material_of_a_split_part_changes_the_gap_of_its_joints() {
    let bias = mm(0.1);
    let plain = Printer::unmeasured();
    let set = plain.clone();
    let set = set.with_material_clearance_bias(crate::Material::Petg, bias);
    let set = set.unwrap();
    let tails = Dovetails {
        count: 2,
        ..Dovetails::along(toward(0.0, 0.0, -3.0))
    };
    let color = crate::Color::rgb(1, 2, 3);
    let petg = crate::Filament::new(1, "PETG", color).unwrap();
    let fill = |printer: &Printer, joint: &Joint, is_petg| {
        let seams = Seam::evenly(&beam().into(), crate::Direction::X, 3, *joint).unwrap();
        let part = match joint {
            Joint::Dovetails(_) => Part::split("beam", &beam().into(), seams).unwrap(),
            _ => lying("beam", &beam(), seams, 600.0),
        };
        let part = if is_petg {
            part.with_filament(&petg).unwrap()
        } else {
            part
        };
        // the check of every gap still passes, as it wants what the joints have
        let done = sound(printer, part);
        assert!(told(&done, Subject::Clearance) > 0);
        let pieces = done.pieces();
        pieces.iter().map(|p| p.volume.in_mm3()).sum::<f64>()
    };
    for joint in [Joint::Pins(pins(8.0, 12.0)), Joint::Dovetails(tails)] {
        let usual = fill(&plain, &joint, false);
        assert_eq!(fill(&plain, &joint, true), usual);
        assert_eq!(fill(&set, &joint, false), usual);
        // wider gaps leave less plastic
        assert!(fill(&set, &joint, true) < usual - 1.0);
    }
}
