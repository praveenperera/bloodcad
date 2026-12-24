//! What joining, cutting and intersecting give, judged with whole numbers of any length

use bloodcad_kernel::trig::sin_cos;
use bloodcad_kernel::{
    BoxPosition, Loop, Profile, ShapeErrorKind, Solid, Tolerance, V3, block, extrude, v2, v3,
};
use bloodcad_stress::hostile::judge::HostileVerdict;
use bloodcad_stress::hostile::recipes::{Hostile, Recipe};

/// The verdicts of the first seeds of a family
fn verdicts(family: Hostile, seeds: u64) -> Vec<HostileVerdict> {
    let all: Vec<HostileVerdict> = (1..=seeds)
        .filter_map(|seed| Some(Recipe::build(family, seed).ok()?.judged(seed, 100)))
        .collect();
    assert!(all.len() as u64 > seeds / 8, "{family:?}: {}", all.len());
    all
}

/// What has to hold for every result, however hostile the solids are
fn assert_sound(family: Hostile, seeds: u64) -> Vec<HostileVerdict> {
    let all = verdicts(family, seeds);
    for v in &all {
        assert!(!v.open && !v.is_crossing_known, "{family:?}: {v:?}");
        // crossings below 1.1 specks are not looked for
        assert!(v.crossed_by() <= 2.2e-5, "{family:?}: {v:?}");
        assert_eq!(v.refused, None, "{family:?}: {v:?}");
    }
    all
}

#[test]
fn blocks_with_whole_corners_give_the_exact_solid() {
    for v in assert_sound(Hostile::Whole, 120) {
        assert_eq!(v.astray_by(), 0.0, "{v:?}");
        // nothing is left of some, and they stop there
        assert!(v.places > 20, "{v:?}");
        assert!(
            v.volume_off.map_or(v.named == 0, |off| off.abs() < 1e-10),
            "{v:?}"
        );
        assert!(v.misnamed.is_none_or(|(off, _)| off < 1e-12), "{v:?}");
    }
}

#[test]
fn plates_that_people_draw_have_no_wrong_place() {
    for v in assert_sound(Hostile::Ordinary, 40) {
        assert!(v.places > 80 && v.named > 20, "{v:?}");
        assert_eq!(v.astray_by(), 0.0, "{v:?}");
        assert!(v.books_off < 1e-6 && v.swapped_off < 1e-5, "{v:?}");
        assert!(!v.swapped_refused, "{v:?}");
        assert!(v.misnamed.is_some_and(|(off, _)| off < 1e-5), "{v:?}");
    }
}

#[test]
fn hostile_solids_go_wrong_by_less_than_a_thin_wall() {
    // walls and tips of a few specks can go, and nothing deeper does
    for (family, seeds) in [
        (Hostile::Planes, 1500),
        (Hostile::TurnedPlanes, 1500),
        (Hostile::LongPlanes, 1500),
        (Hostile::Hinge, 300),
        (Hostile::Tips, 400),
        (Hostile::Slivers, 300),
        (Hostile::Tangent, 30),
        (Hostile::Walls, 150),
        (Hostile::Hollow, 150),
    ] {
        for v in assert_sound(family, seeds) {
            assert!(v.astray_by() < 5e-5, "{family:?}: {v:?}");
        }
    }
}

fn between(low: V3, high: V3) -> Solid {
    block(high - low, BoxPosition::Corner(low)).unwrap()
}

/// A round piece of pie with a radius of 1 mm, whose outline has points 0.000018 mm apart
fn dense(count: u32) -> Solid {
    let mut points: Vec<_> = (0..=count)
        .map(|i| {
            let (s, c) = sin_cos(1.8e-5 * f64::from(i));
            v2(c, s)
        })
        .collect();
    points.push(v2(0.0, 0.0));
    let outline = Profile::new(Loop::polygon(&points).unwrap()).unwrap();
    extrude(&outline, 2.0, Tolerance::STANDARD).unwrap()
}

#[test]
#[ignore = "open: a corner walks along a run of edges shorter than a speck, and takes the solid with it"]
fn a_corner_stays_beside_a_run_of_short_edges() {
    let tip = between(v3(-0.005, -0.005, 1.5), v3(0.005, 0.005, 3.0));
    for count in [60, 300, 1000] {
        let part = dense(count);
        // less than a speck of it can be in the tip, and that counts as nothing
        let shared = part.intersect(&tip).map_or(0.0, |s| s.volume());
        let lost = part.volume() - part.cut(&tip).unwrap().volume() - shared;
        // no more than a speck off everywhere
        assert!(lost.abs() < 2.0 * 2.0 * 2e-5 * 2.1, "{count}: {lost:e}");
    }
}

#[test]
fn sheets_under_two_specks_can_count_as_nothing_in_one_order() {
    // a thick one and a flat one that stand at a right angle, with a step of 0.000015 mm
    let sheets = |a: f64, b: f64| {
        [
            between(v3(4.92446, 0.41796, 0.04), v3(4.92446 + a, 2.55398, 4.26)),
            between(
                v3(0.692134, 0.417945, 0.04),
                v3(4.92446, 0.417945 + b, 4.26),
            ),
        ]
    };
    let volume = |p: &Solid, q: &Solid| p.union(q).map(|s| s.volume()).map_err(|e| e.kind);
    let [one, other] = sheets(2.6e-5, 3e-5);
    assert!(volume(&other, &one).unwrap() > 7e-4);
    match volume(&one, &other) {
        Ok(v) => assert!(v > 7e-4, "{v}"),
        Err(e) => assert_eq!(e, ShapeErrorKind::Nothing),
    }
    // from two and a half specks on, both orders keep them
    let [one, other] = sheets(5e-5, 5e-5);
    for (p, q) in [(&one, &other), (&other, &one)] {
        assert!(volume(p, q).unwrap() > 1.2e-3);
    }
}
