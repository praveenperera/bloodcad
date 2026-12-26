//! Which way up a part prints best, as a model asks it

use std::time::Duration;

use feruscad::{
    Area, Bed, Budget, Direction, DirectionGain, DirectionOptions, FaultCode, Length, Part, Point3,
    PrintGoal, Printer, Solid, degrees, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A top of 60 x 40 x 4 mm on a leg of 20 x 20 x 30 mm
fn table() -> Solid {
    let leg = Solid::block(mm(20.0), mm(20.0), mm(31.0), at(0.0, 0.0, 15.5)).unwrap();
    let top = Solid::block(mm(60.0), mm(40.0), mm(4.0), at(0.0, 0.0, 32.0)).unwrap();
    leg.join(&top).unwrap()
}

/// Two legs of 40 mm, 5 mm thick and 30 mm wide, standing on one of them
fn bracket() -> Solid {
    let foot = Solid::block(mm(40.0), mm(30.0), mm(5.0), at(20.0, 0.0, 2.5)).unwrap();
    let back = Solid::block(mm(5.0), mm(30.0), mm(40.0), at(2.5, 0.0, 20.0)).unwrap();
    foot.join(&back).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6 * b.abs().max(1.0)
}

#[test]
fn a_table_prints_on_its_top() {
    let printer = Printer::unmeasured();
    let ways = table()
        .print_directions(&printer, &DirectionOptions::default())
        .unwrap();
    let (best, now) = (ways.best(), ways.present());
    assert!(near(best.up.z(), -1.0) && !best.is_present && best.fits);
    assert!(near(best.contact.in_mm2(), 2400.0), "{}", best.contact);
    assert!(best.places.is_empty() && best.starts.is_empty());
    assert_eq!((best.bed_turn, best.load_angle), (None, None));
    assert!(near(best.height.in_mm(), 34.0), "{}", best.height);

    assert!(now.is_present);
    assert!(near(now.contact.in_mm2(), 400.0), "{}", now.contact);
    assert!(near(now.overhang.in_mm2(), 2000.0), "{}", now.overhang);
    assert!(near(now.support.in_mm3(), 60000.0), "{}", now.support);
    assert!(near(now.margin.in_mm(), 10.0), "{}", now.margin);
    assert_eq!(now.places.len(), 1);
    assert!(near(now.places[0].low().z.in_mm(), 30.0));

    assert_eq!(ways.clear_gain(), Some(DirectionGain::LessSupport));
    assert_eq!(ways.clearly_better(), Some(best.clone()));
    assert_eq!(ways.all()[0], best);
    assert!(ways.why().contains("needs no support"), "{}", ways.why());

    // `lay` is what a part takes as its way to the bed
    let there = table().moved(best.lay).unwrap();
    assert!(near(there.bounds().low().z.in_mm(), 0.0));
    Part::new("table", &table())
        .unwrap()
        .with_print(best.lay)
        .unwrap();
}

#[test]
fn loads_and_goals_choose() {
    let printer = Printer::unmeasured();
    let pulled = DirectionOptions {
        loads: vec![Direction::X, Direction::Z],
        ..DirectionOptions::default()
    };
    let ways = bracket().print_directions(&printer, &pulled).unwrap();
    assert!(near(ways.best().up.y().abs(), 1.0));
    assert!(near(ways.present().load_angle.unwrap().in_degrees(), 90.0));
    assert!(ways.best().load_angle.unwrap().in_degrees().abs() < 1e-9);
    // contact before strength brings the leg back
    let held = DirectionOptions {
        goals: vec![PrintGoal::MostContact],
        ..pulled
    };
    let ways = bracket().print_directions(&printer, &held).unwrap();
    assert!(ways.best().is_present);
    assert_eq!(ways.clearly_better(), None);
}

#[test]
fn the_room_is_that_of_the_printer() {
    let small = Printer::unmeasured().with_bed(Bed {
        width: mm(50.0),
        depth: mm(50.0),
        height: mm(50.0),
    });
    let small = small.unwrap();
    let stick = |long: Length| Solid::block(mm(4.0), long, mm(10.0), at(0.0, 0.0, 5.0)).unwrap();
    let options = DirectionOptions::default();
    let across = stick(mm(60.0)).print_directions(&small, &options).unwrap();
    assert_eq!(across.clear_gain(), Some(DirectionGain::Fits));
    assert!(across.best().bed_turn.is_some() && across.best().fits);
    // what fits in no way is never told to fit
    let never = stick(mm(90.0)).print_directions(&small, &options).unwrap();
    assert!(never.all().iter().all(|way| !way.fits));
    assert_eq!(never.clearly_better(), None);
}

#[test]
fn another_measure_of_contact_chooses_once_more() {
    let printer = Printer::unmeasured();
    let ways = table().print_directions(&printer, &DirectionOptions::default());
    let ways = ways.unwrap();
    // nothing is known of the others, so they are left out
    let alone = ways.with_contact(|way| way.is_present.then_some(way.contact));
    let alone = alone.unwrap();
    assert_eq!((alone.all().len(), alone.clearly_better()), (1, None));
    let unknown = ways.with_contact(|_| None).unwrap_err();
    assert_eq!(unknown.code, FaultCode::NotFound);
    assert_eq!(
        unknown.reason,
        "the way in which the part lies now has no contact to compare with"
    );
    let below = ways.with_contact(|_| Some(Area::mm2(-1.0)));
    assert_eq!(below.unwrap_err().code, FaultCode::OutOfRange);
}

#[test]
fn rules_without_sense_are_refused() {
    let usual = DirectionOptions::default;
    let cases = [
        (
            DirectionOptions {
                margin: mm(-1.0),
                ..usual()
            },
            "`margin` cannot be -1mm",
        ),
        (
            DirectionOptions {
                margin: mm(f64::NAN),
                ..usual()
            },
            "`margin` cannot be NaNmm",
        ),
        (
            DirectionOptions {
                least_contact: Area::mm2(-2.0),
                ..usual()
            },
            "`least_contact` cannot be -2mm2",
        ),
        (
            DirectionOptions {
                least_lean: degrees(91.0),
                ..usual()
            },
            "`least_lean` cannot be 91deg",
        ),
    ];
    for (options, reason) in cases {
        let refused = table().print_directions(&Printer::unmeasured(), &options);
        let refused = refused.unwrap_err();
        assert_eq!(
            (refused.code, refused.reason.as_str()),
            (FaultCode::OutOfRange, reason)
        );
    }
    for overhang in [-5.0, 90.1, f64::NAN] {
        let options = DirectionOptions {
            overhang: degrees(overhang),
            ..usual()
        };
        let refused = table().print_directions(&Printer::unmeasured(), &options);
        assert!(refused.is_err(), "{overhang}");
    }
}

#[test]
fn a_search_without_time_has_no_answer() {
    let (table, mut inside) = (table(), None);
    let late = Budget::new().time(Duration::ZERO).run(|| {
        let ways = table.print_directions(&Printer::unmeasured(), &DirectionOptions::default());
        inside = Some(ways.is_err());
        Ok(())
    });
    assert_eq!(late.unwrap_err().code, FaultCode::OverBudget);
    assert_eq!(inside, Some(true));
}

#[test]
fn large_beds_allow_large_least_contact() {
    let huge = Printer::unmeasured()
        .with_bed(Bed {
            width: mm(2000.0),
            depth: mm(2000.0),
            height: mm(2000.0),
        })
        .unwrap();
    let slab = Solid::block(mm(1500.0), mm(1500.0), mm(100.0), at(0.0, 0.0, 50.0)).unwrap();
    let options = DirectionOptions {
        least_contact: Area::mm2(2_000_000.0),
        ..DirectionOptions::default()
    };
    let ways = slab.print_directions(&huge, &options).unwrap();
    assert!(near(ways.best().contact.in_mm2(), 2_250_000.0));
    assert!(ways.best().is_present);

    let too_large = DirectionOptions {
        least_contact: Area::mm2(2e12),
        ..DirectionOptions::default()
    };
    let refused = slab.print_directions(&huge, &too_large).unwrap_err();
    assert_eq!(refused.code, FaultCode::OutOfRange);
}
