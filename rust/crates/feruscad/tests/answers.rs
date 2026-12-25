//! Each answer of a report has a name of its own, and an exception is for one of them

use std::collections::HashSet;

use feruscad::{
    Body, Color, Density, Design, Direction, Dovetails, Exceptions, FaultCode, Filament, Fit,
    Joint, Length, Mass, Part, PartFit, Pins, Plane, Point3, Printer, Report, Requirement, Result,
    Seam, Solid, Volume, mm,
};

fn block(size: (f64, f64, f64), at: (f64, f64, f64)) -> Solid {
    let at = Point3::new(mm(at.0), mm(at.1), mm(at.2));
    Solid::block(mm(size.0), mm(size.1), mm(size.2), at).unwrap()
}

fn cube(name: &str, x: f64) -> Part {
    Part::new(name, &block((10.0, 10.0, 10.0), (x, 0.0, 0.0))).unwrap()
}

/// A bar along x that a joint in its middle holds together
fn split(name: &str, joint: Joint) -> Part {
    let middle = Plane::facing(Point3::ORIGIN, Direction::X).unwrap();
    let bar = block((80.0, 40.0, 12.0), (0.0, 0.0, 0.0));
    Part::split(name, &bar, vec![Seam::new(middle, joint).unwrap()]).unwrap()
}

fn design(parts: Vec<Part>, fits: Vec<PartFit>, needs: Vec<Requirement>) -> Result<Design> {
    Design::new(&Printer::unmeasured(), parts, fits, needs)
}

fn report(design: Design, exceptions: &Exceptions) -> Report {
    match design.verify(exceptions) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report,
    }
}

fn open(report: &Report) -> Vec<String> {
    report.open().map(|a| a.id()).collect()
}

#[test]
fn no_part_takes_the_name_of_a_piece() {
    let taken = |parts: Vec<Part>| design(parts, vec![], vec![]).err().map(|e| e.code);
    let rail = || split("rail", Joint::Flat);
    // the bar has two pieces and no pins, and a longer one could have more of both
    for name in ["rail-1", "rail-2", "rail-14", "rail-pin-1"] {
        let own = || cube(name, 60.0);
        assert_eq!(taken(vec![rail(), own()]), Some(FaultCode::NameTaken));
        assert_eq!(taken(vec![own(), rail()]), Some(FaultCode::NameTaken));
        // without a seam, the rail has no pieces
        assert_eq!(taken(vec![cube("rail", 0.0), own()]), None, "{name}");
    }
    for name in [
        "rail-a",
        "rail-0",
        "rail-01",
        "rail-pin",
        "rails-1",
        "side-rail-1",
    ] {
        assert_eq!(taken(vec![rail(), cube(name, 60.0)]), None, "{name}");
    }
    // the first piece of the one and the first pin of the other would both be `rail-pin-1`
    let pin = split("rail-pin", Joint::Flat);
    assert_eq!(taken(vec![rail(), pin]), Some(FaultCode::NameTaken));
}

#[test]
fn an_exception_for_one_limit_of_a_volume_leaves_the_other_alone() {
    // it has 1000 mm³, which is out of both limits
    let lid = cube("lid", 0.0);
    let most = Requirement::volume_at_most(&lid, Volume::mm3(900.0)).unwrap();
    let least = Requirement::volume_at_least(&lid, Volume::mm3(1100.0)).unwrap();
    let design = design(vec![lid], vec![], vec![most, least]).unwrap();
    let (first, second) = ("volume-at-most:lid", "volume-at-least:lid");
    let all = report(design.clone(), &Exceptions::none());
    assert_eq!(open(&all), [first, second]);
    let left = report(design.clone(), &Exceptions::named([first]));
    assert_eq!(open(&left), [second]);
    assert!(design.verify(&Exceptions::named([first, second])).is_ok());
}

#[test]
fn a_design_asks_each_question_once() {
    let (base, lid) = (cube("base", 0.0), cube("lid", 10.2));
    let up = |by: f64| (mm(0.0), mm(0.0), mm(by));
    let gap = |a: &Part, b: &Part, fit: Fit, by: f64| {
        let fit = PartFit::clearance(a, b, fit).unwrap();
        fit.pulled(up(by)).unwrap()
    };
    let with = |fits: Vec<PartFit>, needs: Vec<Requirement>| {
        design(vec![base.clone(), lid.clone()], fits, needs)
    };
    let refused = |fits: [PartFit; 2]| with(fits.into(), vec![]).unwrap_err().code;
    let twice = FaultCode::AskedTwice;
    let first = || gap(&base, &lid, Fit::Sliding, 5.0);
    // another class asks for another size of the same gap, also from the other side
    assert_eq!(refused([first(), gap(&base, &lid, Fit::Loose, 5.0)]), twice);
    assert_eq!(
        refused([first(), gap(&lid, &base, Fit::Loose, -5.0)]),
        twice
    );
    let press = PartFit::press(&lid, &base).unwrap();
    assert_eq!(
        refused([gap(&base, &lid, Fit::Snug, 0.0), press.clone()]),
        twice
    );
    let rests = |a, b| PartFit::rests_on(a, b).unwrap();
    assert_eq!(refused([rests(&base, &lid), rests(&base, &lid)]), twice);

    // each of these is another question
    let fits = vec![
        first(),
        gap(&base, &lid, Fit::Sliding, -5.0),
        gap(&base, &lid, Fit::Sliding, 0.5),
        press,
        rests(&base, &lid),
        rests(&lid, &base),
    ];
    let all = report(with(fits, vec![]).unwrap(), &Exceptions::none());
    let about_both = all
        .answers
        .iter()
        .filter(|a| a.parts.len() == 2 && a.limits.is_some());
    let ids: Vec<String> = about_both.map(|a| a.id()).collect();
    let of_fits = [
        "clearance:base+lid/0,0,5",
        "clearance:base+lid/0,0,-5",
        "clearance:base+lid/0,0,0.5",
        "clearance:lid+base",
        "rests-on:base+lid",
        "rests-on:lid+base",
    ];
    for id in of_fits {
        assert_eq!(
            ids.iter().filter(|own| *own == id).count(),
            1,
            "{id}: {ids:?}"
        );
    }

    let grams = |most: f64, density: f64| {
        Requirement::mass_at_most(&lid, Mass::grams(most), Density::grams_per_cm3(density)).unwrap()
    };
    let fault = with(vec![], vec![grams(5.0, 1.24), grams(5.0, 1.05)]).unwrap_err();
    assert_eq!(
        (fault.code, &fault.subject[..]),
        (twice, "mass-at-most of lid")
    );
}

/// Numbers that look random and are the same in every run
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % most
    }

    fn is_heads(&mut self) -> bool {
        self.below(2) == 0
    }
}

fn some_part(dice: &mut Dice, name: &str, at: f64) -> Part {
    let up = (0.0, 0.0, 0.0);
    match dice.below(5) {
        0 => cube(name, at),
        1 => split(name, Joint::Dovetails(Dovetails::along(Direction::Z))),
        2 => {
            let fixed = dice.is_heads();
            split(
                name,
                Joint::Pins(Pins {
                    fixed,
                    ..Pins::default()
                }),
            )
        }
        3 => {
            // two or three bodies that touch, share material or lie apart
            let step = [8.0, 10.0, 10.1][dice.below(3) as usize];
            let bodies = (0..2 + dice.below(2)).map(|i| {
                let slot = i as u32 + 1;
                let ink = Filament::new(slot, "Ink", Color::rgb(9, 9, slot as u8)).unwrap();
                let solid = block((10.0, 10.0, 10.0), (at + step * i as f64, 0.0, 0.0));
                Body::new(["left", "middle", "right"][i as usize], &solid, &ink).unwrap()
            });
            Part::of_bodies(name, bodies.collect()).unwrap()
        }
        _ => {
            // loose blocks in one part, some of them too close
            let step = [10.05, 10.5][dice.below(2) as usize];
            let pair = block((10.0, 10.0, 10.0), up)
                .join(&block((10.0, 10.0, 10.0), (step, 0.0, 0.0)))
                .and_then(|s| s.join(&block((10.0, 10.0, 10.0), (0.0, step, 0.0))))
                .unwrap();
            Part::new(name, &pair).unwrap().with_pieces(3).unwrap()
        }
    }
}

fn some_design(dice: &mut Dice) -> Option<Design> {
    let names = ["base", "lid", "pin"];
    let count = 2 + dice.below(2) as usize;
    let parts: Vec<Part> = (0..count)
        .map(|i| some_part(dice, names[i], 9.0 * i as f64))
        .collect();
    let mut fits = Vec::new();
    for _ in 0..dice.below(4) {
        let a = dice.below(count as u64) as usize;
        let b = (a + 1 + dice.below(count as u64 - 1) as usize) % count;
        let (a, b) = (&parts[a], &parts[b]);
        let by: [Length; 3] = std::array::from_fn(|_| mm(dice.below(3) as f64 * 0.25));
        fits.push(match dice.below(3) {
            0 => PartFit::press(a, b),
            1 => PartFit::rests_on(a, b),
            _ => PartFit::clearance(a, b, Fit::Loose).and_then(|f| f.pulled((by[0], by[1], by[2]))),
        });
    }
    let mut needs = Vec::new();
    for part in &parts {
        let tight = Volume::mm3(500.0 + dice.below(2000) as f64);
        if dice.is_heads() {
            needs.push(Requirement::volume_at_most(part, tight));
        }
        if dice.is_heads() {
            needs.push(Requirement::volume_at_least(part, tight));
        }
        if dice.is_heads() {
            let water = Density::grams_per_cm3(1.0);
            needs.push(Requirement::mass_at_most(part, Mass::grams(1.0), water));
        }
        if dice.is_heads() {
            needs.push(Requirement::fits_in(part, (mm(12.0), mm(12.0), mm(9.0))));
        }
    }
    let fits: Result<Vec<PartFit>> = fits.into_iter().collect();
    let needs: Result<Vec<Requirement>> = needs.into_iter().collect();
    match design(parts, fits.unwrap(), needs.unwrap()) {
        Ok(design) => Some(design),
        Err(fault) => {
            assert_eq!(fault.code, FaultCode::AskedTwice, "{fault}");
            None
        }
    }
}

#[test]
fn every_answer_has_a_name_of_its_own_and_an_exception_opens_one() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let (mut designs, mut opened, mut subjects) = (0, 0, HashSet::new());
    while designs < 24 {
        let Some(design) = some_design(&mut dice) else {
            continue;
        };
        designs += 1;
        let all = report(design.clone(), &Exceptions::none());
        let mut ids = HashSet::new();
        for answer in &all.answers {
            assert!(
                ids.insert(answer.id()),
                "{} is there twice\n{all}",
                answer.id()
            );
            if answer.detail.is_some() {
                subjects.insert(answer.subject);
            }
        }
        let open = open(&all);
        opened += open.len();
        // one at a time is slow, and the one in the middle has others on both sides
        if let Some(one) = open.get(open.len() / 2) {
            let left = self::open(&report(design, &Exceptions::named([one])));
            let others: Vec<&String> = open.iter().filter(|id| *id != one).collect();
            assert_eq!(left.iter().collect::<Vec<_>>(), others);
        }
    }
    assert!(opened > 100, "{opened} answers were open");
    // all subjects that can have several answers about the same parts
    assert!(subjects.len() >= 5, "{subjects:?}");
}

#[test]
fn loose_bodies_that_are_too_close_are_one_answer_that_names_them_all() {
    let step = |x: f64| block((10.0, 10.0, 10.0), (x, 0.0, 0.0));
    // the first two are 0.05 mm apart, and the third one 0.1 mm from the second
    let row = step(0.0)
        .join(&step(10.05))
        .and_then(|s| s.join(&step(20.15)));
    let row = Part::new("row", &row.unwrap()).unwrap();
    let design = design(vec![row.with_pieces(3).unwrap()], vec![], vec![]).unwrap();
    let all = report(design.clone(), &Exceptions::none());
    assert_eq!(open(&all), ["body-gap:row"]);
    let left = design.verify(&Exceptions::named(["body-gap:row"])).unwrap();
    // the exception hides none of the pairs, in words or in the file
    let told = left.report().to_string();
    let file = left.files().unwrap();
    let file = file.iter().find(|f| f.path() == "report.json").unwrap();
    let file = String::from_utf8(file.bytes().to_vec()).unwrap();
    for text in [&told, &file] {
        assert!(text.contains("between row body 1 around"), "{text}");
        assert!(
            text.contains("Also, 0.1mm between row body 2 around"),
            "{text}"
        );
        assert_eq!(text.matches("in the first layer at (").count(), 2, "{text}");
    }
    let first_layer = left
        .report()
        .answers
        .iter()
        .find(|a| a.id() == "first-layer:row");
    assert!(first_layer.unwrap().is_warning);
}

#[test]
fn fits_between_different_bodies_of_one_part_have_distinct_answers() {
    let at = |x: f64, z: f64| Point3::new(mm(x), mm(0.0), mm(z));
    let leaf = |x: f64| block((10.0, 10.0, 4.0), (x, 0.0, 2.0));
    let three = leaf(-10.3)
        .join(&leaf(0.0))
        .and_then(|s| s.join(&leaf(10.4)))
        .unwrap();
    let hinge = Part::new("hinge", &three).unwrap().with_pieces(3).unwrap();
    let left = hinge.body_at(at(-10.3, 2.0)).unwrap();
    let middle = hinge.body_at(at(0.0, 2.0)).unwrap();
    let right = hinge.body_at(at(10.4, 2.0)).unwrap();
    // sits on the left leaf and hovers above the right one
    let lid = Part::new("lid", &block((24.0, 10.0, 4.0), (0.0, 0.0, 6.0))).unwrap();
    let ask = |a: &feruscad::FitSide, b: &feruscad::FitSide, gap: f64| {
        PartFit::clearance(a, b, feruscad::Clearance::new(mm(gap)).unwrap()).unwrap()
    };
    let fits = vec![
        ask(&left, &middle, 0.4),
        ask(&middle, &right, 0.3),
        PartFit::rests_on(&lid, &left).unwrap(),
        PartFit::rests_on(&lid, &right).unwrap(),
    ];
    let made = design(vec![hinge.clone(), lid.clone()], fits, vec![]).unwrap();
    let all = report(made.clone(), &Exceptions::none());
    let mut ids = HashSet::new();
    for answer in &all.answers {
        assert!(
            ids.insert(answer.id()),
            "{} is there twice\n{all}",
            answer.id()
        );
    }
    let first_gap = "clearance:hinge+hinge/-10.3,0,2+0,0,2";
    let second_gap = "clearance:hinge+hinge/0,0,2+10.4,0,2";
    let left_rest = "rests-on:lid+hinge/+-10.3,0,2";
    let right_rest = "rests-on:lid+hinge/+10.4,0,2";
    for id in [first_gap, second_gap, left_rest, right_rest] {
        assert!(ids.contains(id), "{id} missing from {ids:?}");
    }
    // both clearance fits fail (0.3 != 0.4 and 0.4 != 0.3), and excepting one leaves the other open
    let left_open = open(&report(made.clone(), &Exceptions::named([first_gap])));
    assert!(!left_open.iter().any(|id| id == first_gap), "{left_open:?}");
    assert!(left_open.iter().any(|id| id == second_gap), "{left_open:?}");

    // two different points inside the same body still ask the same question
    let left_again = hinge.body_at(at(-11.0, 2.0)).unwrap();
    let dup = design(
        vec![hinge.clone()],
        vec![ask(&left, &middle, 0.3), ask(&left_again, &middle, 0.4)],
        vec![],
    );
    assert_eq!(dup.unwrap_err().code, FaultCode::AskedTwice);
    let swapped = design(
        vec![hinge.clone()],
        vec![ask(&left, &middle, 0.3), ask(&middle, &left_again, 0.4)],
        vec![],
    );
    assert_eq!(swapped.unwrap_err().code, FaultCode::AskedTwice);
    let dup_rest = design(
        vec![hinge, lid],
        vec![
            PartFit::rests_on(
                &Part::new("lid", &block((24.0, 10.0, 4.0), (0.0, 0.0, 6.0))).unwrap(),
                &left,
            )
            .unwrap(),
            PartFit::rests_on(
                &Part::new("lid", &block((24.0, 10.0, 4.0), (0.0, 0.0, 6.0))).unwrap(),
                &left_again,
            )
            .unwrap(),
        ],
        vec![],
    );
    assert_eq!(dup_rest.unwrap_err().code, FaultCode::AskedTwice);
}
