//! Which way up a part prints best

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use feruscad_kernel::trig::{acos, atan2, sin_cos_degrees};
use feruscad_kernel::{
    Affine, BedFit, BetterDirection, Budget, Direction, DirectionGain, DirectionRules,
    DirectionTest, InspectErrorKind, Limit, Mesh, ORIGIN, PrintDirection, PrintDirections,
    PrintGoal, PrintRoom, REACH, RingOptions, RoundOptions, ShapeErrorKind, Solid, Tolerance, V3,
    cylinder, sphere, v2, v3,
};

use crate::{
    angle, assert_near, bar, boxed, centered, cone_at, cut, layer, moved, prism, round_post,
    shifted, slab, stood, union,
};

fn directions(s: &Solid) -> PrintDirections {
    by(s, &DirectionRules::default())
}

fn by(s: &Solid, rules: &DirectionRules) -> PrintDirections {
    s.print_directions(rules).unwrap()
}

fn loaded(loads: &[Direction], goals: &[PrintGoal]) -> DirectionRules {
    DirectionRules {
        loads: loads.to_vec(),
        goals: goals.to_vec(),
        ..DirectionRules::default()
    }
}

fn small_printer() -> DirectionRules {
    DirectionRules {
        room: PrintRoom::new(50.0, 50.0, 50.0).unwrap(),
        ..DirectionRules::default()
    }
}

/// Whether the best direction is one of these, in the coordinates of the solid
fn best_up(d: &PrintDirections, wanted: &[V3]) -> bool {
    let up = d.best().up.vector();
    wanted.iter().any(|w| (up - w.unit()).len() < 1e-6)
}

const DOWN: V3 = v3(0.0, 0.0, -1.0);

/// Two legs of 40 mm, 5 mm thick and 30 mm wide, standing on one of them
fn bracket() -> Solid {
    let outline = [
        v2(0.0, 0.0),
        v2(40.0, 0.0),
        v2(40.0, 5.0),
        v2(5.0, 5.0),
        v2(5.0, 40.0),
        v2(0.0, 40.0),
    ];
    moved(&prism(&outline, 30.0), Affine::turn_x(90.0))
}

/// A top of 60 x 40 mm on four legs
fn table() -> Solid {
    let mut table = slab([0.0, 60.0], [0.0, 40.0], [30.0, 34.0]);
    for x in [3.0, 51.0] {
        for y in [2.0, 32.0] {
            table = union(&table, &stood(6.0, 6.0, 31.0, v3(x, y, 0.0)));
        }
    }
    table
}

#[test]
fn a_bracket_stays_as_it_is() {
    let d = directions(&bracket());
    let best = d.best();
    assert!(best.is_present && best.places.is_empty());
    assert_near(best.contact, 1200.0, 1e-9);
    assert_eq!(best.support, 0.0);
    assert_near(best.height, 40.0, 1e-9);
    assert_eq!(
        d.why(),
        "Leave the part as it is. Of 7 directions, 5 stand without falling over. Of these 5, 4 \
         have enough contact with the bed. Of these 4, 2 have about the most contact with the bed, \
         here 1200 mm2. Of these 2, it is the present one."
    );
    assert_eq!(d.clear_gain(), None);
}

#[test]
fn a_bracket_lies_on_its_side_when_both_legs_are_pulled() {
    // the two legs bend along x and along z, and only on its side do the layers run along both
    let (s, loads) = (bracket(), [Direction::X, Direction::Z]);
    let strong = by(&s, &loaded(&loads, &[]));
    assert!(best_up(&strong, &[v3(0.0, 1.0, 0.0), v3(0.0, -1.0, 0.0)]));
    assert_near(strong.best().load_angle.unwrap(), 0.0, 1e-9);
    assert_near(strong.best().contact, 375.0, 1e-9);
    assert_near(strong.present().load_angle.unwrap(), 90.0, 1e-9);
    // contact before strength brings the leg back, and the lowest is the side again
    let held = by(&s, &loaded(&loads, &[PrintGoal::MostContact]));
    assert!(held.best().is_present);
    let low = by(&s, &loaded(&loads, &[PrintGoal::Lowest]));
    assert_near(low.best().height, 30.0, 1e-9);
    // without loads there is no angle to tell
    assert_eq!(directions(&s).best().load_angle, None);
}

#[test]
fn a_table_stands_on_its_top() {
    let d = directions(&table());
    assert!(best_up(&d, &[DOWN]));
    assert_near(d.best().contact, 2400.0, 1e-9);
    assert_eq!((d.best().overhang, d.best().support), (0.0, 0.0));
    assert_near(d.clearly_better().unwrap().contact, 2400.0, 1e-9);
    assert_eq!(d.clear_gain(), Some(DirectionGain::LessSupport));
    // on its legs, all of the top between them hangs 30 mm above the bed
    let now = d.present();
    assert_near(now.contact, 144.0, 1e-9);
    assert_near(now.overhang, 2256.0, 1e-9);
    assert_near(now.support, 2256.0 * 30.0, 1e-6);
    assert_eq!(now.places.len(), 1);
    assert_near(now.places[0].bounds.low.z, 30.0, 1e-9);
    assert_near(now.places[0].bounds.size().x, 60.0, 1e-9);
    // the outline around the legs is 54 x 36 mm around the center of gravity
    assert_near(now.margin, 18.0, 1e-9);
    assert!(now.fits());
    assert!(d.why().contains("1 needs no support."), "{}", d.why());
}

#[test]
fn a_t_stands_on_its_bar() {
    let outline = [
        v2(-20.0, 30.0),
        v2(-3.0, 30.0),
        v2(-3.0, 0.0),
        v2(3.0, 0.0),
        v2(3.0, 30.0),
        v2(20.0, 30.0),
        v2(20.0, 36.0),
        v2(-20.0, 36.0),
    ];
    let d = directions(&moved(&prism(&outline, 50.0), Affine::turn_x(90.0)));
    assert!(best_up(&d, &[DOWN]));
    assert_near(d.best().contact, 2000.0, 1e-9);
    let now = d.present();
    assert_eq!(now.places.len(), 2);
    assert_near(now.places[0].area, 850.0, 1e-9);
    assert_near(now.support, 51000.0, 1e-6);
}

#[test]
fn a_cone_on_its_tip_turns_over() {
    let cone = cone_at(10.0, 0.0, 20.0, ORIGIN);
    let tip = directions(&moved(&cone, Affine::turn_x(180.0)));
    assert!(best_up(&tip, &[DOWN]));
    let now = tip.present();
    assert!(now.margin <= 1e-9 && now.contact == 0.0);
    assert_eq!(tip.clear_gain(), Some(DirectionGain::Stands));
}

/// A tube around the z axis
fn tube(outer: f64, inner: f64, high: f64) -> Solid {
    let hole = round_post(inner, high + 20.0, v3(0.0, 0.0, -10.0));
    cut(&round_post(outer, high, ORIGIN), &hole)
}

#[test]
fn a_tube_stands_on_its_end() {
    let tube = tube(12.0, 9.0, 40.0);
    let d = directions(&moved(&tube, Affine::turn_y(90.0)));
    assert!(best_up(&d, &[v3(1.0, 0.0, 0.0), v3(-1.0, 0.0, 0.0)]));
    assert_near(d.best().contact, tube.bed_contact(), 1e-6);
    assert_eq!(d.best().support, 0.0);
}

#[test]
fn a_hook_lies_on_its_side() {
    // three quarters of a ring with a straight back, 8 mm thick, hanging by its back
    let open = cut(
        &tube(15.0, 9.0, 8.0),
        &slab([-20.0, 0.0], [0.0, 20.0], [-11.0, 19.0]),
    );
    let back = slab([9.0, 15.0], [-0.5, 39.5], [0.0, 8.0]);
    let hook = moved(&union(&open, &back), Affine::turn_x(90.0));
    let d = by(&hook, &loaded(&[Direction::Z], &[]));
    assert!(best_up(&d, &[v3(0.0, 1.0, 0.0), v3(0.0, -1.0, 0.0)]));
    assert_near(d.best().height, 8.0, 1e-9);
    assert_near(d.best().load_angle.unwrap(), 0.0, 1e-9);
    assert!(d.present().support > 500.0);
}

#[test]
fn a_plate_on_its_rib_turns_over() {
    let rib = slab([0.0, 60.0], [18.5, 21.5], [2.0, 17.0]);
    let ribbed = union(&boxed(60.0, 40.0, 3.0), &rib);
    let d = directions(&moved(&ribbed, Affine::turn_x(180.0)));
    assert!(best_up(&d, &[DOWN]));
    assert_near(d.best().contact, 2400.0, 1e-9);
    // upside down it balances on the rib of 3 mm, 1.5 mm to each side
    assert_near(d.present().margin, 1.5, 1e-9);
    assert_near(d.present().contact, 180.0, 1e-9);
}

#[test]
fn a_long_stick_lies_across_the_bed() {
    // 300 mm fit a bed of 256 mm only from corner to corner, and `lay` makes that turn
    let stick = boxed(10.0, 10.0, 300.0);
    let d = directions(&stick);
    let best = d.best();
    assert!(best.fits() && !d.present().fits());
    assert!(best.bed_turn().is_some_and(|degrees| degrees > 0.0));
    assert_near(best.height, 10.0, 1e-9);
    assert_near(d.present().height, 300.0, 1e-9);
    assert!(matches!(d.present().fit, BedFit::TooTall { by } if (by - 44.0).abs() < 1e-9));
    let there = moved(&stick, best.lay);
    assert_eq!(
        there.bed_fit(DirectionRules::default().room, 5.0),
        Ok(BedFit::Fits)
    );
    assert_near(there.bed_contact(), 3000.0, 1e-6);
    assert_near(there.bounds().low.z, 0.0, 1e-9);
    assert_near(there.bounds().center().x, 0.0, 1e-9);
    assert_near(there.bounds().center().y, 0.0, 1e-9);
    assert_eq!(d.clear_gain(), Some(DirectionGain::Fits));
}

#[test]
fn what_fits_no_way_is_never_told_to_fit() {
    for stick in [boxed(10.0, 10.0, 300.0), boxed(300.0, 10.0, 10.0)] {
        let d = by(&stick, &small_printer());
        assert_eq!(
            (d.steps()[0].rule, d.steps()[0].left),
            (DirectionTest::Fits, 0)
        );
        assert!(d.all().iter().all(|w| !w.fits() && w.bed_turn().is_none()));
        assert_eq!((d.clearly_better(), d.clear_gain()), (None, None));
        let none = format!("None of the {} directions fits the printer.", d.all().len());
        assert!(d.why().contains(&none), "{}", d.why());
    }
}

#[test]
fn when_nothing_stands_the_closest_wins() {
    // a rod of 3 mm holds on to the bed much better along its side, but still rolls, so nothing is
    // clearly better
    let rod = directions(&round_post(1.5, 100.0, ORIGIN));
    assert_near(rod.best().height, 3.0, 0.1);
    assert_eq!(
        (rod.steps()[1].rule, rod.steps()[1].left),
        (DirectionTest::Stands, 0)
    );
    assert!(rod.best().lean < 5.0);
    assert_eq!(rod.clearly_better(), None);
    assert!(rod.why().contains("None of them stands safely"));
}

#[test]
fn a_cube_is_as_good_as_it_gets() {
    let dice = directions(&boxed(20.0, 20.0, 20.0));
    assert_eq!(dice.clearly_better(), None);
    assert!(dice.best().is_present);
    assert_eq!(dice.all().len(), 6);
    assert_eq!(
        dice.why(),
        "Leave the part as it is. The 6 directions compared are about as good as each other."
    );
}

#[test]
fn a_part_that_only_fits_across_the_bed_has_to_turn_there() {
    let stick = boxed(300.0, 10.0, 10.0);
    let d = directions(&stick);
    let way = d.clearly_better().unwrap();
    let degrees = way.bed_turn().unwrap();
    assert!(way.is_present && degrees > 0.0);
    let turned = moved(&stick, Affine::turn_z(degrees));
    assert_eq!(
        turned.bed_fit(DirectionRules::default().room, 5.0),
        Ok(BedFit::Fits)
    );
    let first = format!("Turn the part on the bed by {degrees} degrees.");
    assert!(d.why().starts_with(&first), "{}", d.why());
}

#[test]
fn another_measure_of_contact_chooses_once_more() {
    let d = directions(&boxed(30.0, 20.0, 10.0));
    assert!(d.best().is_present);
    assert_near(d.best().contact, 600.0, 1e-9);
    // when only the sides of 30 x 10 mm hold on, one of them wins
    let is_on_edge = |w: &PrintDirection| (w.height - 20.0).abs() < 1e-9;
    let on_edge = d
        .with_contact(|w| Some(if is_on_edge(w) { 300.0 } else { 1.0 }))
        .unwrap();
    assert!(is_on_edge(on_edge.best()));
    assert_eq!(on_edge.all().len(), 6);
    assert_eq!(on_edge.clear_gain(), Some(DirectionGain::Holds));
    // directions without an answer go
    let gone = d
        .with_contact(|w| (w.is_present || is_on_edge(w)).then_some(300.0))
        .unwrap();
    assert_eq!(gone.all().len(), 3);
    assert_near(gone.best().contact, 300.0, 1e-9);
}

#[test]
fn a_contact_that_nobody_knows_is_refused() {
    let d = directions(&boxed(30.0, 20.0, 10.0));
    // without the present one there is nothing to compare with
    let none = d.with_contact(|w| (!w.is_present).then_some(1.0));
    assert_eq!(none.unwrap_err().kind, InspectErrorKind::NotFound);
    for bad in [-1.0, f64::NAN, f64::INFINITY] {
        let refused = d.with_contact(|_| Some(bad));
        assert_eq!(refused.unwrap_err().kind, InspectErrorKind::BadNumber);
    }
}

#[test]
fn the_present_direction_wins_again_among_equals() {
    let rules = DirectionRules {
        least_contact: 400.05,
        ..DirectionRules::default()
    };
    let tall = by(&boxed(20.0, 20.0, 20.005), &rules);
    assert!(!tall.best().is_present);
    let equal = tall.with_contact(|_| Some(400.1)).unwrap();
    assert!(equal.best().is_present);
}

#[test]
fn of_about_equal_directions_the_one_with_the_better_numbers_wins() {
    // one of the two large sides has a shallow pocket, which the convex hull does not see
    let pocket = shifted(&centered(28.0, 28.0, 1.0), 0.0, 0.0, -45.0);
    let tilt = Affine::turn_x(25.0).then(Affine::turn_y(15.0));
    let s = moved(&cut(&centered(100.0, 100.4, 90.0), &pocket), tilt);
    let d = directions(&s);
    assert_near(d.best().contact, 10040.0, 1e-6);
    assert_eq!(d.best().support, 0.0);
    assert_near(d.best().height, 90.0, 1e-9);
    // the pocket has a ceiling of 784 mm2, 0.5 mm above the bed
    let second = &d.all()[1];
    assert_near(second.contact, 10040.0 - 784.0, 1e-6);
    assert_near(second.support, 392.0, 1e-6);
    let why = d.why();
    assert!(
        why.contains("4 have about the most contact with the bed, here 10040 mm2."),
        "{why}"
    );
    assert!(
        why.ends_with("Of these 2, 1 is the best when the same numbers are compared closely."),
        "{why}"
    );
}

#[test]
fn what_one_direction_needs_is_not_said_of_both() {
    let cube = cut(&centered(100.0, 100.0, 100.0), &centered(20.0, 20.0, 200.0));
    let pocket = shifted(&centered(60.0, 60.0, 2.0), 0.0, 0.0, 50.0);
    let why = directions(&cut(&cube, &pocket)).why();
    assert!(
        why.contains("2 need about the least support, here none."),
        "{why}"
    );
    assert!(!why.contains("need no support"), "{why}");
}

#[test]
fn a_direction_is_better_when_less_of_the_part_starts_in_the_air() {
    // the lowest edge of a bar beside a wall that stands well, so that nothing else decides
    let side = [
        v2(0.0, 10.3),
        v2(5.0, 16.3),
        v2(5.0, 18.3),
        v2(-5.0, 18.3),
        v2(-5.0, 16.3),
    ];
    let bar = shifted(&bar(&side, 12.0), 0.0, 5.0, 0.0);
    let s = union(&bar, &slab([0.0, 12.0], [9.0, 21.0], [0.0, 30.0]));
    let rules = DirectionRules {
        overhang: angle(40.0),
        ..DirectionRules::default()
    };
    let d = by(&s, &rules);
    let now = d.present();
    assert_eq!((now.steep_starts(), now.support), (1, 0.0));
    assert_near(now.starts[0].length, 12.0, 1e-9);
    assert_eq!(d.best().steep_starts(), 0);
    assert_eq!(d.clear_gain(), Some(DirectionGain::NoStarts));
    let why = d.why();
    assert!(why.contains("nothing in the air."), "{why}");
    assert!(!why.contains("needs no support"), "{why}");
    // when the contact matters most, the choice does not look at that
    let first = by(
        &s,
        &DirectionRules {
            goals: vec![PrintGoal::MostContact],
            ..rules
        },
    );
    for w in first.all() {
        assert!(first.best().contact >= 0.9 * w.contact || !w.fits() || w.lean < 5.0);
    }
}

#[test]
fn rules_without_sense_are_refused() {
    let s = boxed(1.0, 2.0, 3.0);
    let usual = DirectionRules::default;
    let mut bad = Vec::new();
    for x in [-1.0, f64::NAN, f64::INFINITY] {
        bad.extend([
            DirectionRules {
                least_lean: x,
                ..usual()
            },
            DirectionRules {
                least_contact: x,
                ..usual()
            },
            DirectionRules {
                margin: x,
                ..usual()
            },
        ]);
    }
    bad.push(DirectionRules {
        least_lean: 90.1,
        ..usual()
    });
    for rules in bad {
        let refused = s.print_directions(&rules).unwrap_err();
        assert_eq!(refused.kind, InspectErrorKind::BadNumber, "{rules:?}");
    }
}

#[test]
fn a_part_from_a_file_lies_as_flat_as_before() {
    let there = Affine::turn_x(33.0)
        .then(Affine::turn_z(21.0))
        .then(Affine::shift(v3(150.0, 90.0, 40.0)));
    let rough = |x: f64| f64::from(x as f32);
    let places: Vec<[V3; 3]> = moved(&bracket(), there)
        .places()
        .map(|t| t.map(|p| v3(rough(p.x), rough(p.y), rough(p.z))))
        .collect();
    let read = Mesh::from_places(&places).unwrap().to_solid().unwrap();
    let d = directions(&read);
    let best = d.best();
    assert_near(best.contact, 1200.0, 0.01);
    assert_eq!(best.overhang, 0.0);
    assert_near(best.height, 40.0, 1e-3);
    assert!(!best.is_present);
    // each leg is as good as the other, and a file turns them by a tiny angle
    let legs = [v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0)].map(|leg| there.vector(leg));
    let up = best.up.vector();
    assert!(legs.iter().any(|&leg| (up - leg).len() < 1e-4));
}

#[test]
fn each_body_has_to_stand_by_itself() {
    let plate = boxed(100.0, 100.0, 1.0);
    let rod = stood(1.0, 1.0, 100.0, v3(110.0, 0.0, 0.0));
    let both = directions(&union(&plate, &rod));
    // half a millimeter to the side at a height of 50 mm
    assert_near(both.present().margin, 0.5, 1e-9);
    assert_near(both.present().lean, 0.5729, 1e-4);
    assert_near(both.present().contact, 10001.0, 1e-6);
    // what does not reach the bed rests on support
    let above = directions(&union(&plate, &shifted(&rod, 0.0, 0.0, 2.0)));
    assert_near(above.present().margin, 50.0, 1e-9);
    assert_near(above.present().support, 2.0, 1e-9);
}

#[test]
fn a_part_far_from_the_origin_has_the_same_directions() {
    let s = moved(&boxed(20.0, 30.0, 10.0), Affine::turn_z(45.0));
    let far = shifted(&s, 900_000.0, 900_000.0, 0.0);
    let (a, b) = (directions(&s), directions(&far));
    assert_eq!((a.all().len(), b.all().len()), (6, 6));
    assert_eq!(a.why(), b.why());
    assert_near(b.best().contact, 600.0, 1e-6);
    let laid = moved(&far, b.best().lay);
    assert_near(laid.bounds().center().x, 0.0, 1e-6);
}

#[test]
fn a_part_as_long_as_the_reach_cannot_stand_up() {
    let long = centered(1_999_999.0, 10.0, 10.0);
    let refused = long.print_directions(&DirectionRules::default());
    assert_eq!(
        refused.unwrap_err().kind,
        InspectErrorKind::Shape(ShapeErrorKind::OutOfReach)
    );
}

/// A ball with many facets, which takes the search a while
fn fine_ball() -> Solid {
    let options = RingOptions {
        tolerance: Tolerance::new(0.002, 1.0).unwrap(),
        ..RingOptions::default()
    };
    sphere(40.0, options).unwrap()
}

#[test]
fn a_search_without_time_has_no_answer() {
    let table = table();
    let search = || table.print_directions(&DirectionRules::default());
    let late = Budget {
        time: Some(Duration::ZERO),
        ..Budget::default()
    };
    let mut inside = None;
    assert_eq!(late.run(|| inside = Some(search())), Err(Limit::Time));
    assert_eq!(
        inside.unwrap().unwrap_err().kind,
        InspectErrorKind::Shape(ShapeErrorKind::OverBudget(Limit::Time))
    );
    let stopped = Budget {
        stop: Some(Arc::new(AtomicBool::new(true))),
        ..Budget::default()
    };
    assert_eq!(stopped.run(search).unwrap_err(), Limit::Stopped);
    // with enough of it the answer is the same as without a limit
    let long = Budget {
        time: Some(Duration::from_secs(600)),
        ..Budget::default()
    };
    assert_eq!(long.run(search).unwrap(), search());
}

#[test]
fn a_search_stops_soon_after_its_time_is_over() {
    let ball = fine_ball();
    let short = Budget {
        time: Some(Duration::from_millis(30)),
        ..Budget::default()
    };
    let start = Instant::now();
    let ended = short.run(|| ball.print_directions(&DirectionRules::default()).is_err());
    assert_eq!(ended, Err(Limit::Time));
    // far more than it takes, for a machine that is busy with other tests
    assert!(start.elapsed() < Duration::from_secs(5));
}

/// Random numbers that are the same in every run
struct Lot(u64);

impl Lot {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        low + (high - low) * (((z ^ (z >> 31)) >> 11) as f64 / 9_007_199_254_740_992.0)
    }
}

/// A block with a random round or square piece added and one taken away
fn random_shape(seed: u64) -> Solid {
    let mut d = Lot(seed);
    let mut s = centered(
        d.between(10.0, 30.0),
        d.between(10.0, 30.0),
        d.between(5.0, 30.0),
    );
    for is_added in [true, false] {
        let at = v3(
            d.between(-10.0, 10.0),
            d.between(-10.0, 10.0),
            d.between(-10.0, 10.0),
        );
        let turn = Affine::turn_x(d.between(0.0, 90.0))
            .then(Affine::turn_z(d.between(0.0, 90.0)))
            .then(Affine::shift(at));
        let tool = if d.between(0.0, 1.0) < 0.5 {
            let options = RoundOptions {
                centered: true,
                tolerance: Tolerance::new(0.1, 20.0).unwrap(),
                ..RoundOptions::default()
            };
            cylinder(d.between(2.0, 6.0), 30.0, options).unwrap()
        } else {
            centered(d.between(3.0, 9.0), 7.0, 25.0)
        };
        let tool = moved(&tool, turn);
        s = if is_added {
            union(&s, &tool)
        } else {
            cut(&s, &tool)
        };
    }
    s
}

/// Compares the numbers of a direction with those of the solid as it was given, without turning it
fn assert_direction(s: &Solid, w: &PrintDirection) {
    let up = w.up.vector();
    let heights = || s.points().iter().map(|p| p.dot(up));
    let low = heights().fold(f64::INFINITY, f64::min);
    let high = heights().fold(f64::NEG_INFINITY, f64::max);
    let limit = sin_cos_degrees(45.0 - 0.008).1;
    let (mut contact, mut hanging) = (0.0, 0.0);
    for t in s.triangles() {
        let n = s.normal(t);
        if s.triangle(t).iter().all(|p| p.dot(up) - low <= 1e-4) {
            contact += n.len() / 2.0;
        } else if n.unit().dot(up) < -limit {
            hanging += n.len() / 2.0;
        }
    }
    assert_near(w.contact, contact, 1e-6);
    assert_near(w.overhang, hanging, 1e-6);
    assert_near(w.height, high - low, 1e-9);
    // the distance to a convex outline is the least room left over all ways to look at it
    let side = if up.x.abs() < 0.7 {
        v3(1.0, 0.0, 0.0)
    } else {
        v3(0.0, 0.0, 1.0)
    };
    let x = up.cross(side).unit();
    let y = up.cross(x);
    // the body that falls first decides, among those on the bed
    let (mut margin, mut lean) = (f64::INFINITY, f64::INFINITY);
    for b in s.bodies().unwrap() {
        let center = b.volume_props().center;
        let on_bed: Vec<_> = b
            .points()
            .iter()
            .filter(|p| p.dot(up) - low <= 1e-4)
            .map(|&p| v2((p - center).dot(x), (p - center).dot(y)))
            .collect();
        if on_bed.is_empty() {
            continue;
        }
        let room = |k: i32| {
            let (sin, cos) = sin_cos_degrees(f64::from(k) / 5.0);
            let far = on_bed.iter().map(|p| p.dot(v2(cos, sin)));
            far.fold(f64::NEG_INFINITY, f64::max)
        };
        let own = (0..1800).map(room).fold(f64::INFINITY, f64::min);
        let steady = atan2(own, center.dot(up) - low).to_degrees();
        if steady < lean {
            (margin, lean) = (own, steady);
        }
    }
    assert!(w.margin <= margin + 1e-9 && w.lean <= lean + 1e-6);
    assert_near(w.margin, margin, 0.002 * s.bounds().size().len());
    assert_near(w.lean, lean, 1.0);
}

#[test]
fn every_number_of_random_parts_agrees_with_a_direct_computation() {
    let pull = v3(1.0, 2.0, 3.0);
    let rules = loaded(&[Direction::new(pull).unwrap()], &[]);
    for seed in 1..7 {
        let s = random_shape(seed);
        let d = by(&s, &rules);
        assert!(d.all().len() >= 6);
        for w in d.all() {
            assert_direction(&s, w);
            let there = moved(&s, w.lay);
            assert_near(there.bounds().low.z, 0.0, 1e-9);
            assert_near(there.overhang(angle(45.0)), w.overhang, 1e-6);
            let steep = 90.0 - acos(pull.unit().dot(w.up.vector()).abs()).to_degrees();
            assert_near(w.load_angle.unwrap(), steep, 1e-6);
            // what the solid tells by itself once it lies there is the same
            assert_eq!(
                there.air_starts(angle(45.0), layer(0.2)).len(),
                w.starts.len()
            );
            assert_eq!(there.overhang_places(angle(45.0)).len(), w.places.len());
        }
    }
}

/// The room below overhangs from single lines straight through all triangles, on a grid that is not
/// that of the kernel
fn direct_support(there: &Solid) -> f64 {
    let around = there.bounds();
    let size = around.size();
    let limit = sin_cos_degrees(45.0 - 0.008).1;
    let faces: Vec<([V3; 3], bool)> = there
        .triangles()
        .map(|t| (there.triangle(t), there.normal(t).unit().z < -limit))
        .collect();
    let count = 90;
    let share = |i: i32, off: f64| (f64::from(i) + off) / f64::from(count);
    let mut sum = 0.0;
    for i in 0..count {
        let x = around.low.x + size.x * share(i, 0.4142);
        for k in 0..count {
            let y = around.low.y + size.y * share(k, 0.5757);
            let mut hits: Vec<(f64, bool)> = Vec::new();
            for &([p, q, r], hangs) in &faces {
                // shares of the corners at this place
                let whole = (q.x - p.x) * (r.y - p.y) - (r.x - p.x) * (q.y - p.y);
                if whole.abs() < 1e-12 {
                    continue;
                }
                let b = ((x - p.x) * (r.y - p.y) - (r.x - p.x) * (y - p.y)) / whole;
                let c = ((q.x - p.x) * (y - p.y) - (x - p.x) * (q.y - p.y)) / whole;
                if b < 0.0 || c < 0.0 || b + c > 1.0 {
                    continue;
                }
                let z = p.z + b * (q.z - p.z) + c * (r.z - p.z);
                hits.push((z, hangs && z > 1e-4));
            }
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut below = 0.0;
            for (z, hangs) in hits {
                if hangs {
                    sum += z - below;
                }
                below = z;
            }
        }
    }
    sum * size.x * size.y / f64::from(count * count)
}

#[test]
fn support_of_random_parts_agrees_with_a_direct_computation() {
    for seed in 1..7 {
        let s = random_shape(seed);
        for w in &directions(&s).all()[..3] {
            let there = moved(&s, w.lay);
            // rounding can take a piece to the other side of an edge
            assert_near(
                there.support_volume(angle(45.0)),
                w.support,
                1e-4 * w.support + 1e-6,
            );
            let direct = direct_support(&there);
            assert_near(w.support, direct, 0.03 * direct + 0.002 * s.volume());
        }
    }
}

/// What the short way to a clearly better direction says, after a look that all ways together say
/// the same, but for the support that it only estimates
#[track_caller]
fn better(s: &Solid, rules: &DirectionRules, share: f64) -> Option<BetterDirection> {
    let short = s.better_print_direction(rules, |_, area, _| Ok(Some(share * area)));
    let mut short = short.unwrap();
    let all = by(s, rules)
        .with_contact(|w| Some(share * w.contact))
        .unwrap();
    let long = all.clear_gain().map(|gain| BetterDirection {
        gain,
        present: all.present().clone(),
        best: all.best().clone(),
    });
    if let (Some(short), Some(long)) = (&mut short, &long) {
        let both = [
            (&mut short.present, &long.present),
            (&mut short.best, &long.best),
        ];
        for (own, whole) in both {
            assert_near(
                own.support,
                whole.support,
                0.03 * whole.support + 0.002 * s.volume(),
            );
            own.support = whole.support;
        }
    }
    assert_eq!(short, long);
    long
}

#[test]
fn the_short_way_to_a_better_direction_says_the_same() {
    let usual = DirectionRules::default();
    let gain = |s: &Solid, rules: &DirectionRules| better(s, rules, 1.0).map(|b| b.gain);
    let table = table();
    assert_eq!(gain(&table, &usual), Some(DirectionGain::LessSupport));
    assert_eq!(gain(&bracket(), &usual), None);
    assert_eq!(gain(&boxed(20.0, 20.0, 20.0), &usual), None);
    let (stick, needle) = (boxed(2.0, 6.0, 51.0), boxed(2.0, 6.0, 49.0));
    assert_eq!(gain(&stick, &small_printer()), Some(DirectionGain::Fits));
    let easy = DirectionRules {
        least_contact: 0.0,
        ..usual.clone()
    };
    assert_eq!(gain(&needle, &easy), Some(DirectionGain::Stands));
    // nothing holds on with a tenth of its contact, and with a hundredth of it nor does the top
    let some = better(&table, &usual, 0.1).unwrap();
    assert_eq!(some.gain, DirectionGain::Holds);
    assert_near(some.best.contact, 240.0, 1e-9);
    assert_eq!(better(&table, &usual, 0.01), None);
}

#[test]
fn the_short_way_agrees_on_random_parts_with_any_rules() {
    let mut gains = Vec::new();
    for seed in 1..25 {
        let mut d = Lot(seed * 977);
        let s = random_shape(seed);
        let goals = PrintGoal::ALL[(d.between(0.0, 5.0) as usize)..].iter();
        let rules = DirectionRules {
            room: PrintRoom::new(d.between(25.0, 60.0), d.between(25.0, 60.0), 40.0).unwrap(),
            margin: 0.0,
            overhang: angle(d.between(20.0, 60.0)),
            least_contact: d.between(0.0, 200.0),
            goals: goals.copied().take(seed as usize % 3).collect(),
            ..DirectionRules::default()
        };
        let turned = moved(&s, Affine::turn_x(90.0 * (seed % 4) as f64));
        gains.extend(better(&turned, &rules, d.between(0.5, 1.0)).map(|b| b.gain));
    }
    // the parts are of all kinds, and some lie well
    assert!((3..24).contains(&gains.len()), "{gains:?}");
    assert!(gains.contains(&DirectionGain::LessSupport), "{gains:?}");
}

#[test]
fn a_better_direction_that_nobody_knows_is_never_none() {
    let (table, usual) = (table(), DirectionRules::default());
    for bad in [-1.0, f64::NAN, f64::INFINITY] {
        let refused = table.better_print_direction(&usual, |_, _, _| Ok(Some(bad)));
        assert_eq!(refused.unwrap_err().kind, InspectErrorKind::BadNumber);
    }
    let senseless = DirectionRules {
        least_lean: -1.0,
        ..usual.clone()
    };
    let refused = table.better_print_direction(&senseless, |_, area, _| Ok(Some(area)));
    assert_eq!(refused.unwrap_err().kind, InspectErrorKind::BadNumber);
    let late = Budget {
        time: Some(Duration::ZERO),
        ..Budget::default()
    };
    let mut inside = None;
    let ended = late
        .run(|| inside = Some(table.better_print_direction(&usual, |_, area, _| Ok(Some(area)))));
    assert_eq!(ended, Err(Limit::Time));
    assert_eq!(
        inside.unwrap().unwrap_err().kind,
        InspectErrorKind::Shape(ShapeErrorKind::OverBudget(Limit::Time))
    );
}

#[test]
fn large_beds_allow_least_contact_up_to_reach_squared() {
    let rules = DirectionRules {
        room: PrintRoom::new(2_000.0, 2_000.0, 2_000.0).unwrap(),
        least_contact: 2_000_000.0,
        ..DirectionRules::default()
    };
    let slab = boxed(1_500.0, 1_500.0, 100.0);
    let d = by(&slab, &rules);
    assert!(d.best().is_present);
    assert_near(d.best().contact, 2_250_000.0, 1e-6);
    assert_eq!(
        (d.steps()[2].rule, d.steps()[2].left),
        (DirectionTest::HoldsOn, 2)
    );

    let too_large = DirectionRules {
        least_contact: REACH * REACH * 2.0,
        ..rules
    };
    let refused = slab.print_directions(&too_large).unwrap_err();
    assert_eq!(refused.kind, InspectErrorKind::BadNumber);
}

#[test]
fn why_introduces_tied_closest_survivors_when_none_passes() {
    // 6 directions, all fit; none stands at least_lean 80 deg, and 2 tie as closest (~63.4 deg)
    let block = boxed(30.0, 20.0, 10.0);
    let steep = DirectionRules {
        least_lean: 80.0,
        ..DirectionRules::default()
    };
    let d_stands = by(&block, &steep);
    assert_eq!(
        (d_stands.steps()[1].rule, d_stands.steps()[1].left),
        (DirectionTest::Stands, 0)
    );
    assert_eq!(d_stands.steps()[2].among, 2);
    let why_stands = d_stands.why();
    let closest = why_stands
        .find("2 come closest")
        .unwrap_or_else(|| panic!("missing survivor count in: {why_stands}"));
    let of_these = why_stands
        .find("Of these 2")
        .unwrap_or_else(|| panic!("missing follow-up in: {why_stands}"));
    assert!(closest < of_these, "{why_stands}");

    // 6 directions, all fit and stand; none meets least_contact 1000, and 2 tie as closest (600)
    let needy = DirectionRules {
        least_contact: 1_000.0,
        ..DirectionRules::default()
    };
    let d_holds = by(&block, &needy);
    assert_eq!(
        (d_holds.steps()[2].rule, d_holds.steps()[2].left),
        (DirectionTest::HoldsOn, 0)
    );
    assert_eq!(d_holds.steps()[3].among, 2);
    let why_holds = d_holds.why();
    let closest = why_holds
        .find("2 come closest")
        .unwrap_or_else(|| panic!("missing survivor count in: {why_holds}"));
    let of_these = why_holds
        .find("Of these 2")
        .unwrap_or_else(|| panic!("missing follow-up in: {why_holds}"));
    assert!(closest < of_these, "{why_holds}");
}
