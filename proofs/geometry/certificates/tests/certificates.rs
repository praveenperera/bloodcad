//! What the certificates say about results of the engine, right and wrong ones

use feruscad_certificates::attack::{False, REASONS, Tally, attack, mesh};
use feruscad_certificates::bytes;
use feruscad_certificates::checker::read::{Step, certificate};
use feruscad_certificates::checker::{Claim, Mesh, No, check, steps_of};
use feruscad_certificates::dice::Dice;
use feruscad_certificates::engine::{Said, relation};
use feruscad_certificates::maker::{NotMade, apart, touch};
use feruscad_certificates::pairs::{FAMILIES, Family, pair};
use feruscad_check::{Judged, Model, Point};
use feruscad_kernel::{BoxPosition, ORIGIN, Solid, V3, block, v3};

fn cube(low: [f64; 3], high: [f64; 3]) -> Solid {
    let ([a, b, c], [x, y, z]) = (low, high);
    let middle = v3((a + x) / 2.0, (b + y) / 2.0, (c + z) / 2.0);
    block(v3(x - a, y - b, z - c), BoxPosition::Center(middle)).unwrap()
}

/// Whether a certificate shows the claim. The checker has to agree with the maker
fn is_shown(a: &Solid, b: &Solid, claim: Claim) -> bool {
    let (p, q) = (mesh(a), mesh(b));
    let made = match claim {
        Claim::Apart(gap) => apart(&p, &q, f64::from_bits(gap)),
        Claim::Touch(width) => touch(&p, &q, f64::from_bits(width)),
    };
    made.is_ok_and(|bytes| {
        assert_eq!(check(&p, &q, claim, &bytes), Ok(()));
        true
    })
}

fn at_least(gap: f64) -> Claim {
    Claim::Apart(gap.to_bits())
}

fn touches(width: f64) -> Claim {
    Claim::Touch(width.to_bits())
}

#[test]
fn numbers_are_read_as_they_are() {
    let mut r = Dice::new(1);
    let mut inside = 0;
    for i in 0..200_000 {
        let x = match i % 4 {
            0 => r.between(-300.0, 300.0),
            1 => r.size(1e-30, 1e6) * if r.below(2) == 0 { 1.0 } else { -1.0 },
            2 => f64::from_bits(r.roll()),
            // whole steps, and the numbers right beside them
            _ => {
                let step = r.between(-1e9, 1e9).round() / 1_099_511_627_776.0;
                f64::from_bits(step.to_bits() + r.below(3) as u64 - 1)
            }
        };
        // a power of two only moves the exponent, so nothing is rounded here
        let steps = (x * 1_099_511_627_776.0).floor();
        let wanted = (x.abs() < 1_048_576.0).then_some(steps as i64);
        inside += usize::from(wanted.is_some());
        assert_eq!(steps_of(x.to_bits()), wanted, "{x:e}");
    }
    assert!(inside > 100_000, "{inside}");
    for (x, wanted) in [
        (0.0, Some(0)),
        (-0.0, Some(0)),
        (f64::from_bits(1), Some(0)),
        (-f64::from_bits(1), Some(-1)),
        (1.0, Some(1 << 40)),
        (-1.0, Some(-1 << 40)),
        (1_048_576.0, None),
        (f64::NAN, None),
        (f64::INFINITY, None),
        (f64::NEG_INFINITY, None),
    ] {
        assert_eq!(steps_of(x.to_bits()), wanted, "{x:e}");
    }
}

#[test]
fn gaps_of_the_engine_are_shown() {
    let mut shown = 0;
    for family in FAMILIES {
        for seed in 0..6 {
            let Some([a, b]) = pair(family, seed) else {
                continue;
            };
            // a body in a closed hollow has no way out, so no certificate shows its gap
            if family == Family::Hollow {
                let made = apart(&mesh(&a), &mesh(&b), 1e-9);
                assert!(
                    matches!(made, Err(NotMade::NoWayOut(_))),
                    "{seed}: {made:?}"
                );
                continue;
            }
            if let Some(gap) = a.gap_to(&b).unwrap() {
                let least = gap * (1.0 - 1e-6) - 1e-8;
                assert!(
                    is_shown(&a, &b, at_least(least)),
                    "{family:?} {seed}: {gap}"
                );
                shown += 1;
            }
        }
    }
    assert!(shown >= 20, "{shown}");
}

/// All pairs that `hunt` ever found where neither the engine nor a certificate knows. A user has to hear that, and never a yes
#[test]
fn pairs_that_nobody_can_tell_are_not_clear() {
    for seed in [
        100_067,
        100_148,
        100_266,
        100_386,
        7_487_106_609_484_474_774,
        8_417_231_521_975_908_106,
    ] {
        let [a, b] = pair(Family::Thin, seed).unwrap();
        assert_eq!(a.gap_to(&b).unwrap(), None, "{seed}");
        let words = "they touch on several sides in the finished object, so an overlap cannot be ruled out. Leave a gap between them";
        assert_eq!(
            relation(&a, &b).unwrap(),
            Said::NotClear(words.to_owned()),
            "{seed}"
        );
        assert!(!is_shown(&a, &b, touches(0.001)), "{seed}");
        assert!(!is_shown(&a, &b, at_least(1e-6)), "{seed}");
    }
}

#[test]
fn no_attack_gets_a_yes() {
    let mut all = Tally::default();
    let mut r = Dice::new(3);
    let plate = cube([-10.0, -10.0, -5.0], [10.0, 10.0, 0.0]);
    let above = cube([-3.0, -3.0, 0.5], [3.0, 3.0, 4.0]);
    let inner = cube([-1.0, -1.0, -3.0], [1.0, 1.0, -2.0]);
    let deep = cube([-3.0, -3.0, -0.002], [3.0, 3.0, 4.0]);
    for f in [
        False::too_far(&plate, &above, 0.500_001),
        False::too_far(&plate, &above, 3.0),
        // the surfaces are 2 mm apart
        False::too_far(&plate, &inner, 1.0),
        False::too_far(&inner, &plate, 1.0),
        False::no_touch(&plate, &inner, 0.001),
        False::no_touch(&plate, &deep, 0.001),
        False::no_touch(&deep, &plate, 0.001),
        // two certificates for one part with itself
        False::too_far(&plate, &plate, 0.001),
        False::no_touch(&plate, &plate, 0.001),
    ] {
        all.add(attack(&f, &mut r));
    }
    assert_eq!(all.wrong_yes, 0, "{all:?}");
    assert!(all.tries > 20_000, "{}", all.tries);
    for reason in REASONS {
        let count = all.reasons.get(&format!("{reason:?}"));
        assert!(count.is_some(), "{reason:?} never came");
    }
}

#[test]
fn a_part_or_claim_that_is_nothing_gets_no_yes() {
    let (a, b) = (
        mesh(&cube([0.0; 3], [1.0; 3])),
        mesh(&cube([3.0; 3], [4.0; 3])),
    );
    let right = apart(&a, &b, 1.0).unwrap();
    assert_eq!(check(&a, &b, at_least(1.0), &right), Ok(()));
    let mut none = a.clone();
    none.facets.clear();
    assert_eq!(check(&none, &b, at_least(1.0), &right), Err(No::Empty));
    let mut lost = a.clone();
    lost.corners.truncate(7);
    assert_eq!(
        check(&lost, &b, at_least(1.0), &right),
        Err(No::NoSuchCorner)
    );
    let mut odd = a.clone();
    odd.corners[3][1] = f64::NAN.to_bits();
    assert_eq!(
        check(&odd, &b, at_least(1.0), &right),
        Err(No::CornerOutOfReach)
    );
    for gap in [0.0, -0.0, -1.0, 1e-13, f64::NAN, f64::INFINITY, 2e6] {
        assert_eq!(
            check(&a, &b, at_least(gap), &right),
            Err(No::BadClaim),
            "{gap}"
        );
        assert_eq!(
            check(&a, &b, touches(gap), &right),
            Err(No::BadClaim),
            "{gap}"
        );
    }
}

#[test]
fn a_walk_that_looks_too_often_is_stopped() {
    // each triangle of the first part is compared with all of the second one, which is right and slow
    let steps = |count: usize| {
        let wall = |x: f64| {
            let corners = [[x, 0.0, 0.0], [x, 1.0, 0.0], [x, 0.0, 1.0]];
            Mesh {
                corners: corners.map(|c| c.map(f64::to_bits)).to_vec(),
                facets: vec![[0, 1, 2]; count],
            }
        };
        let (a, b) = (wall(0.0), wall(5.0));
        let right = apart(&a, &b, 1.0).unwrap();
        let mut c = certificate(&right).unwrap();
        let (last, rows) = (*c.steps.last().unwrap(), c.first.row.len());
        assert!(matches!(last, Step::Parted { .. }));
        c.steps.clear();
        // how many triangles the open pieces have, the next one last
        let mut open = vec![rows];
        while let Some(n) = open.pop() {
            if n == 1 {
                c.steps.push(last);
            } else {
                c.steps.push(Step::HalveFirst);
                open.extend([n / 2, n - n / 2]);
            }
        }
        check(&a, &b, at_least(1.0), &bytes(&c))
    };
    assert_eq!(steps(4000), Ok(()));
    assert_eq!(steps(9000), Err(No::TooManyLooks));
}

/// Searches with the mistakes that such searches have
fn broken_gap(a: &Solid, b: &Solid, mistake: usize) -> f64 {
    use feruscad_kernel::closest_on_triangle;
    let mut best = f64::INFINITY;
    for (i, p) in a.places().enumerate() {
        for (k, q) in b.places().enumerate() {
            // leaves some pairs out, as a tree does that prunes too much
            if mistake == 0 && (i + k) % 3 == 0 {
                continue;
            }
            for n in 0..3 {
                best = best.min((closest_on_triangle(p[n], q) - p[n]).len());
                // looks at the corners of one part only
                if mistake != 1 {
                    best = best.min((closest_on_triangle(q[n], p) - q[n]).len());
                }
            }
            // never looks at two edges that cross, and does not ask what lies inside of what
        }
    }
    best
}

#[test]
fn wrong_gaps_of_a_broken_engine_are_never_shown() {
    let mut wrong = [0; 3];
    for family in [
        Family::Beside,
        Family::Links,
        Family::Swallowed,
        Family::Scattered,
    ] {
        for seed in 0..12 {
            let Some([a, b]) = pair(family, seed) else {
                continue;
            };
            if a.triangle_count() * b.triangle_count() > 400_000 {
                continue;
            }
            let right = a.gap_to(&b).unwrap().unwrap_or(0.0);
            for (mistake, wrong) in wrong.iter_mut().enumerate() {
                let told = broken_gap(&a, &b, mistake);
                if told > right * 1.0001 + 1e-6 {
                    *wrong += 1;
                    assert!(
                        !is_shown(&a, &b, at_least(told)),
                        "{family:?} {seed} {mistake}: {told}, not {right}"
                    );
                }
            }
        }
    }
    assert!(wrong.iter().all(|&n| n >= 5), "{wrong:?}");
}

/// What the crate that checks files says about a fact
fn judge(parts: [(&str, &Solid); 2], fact: &str) -> Judged {
    let parts = parts.map(|(name, s)| {
        let corners = |t: [V3; 3]| t.map(|p| Point::new(p.x, p.y, p.z));
        (name.to_owned(), s.places().map(corners).collect())
    });
    let model = Model::from_corners(parts.into()).unwrap();
    model.measure(fact).unwrap()
}

/// A gem that is 2 mm deep in a plate, whose top is just above its rim
fn gem_in_plate() -> [Solid; 2] {
    let points = [
        v3(5.0, 0.0, 0.0),
        v3(0.0, 5.0, 0.0),
        v3(-5.0, 0.0, 0.0),
        v3(0.0, -5.0, 0.0),
        v3(0.0, 0.0, 2.0),
        v3(0.0, 0.0, -2.0),
    ];
    let gem = Solid::hull_of_points(&points).unwrap();
    [gem, cube([-20.0, -25.0, -30.0], [70.0, 55.0, 0.0001])]
}

#[test]
fn judge_tells_a_gem_in_a_plate_from_one_that_touches() {
    let [gem, plate] = gem_in_plate();
    let check = |plate: &Solid| judge([("gem", &gem), ("plate", plate)], "gap gem plate min 0");
    let overlap = check(&plate);
    assert_eq!(
        overlap.missed,
        ["1 gap gem plate min 0"],
        "{}",
        overlap.told
    );
    let below = cube([-20.0, -25.0, -30.0], [70.0, 55.0, -2.0]);
    let contact = check(&below);
    assert!(contact.holds(), "{}", contact.told);
}

#[test]
fn a_certificate_cannot_show_that_a_gem_deep_in_a_plate_only_touches_it() {
    let [gem, plate] = gem_in_plate();
    for width in [0.001, 0.1, 1.0] {
        assert!(!is_shown(&gem, &plate, touches(width)), "{width}");
    }
    // where it really only touches, the same claim is shown
    let below = cube([-20.0, -25.0, -30.0], [70.0, 55.0, -2.0]);
    assert!(is_shown(&gem, &below, touches(0.001)));
}

#[test]
fn moments_of_movements_that_were_called_free_are_not_shown() {
    // parts at rest that are 5 mm in each other, where touching was allowed
    let (a, b) = (
        cube([0.0; 3], [10.0; 3]),
        cube([5.0, 0.0, 0.0], [15.0, 10.0, 10.0]),
    );
    assert!(!is_shown(&a, &b, touches(0.05)));
    // a bar that goes by a wall, at the moment when it is nearest: 9.05 and 0.455 mm, where 10 and 0.5 were promised
    let wall = cube([10.0, 0.0, 0.0], [11.0, 10.0, 10.0]);
    for (low, high, gap, promised) in [(19.05, 20.05, 9.05, 10.0), (10.455, 11.455, 0.455, 0.5)] {
        let bar = cube([10.0, low, 0.0], [11.0, high, 1.0]);
        assert!(!is_shown(&wall, &bar, at_least(promised)));
        assert!(is_shown(&wall, &bar, at_least(gap - 1e-6)));
    }
    // two bars that cross in each other
    let held = cube([-50.0, -2.0, 0.0], [50.0, 2.0, 4.0]);
    let loose = cube([-2.0, -50.0, 0.0], [2.0, 50.0, 4.0]);
    assert!(!is_shown(&loose, &held, touches(0.001)));
}

#[test]
fn a_ball_gets_out_of_a_cage_with_openings_and_not_out_of_a_closed_one() {
    let cube = |s: f64| block(v3(s, s, s), BoxPosition::Center(ORIGIN)).unwrap();
    let hollow = cube(12.0).cut(&cube(9.0)).unwrap();
    let inner = cube(8.0);
    assert!(!is_shown(&hollow, &inner, at_least(0.4)));
    let opening = block(v3(3.0, 3.0, 20.0), BoxPosition::Center(v3(2.0, 1.0, 0.0))).unwrap();
    assert!(is_shown(
        &hollow.cut(&opening).unwrap(),
        &inner,
        at_least(0.4)
    ));
}
