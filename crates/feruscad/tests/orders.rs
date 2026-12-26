//! The order in which the parts of a design go together

use feruscad::{
    Answer, AssemblyOrder, Basis, Design, Direction, Exceptions, FaultCode, InsertStep, Move, Part,
    PartFit, Point3, Printer, Requirement, RigidGroup, Solid, Subject, Verdict, mm,
};

const DOWN: f64 = -1.0;
const UP: f64 = 1.0;

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A box between two places along each axis
fn span(x: (f64, f64), y: (f64, f64), z: (f64, f64)) -> Solid {
    let size = |(low, high): (f64, f64)| mm(high - low);
    let middle = |(low, high): (f64, f64)| (low + high) / 2.0;
    let center = at(middle(x), middle(y), middle(z));
    Solid::block(size(x), size(y), size(z), center).unwrap()
}

fn part(name: &str, solid: &Solid) -> Part {
    Part::new(name, solid).unwrap()
}

/// An open box of 40 x 40 x 20 mm, a block that fills its room up to 0.3 mm, and a flat lid on top
fn enclosure() -> [Part; 3] {
    let room = span((2.0, 38.0), (2.0, 38.0), (2.0, 21.0));
    let base = span((0.0, 40.0), (0.0, 40.0), (0.0, 20.0))
        .cut(&room)
        .unwrap();
    [
        part("base", &base),
        part("inner", &span((2.3, 37.7), (2.3, 37.7), (2.0, 12.0))),
        part("lid", &span((0.0, 40.0), (0.0, 40.0), (20.0, 23.0))),
    ]
}

fn step(part: &Part, along_z: f64, distance: f64) -> InsertStep {
    let way = Direction::toward(at(0.0, 0.0, along_z)).unwrap();
    InsertStep::new(part, way, mm(distance)).unwrap()
}

fn answer_with(parts: &[Part], fits: Vec<PartFit>, order: AssemblyOrder) -> Answer {
    let rules = vec![Requirement::from(order)];
    let made = Design::new(&Printer::unmeasured(), parts.to_vec(), fits, rules).unwrap();
    let report = match made.verify(&Exceptions::none()) {
        Ok(v) => v.report().clone(),
        Err(r) => r.report,
    };
    let mut found = report.answers.into_iter();
    found
        .find(|a| a.subject == Subject::AssemblyOrder)
        .expect("an order has an answer")
}

fn answer(parts: &[Part], base: &[&Part], steps: Vec<InsertStep>) -> Answer {
    answer_with(parts, vec![], AssemblyOrder::new(base, steps).unwrap())
}

#[test]
fn an_enclosure_goes_together_from_the_bottom_up() {
    let parts = enclosure();
    let [base, inner, lid] = &parts;
    let steps = vec![step(inner, DOWN, 40.0), step(lid, DOWN, 40.0)];
    let found = answer(&parts, &[base], steps);
    assert_eq!(found.verdict, Verdict::Holds(Basis::Bounded), "{found}");
    assert!(!found.is_warning, "{found}");
    assert_eq!(found.id(), "assembly-order:base+inner+lid");
    assert_eq!(found.text, "nothing is in the way of its 2 steps");
}

#[test]
fn a_lid_that_is_there_already_blocks_the_block_under_it() {
    let parts = enclosure();
    let [base, inner, lid] = &parts;
    let steps = vec![step(lid, DOWN, 40.0), step(inner, DOWN, 40.0)];
    let found = answer(&parts, &[base], steps);
    assert_eq!(found.verdict, Verdict::Fails(Basis::Bounded), "{found}");
    assert_eq!(found.id(), "assembly-order:base+lid+inner");
    // the bottom of the block at 2 mm has to pass the top of the lid at 23 mm
    assert_eq!(found.measured, Some(mm(21.0).into()));
    assert_eq!(
        found.text,
        "step 2 does not work: inner goes toward -z and meets lid that far before its place. Put inner in before lid, or let it come another way"
    );
    let place = found.place.unwrap();
    assert!((place.z.in_mm() - 23.0).abs() < 1e-3, "{place}");
}

#[test]
fn a_cover_thinner_than_any_look_still_stops_a_part() {
    let parts = [
        part("base", &span((0.0, 40.0), (0.0, 40.0), (0.0, 5.0))),
        part("foil", &span((0.0, 40.0), (0.0, 40.0), (500.0, 500.1))),
        part("pin", &span((19.0, 21.0), (19.0, 21.0), (5.0, 6.0))),
    ];
    let [base, foil, pin] = &parts;
    let found = answer(&parts, &[base, foil], vec![step(pin, DOWN, 900.0)]);
    assert_eq!(found.verdict, Verdict::Fails(Basis::Bounded), "{found}");
    assert_eq!(found.measured, Some(mm(495.1).into()));
    assert!(found.text.contains("meets foil"), "{found}");
}

#[test]
fn a_lid_blocks_the_pin_before_its_way_past_the_guide_becomes_uncertain() {
    // The guide is too thin for the sweep to settle how deep the pin goes into it.
    let parts = [
        part("guide", &span((2.0, 2.1), (2.0, 2.1), (10.0, 10.0003))),
        part("lid", &span((0.0, 4.0), (0.0, 4.0), (30.0, 32.0))),
        part("pin", &span((0.0, 4.0), (0.0, 4.0), (0.0, 4.0))),
    ];
    let [guide, lid, pin] = &parts;
    let insert = |base: &[&Part]| answer(&parts, base, vec![step(pin, DOWN, 50.0)]);
    let alone = insert(&[guide]);
    assert_eq!(alone.verdict, Verdict::NotClear, "{alone}");
    assert!(alone.text.contains("too close to guide"), "{alone}");
    for base in [[guide, lid], [lid, guide]] {
        let found = insert(&base);
        assert_eq!(found.verdict, Verdict::Fails(Basis::Bounded), "{found}");
        assert_eq!(found.measured, Some(mm(32.0).into()));
        assert!(found.text.contains("meets lid"), "{found}");
    }
}

#[test]
fn the_part_that_is_met_first_is_the_one_named() {
    let slab = |low: f64| span((0.0, 20.0), (0.0, 20.0), (low, low + 2.0));
    let parts = [
        part("low", &slab(20.0)),
        part("high", &slab(40.0)),
        part("block", &slab(0.0)),
    ];
    let [low, high, block] = &parts;
    for base in [[low, high], [high, low]] {
        let found = answer(&parts, &base, vec![step(block, DOWN, 100.0)]);
        assert_eq!(found.measured, Some(mm(42.0).into()), "{found}");
        assert!(found.text.contains("meets high"), "{found}");
    }
}

/// The part that a block meets on its way down onto two posts with these heights, whichever of the posts the
/// order names first. The block starts `distance` over its place, where its bottom is at 0
fn first_met(heights: [f64; 2], distance: f64) -> [Answer; 2] {
    let post = |x: f64, top: f64| span((x, x + 4.0), (0.0, 4.0), (0.0, top));
    let parts = [
        part("one", &post(0.0, heights[0])),
        part("two", &post(10.0, heights[1])),
        part("block", &span((0.0, 14.0), (0.0, 4.0), (0.0, 5.0))),
    ];
    let [one, two, block] = &parts;
    [[one, two], [two, one]].map(|base| answer(&parts, &base, vec![step(block, DOWN, distance)]))
}

#[test]
fn a_blocker_that_is_sooner_by_less_than_the_answer_shows_is_the_one_named() {
    // a contact shows only once the parts are 0.02 mm deep in each other, so each difference here is smaller than
    // that, and the first ones smaller than the thousandth to which an answer tells the way that is left
    for more in [0.0003, 0.0004, 0.001, 0.005, 0.015] {
        for found in first_met([10.0 + more, 10.0], 30.0) {
            assert_eq!(found.verdict, Verdict::Fails(Basis::Bounded), "{found}");
            assert!(found.text.contains("meets one that far"), "{more}: {found}");
        }
        for found in first_met([10.0004 - more, 10.0004], 30.0) {
            assert!(found.text.contains("meets two that far"), "{more}: {found}");
        }
    }
}

#[test]
fn a_blocker_right_at_the_start_is_the_one_named() {
    // the way that is left to the later one rounds up to the whole way
    for found in first_met([9.9996, 10.0], 10.0) {
        assert_eq!(found.measured, Some(mm(10.0).into()), "{found}");
        assert!(found.text.contains("meets two that far"), "{found}");
    }
}

#[test]
fn a_start_that_is_still_inside_is_a_warning() {
    let parts = enclosure();
    let [base, inner, lid] = &parts;
    let steps = vec![step(lid, DOWN, 40.0), step(inner, DOWN, 5.0)];
    let found = answer(&parts, &[base], steps);
    assert_eq!(found.verdict, Verdict::Holds(Basis::Bounded), "{found}");
    assert!(found.is_warning, "{found}");
    let told = "step 2, inner begins only 5mm before its place, and lid is in the way there";
    assert!(found.text.contains(told), "{found}");
}

#[test]
fn a_pressed_pin_goes_into_its_hole_and_not_through_another_part() {
    let hole = Solid::cylinder(mm(3.0), mm(12.0), at(10.0, 10.0, -1.0)).unwrap();
    let plate = span((0.0, 20.0), (0.0, 20.0), (0.0, 10.0))
        .cut(&hole)
        .unwrap();
    let pin = Solid::cylinder(mm(3.1), mm(20.0), at(10.0, 10.0, 0.0)).unwrap();
    let cap = span((0.0, 20.0), (0.0, 20.0), (30.0, 32.0));
    let parts = [part("plate", &plate), part("pin", &pin), part("cap", &cap)];
    let [plate, pin, cap] = &parts;
    let fits = || vec![PartFit::press_by(plate, pin, mm(0.1)).unwrap()];
    let order = |base: &[&Part]| AssemblyOrder::new(base, vec![step(pin, DOWN, 50.0)]).unwrap();
    let held = answer_with(&parts, fits(), order(&[plate]));
    assert_eq!(held.verdict, Verdict::Holds(Basis::Bounded), "{held}");
    assert!(held.text.ends_with(". Not in the order: cap"), "{held}");
    // without the fit the pin is wider than its hole
    let loose = answer(&parts, &[plate], vec![step(pin, DOWN, 50.0)]);
    assert_eq!(loose.verdict, Verdict::Fails(Basis::Bounded), "{loose}");
    assert_eq!(loose.measured, Some(mm(10.0).into()));
    let covered = answer_with(&parts, fits(), order(&[plate, cap]));
    assert_eq!(covered.verdict, Verdict::Fails(Basis::Bounded), "{covered}");
    assert!(covered.text.contains("meets cap"), "{covered}");
}

#[test]
fn parts_go_in_where_the_finished_object_has_them() {
    let [base, _, lid] = enclosure();
    let aside = span((102.3, 137.7), (2.3, 37.7), (2.0, 12.0));
    let back = Move::shift(at(-100.0, 0.0, 0.0));
    let inner = part("inner", &aside).with_place(back).unwrap();
    let parts = [base, inner, lid];
    let [base, inner, lid] = &parts;
    let steps = vec![step(inner, DOWN, 40.0), step(lid, UP, 40.0)];
    let found = answer(&parts, &[base], steps);
    // a lid cannot come from below
    assert_eq!(found.verdict, Verdict::Fails(Basis::Bounded), "{found}");
    assert!(found.text.starts_with("step 2 "), "{found}");
}

#[test]
fn an_order_that_makes_no_sense_is_refused() {
    let [base, inner, lid] = &enclosure();
    let code = |made: Result<AssemblyOrder, feruscad::Fault>| made.unwrap_err().code;
    let down = |part| step(part, DOWN, 40.0);
    assert_eq!(
        code(AssemblyOrder::new(&[], vec![down(inner)])),
        FaultCode::BadCount
    );
    assert_eq!(
        code(AssemblyOrder::new(&[base], vec![])),
        FaultCode::BadCount
    );
    let twice = vec![down(inner), down(lid), down(inner)];
    assert_eq!(
        code(AssemblyOrder::new(&[base], twice)),
        FaultCode::NameTaken
    );
    for distance in [0.0, -1.0, f64::NAN, f64::INFINITY, 2e6] {
        let made = InsertStep::new(lid, -Direction::Z, mm(distance));
        assert_eq!(made.unwrap_err().code, FaultCode::OutOfRange);
    }
    let order = AssemblyOrder::new(&[base], vec![down(lid)]).unwrap();
    let parts = vec![base.clone()];
    let made = Design::new(&Printer::unmeasured(), parts, vec![], vec![order.into()]);
    assert_eq!(made.unwrap_err().code, FaultCode::UnknownPart);
}

#[test]
fn an_order_is_asked_once_and_counts_for_the_digest() {
    let parts = enclosure();
    let [base, inner, lid] = &parts;
    let order = |far: f64| {
        let steps = vec![step(inner, DOWN, far), step(lid, DOWN, far)];
        Requirement::from(AssemblyOrder::new(&[base], steps).unwrap())
    };
    let made = |rules| Design::new(&Printer::unmeasured(), parts.to_vec(), vec![], rules);
    let digest = |rules| made(rules).unwrap().digest();
    assert_ne!(digest(vec![]), digest(vec![order(40.0)]));
    assert_ne!(digest(vec![order(40.0)]), digest(vec![order(41.0)]));
    assert_eq!(digest(vec![order(40.0)]), digest(vec![order(40.0)]));
    let twice = made(vec![order(40.0), order(41.0)]);
    assert_eq!(twice.unwrap_err().code, FaultCode::AskedTwice);
}

#[test]
fn the_base_cannot_leave_out_a_rigidly_attached_part() {
    let [base, inner, lid] = enclosure();
    let group = RigidGroup::of("fixed", [&base, &inner], []).unwrap();
    let order = AssemblyOrder::new(&[&base], vec![step(&lid, DOWN, 40.0)]).unwrap();
    let design = Design::new(
        &Printer::unmeasured(),
        vec![base, inner, lid],
        vec![],
        vec![order.into()],
    )
    .unwrap();
    let error = design.with_rigid_group(&group).unwrap_err();
    assert_eq!(error.code, FaultCode::Torn);
    assert!(error.reason.contains("base without inner"), "{error}");
}

#[test]
fn a_group_can_stay_in_the_base_or_outside_the_order() {
    let [base, inner, lid] = enclosure();
    let post = part("post", &span((50.0, 55.0), (0.0, 5.0), (0.0, 5.0)));
    let group = RigidGroup::of("fixed", [&base, &inner], []).unwrap();
    for (start, expected) in [
        (vec![&base, &inner], "assembly-order:base+inner+lid"),
        (vec![&post], "assembly-order:post+lid"),
    ] {
        let order = AssemblyOrder::new(&start, vec![step(&lid, DOWN, 40.0)]).unwrap();
        let design = Design::new(
            &Printer::unmeasured(),
            vec![base.clone(), inner.clone(), lid.clone(), post.clone()],
            vec![],
            vec![order.into()],
        )
        .unwrap()
        .with_rigid_group(&group)
        .unwrap();
        let verified = design.verify(&Exceptions::none()).unwrap();
        assert!(
            verified
                .report()
                .answers
                .iter()
                .any(|answer| answer.id() == expected && answer.verdict.is_holds())
        );
    }
}
