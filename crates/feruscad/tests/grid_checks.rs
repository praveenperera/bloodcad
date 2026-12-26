//! What checks make of parts that a grid rounded

use feruscad::Basis;

use feruscad::{
    Answer, Blend, Density, Design, Direction, Exceptions, FaultCode, Length, Mass, Part, Point3,
    Printer, Requirement, Sampling, Solid, Subject, Verdict, Volume, mm,
};

/// A box of 20 mm on cells of 0.5 mm, whose faces may be off by 0.87 mm
fn rough() -> Solid {
    let exact = Solid::block(mm(18.0), mm(18.0), mm(18.0), Point3::ORIGIN).unwrap();
    let sampling = Sampling::cell(mm(0.5)).unwrap();
    exact.voxel_offset(mm(1.0), sampling).unwrap()
}

/// The answer about one subject
fn answer(printer: &Printer, part: &Part, what: Vec<Requirement>, subject: Subject) -> Answer {
    let design = Design::new(printer, vec![part.clone()], vec![], what).unwrap();
    let report = match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report,
    };
    let answers = report.answers;
    let mut of_subject = answers.into_iter().filter(|a| a.subject == subject);
    of_subject.next().expect("there is such an answer")
}

fn verdict(part: &Part, what: Requirement, subject: Subject) -> Verdict {
    answer(&Printer::unmeasured(), part, vec![what], subject).verdict
}

#[test]
fn a_limit_within_the_error_of_a_grid_is_not_clear() {
    let part = Part::new("rough", &rough()).unwrap();
    let size = part.bodies()[0].solid().bounds().size();
    assert!((size.x - mm(20.0)).abs() < mm(0.05));
    let room = |width: f64| Requirement::fits_in(&part, (mm(width), mm(30.0), mm(30.0))).unwrap();
    for (width, expected) in [
        (18.0, Verdict::Fails(Basis::Bounded)),
        (19.0, Verdict::NotClear),
        (20.5, Verdict::NotClear),
        (21.5, Verdict::NotClear),
        (22.0, Verdict::Holds(Basis::Bounded)),
    ] {
        let found = answer(
            &Printer::unmeasured(),
            &part,
            vec![room(width)],
            Subject::Size,
        );
        assert_eq!(found.verdict, expected, "{width} {}", found.text);
        assert_eq!(found.assumptions.len(), 1);
    }

    // 20 mm to a side have 8000 mm3 and 2400 mm2, so the volume is off by up to 2080 mm3
    let most = |v: f64| Requirement::volume_at_most(&part, Volume::mm3(v)).unwrap();
    let least = |v: f64| Requirement::volume_at_least(&part, Volume::mm3(v)).unwrap();
    for (about, what, expected) in [
        (
            Subject::VolumeAtMost,
            most(5_000.0),
            Verdict::Fails(Basis::Bounded),
        ),
        (Subject::VolumeAtMost, most(7_000.0), Verdict::NotClear),
        (Subject::VolumeAtMost, most(9_000.0), Verdict::NotClear),
        (
            Subject::VolumeAtMost,
            most(10_500.0),
            Verdict::Holds(Basis::Bounded),
        ),
        (
            Subject::VolumeAtLeast,
            least(5_000.0),
            Verdict::Holds(Basis::Bounded),
        ),
        (Subject::VolumeAtLeast, least(7_000.0), Verdict::NotClear),
        (Subject::VolumeAtLeast, least(9_000.0), Verdict::NotClear),
        (
            Subject::VolumeAtLeast,
            least(10_500.0),
            Verdict::Fails(Basis::Bounded),
        ),
    ] {
        assert_eq!(verdict(&part, what, about), expected);
    }
    let heavy = |grams: f64| {
        let limit = Mass::grams(grams);
        Requirement::mass_at_most(&part, limit, Density::grams_per_cm3(1.0)).unwrap()
    };
    assert_eq!(
        verdict(&part, heavy(9.0), Subject::MassAtMost),
        Verdict::NotClear
    );
    assert_eq!(
        verdict(&part, heavy(10.5), Subject::MassAtMost),
        Verdict::Holds(Basis::Bounded)
    );
}

#[test]
fn a_volume_is_that_of_the_facets_and_not_of_the_round_shape() {
    let height = mm(10.0);
    let block = Solid::block(mm(30.0), mm(30.0), height, Point3::ORIGIN).unwrap();
    let hole = Solid::cylinder(mm(10.0), mm(12.0), Point3::new(mm(0.0), mm(0.0), mm(-6.0)));
    let ring = Part::new("ring", &block.cut(&hole.unwrap()).unwrap()).unwrap();
    let rod = Solid::cylinder(mm(10.0), height, Point3::ORIGIN).unwrap();
    let rod = Part::new("rod", &rod).unwrap();
    // the facets of a hole leave more material than its circle, and those of a rod less
    let circle = 1000.0 * std::f64::consts::PI;
    for (part, formula, side) in [(&ring, 9000.0 - circle, 1.0), (&rod, circle, -1.0)] {
        let volume = part.bodies()[0].solid().volume();
        let off = (volume.in_mm3() - formula) * side;
        assert!((3.0..10.0).contains(&off), "{off}");
        let speck = Volume::mm3(0.001);
        for (about, what, expected) in [
            (
                Subject::VolumeAtLeast,
                Requirement::volume_at_least(part, volume - speck).unwrap(),
                Verdict::Holds(Basis::Bounded),
            ),
            (
                Subject::VolumeAtLeast,
                Requirement::volume_at_least(part, volume + speck).unwrap(),
                Verdict::Fails(Basis::Bounded),
            ),
            (
                Subject::VolumeAtMost,
                Requirement::volume_at_most(part, volume - speck).unwrap(),
                Verdict::Fails(Basis::Bounded),
            ),
            (
                Subject::VolumeAtMost,
                Requirement::volume_at_most(part, volume + speck).unwrap(),
                Verdict::Holds(Basis::Bounded),
            ),
        ] {
            let found = answer(&Printer::unmeasured(), part, vec![what], about);
            assert_eq!(found.verdict, expected);
            assert_eq!(
                found.assumptions,
                ["it is about the facets that print, and round shapes have a little more or less"]
            );
        }
    }
}

#[test]
fn only_the_faces_of_a_grid_blur_a_size() {
    let plate = Solid::block(mm(40.0), mm(10.0), mm(4.0), Point3::ORIGIN).unwrap();
    let part = Part::new("both", &plate.join(&rough()).unwrap()).unwrap();
    let limits = (mm(40.0), mm(30.0), mm(30.0));
    let along_plate = Requirement::fits_in(&part, limits).unwrap();
    assert_eq!(
        verdict(&part, along_plate, Subject::Size),
        Verdict::Holds(Basis::Bounded)
    );
    let along_box = Requirement::fits_in(&part, (mm(40.0), mm(20.0), mm(30.0))).unwrap();
    assert_eq!(verdict(&part, along_box, Subject::Size), Verdict::NotClear);
}

#[test]
fn a_part_that_may_be_larger_than_the_bed_is_not_clear() {
    let bed = Printer::unmeasured().bed();
    let tall = |height: Length| {
        let exact = Solid::block(mm(18.0), mm(18.0), height - mm(2.0), Point3::ORIGIN).unwrap();
        let s = exact.voxel_offset(mm(1.0), Sampling::cell(mm(1.0)).unwrap());
        let part = Part::new("tall", &s.unwrap()).unwrap();
        answer(&Printer::unmeasured(), &part, vec![], Subject::Bed).verdict
    };
    assert_eq!(tall(bed.height - mm(4.0)), Verdict::Holds(Basis::Bounded));
    assert_eq!(tall(bed.height - mm(1.0)), Verdict::NotClear);
    assert_eq!(tall(bed.height + mm(4.0)), Verdict::Fails(Basis::Bounded));
    let up = Solid::cylinder(mm(3.0), bed.height, Point3::ORIGIN).unwrap();
    assert!(
        up.find_face(&feruscad::faces().facing(Direction::Z))
            .is_ok()
    );
    let part = Part::new("exact", &up).unwrap();
    let found = answer(&Printer::unmeasured(), &part, vec![], Subject::Bed);
    assert_eq!(found.verdict, Verdict::Holds(Basis::Bounded));
}

#[test]
fn a_post_with_a_blend_has_nothing_that_keeps_it_from_printing() {
    let at = |z| Point3::new(mm(0.0), mm(0.0), mm(z));
    let plate = Solid::block(mm(24.0), mm(24.0), mm(4.0), at(2.0)).unwrap();
    let post = Solid::cylinder(mm(6.0), mm(12.0), at(3.0)).unwrap();
    let made = plate.blend(&post, &Blend::of(mm(3.0))).unwrap();
    let part = Part::new("post", &made).unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    let report = match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report,
    };
    for a in &report.answers {
        assert!(a.verdict.is_holds(), "{a}");
    }
    for subject in [Subject::Crossing, Subject::Overhang, Subject::MidAir] {
        assert!(report.answers.iter().any(|a| a.subject == subject));
    }
}

#[test]
fn part_gap_checks_both_names_before_grid_error() {
    let part = Part::new("rough", &rough()).unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    for (a, b) in [("rough", "missing"), ("missing", "rough")] {
        let fault = design.part_gap(a, b).unwrap_err();
        assert_eq!(fault.code, FaultCode::UnknownPart);
        assert_eq!(fault.subject, "part gap");
    }
}
