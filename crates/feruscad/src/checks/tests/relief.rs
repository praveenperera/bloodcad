//! A narrower first layer: what goes, and what the checks say of the rest

use std::f64::consts::PI;

use feruscad_kernel::{Affine, ORIGIN, RingOptions, RoundOptions, V3, cylinder, sphere, v3};
use feruscad_units::{Area, Clearance, Density, Mass, Volume};

use super::super::Outcome::{Failed, Passed, Warned};
use super::*;
use crate::fault::{Fault, FaultCode, FaultPlace};
use crate::joint::{Joint, Seam};
use crate::piece::{Piece, PieceSet};
use crate::printer::Fit;
use crate::relief::Relief;
use crate::report::Basis;
use crate::require::Requirement;
use crate::{Direction, Plane, Point3};

/// The height of the usual first layer, and how far it spreads
const LAYER: f64 = 0.2;
const SPREAD: f64 = 0.15;

fn relieved(s: &Solid) -> Part {
    thing(s).with_relief(Relief::By(mm(SPREAD))).unwrap()
}

fn pieces_of(p: &Part) -> PieceSet {
    p.pieces(&Printer::unmeasured()).unwrap()
}

/// The only piece of a part
#[track_caller]
fn piece(p: &Part) -> Piece {
    let mut set = pieces_of(p);
    assert_eq!(set.pieces.len(), 1);
    set.pieces.remove(0)
}

fn refused(p: &Part) -> Fault {
    p.pieces(&Printer::unmeasured()).unwrap_err()
}

/// What a part loses, in mm³
fn lost(p: &Part) -> f64 {
    let before: f64 = p.bodies().iter().map(|b| b.solid().kernel().volume()).sum();
    before - piece(p).lying.volume()
}

#[track_caller]
fn assert_loses(p: &Part, wanted: f64, within: f64) {
    let lost = lost(p);
    assert!((lost - wanted).abs() < within, "{lost} and not {wanted}");
}

fn plate() -> Solid {
    span((0.0, 20.0), (0.0, 10.0), (0.0, 5.0))
}

/// What the plate loses on its sides
const PLATE: f64 = LAYER * (200.0 - 19.7 * 9.7);

#[test]
fn the_first_layer_loses_a_step_on_every_side_and_around_holes() {
    let near = 1e-6;
    assert_loses(&relieved(&plate()), PLATE, near);
    // nothing above the layer changes, and the part stays where it is
    let own = piece(&relieved(&plate())).lying;
    let around = own.bounds();
    assert!((around.low - ORIGIN).len() < 1e-9);
    assert!((around.high - v3(20.0, 10.0, 5.0)).len() < 1e-9);

    let hole = span((8.0, 12.0), (3.0, 7.0), (-1.0, 6.0));
    let holed = PLATE + LAYER * (4.3 * 4.3 - 16.0);
    assert_loses(&relieved(&without(&plate(), &hole)), holed, near);

    // two feet below a bridge
    let gap = span((5.0, 15.0), (-1.0, 11.0), (-1.0, 3.0));
    let feet = 2.0 * LAYER * (50.0 - 4.7 * 9.7);
    assert_loses(&relieved(&without(&plate(), &gap)), feet, near);

    // a tiny chamfer at a corner changes next to nothing
    let corners = [
        (0.1, 0.0),
        (20.0, 0.0),
        (20.0, 10.0),
        (0.0, 10.0),
        (0.0, 0.1),
    ];
    assert_loses(&relieved(&prism(&corners, 5.0)), PLATE, 0.01);

    let round = cylinder(6.0, 5.0, RoundOptions::default()).unwrap();
    let ring = LAYER * PI * (36.0 - 5.85 * 5.85);
    assert_loses(&relieved(&round), ring, 0.01);
}

#[test]
fn a_foot_that_is_not_quite_flat_loses_no_more_than_a_flat_one() {
    // one corner of the plate is a hair lower than the others
    let bump = span((0.0, 1.0), (0.0, 1.0), (-0.000_03, 1.0));
    assert_loses(&relieved(&joined(&plate(), &bump)), PLATE, 0.01);

    // a ball lies in a layer that is as wide as the ball in its middle
    let ball = sphere(10.0, RingOptions::default()).unwrap();
    let radius = (10.0_f64 * 10.0 - 9.9 * 9.9).sqrt();
    let cap = PI * 0.2 * 0.2 * (10.0 - 0.2 / 3.0);
    let lost = lost(&relieved(&ball));
    let narrower = PI * (radius - SPREAD) * (radius - SPREAD) * LAYER;
    assert!(lost > cap - narrower, "{lost}");
    assert!(lost < 0.5 * cap, "{lost} of {cap}");
    // near the pole, the triangles of the ball are a little inside of it
    let middle = slice(&ball, (LAYER / 2.0 - 1e-4, LAYER / 2.0));
    assert!((middle.x - 2.0 * radius).abs() < 0.2, "{middle:?}");
    let first = first_layer(&relieved(&ball));
    let narrower = middle.x - 2.0 * SPREAD;
    assert!((first.x - narrower).abs() < 0.01, "{first:?}, {middle:?}");

    // a bevel of 1 mm on the bed: the middle of the layer is 0.1 mm further out than its foot
    let low = [
        (1.0, 0.0),
        (19.0, 0.0),
        (20.0, 1.0),
        (20.0, 5.0),
        (0.0, 5.0),
        (0.0, 1.0),
    ];
    let bevelled = prism(&low, 10.0).moved(Affine::turn_x(90.0)).unwrap();
    let first = first_layer(&relieved(&bevelled));
    assert!((first.x - (18.2 - 2.0 * SPREAD)).abs() < 1e-6, "{first:?}");
    assert!((first.y - (10.0 - 2.0 * SPREAD)).abs() < 1e-6, "{first:?}");
}

/// The size of the part near the top of the first layer
fn first_layer(p: &Part) -> V3 {
    slice(&piece(p).lying, (LAYER - 0.01, LAYER - 0.005))
}

/// The size of a solid between two heights above its lowest point
fn slice(own: &Solid, (low, high): (f64, f64)) -> V3 {
    let around = own.bounds();
    let layer = span(
        (around.low.x - 1.0, around.high.x + 1.0),
        (around.low.y - 1.0, around.high.y + 1.0),
        (around.low.z + low, around.low.z + high),
    );
    own.intersect(&layer).unwrap().bounds().size()
}

#[test]
fn a_hole_gets_wider_in_the_first_layer_and_only_there() {
    let hole = span((8.0, 12.0), (3.0, 7.0), (-1.0, 6.0));
    let own = piece(&relieved(&without(&plate(), &hole))).lying;
    // whether a plug goes into the hole at a height without touching the part
    let is_free = |wide: f64, z: (f64, f64)| {
        let half = wide / 2.0;
        let plug = span((10.0 - half, 10.0 + half), (5.0 - half, 5.0 + half), z);
        own.gap_to(&plug).unwrap().is_some_and(|gap| gap > 0.0)
    };
    assert!(is_free(4.29, (0.01, 0.19)));
    assert!(!is_free(4.31, (0.01, 0.19)));
    assert!(is_free(3.99, (0.21, 4.0)));
    assert!(!is_free(4.01, (0.21, 4.0)));
}

#[test]
fn a_part_that_is_turned_loses_what_lies_on_the_bed() {
    let own = relieved(&plate());
    let end = LAYER * (50.0 - 9.7 * 4.7);
    for (turn, wanted) in [
        (Affine::turn_x(180.0), PLATE),
        (Affine::turn_z(33.0), PLATE),
        (Affine::turn_y(90.0), end),
    ] {
        assert_loses(&turned(&own, turn), wanted, 1e-5);
    }
    // on its end, the finished object is narrower at the side of the model that was down
    let standing = piece(&turned(&own, Affine::turn_y(90.0)));
    let modeled = standing.modeled[0].solid().kernel();
    let first = span((19.8, 21.0), (-1.0, 11.0), (-1.0, 6.0));
    let there = modeled.intersect(&first).unwrap();
    assert!((there.volume() - LAYER * 9.7 * 4.7).abs() < 1e-6);
    assert!((standing.placed.volume() - modeled.volume()).abs() < 1e-6);
}

#[test]
fn every_body_and_every_piece_loses_its_share() {
    let half = |x: f64| span((x, x + 10.0), (0.0, 20.0), (0.0, 5.0));
    let ink = Filament::new(1, "White", crate::Color::rgb(255, 255, 255)).unwrap();
    let inked = |name: &str, x: f64| Body::new(name, &sdk(&half(x)), &ink).unwrap();
    let bodies = vec![inked("one", 0.0), inked("two", 10.0)];
    let both = Part::of_bodies("thing", bodies).unwrap();
    let both = both.with_relief(Relief::By(mm(0.5))).unwrap();
    // where the two touch, nothing goes
    let each = 1000.0 - LAYER * (200.0 - 9.5 * 19.0);
    let own = piece(&both);
    for b in &own.modeled {
        let volume = b.solid().kernel().volume();
        assert!((volume - each).abs() < 1e-6, "{} has {volume}", b.name());
    }

    let at = Plane::facing(Point3::new(mm(10.0), mm(0.0), mm(0.0)), Direction::X).unwrap();
    let seams = vec![Seam::new(at, Joint::Flat).unwrap()];
    let whole = span((0.0, 20.0), (0.0, 20.0), (0.0, 5.0));
    let split = Part::split("thing", &sdk(&whole), seams).unwrap();
    let split = split.with_relief(Relief::By(mm(0.5))).unwrap();
    let set = pieces_of(&split);
    assert_eq!(set.pieces.len(), 2);
    // each piece prints by itself, so it loses a step at the cut too
    for p in &set.pieces {
        let wanted = 1000.0 - LAYER * (200.0 - 9.0 * 19.0);
        assert!((p.lying.volume() - wanted).abs() < 1e-6, "{}", p.name);
    }
    let taken = set.taken_by_relief(&split).unwrap().in_mm3();
    assert!((taken - 2.0 * LAYER * (200.0 - 9.0 * 19.0)).abs() < 1e-6);
}

#[test]
fn the_width_is_that_of_the_printer_or_one_from_0_to_1_mm() {
    let by = |width: f64| thing(&plate()).with_relief(Relief::By(mm(width)));
    for bad in [-0.1, 1.01, f64::NAN, f64::INFINITY] {
        let fault = by(bad).unwrap_err();
        assert_eq!(fault.code, FaultCode::OutOfRange, "{bad}");
        assert_eq!(fault.subject, "part thing, relief");
        assert_eq!(
            fault.reason,
            "a first layer gets from 0 to 1 mm narrower on each side"
        );
    }
    assert!((lost(&by(1.0).unwrap()) - LAYER * (200.0 - 18.0 * 8.0)).abs() < 1e-6);
    // zero is the same as none, so no byte of a file changes
    let zero = by(0.0).unwrap();
    let design = |p: Part| Design::new(&Printer::unmeasured(), vec![p], vec![], vec![]).unwrap();
    let bare = thing(&plate());
    assert_eq!(design(zero.clone()).digest(), design(bare.clone()).digest());
    assert!(piece(&zero).before.is_none());
    assert_eq!(answers(vec![zero]), answers(vec![bare]));

    let printer = |spread: f64| {
        let text = format!(
            "{{\"format\": \"kit-printer\", \"version\": 1, \"first_layer\": {{\"height_mm\": 0.3, \"relief_mm\": {spread}}}}}"
        );
        Printer::parse(&text).unwrap()
    };
    let own = thing(&plate()).with_relief(Relief::ByPrinter).unwrap();
    assert_loses(&own, PLATE, 1e-6);
    for (spread, wanted) in [(0.25, 0.3 * (200.0 - 19.5 * 9.5)), (0.0, 0.0)] {
        let set = own.pieces(&printer(spread)).unwrap();
        let taken = set.taken_by_relief(&own).unwrap().in_mm3();
        assert!((taken - wanted).abs() < 1e-6, "{taken} for {spread}");
    }
}

#[test]
fn a_foot_without_room_for_it_is_refused_with_its_place() {
    // a rib of 0.25 mm that stands on the bed beside the plate
    let rib = span((20.0, 30.0), (4.0, 4.25), (0.0, 5.0));
    let ribbed = joined(&plate(), &rib);
    let fault = refused(&relieved(&ribbed));
    assert_eq!(fault.code, FaultCode::TooThin, "{fault}");
    assert_eq!(
        fault.reason,
        "the first layer has a place that is too narrow to lose 0.15mm on each side"
    );
    let measured = fault.measured.unwrap().value;
    assert!((measured - 0.25).abs() < 1e-6, "{measured}");
    let place = |f: &Fault| match f.place {
        Some(FaultPlace::Space(at)) => at,
        _ => panic!("no place in {f}"),
    };
    let at = place(&fault);
    assert!(
        (at.y.in_mm() - 4.125).abs() < 0.01 && at.x.in_mm() > 19.9,
        "{fault}"
    );
    // the place is one in the model, however the part lies
    let top = relieved(&ribbed).with_place(Move(Affine::shift(v3(7.0, 0.0, 0.0))));
    let over = turned(&top.unwrap(), Affine::turn_x(180.0));
    let at = place(&refused(&over));
    assert!((at.y.in_mm() - 4.125).abs() < 0.01, "{at:?}");
    assert!((at.z.in_mm() - 5.0).abs() < 1e-6, "{at:?}");

    // the report has it too, and nothing about such a part holds because of it
    let told = look(Subject::Pieces, relieved(&ribbed));
    assert_eq!(told.verdict, Verdict::Fails(Basis::Exhaustive));
    assert!(told.place.is_some());
    assert_says(&told, "widen it there, or leave out the relief");
    // a post that the relief would eat whole is a fault, and never a part without its foot
    let foot = span((25.0, 25.25), (4.0, 4.25), (0.0, 4.5));
    let bridge = span((15.0, 30.0), (0.0, 10.0), (4.0, 5.0));
    let on_foot = joined(&joined(&plate(), &bridge), &foot);
    let fault = refused(&relieved(&on_foot));
    assert_eq!(fault.code, FaultCode::TooThin, "{fault}");
    let at = place(&fault);
    assert!((at.x.in_mm() - 25.125).abs() < 0.05, "{at:?}");

    // a little more than twice the width is enough
    let wide = span((20.0, 30.0), (4.0, 4.31), (0.0, 5.0));
    assert!(lost(&relieved(&joined(&plate(), &wide))) > PLATE);
}

#[test]
fn a_part_as_low_as_the_first_layer_is_refused() {
    let low = |high: f64| relieved(&span((0.0, 20.0), (0.0, 10.0), (0.0, high)));
    let fault = refused(&low(0.2));
    assert_eq!(fault.code, FaultCode::BadOptions);
    assert_eq!(
        fault.reason,
        "it is no higher than the first layer, so relief would make all of it smaller"
    );
    assert_loses(&low(0.25), PLATE, 1e-6);
}

#[test]
fn the_step_is_no_overhang_but_everything_beside_it_is() {
    let strict = |s: &Solid| {
        let own = relieved(s).with_most_overhang(Area::ZERO).unwrap();
        let own = own.with_most_reach(mm(0.0)).unwrap();
        own.with_most_mid_air(0).unwrap()
    };
    let all = found(answers(vec![strict(&plate())]));
    assert_eq!(all, []);

    // a ceiling of 20 x 20 mm as high as the first layer still hangs
    let block = cube(40.0, 40.0, 5.0, v3(0.0, 0.0, 2.5));
    let recess = without(&block, &cube(20.0, 20.0, 0.4, ORIGIN));
    let over = look(Subject::Overhang, strict(&recess));
    assert_is(&over, Subject::Overhang, Failed, 400.0);
}

#[test]
fn contact_and_requirements_count_what_is_left() {
    let own = relieved(&plate());
    let contact = look(Subject::Contact, own.clone());
    assert_is(&contact, Subject::Contact, Passed, 19.7 * 9.7);
    // a post of 3.2 x 3.2 mm has 10.24 mm2 on the bed, and 8.41 mm2 with the relief
    let post = post(3.2, 5.0);
    let bare = look(Subject::Contact, thing(&post));
    assert_eq!(outcome(&bare), Some(Passed));
    let narrow = look(Subject::Contact, relieved(&post));
    assert_is(&narrow, Subject::Contact, Failed, 8.41);

    let left = 1000.0 - PLATE;
    let ask = |p: &Part, rule: Requirement| {
        let design = Design::new(&Printer::unmeasured(), vec![p.clone()], vec![], vec![rule]);
        let rules = [
            Subject::VolumeAtMost,
            Subject::VolumeAtLeast,
            Subject::MassAtMost,
        ];
        let mut all = answers_of(design.unwrap());
        all.retain(|a| rules.contains(&a.subject));
        assert_eq!(all.len(), 1);
        all.remove(0)
    };
    let most = |p: &Part, by: f64| {
        let volume = Volume::mm3(left + by);
        ask(p, Requirement::volume_at_most(p, volume).unwrap())
    };
    let least = |p: &Part, by: f64| {
        let volume = Volume::mm3(left + by);
        ask(p, Requirement::volume_at_least(p, volume).unwrap())
    };
    assert_is(&most(&own, 0.01), Subject::VolumeAtMost, Passed, left);
    assert_is(&most(&own, -0.01), Subject::VolumeAtMost, Failed, left);
    assert_is(&least(&own, -0.01), Subject::VolumeAtLeast, Passed, left);
    assert_is(&least(&own, 0.01), Subject::VolumeAtLeast, Failed, left);
    let told = most(&own, 0.01);
    let words = "the relief of its first layer took ";
    assert!(told.assumptions.iter().any(|a| a.starts_with(words)));
    let heavy = Mass::grams(left / 1000.0 + 1e-4);
    let mass = Requirement::mass_at_most(&own, heavy, Density::grams_per_cm3(1.0)).unwrap();
    assert_eq!(ask(&own, mass).verdict, Verdict::Holds(Basis::Bounded));

    // nobody knows how much a part has whose first layer could not be narrowed
    let thin = joined(&plate(), &span((20.0, 30.0), (4.0, 4.25), (0.0, 5.0)));
    let thin = relieved(&thin);
    assert_eq!(most(&thin, 1000.0).verdict, Verdict::NotClear);
    assert_eq!(least(&thin, -500.0).verdict, Verdict::NotClear);
}

#[test]
fn a_wall_that_stands_on_the_bed_is_measured_after_the_relief() {
    let wall = |wide: f64| relieved(&cube(60.0, wide, 20.0, v3(0.0, 0.0, 10.0)));
    // 0.7 mm less 0.3 mm is too narrow for a first layer
    let told = look(Subject::BodyWidth, wall(0.7));
    assert_is(&told, Subject::BodyWidth, Warned, 0.4);
    let fine = look(Subject::BodyWidth, wall(0.9));
    assert_eq!(outcome(&fine), Some(Passed));
    // an explicit limit checks the unrelieved wall
    let limited = |least: f64| {
        let own = wall(0.7).with_least_width(mm(least)).unwrap();
        look(Subject::BodyWidth, own)
    };
    assert_eq!(outcome(&limited(0.7)), Some(Passed));
    assert_eq!(outcome(&limited(0.75)), Some(Failed));
    assert_eq!(outcome(&limited(0.2)), Some(Passed));
}

#[test]
fn an_inlaid_or_flush_body_in_a_relieved_part_keeps_its_wall_limit() {
    let white = Filament::new(1, "White", crate::Color::rgb(255, 255, 255)).unwrap();
    let black = Filament::new(2, "Black", crate::Color::rgb(30, 30, 30)).unwrap();
    let widths = |part: Part| -> Vec<Verdict> {
        of(Subject::BodyWidth, answers(vec![part]))
            .into_iter()
            .map(|a| a.verdict)
            .collect()
    };

    // an inlaid bar is untouched by the relief and must still fail least_width
    let inlaid = |wide: f64, tall: f64| {
        let bar = span((5.0, 25.0), (5.0, 5.0 + wide), (0.0, tall));
        let host = without(&span((0.0, 30.0), (0.0, 20.0), (0.0, tall)), &bar);
        vec![
            Body::new("plate", &sdk(&host), &white).unwrap(),
            Body::new("bar", &sdk(&bar), &black).unwrap(),
        ]
    };
    let narrow = Part::of_bodies("thing", inlaid(0.45, 4.0))
        .unwrap()
        .with_least_width(mm(0.7))
        .unwrap()
        .with_relief(Relief::ByPrinter)
        .unwrap();
    assert_eq!(
        widths(narrow),
        [
            Verdict::Holds(Basis::Sampled),
            Verdict::Fails(Basis::Sampled)
        ]
    );

    let hair = Part::of_bodies("thing", inlaid(0.1, 10.0))
        .unwrap()
        .with_least_width(mm(0.8))
        .unwrap()
        .with_relief(Relief::By(mm(0.5)))
        .unwrap();
    assert_eq!(
        widths(hair),
        [
            Verdict::Holds(Basis::Sampled),
            Verdict::Fails(Basis::Sampled)
        ]
    );

    // a one-layer trim strip flush on one outer side loses only one side to the relief
    let host = span((0.0, 20.0), (0.0, 20.0), (0.0, 5.0));
    let strip = span((20.0, 20.66), (0.0, 20.0), (0.0, LAYER));
    let trim = Part::of_bodies(
        "thing",
        vec![
            Body::new("plate", &sdk(&host), &white).unwrap(),
            Body::new("trim", &sdk(&strip), &black).unwrap(),
        ],
    )
    .unwrap()
    .with_least_width(mm(0.8))
    .unwrap()
    .with_relief(Relief::ByPrinter)
    .unwrap();
    assert_eq!(
        widths(trim),
        [
            Verdict::Holds(Basis::Sampled),
            Verdict::Fails(Basis::Sampled)
        ]
    );
}

#[test]
fn a_relieved_wall_beside_a_bevel_holds_with_a_tall_first_layer() {
    let wall_beside_bevel = |wide: f64| {
        let bevel = prism(
            &[
                (0.0, 0.0),
                (8.0, 0.0),
                (10.0, 1.0),
                (10.0, 10.0),
                (0.0, 10.0),
            ],
            30.0,
        )
        .moved(Affine::turn_x(90.0))
        .unwrap()
        .moved(Affine::shift(v3(29.5, 20.0, 0.0)))
        .unwrap();
        joined(&span((0.0, 30.0), (0.0, wide), (0.0, 10.0)), &bevel)
    };
    let printer = Printer::parse(
        "{\"format\": \"kit-printer\", \"version\": 1, \"first_layer\": {\"relief_mm\": 0.15, \"height_mm\": 0.3}}",
    )
    .unwrap();
    let check = |wide: f64| -> Vec<Verdict> {
        let part = thing(&wall_beside_bevel(wide))
            .with_least_width(mm(0.8))
            .unwrap()
            .with_relief(Relief::ByPrinter)
            .unwrap();
        of(
            Subject::BodyWidth,
            answers_with(&printer, vec![part], vec![]),
        )
        .into_iter()
        .map(|a| a.verdict)
        .collect()
    };
    assert_eq!(check(0.9), [Verdict::Holds(Basis::Sampled)]);
    assert_eq!(check(0.7), [Verdict::Fails(Basis::Sampled)]);
}

/// Two walls beside each other in one part, with a class or a length for the gap between them
fn walls(gap: f64, ask: impl FnOnce(&Part) -> Part) -> Vec<Answer> {
    let low = |x: f64| span((x, x + 10.0), (0.0, 10.0), (0.0, 5.0));
    let pair = joined(&low(0.0), &low(10.0 + gap));
    answers(vec![ask(&thing(&pair).with_pieces(2).unwrap())])
}

#[test]
fn the_first_layer_of_bodies_that_print_together_stays_open_with_a_relief() {
    let open = |all: Vec<Answer>| {
        let mut low = of(Subject::FirstLayer, all);
        assert_eq!(low.len(), 1);
        low.remove(0)
    };
    let bare = open(walls(0.3, Part::clone));
    assert_is(&bare, Subject::FirstLayer, Warned, 0.0);
    assert_says(&bare, "relief");
    let own = open(walls(0.3, |p| p.with_relief(Relief::ByPrinter).unwrap()));
    assert_is(&own, Subject::FirstLayer, Passed, 0.3);
    // what is far enough apart gets no advice
    assert!(!own.text.contains("stick"), "{}", own.text);
}

#[test]
fn the_gap_between_bodies_is_a_class_or_a_length() {
    let gap = |own: f64, wanted: f64| {
        let wanted = Clearance::new(mm(wanted)).unwrap();
        let all = walls(own, |p| p.with_body_gap(wanted).unwrap());
        let mut gaps = of(Subject::BodyGap, all);
        assert_eq!(gaps.len(), 1);
        gaps.remove(0)
    };
    let close = gap(0.1, 0.1);
    assert_is(&close, Subject::BodyGap, Passed, 0.1);
    assert_eq!(least(&close), Some(0.08));
    let far = gap(5.0, 6.0);
    assert_is(&far, Subject::BodyGap, Failed, 5.0);
    assert_eq!(least(&far), Some(5.98));
    assert_says(&far, "Wanted 6 mm, or");
    let class = |fit: Fit| {
        let all = walls(0.25, |p| p.with_body_gap(fit).unwrap());
        let gaps = of(Subject::BodyGap, all);
        (outcome(&gaps[0]), least(&gaps[0]))
    };
    assert_eq!(class(Fit::Sliding), (Some(Passed), Some(0.18)));
    assert_eq!(class(Fit::Loose), (Some(Failed), Some(0.28)));

    let press = thing(&plate()).with_body_gap(Fit::Press).unwrap_err();
    assert_eq!(press.code, FaultCode::NoGap);
    for bad in [0.01, 0.02] {
        let gap = Clearance::new(mm(bad)).unwrap();
        let fault = thing(&plate()).with_body_gap(gap).unwrap_err();
        assert_eq!(fault.subject, "part thing, body gap", "{bad}: {fault}");
    }
}

#[test]
fn a_body_gap_hint_accounts_for_negative_material_bias() {
    let printer = Printer::unmeasured()
        .with_material_clearance_bias(crate::Material::Petg, mm(-0.19))
        .unwrap();
    let filament = Filament::new(1, "PETG", crate::Color::rgb(1, 2, 3)).unwrap();
    let body = |x| cube(10.0, 10.0, 10.0, v3(x, 0.0, 5.0));
    let part = thing(&joined(&body(0.0), &body(10.2)))
        .with_pieces(2)
        .unwrap()
        .with_body_gap(Fit::Sliding)
        .unwrap()
        .with_filament(&filament)
        .unwrap();
    let fault = Design::new(&printer, vec![part], vec![], vec![]).unwrap_err();
    assert_eq!(fault.code, FaultCode::NoGap);
    assert_eq!(fault.subject, "part thing, body gap");
    assert_eq!(fault.hints, ["ask for more than 0.21mm"]);
}

#[test]
fn a_fit_is_judged_in_the_finished_object_with_the_narrower_layer() {
    let at = |x: f64| cube(10.0, 10.0, 10.0, v3(x, 0.0, 5.0));
    let left = part("left", &at(0.0));
    let own = |relief: bool| {
        let right = part("right", &at(10.2));
        let right = if relief {
            right.with_relief(Relief::By(mm(0.5))).unwrap()
        } else {
            right
        };
        let fit = PartFit::clearance(&left, &right, Clearance::new(mm(0.2)).unwrap()).unwrap();
        let all = answers_with(&Printer::unmeasured(), vec![left.clone(), right], vec![fit]);
        let gap = of(Subject::Clearance, all);
        assert_eq!(gap.len(), 1);
        (
            outcome(&gap[0]),
            number(&gap[0]).map(|x| (x * 1e6).round() / 1e6),
        )
    };
    // above the first layer the gap is what it was
    assert_eq!(own(false), (Some(Passed), Some(0.2)));
    assert_eq!(own(true), (Some(Passed), Some(0.2)));
}
